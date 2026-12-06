//! History (slice 6.2; docs/03 §5.5, §5.9): a page of a channel's
//! messages, opened for the reader.
//!
//! - **Who may read:** `see` on the channel (decision cache; fail closed).
//!   No such channel and no permission get the same answer
//!   (`CANNOT_READ`), so a channel can't be probed.
//! - **The page** comes from messaging (`Messaging::page`: the newest,
//!   before or after a seq, around a seq or a message), at most
//!   `HISTORY_PAGE_MAX` messages.
//! - **Its keys** load together: one query and one Transit batch call for
//!   those not cached (`Keys::load`); cached keys never reach OpenBao.
//!   OpenBao down with a key not cached refuses the whole page as
//!   unavailable; never part of it in the clear and part missing.
//! - **Each body** opens with its row's AAD (channel, id, author, kind,
//!   key: `kizuna_module_messaging::body_aad`), then decodes as the
//!   contract's `Body` or `SystemEvent`. A message whose key is gone
//!   (destroyed, docs/03 §11.4) comes back `unreadable`, in its place. So
//!   does one that fails to open or decode, which also means the row was
//!   altered or is broken: that is logged as an error, and the rest of the
//!   page is unaffected.
//!
//! The joiner's own devices may miss the head of their "joined" message
//! (6.1: who hears is checked against SpiceDB, which learns of the join a
//! moment later); the next page read shows it.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, Message as _, fetch_history::Anchor as Asked};
use kizuna_module_access::Question;
use kizuna_module_messaging::{Anchor, BODY_FORMAT_PROTO, Kind, Stored, body_aad};
use uuid::Uuid;

