//! The outbox kept across quitting (O4, plan step C5.4; docs/02 §15.1):
//! your messages on their way, or failed, kept in the [`LocalStore`] the
//! host hands over ([`Engine::keep_outbox`]), so quitting (or a crash)
//! loses none.
//!
//! - **What is kept:** each send in the store's outbox (the
//!   [`kizuna_client_store::Messages`] outbox): what it carries, when it
//!   was written, the idempotency key it went with ([`Backend::key`]), how
//!   many runs sent it, and whether it failed and why (`record`). Written
//!   as it is queued, and at each poll whatever changed: put when its key
//!   or state changes, deleted once it leaves the outbox (the server's
//!   answer, its approval from review, Retry and Discard, signing out).
//!   A send held for review isn't kept: the server has it, and sent again
//!   it would be held again (docs/02, 10.4).
//! - **Opened with the next run** for the same person: what was on its
//!   way goes again under the key it went with
//!   ([`Backend::send_keyed`]), in the order written, so the server runs
//!   it once (docs/02 §9.1) and answers with its first result if it did;
//!   one never sent goes as a new send. One written more than
//!   [`IDEMPOTENCY_WINDOW_HOURS`] ago (the server may have forgotten its
//!   key), one that went with no key known, and one that had failed come
//!   back failed: "Not sent", Retry and Discard. Retry sends it under its
//!   kept key.
//! - **Whose:** each key starts with the signed-in person's id; another
//!   person's are deleted when opened, never shown or sent. Signing out,
//!   a sign-in, or the server ending the session wipes the whole store
//!   ([`LocalStore::wipe`]), as it does what else the device kept of the
//!   person (F-C33).
//! - **Bounded:** at most [`OUTBOX_MAX`] sends and [`OUTBOX_BYTES_MAX`]
//!   bytes of words wait (kept or not); one more is refused at once
//!   ([`OUTBOX_FULL`]).
//! - **Never fatal:** a kept send that can't be read is dropped with a
//!   line in the log; a store that can't be read or written is let go,
//!   the outbox staying in memory as before, said once in the log (a
//!   damaged one is wiped). Nothing on screen says so: no status shows
//!   it yet.
//!
//! [`Backend::key`]: kizuna_client_core::backend::Backend::key
//! [`Backend::send_keyed`]: kizuna_client_core::backend::Backend::send_keyed

mod formatted;
mod record;

use std::collections::{BTreeMap, BTreeSet};

use kizuna_client_core::backend::body::Span;
use kizuna_client_core::backend::{
    BackendError, Command, CommandId, Formatted, IDEMPOTENCY_WINDOW_HOURS, IdempotencyKey, Moment,
    PersonId, Refusal, SendOptions,
};
use kizuna_client_store::{Delivery, LocalId, Outgoing};

use crate::local_store::{Batch, Entry, LocalStore, StoreError, Table};
use crate::{Effect, Engine, requests};
pub(crate) use record::{FORMAT, json_error};
use record::{KeptSend, Owner};

/// The most of your sends that may wait at once (on their way, failed or
/// held, kept or not). Someone offline for a day writes a few dozen; 200
/// is far past that and keeps opening, scanning and sending them again
/// quick.
pub const OUTBOX_MAX: usize = 200;

/// The most bytes of words they may hold together (2 MiB): what the store
/// keeps and memory holds stays small, even at the longest body (~64 of
/// those), and typical messages never reach it before [`OUTBOX_MAX`].
pub const OUTBOX_BYTES_MAX: usize = 2 * 1024 * 1024;

/// Why a send is refused when the outbox is full (beside what was typed).
pub const OUTBOX_FULL: &str =
    "Too many messages are waiting to send. Wait for them to go, or delete those not sent.";

/// [`IDEMPOTENCY_WINDOW_HOURS`] in milliseconds.
const WINDOW_MS: i64 = IDEMPOTENCY_WINDOW_HOURS as i64 * 3_600_000;

/// The outbox's store, and what each send in it was kept as.
#[derive(Default)]
pub(crate) struct KeptOutbox {
    /// `None`: kept in memory only (none handed over, or let go).
    store: Option<Box<dyn LocalStore>>,
    /// The signed-in person's id, which starts each key.
    owner: Owner,
    rows: BTreeMap<LocalId, Row>,
    /// The next send's number.
    next_seq: u64,
}