use super::messages::{CANT_READ_NOW, bytes};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The page size asked for, as served: 0 means the most.
fn page_size(asked: u32) -> usize {
    let max = contract::HISTORY_PAGE_MAX;
    let n = if asked == 0 { max } else { asked.min(max) };
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// A seq from the wire (u64) as stored (i64); past the largest is the
/// largest.
fn seq(s: u64) -> i64 {
    i64::try_from(s).unwrap_or(i64::MAX)
}

/// The anchor asked for; none set reads the newest.
fn anchor(asked: Option<&Asked>) -> Result<Anchor, Error> {
    Ok(match asked {
        None | Some(Asked::Latest(_)) => Anchor::Latest,
        Some(Asked::BeforeSeq(s)) => Anchor::Before(seq(*s)),
        Some(Asked::AfterSeq(s)) => Anchor::After(seq(*s)),
        Some(Asked::AroundSeq(s)) => Anchor::Around(seq(*s)),
        Some(Asked::AroundId(id)) => {
            Anchor::AroundId(Uuid::from_slice(id).map_err(|_| Error::Invalid(MALFORMED.into()))?)
        }
    })
}

/// `m` as the contract carries it: opened with `key`, or unreadable.
fn opened(m: Stored, key: Option<&kizuna_module_crypto::DataKey>) -> contract::ChatMessage {
    let kind = match m.kind {
        Kind::Default => contract::MessageKind::Default,
        Kind::System => contract::MessageKind::System,
    };
    let mut out = contract::ChatMessage {
        channel_id: bytes(m.channel_id),
        id: bytes(m.id),
        seq: u64::try_from(m.seq).unwrap_or(0),
        author_id: bytes(m.author_id),
        kind: kind.into(),
        created_at_ms: m.created_at_ms,
        ..contract::ChatMessage::default()
    };
    let Some(key) = key else {
        // Its key is destroyed (or missing): kept in its place, unreadable.
        out.unreadable = true;
        return out;
    };
    let aad = body_aad(m.channel_id, m.id, m.author_id, m.kind, m.key_id);
    let decoded = key
        .open(&m.body_ct, &m.body_nonce, &aad)
        .ok()
        .filter(|_| m.body_format == BODY_FORMAT_PROTO)
        .and_then(|plain| match m.kind {
            Kind::Default => contract::Body::decode(plain.as_slice())
                .ok()
                .map(|b| out.body = Some(b)),
            Kind::System => contract::SystemEvent::decode(plain.as_slice())
                .ok()
                .map(|e| out.system = Some(e)),
        });
    if decoded.is_none() {
        tracing::error!(
            channel = %m.channel_id,
            message = %m.id,
            seq = m.seq,
            key = %m.key_id,
            "a stored message failed its integrity check or doesn't decode: altered or broken"
        );
        out.unreadable = true;
    }
    out
}

impl Workspaces {
    /// `stored` opened, in order: their keys loaded together (one query
    /// and one Transit batch call for those not cached), each body opened
    /// or marked unreadable (history and resync share this).
    ///
    /// # Errors
    /// `Down` when keys can't be had (not set up, or OpenBao down and a key
    /// not cached); `Unavailable` when a module fails.
    pub(super) async fn open_all(
        &self,
        stored: Vec<Stored>,
    ) -> Result<Vec<contract::ChatMessage>, Error> {
        if stored.is_empty() {
            return Ok(Vec::new());
        }
        let vault = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
        let mut ids: Vec<Uuid> = stored.iter().map(|m| m.key_id).collect();
        ids.sort_unstable();
        ids.dedup();
        let keys = vault.load(&ids).await.map_err(|e| match e {
            kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
            other => unavailable(other),
        })?;
        Ok(stored
            .into_iter()
            .map(|m| {
                let key = keys.get(&m.key_id);
                opened(m, key)
            })
            .collect())
    }

    /// A page of `asked`'s channel for `principal`, opened.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`CANNOT_READ`) without
    /// see or for no such channel; `NotFound` (`NO_SUCH_MESSAGE`) for an
    /// `around_id` not in the channel; `Down` when keys can't be had (not
    /// set up, or OpenBao down and a key not cached); `Unavailable` when a
    /// module fails.
    pub async fn fetch_history(
        &self,
        principal: Uuid,
        asked: &contract::FetchHistory,
    ) -> Result<contract::History, Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let anchor = anchor(asked.anchor.as_ref())?;
        let Some(&ws) = self.places(&[channel]).await?.get(&channel) else {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        };
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace: Some(ws),
                    channel,
                    permission: ChannelPermission::View,
                },
            )
            .await;
        if !may {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        }
        let page = self
            .messaging
            .page(channel, anchor, page_size(asked.limit))
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(contract::NO_SUCH_MESSAGE.into()))?;
        Ok(contract::History {
            messages: self.open_all(page.messages).await?,
            more_before: page.more_before,
            more_after: page.more_after,
            last_seq: u64::try_from(page.last_seq).unwrap_or(0),
        })
    }
}

#[cfg(test)]
mod tests {
    //! Against a real PostgreSQL and SpiceDB, as the workspace tests, with
    //! an in-memory KEK standing in for OpenBao Transit.

    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use kizuna_contract_authz::Rule;
    use kizuna_contract_conversation as conv;
    use kizuna_contract_directory as directory;
    use kizuna_module_access::{Access, Who};
    use kizuna_module_crypto::testing::FakeKek;
    use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
    use kizuna_module_messaging::Messaging;

    use super::super::tests::{World, join, relay_all, service};
    use super::*;

    /// A node of its own (its key cache cold) on the same KEK.
    fn node(world: &World, access: &Access, kek: &Arc<FakeKek>) -> Workspaces {
        let kek: Arc<dyn Kek> = kek.clone();
        service(world, access).with_keys(Some(Keys::new(
            world.pool.clone(),
            kek,
            KeyCacheConfig::default(),
        )))
    }

    fn uuid(b: &[u8]) -> Uuid {
        Uuid::from_slice(b).unwrap()
    }

    async fn channel(w: &Workspaces, made: &directory::Workspace, name: &str) -> Uuid {
        let owner = uuid(&made.owner_id);
        let list = w.fetch_channels(owner, &made.id).await.unwrap();
        uuid(&list.channels.iter().find(|c| c.name == name).unwrap().id)
    }