/// One kept send, as last written.
#[derive(Debug, Clone)]
struct Row {
    seq: u64,
    key: Option<IdempotencyKey>,
    attempts: u32,
    failed: Option<BackendError>,
    /// Written again at the next write, changed or not.
    dirty: bool,
}

impl Engine {
    /// Keeps the outbox in `store` from now on (O4): the store the host
    /// opened for the signed-in person on this server, after
    /// [`crate::Intent::SignedIn`] or at launch with the session restored.
    /// What an earlier run kept for them comes back now: sends on their
    /// way go again under their keys, the rest show "Not sent" (`wall_ms`:
    /// this computer's time, ms since the epoch, for how old each is).
    /// Poll after it. False if it isn't kept (nobody signed in, one
    /// already kept, or the store failed: the outbox stays in memory, and
    /// the log says why).
    pub fn keep_outbox(
        &mut self,
        mut store: Box<dyn LocalStore>,
        wall_ms: i64,
        now: Moment,
    ) -> bool {
        let Some(author) = self.outbox_owner() else {
            self.warn_outbox("nobody is signed in");
            return false;
        };
        if self.kept.store.is_some() {
            self.warn_outbox("one is kept already");
            return false;
        }
        let entries = match open(store.as_mut()) {
            Ok(entries) => entries,
            Err(e) => {
                self.store_failed(store, &e);
                return false;
            }
        };
        let owner = *author.as_bytes();
        let mut batch = Batch::new();
        let found = self.read_kept(entries, &owner, &mut batch);
        self.kept.owner = owner;
        self.kept.next_seq = found.last().map_or(0, |(seq, _)| seq.saturating_add(1));
        for (seq, send) in found {
            self.restore(seq, send, author, wall_ms, now);
        }
        // The drafts the server doesn't have yet are kept beside it (G97).
        if let Err(e) = self.restore_drafts(store.as_ref(), &owner, &mut batch) {
            self.store_failed(store, &e);
            return false;
        }
        if !batch.is_empty()
            && let Err(e) = store.apply(&batch)
        {
            self.store_failed(store, &e);
            return false;
        }
        self.kept.store = Some(store);
        self.keep_outbox_now();
        self.kept.store.is_some()
    }

    /// Writes what changed in the outbox since the last write: each poll,
    /// and as a send is queued.
    pub(crate) fn keep_outbox_now(&mut self) {
        let KeptOutbox {
            store: Some(store),
            owner,
            rows,
            next_seq,
        } = &mut self.kept
        else {
            return;
        };
        let mut batch = Batch::new();
        let mut seen = BTreeSet::new();
        let mut broken = None;
        for o in self.messages.all_outgoing() {
            let failed = match &o.delivery {
                Delivery::Sending | Delivery::Queued => None,
                Delivery::Failed(why) => Some(why.clone()),
                // The server has it; sent again it would be held again.
                Delivery::Held(_) | Delivery::Rejected(_) => continue,
            };
            seen.insert(o.local_id);
            let row = rows.entry(o.local_id).or_insert_with(|| {
                let seq = *next_seq;
                *next_seq = next_seq.saturating_add(1);
                Row {
                    seq,
                    key: None,
                    attempts: 0,
                    failed: None,
                    dirty: true,
                }
            });
            if let Some(id) = o.command_id() {
                if row.key.is_none()
                    && let Some(key) = self.backend.key(id)
                {
                    row.key = Some(key);
                    row.dirty = true;
                }
                if row.attempts == 0 {
                    row.attempts = 1;
                    row.dirty = true;
                }
            }
            if row.failed != failed {
                row.failed = failed;
                row.dirty = true;
            }
            if row.dirty {
                row.dirty = false;
                match record::encode(&kept_send(o, row)) {
                    Ok(value) => {
                        batch.put(Table::Outbox, record::key(owner, row.seq), value);
                    }
                    Err(why) => broken = Some(why),
                }
            }
        }
        rows.retain(|local, row| {
            let keep = seen.contains(local);
            if !keep {
                batch.delete(Table::Outbox, record::key(owner, row.seq));
            }
            keep
        });
        let result = match broken {
            Some(why) => Err(StoreError::Unavailable(why)),
            None if batch.is_empty() => Ok(()),
            None => store.apply(&batch),
        };
        if let Err(e) = result
            && let Some(store) = self.kept.store.take()
        {
            self.store_failed(store, &e);
        }
    }