    async fn send(w: &Workspaces, who: Uuid, channel: Uuid, text: &str) {
        w.send_message(
            who,
            &contract::SendMessage {
                channel_id: bytes(channel),
                body: Some(contract::Body { text: text.into() }),
            },
        )
        .await
        .unwrap();
    }

    fn ask(channel: Uuid, anchor: Option<Asked>, limit: u32) -> contract::FetchHistory {
        contract::FetchHistory {
            channel_id: bytes(channel),
            anchor,
            limit,
        }
    }

    async fn read(
        w: &Workspaces,
        who: Uuid,
        channel: Uuid,
        anchor: Option<Asked>,
        limit: u32,
    ) -> Result<contract::History, Error> {
        w.fetch_history(who, &ask(channel, anchor, limit)).await
    }

    fn seqs(page: &contract::History) -> Vec<u64> {
        page.messages.iter().map(|m| m.seq).collect()
    }

    fn text(m: &contract::ChatMessage) -> Option<&str> {
        m.body.as_ref().map(|b| b.text.as_str())
    }

    /// Ada's team with Bo in it, and #random with `n` messages "m{seq}",
    /// Ada writing the odd ones and Bo the even.
    async fn studio(
        world: &World,
        access: &Access,
        kek: &Arc<FakeKek>,
        n: u64,
    ) -> (Workspaces, directory::Workspace, Uuid, Uuid, Uuid) {
        let w = node(world, access, kek);
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let made = w
            .create(ada, "Studio", directory::Kind::Team)
            .await
            .unwrap();
        join(&w, access, &made, &[bo]).await;
        let random = channel(&w, &made, "random").await;
        for seq in 1..=n {
            let who = if seq % 2 == 1 { ada } else { bo };
            send(&w, who, random, &format!("m{seq}")).await;
        }
        (w, made, random, ada, bo)
    }

    /// Slice 6.2's paging through the app: every anchor and both ends,
    /// opened for whoever can see the channel and refused alike to a
    /// stranger, a member who can't see it and a channel that doesn't
    /// exist.
    #[tokio::test]
    async fn pages_open_for_whoever_can_see_the_channel() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let (w, made, random, ada, bo) = studio(&world, &access, &kek, 130).await;
        let ws = uuid(&made.id);

        // The newest page (no anchor, no limit): 120, oldest first.
        let page = read(&w, bo, random, None, 0).await.unwrap();
        assert_eq!(seqs(&page), (11..=130).collect::<Vec<_>>());
        assert!(page.more_before && !page.more_after);
        assert_eq!(page.last_seq, 130);
        for m in &page.messages {
            assert!(!m.unreadable);
            assert_eq!(text(m), Some(format!("m{}", m.seq).as_str()));
            let author = if m.seq % 2 == 1 { ada } else { bo };
            assert_eq!(uuid(&m.author_id), author);
            assert_eq!(uuid(&m.channel_id), random);
            assert_eq!(m.kind(), contract::MessageKind::Default);
            assert!(m.system.is_none());
            assert!(m.created_at_ms > 0);
        }
        let latest = read(&w, bo, random, Some(Asked::Latest(contract::Latest {})), 0)
            .await
            .unwrap();
        assert_eq!(latest, page, "`latest` is the default");

        // Scrolling back: the rest, and nothing older.
        let older = read(&w, bo, random, Some(Asked::BeforeSeq(11)), 0)
            .await
            .unwrap();
        assert_eq!(seqs(&older), (1..=10).collect::<Vec<_>>());
        assert!(!older.more_before && older.more_after);
        // Catching up after a gap, and when there's nothing new.
        let newer = read(&w, bo, random, Some(Asked::AfterSeq(125)), 0)
            .await
            .unwrap();
        assert_eq!(seqs(&newer), [126, 127, 128, 129, 130]);
        assert!(newer.more_before && !newer.more_after);
        let none = read(&w, bo, random, Some(Asked::AfterSeq(130)), 0)
            .await
            .unwrap();
        assert!(none.messages.is_empty() && none.more_before && !none.more_after);
        assert_eq!(none.last_seq, 130);
        // Around a seq, at both ends; around a message (a jump to it).
        let first = read(&w, bo, random, Some(Asked::AroundSeq(1)), 5)
            .await
            .unwrap();
        assert_eq!(seqs(&first), [1, 2, 3, 4, 5]);
        assert!(!first.more_before && first.more_after);
        let last = read(&w, bo, random, Some(Asked::AroundSeq(130)), 5)
            .await
            .unwrap();
        assert_eq!(seqs(&last), [126, 127, 128, 129, 130]);
        assert!(last.more_before && !last.more_after);
        let one = older.messages[0].clone();
        let fiftieth = page
            .messages
            .iter()
            .find(|m| m.seq == 50)
            .unwrap()
            .id
            .clone();
        let around = read(&w, bo, random, Some(Asked::AroundId(fiftieth)), 3)
            .await
            .unwrap();
        assert_eq!(seqs(&around), [49, 50, 51]);
        assert!(around.more_before && around.more_after);
        // Past either end: clamped; too many asked: the page's most.
        let past = read(&w, bo, random, Some(Asked::BeforeSeq(u64::MAX)), 1_000)
            .await
            .unwrap();
        assert_eq!(past, page);
        let start = read(&w, bo, random, Some(Asked::AroundSeq(0)), 2)
            .await
            .unwrap();
        assert_eq!(seqs(&start), [1, 2]);
        assert_eq!(start.messages[0], one);

        // #general holds Bo's "joined": a system message about him. (His
        // own devices may have missed its head; this is where they see it.)
        let general = uuid(&made.default_channel.as_ref().unwrap().id);
        let joined = read(&w, bo, general, None, 0).await.unwrap();
        assert_eq!(seqs(&joined), [1]);
        let m = &joined.messages[0];
        assert_eq!(
            (m.kind(), uuid(&m.author_id), m.body.is_none(), m.unreadable),
            (contract::MessageKind::System, bo, true, false)
        );
        assert_eq!(
            m.system.as_ref().unwrap().event,
            Some(contract::system_event::Event::Joined(contract::Joined {}))
        );
        // A message of another channel, or none: not here.
        for id in [m.id.clone(), bytes(Uuid::now_v7())] {
            assert_eq!(
                read(&w, bo, random, Some(Asked::AroundId(id)), 0).await,
                Err(Error::NotFound(contract::NO_SUCH_MESSAGE.into()))
            );
        }

        // A new channel: nothing yet.
        let quiet = w
            .create_channel(
                ada,
                &conv::CreateChannel {
                    workspace_id: made.id.clone(),
                    name: "quiet".into(),
                    ..conv::CreateChannel::default()
                },
            )
            .await
            .unwrap();
        let quiet = uuid(&quiet.value.id);
        relay_all(&access).await;
        for anchor in [None, Some(Asked::AroundSeq(1)), Some(Asked::AfterSeq(0))] {
            let empty = read(&w, bo, quiet, anchor, 0).await.unwrap();
            assert_eq!(empty, contract::History::default());
        }

        // Malformed: refused as such.
        for bad in [
            ask(random, Some(Asked::AroundId(vec![1, 2, 3])), 0),
            contract::FetchHistory {
                channel_id: vec![9; 3],
                ..contract::FetchHistory::default()
            },
        ] {
            assert!(matches!(
                w.fetch_history(bo, &bad).await,
                Err(Error::Invalid(_))
            ));
        }
        // A stranger and a channel that doesn't exist: the same answer.
        let stranger = Uuid::now_v7();
        assert_eq!(
            read(&w, stranger, random, None, 0).await,
            Err(Error::Forbidden(contract::CANNOT_READ))
        );
        assert_eq!(
            read(&w, bo, Uuid::now_v7(), None, 0).await,
            Err(Error::Forbidden(contract::CANNOT_READ))
        );
        // A member who can't see it: #random made private (everyone is no
        // longer a viewer), Bo isn't on its list; Ada manages it.
        let base = access.store().base_role(ws).await.unwrap();
        access
            .store()
            .remove_access(ws, random, Rule::Viewer, Who::Role(base))
            .await
            .unwrap();
        relay_all(&access).await;
        assert_eq!(
            read(&w, bo, random, None, 0).await,
            Err(Error::Forbidden(contract::CANNOT_READ))
        );
        assert_eq!(read(&w, ada, random, None, 0).await.unwrap(), page);