    /// There is room in the outbox for a send of `text` with `options`
    /// ([`OUTBOX_MAX`], [`OUTBOX_BYTES_MAX`]).
    pub(crate) fn outbox_has_room(&self, text: &str, options: &SendOptions) -> bool {
        let all = self.messages.all_outgoing();
        let bytes = all
            .iter()
            .map(|o| words(o.body.text(), &o.options))
            .fold(words(text, options), usize::saturating_add);
        all.len() < OUTBOX_MAX && bytes <= OUTBOX_BYTES_MAX
    }

    /// Sends `command` for your message `local`, which has no command in
    /// this run: under the key it was kept with (an earlier run's), else
    /// as a new command.
    pub(crate) fn send_unsent(
        &mut self,
        local: LocalId,
        command: Command,
        now: Moment,
    ) -> CommandId {
        let key = self.kept.rows.get(&local).and_then(|row| row.key);
        let Some(key) = key else {
            return self.send(command, now);
        };
        let id = self.backend.send_keyed(command.clone(), key, now);
        self.retrying.sent(id, command);
        self.unanswered_now(id);
        id
    }

    /// The key your send `local` was kept with, from an earlier run (O4):
    /// how its message is known when it has no command in this run (O7).
    pub(crate) fn kept_key(&self, local: LocalId) -> Option<IdempotencyKey> {
        self.kept.rows.get(&local).and_then(|row| row.key)
    }

    /// Whose store is held (O5's snapshots go in it too): the person's id,
    /// while one is.
    pub(crate) fn local_owner(&self) -> Option<Owner> {
        self.kept.store.as_ref().map(|_| self.kept.owner)
    }

    /// Applies the batch `make` builds to the store held, if one is (O5's
    /// snapshots), where the store builds it ([`LocalStore::apply_made`]);
    /// what couldn't be kept is said, and a store that fails is let go as
    /// the outbox's own writes do.
    pub(crate) fn apply_local_made(&mut self, make: crate::local_store::MakeBatch) {
        let Some(store) = self.kept.store.as_mut() else {
            return;
        };
        match store.apply_made(make) {
            Ok(warnings) => {
                for why in warnings {
                    self.effects
                        .push(Effect::Warn(format!("the snapshots kept: {why}")));
                }
            }
            Err(e) => {
                if let Some(store) = self.kept.store.take() {
                    self.store_failed(store, &e);
                }
            }
        }
    }

    /// Applies `batch` to the store held, if one is; one that fails is let
    /// go, as the outbox's own writes do.
    pub(crate) fn apply_local(&mut self, batch: &Batch) {
        let Some(store) = self.kept.store.as_mut() else {
            return;
        };
        if let Err(e) = store.apply(batch)
            && let Some(store) = self.kept.store.take()
        {
            self.store_failed(store, &e);
        }
    }

    /// Waits until everything given to the store held is written (the app
    /// quits; the computer sleeps); one that fails is let go.
    pub fn flush_local(&mut self) {
        let Some(store) = self.kept.store.as_mut() else {
            return;
        };
        if let Err(e) = store.flush()
            && let Some(store) = self.kept.store.take()
        {
            self.store_failed(store, &e);
        }
    }

    /// Someone else, or nobody, is signed in now: the store goes, wiped
    /// with all it kept of the person; the outbox stays in memory until
    /// the host hands over the next person's.
    pub(crate) fn forget_kept_outbox(&mut self) {
        let kept = std::mem::take(&mut self.kept);
        self.kept_drafts.clear();
        if let Some(store) = kept.store
            && let Err(e) = store.wipe()
        {
            self.effects
                .push(Effect::Warn(format!("wiping the kept outbox: {e}")));
        }
    }

    /// Whose outbox (and snapshots, O5) is kept: the signed-in person's
    /// (live).
    pub(crate) fn outbox_owner(&self) -> Option<PersonId> {
        let account = self.account.as_ref().filter(|_| self.live)?;
        PersonId::parse(&account.principal.id).ok()
    }