        // A server with no Transit key: an empty channel reads; one with
        // messages is refused, never half shown.
        let unkeyed = service(&world, &access);
        assert!(
            read(&unkeyed, bo, quiet, None, 0)
                .await
                .unwrap()
                .messages
                .is_empty()
        );
        assert!(matches!(
            read(&unkeyed, ada, random, None, 0).await,
            Err(Error::Down(CANT_READ_NOW, _))
        ));
        world.finish().await;
    }

    /// Keys: a page's keys unwrap in one call on a cold node and none on a
    /// warm one; OpenBao down refuses a page whose keys aren't cached.
    /// Messages that can't be opened keep their place, unreadable: a
    /// destroyed key, or a row altered after it was written.
    #[tokio::test]
    async fn keys_unwrap_once_a_page_and_unreadable_messages_keep_their_place() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let (w, _made, random, _ada, bo) = studio(&world, &access, &kek, 10).await;
        let unwraps = || kek.calls().1;

        // A cold node: Ada's and Bo's keys in one batch, then cached.
        let cold = node(&world, &access, &kek);
        let before = unwraps();
        let page = read(&cold, bo, random, None, 0).await.unwrap();
        assert_eq!(seqs(&page), (1..=10).collect::<Vec<_>>());
        assert!(page.messages.iter().all(|m| !m.unreadable));
        assert_eq!(unwraps() - before, 1, "one batch for two keys");
        read(&cold, bo, random, None, 0).await.unwrap();
        assert_eq!(unwraps() - before, 1, "cached");
        let before = unwraps();
        read(&w, bo, random, None, 0).await.unwrap();
        assert_eq!(unwraps(), before, "the senders' node has them already");

        // OpenBao down: the warm nodes read; a cold one refuses the page.
        kek.set_down(true);
        assert_eq!(read(&cold, bo, random, None, 0).await.unwrap(), page);
        assert!(matches!(
            read(&node(&world, &access, &kek), bo, random, None, 0).await,
            Err(Error::Down(CANT_READ_NOW, _))
        ));
        kek.set_down(false);

        // Rows altered after they were written: another author (3), a
        // flipped bit (4), another kind (5), an unknown format (6).
        for (seq, set) in [
            (3, "author_id = gen_random_uuid()"),
            (
                4,
                "body_ct = set_byte(body_ct, 0, get_byte(body_ct, 0) # 1)",
            ),
            (5, "kind = 2"),
            (6, "body_format = 2"),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE messaging.messages SET {set} WHERE channel_id = $1 AND seq = $2"
            )))
            .bind(random)
            .bind(seq)
            .execute(&world.pool)
            .await
            .unwrap();
        }
        let altered = read(&w, bo, random, None, 0).await.unwrap();
        assert_eq!(seqs(&altered), (1..=10).collect::<Vec<_>>());
        for m in &altered.messages {
            let broken = (3..=6).contains(&m.seq);
            assert_eq!(m.unreadable, broken, "seq {}", m.seq);
            assert_eq!(m.body.is_none() && m.system.is_none(), broken);
            if !broken {
                assert_eq!(text(m), Some(format!("m{}", m.seq).as_str()));
            }
        }

        // Bo's key destroyed (erasure, docs/03 §11.4): his messages stay
        // where they were, unreadable; Ada's open. (A node that still has
        // his key cached isn't told yet: that is erasure's slice.)
        sqlx::query(
            "UPDATE crypto.data_keys SET wrapped_dek = NULL, destroyed_at = now()
             WHERE principal_id = $1",
        )
        .bind(bo)
        .execute(&world.pool)
        .await
        .unwrap();
        let fresh = node(&world, &access, &kek);
        let before = unwraps();
        let erased = read(&fresh, bo, random, None, 0).await.unwrap();
        assert_eq!(unwraps() - before, 1, "Ada's key only");
        assert_eq!(seqs(&erased), (1..=10).collect::<Vec<_>>());
        for m in &erased.messages {
            let gone = m.seq % 2 == 0 || (3..=6).contains(&m.seq);
            assert_eq!(m.unreadable, gone, "seq {}", m.seq);
            assert_eq!(uuid(&m.channel_id), random);
            assert!(m.created_at_ms > 0, "its place and time kept");
        }
        world.finish().await;
    }

    /// The time of each of `runs` runs of `f`, sorted.
    async fn timed<F, Fut, T>(runs: usize, mut f: F) -> Vec<Duration>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = T>,
    {
        let mut took = Vec::with_capacity(runs);
        for _ in 0..runs {
            let started = Instant::now();
            std::hint::black_box(f().await);
            took.push(started.elapsed());
        }
        took.sort_unstable();
        took
    }

    /// Slice 6.2's done-check on cost: a 100,000-message channel pages in
    /// a few milliseconds whatever the anchor, on its primary key. The
    /// messages are sealed for real (with the FakeKek's key) and bulk
    /// inserted; timings are printed (`--no-capture`).
    #[tokio::test]
    async fn a_long_channel_pages_in_milliseconds() {
        const N: i64 = 100_000;
        const BATCH: usize = 10_000;
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let (w, _made, random, ada, _bo) = studio(&world, &access, &kek, 1).await;
        let key_id: Uuid =
            sqlx::query_scalar("SELECT id FROM crypto.data_keys WHERE principal_id = $1")
                .bind(ada)
                .fetch_one(&world.pool)
                .await
                .unwrap();
        let kek_dyn: Arc<dyn Kek> = kek.clone();
        let key = Keys::new(world.pool.clone(), kek_dyn, KeyCacheConfig::default())
            .load(&[key_id])
            .await
            .unwrap()
            .remove(&key_id)
            .unwrap();

        // Seed: seqs 2..=N+1 after the one sent, in batches.
        let seeding = Instant::now();
        let mut ids_by_seq = Vec::with_capacity(usize::try_from(N).unwrap());
        let mut seq = 1_i64;
        while seq <= N {
            let (mut ids, mut seqs, mut cts, mut nonces) = (
                Vec::with_capacity(BATCH),
                Vec::with_capacity(BATCH),
                Vec::with_capacity(BATCH),
                Vec::with_capacity(BATCH),
            );
            for _ in 0..BATCH {
                seq += 1;
                let id = Uuid::now_v7();
                let body = contract::Body {
                    text: format!("message {seq}: a line of about the usual length"),
                }
                .encode_to_vec();
                let sealed = key
                    .seal(&body, &body_aad(random, id, ada, Kind::Default, key_id))
                    .unwrap();
                ids.push(id);
                seqs.push(seq);
                cts.push(sealed.ciphertext);
                nonces.push(sealed.nonce.to_vec());
            }
            ids_by_seq.extend_from_slice(&ids);
            sqlx::query(
                "INSERT INTO messaging.messages
                   (channel_id, id, seq, author_id, kind, key_id, body_ct, body_nonce, body_format)
                 SELECT $1, u.id, u.seq, $2, 0, $3, u.ct, u.nonce, 1
                 FROM UNNEST($4::uuid[], $5::bigint[], $6::bytea[], $7::bytea[])
                   AS u(id, seq, ct, nonce)",
            )
            .bind(random)
            .bind(ada)
            .bind(key_id)
            .bind(&ids)
            .bind(&seqs)
            .bind(&cts)
            .bind(&nonces)
            .execute(&world.pool)
            .await
            .unwrap();
        }
        let last = seq;
        sqlx::query(
            "UPDATE messaging.channel_heads
             SET last_seq = $2, last_message_seq = $2, last_message_id = $3,
                 message_count = $2
             WHERE channel_id = $1",
        )
        .bind(random)
        .bind(last)
        .bind(ids_by_seq.last().copied())
        .execute(&world.pool)
        .await
        .unwrap();
        sqlx::query("ANALYZE messaging.messages")
            .execute(&world.pool)
            .await
            .unwrap();
        let seeded = seeding.elapsed();

        // The plans: index scans of the primary key, never the table.
        let mid = last / 2;
        for (name, sql) in [
            (
                "older",
                format!(
                    "SELECT * FROM messaging.messages WHERE channel_id = '{random}' AND seq < {mid} ORDER BY seq DESC LIMIT 121"
                ),
            ),
            (
                "newer",
                format!(
                    "SELECT * FROM messaging.messages WHERE channel_id = '{random}' AND seq > {mid} AND seq <= {last} ORDER BY seq LIMIT 121"
                ),
            ),
            (
                "around_id",
                format!(
                    "SELECT seq FROM messaging.messages WHERE channel_id = '{random}' AND id = '{}' AND seq <= {last}",
                    ids_by_seq[ids_by_seq.len() / 2]
                ),
            ),
        ] {
            let plan: Vec<String> =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("EXPLAIN {sql}")))
                    .fetch_all(&world.pool)
                    .await
                    .unwrap();
            let plan = plan.join("\n");
            println!("{name}:\n{plan}");
            assert!(plan.contains("Index"), "{name}: {plan}");
            assert!(!plan.contains("Seq Scan"), "{name}: {plan}");
            assert!(!plan.contains("Sort"), "{name}: no sort: {plan}");
        }

        // At the database: messaging's page, 30 runs each.
        let messaging = Messaging::new(world.pool.clone());
        let middle = ids_by_seq[ids_by_seq.len() / 2];
        let mut report = Vec::new();
        for (name, anchor) in [
            ("latest", Anchor::Latest),
            ("before(mid)", Anchor::Before(mid)),
            ("after(mid)", Anchor::After(mid)),
            ("around(mid)", Anchor::Around(mid)),
            ("around_id(mid)", Anchor::AroundId(middle)),
            ("before(10)", Anchor::Before(10)),
        ] {
            let page = messaging.page(random, anchor, 120).await.unwrap().unwrap();
            assert!(!page.messages.is_empty(), "{name}");
            let took = timed(30, || messaging.page(random, anchor, 120)).await;
            let (p50, max) = (took[took.len() / 2], took[took.len() - 1]);
            report.push(format!("db {name}: p50 {p50:?}, max {max:?}"));
            assert!(p50 < Duration::from_millis(5), "{name}: p50 {p50:?}");
        }
        // Through the app: permission (cached), keys (cached), 120 bodies
        // opened.
        let full = read(&w, ada, random, None, 0).await.unwrap();
        assert_eq!(full.messages.len(), 120);
        assert!(full.messages.iter().all(|m| !m.unreadable));
        for (name, anchor) in [
            ("latest", None),
            ("before(mid)", Some(Asked::BeforeSeq(mid.unsigned_abs()))),
            ("around(mid)", Some(Asked::AroundSeq(mid.unsigned_abs()))),
        ] {
            let asked = ask(random, anchor, 0);
            let took = timed(30, || w.fetch_history(ada, &asked)).await;
            let (p50, max) = (took[took.len() / 2], took[took.len() - 1]);
            report.push(format!("app {name}: p50 {p50:?}, max {max:?}"));
            assert!(p50 < Duration::from_millis(25), "{name}: p50 {p50:?}");
        }
        println!("seeded {N} messages in {seeded:?}\n{}", report.join("\n"));
        world.finish().await;
    }
}