    /// The person's kept sends among `entries`, in the order written; the
    /// rest (another person's, or damaged) deleted in `batch`, and said.
    fn read_kept(
        &mut self,
        entries: Vec<Entry>,
        owner: &Owner,
        batch: &mut Batch,
    ) -> Vec<(u64, KeptSend)> {
        let mut found = Vec::new();
        let mut others = 0_usize;
        for entry in entries {
            let Some(seq) = record::seq_of(&entry.key, owner) else {
                others += 1;
                batch.delete(Table::Outbox, entry.key);
                continue;
            };
            match record::decode(&entry.value) {
                Ok(send) if found.len() < OUTBOX_MAX => found.push((seq, send)),
                Ok(_) => {
                    self.warn_outbox("a kept send past the most that wait: dropped");
                    batch.delete(Table::Outbox, entry.key);
                }
                Err(why) => {
                    self.warn_outbox(&format!("a kept send can't be read ({why}): dropped"));
                    batch.delete(Table::Outbox, entry.key);
                }
            }
        }
        if others > 0 {
            self.warn_outbox(&format!(
                "{others} kept for someone else: dropped, never shown or sent"
            ));
        }
        found
    }

    /// Shows kept send number `seq` again, and sends it if it may go by
    /// itself.
    fn restore(&mut self, seq: u64, send: KeptSend, author: PersonId, wall_ms: i64, now: Moment) {
        let local = self.messages.asked_send_with(
            None,
            send.channel,
            send.text.clone(),
            send.options.clone(),
            author,
            send.written_at_ms,
        );
        let too_old = wall_ms.saturating_sub(send.written_at_ms) > WINDOW_MS;
        let went_unkeyed = send.key.is_none() && send.attempts > 0;
        let why = match &send.failed {
            Some(why) => Some(why.clone()),
            None if too_old || went_unkeyed => Some(BackendError::Refused(Refusal::NotConnected)),
            None => None,
        };
        let mut row = Row {
            seq,
            key: send.key,
            attempts: send.attempts,
            failed: why.clone(),
            dirty: send.failed.is_none() && why.is_some(),
        };
        if let Some(why) = why {
            self.messages.not_sent(local, why);
            self.kept.rows.insert(local, row);
            return;
        }
        if row.key.is_some() {
            row.attempts = row.attempts.saturating_add(1);
            row.dirty = true;
        }
        self.kept.rows.insert(local, row);
        let command = requests::send_message(send.channel, send.text, send.options);
        let id = self.send_unsent(local, command, now);
        self.messages.sent_as(local, id);
    }

    /// The store failed: it is let go (wiped if damaged), and the outbox
    /// stays in memory; said once in the log.
    fn store_failed(&mut self, store: Box<dyn LocalStore>, e: &StoreError) {
        self.kept.rows.clear();
        self.warn_outbox(&format!("{e}; kept in memory only now"));
        if matches!(e, StoreError::Damaged(_))
            && let Err(e) = store.wipe()
        {
            self.warn_outbox(&format!("wiping it: {e}"));
        }
    }

    /// A line in the log about the kept outbox.
    fn warn_outbox(&mut self, what: &str) {
        self.effects
            .push(Effect::Warn(format!("the kept outbox: {what}")));
    }
}

/// The store's outbox, its layout checked (set in a new one).
fn open(store: &mut dyn LocalStore) -> Result<Vec<Entry>, StoreError> {
    match store.format()? {
        0 => {
            let mut batch = Batch::new();
            batch.set_format(record::FORMAT);
            store.apply(&batch)?;
        }
        record::FORMAT => {}
        newer => {
            return Err(StoreError::Unavailable(format!(
                "kept by a newer build (layout {newer}), left as it is"
            )));
        }
    }
    store.scan(Table::Outbox, &[])
}

/// What `o` is kept as, with what `row` knows.
fn kept_send(o: &Outgoing, row: &Row) -> KeptSend {
    KeptSend {
        channel: o.channel,
        text: o.body.text().to_owned(),
        options: o.options.clone(),
        written_at_ms: o.written_at_ms,
        key: row.key,
        attempts: row.attempts,
        failed: row.failed.clone(),
    }
}

/// The bytes of words a send holds (its body, a formatted body's links, a
/// new post's title, and its files' ids as kept: 36 characters each).
fn words(text: &str, options: &SendOptions) -> usize {
    text.len()
        .saturating_add(options.formatted.as_ref().map_or(0, links))
        .saturating_add(options.new_post.as_ref().map_or(0, |p| p.title.len()))
        .saturating_add(options.files.len().saturating_mul(36))
}

/// The bytes of a formatted body's links (its text is the send's).
fn links(formatted: &Formatted) -> usize {
    formatted
        .lines
        .iter()
        .flat_map(|l| &l.spans)
        .filter_map(|s| match s {
            Span::Text { marks, .. } => marks.link.as_ref().map(String::len),
            Span::Mention(_) => None,
        })
        .fold(0, usize::saturating_add)
}
