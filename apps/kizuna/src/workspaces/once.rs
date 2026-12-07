//! Idempotency keys in the running server (slice 6.3; docs/03 §5.5,
//! §5.12): a mutating command sent with a key runs once; a retry with the
//! key gets the first answer, whether the first reply was lost, the server
//! stopped between the commit and the reply, or the two arrive together.
//!
//! - **Before any work**, the key is looked up ([`Workspaces::replay`]): a
//!   retry is answered without checks or keys being got ready.
//! - **First in the command's transaction**, the key is claimed
//!   ([`claimed`]); the command runs only for a new key, and stores its
//!   reply ([`recorded`]) before it commits. A key that committed meanwhile
//!   (two at once: the second waits on the first's row) gets the stored
//!   reply, and the transaction is rolled back untouched.
//! - **A failed command** rolls its key back with everything else: a retry
//!   runs it again (and fails, or works, on its own).
//! - **A key reused for another command, or with another request** (the
//!   SHA-256 of the command's type and payload as received differs) is
//!   refused ([`KEY_REUSED`]), as payment APIs refuse mismatched
//!   parameters. The apps resend with the same key and the same bytes, so
//!   only a client bug meets this.
//! - **No key** (an empty `idempotency_key`): the command runs as before.
//!
//! What is stored is the reply's payload (its type follows from the
//! command); a message send stores the message's address and re-reads it
//! (`messages.rs`). A replay sends no events: the first run did.

use kizuna_module_infra::{self as infra, Claim, Outcome, Request};
use prost::Message;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

// The window the apps are told (the envelope) is the one the server keeps.
const _: () = assert!(
    infra::RETENTION_HOURS >= 0
        && infra::RETENTION_HOURS.cast_unsigned()
            == kizuna_contract_envelope::IDEMPOTENCY_WINDOW_HOURS
);

/// A key sent before with another command, or another request.
pub const KEY_REUSED: &str = "That request was already used for something else.";

/// A command's idempotency key and the hash of the request it came with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub id: Uuid,
    /// SHA-256 over the command's type, a 0 byte and its payload, as
    /// received.
    pub hash: [u8; 32],
}

impl Key {
    /// The key `id` of `command` with `payload`.
    #[must_use]
    pub fn new(id: Uuid, command: &str, payload: &[u8]) -> Self {
        let mut digest = aws_lc_rs::digest::Context::new(&aws_lc_rs::digest::SHA256);
        digest.update(command.as_bytes());
        digest.update(&[0]);
        digest.update(payload);
        let mut hash = [0u8; 32];
        hash.copy_from_slice(digest.finish().as_ref());
        Self { id, hash }
    }
}

/// A command's answer, and whether it came from its key (the command ran
/// before; nothing happened again, and nobody is told again).
#[derive(Debug, Clone, PartialEq)]
pub struct Done<T> {
    pub value: T,
    pub replayed: bool,
}

impl<T> Done<T> {
    pub(super) fn new(value: T) -> Self {
        Self {
            value,
            replayed: false,
        }
    }

    pub(super) fn again(value: T) -> Self {
        Self {
            value,
            replayed: true,
        }
    }
}

/// The key a command came with (`Command.idempotency_key`: none, or 16
/// bytes), with its type and payload.
///
/// # Errors
/// `Invalid` for a key of any other length.
pub fn key(bytes: &[u8], command: &str, payload: &[u8]) -> Result<Option<Key>, Error> {
    if bytes.is_empty() {
        return Ok(None);
    }
    Uuid::from_slice(bytes)
        .map(|id| Some(Key::new(id, command, payload)))
        .map_err(|_| Error::Invalid(MALFORMED.into()))
}

pub(super) fn infra_error(e: infra::Error) -> Error {
    match e {
        infra::Error::OtherCommand { .. } | infra::Error::OtherRequest => {
            Error::Invalid(KEY_REUSED.into())
        }
        infra::Error::Database(why) => Error::Unavailable(why),
    }
}

fn request<'a>(principal: Uuid, key: &'a Key, command: &'a str) -> Request<'a> {
    Request {
        principal,
        key: key.id,
        command,
        hash: &key.hash,
    }
}

fn reply<T: Message + Default>(outcome: Outcome, command: &str) -> Result<T, Error> {
    match outcome {
        Outcome::Reply(bytes) => T::decode(bytes.as_slice())
            .map_err(|e| Error::Unavailable(format!("stored reply of {command}: {e}"))),
        Outcome::Message { .. } => Err(Error::Unavailable(format!(
            "stored result of {command} is a message"
        ))),
    }
}

/// Claims `key` for `command` in the transaction (`conn`); the stored
/// reply when it ran before.
pub(super) async fn claimed<T: Message + Default>(
    conn: &mut PgConnection,
    principal: Uuid,
    key: Option<Key>,
    command: &str,
) -> Result<Option<T>, Error> {
    let Some(key) = key else {
        return Ok(None);
    };
    match infra::claim(conn, &request(principal, &key, command), None)
        .await
        .map_err(infra_error)?
    {
        Claim::New => Ok(None),
        Claim::Done(outcome) => reply(outcome, command).map(Some),
    }
}

/// Stores `answer` as `command`'s reply for `key`, in its transaction.
pub(super) async fn recorded<T: Message>(
    conn: &mut PgConnection,
    principal: Uuid,
    key: Option<Key>,
    command: &str,
    answer: &T,
) -> Result<(), Error> {
    let Some(key) = key else {
        return Ok(());
    };
    infra::record(
        conn,
        &request(principal, &key, command),
        &answer.encode_to_vec(),
    )
    .await
    .map_err(infra_error)
}

impl Workspaces {
    /// `command`'s stored reply for `key`, if it ran with it already.
    pub(super) async fn replay<T: Message + Default>(
        &self,
        principal: Uuid,
        key: Option<Key>,
        command: &str,
    ) -> Result<Option<T>, Error> {
        let Some(key) = key else {
            return Ok(None);
        };
        self.idempotency
            .find(&request(principal, &key, command))
            .await
            .map_err(infra_error)?
            .map(|outcome| reply(outcome, command))
            .transpose()
    }

    /// What a send with `key` stored: the (channel, message) it wrote.
    pub(super) async fn replay_send(
        &self,
        principal: Uuid,
        key: Option<Key>,
        command: &str,
    ) -> Result<Option<(Uuid, Uuid)>, Error> {
        let Some(key) = key else {
            return Ok(None);
        };
        match self
            .idempotency
            .find(&request(principal, &key, command))
            .await
            .map_err(infra_error)?
        {
            None => Ok(None),
            Some(Outcome::Message { channel, message }) => Ok(Some((channel, message))),
            Some(Outcome::Reply(_)) => Err(unavailable(format!(
                "stored result of {command} isn't a message"
            ))),
        }
    }
}

/// Claims `key` for a send about to write `message` in `channel`; the
/// (channel, message) a send with the key wrote before, if one did.
pub(super) async fn claimed_send(
    conn: &mut PgConnection,
    principal: Uuid,
    key: Option<Key>,
    command: &str,
    channel: Uuid,
    message: Uuid,
) -> Result<Option<(Uuid, Uuid)>, Error> {
    let Some(key) = key else {
        return Ok(None);
    };
    match infra::claim(
        conn,
        &request(principal, &key, command),
        Some((channel, message)),
    )
    .await
    .map_err(infra_error)?
    {
        Claim::New => Ok(None),
        Claim::Done(Outcome::Message { channel, message }) => Ok(Some((channel, message))),
        Claim::Done(Outcome::Reply(_)) => Err(unavailable(format!(
            "stored result of {command} isn't a message"
        ))),
    }
}

#[cfg(test)]
mod tests {
    //! Against a real PostgreSQL and SpiceDB, as the workspace tests, with
    //! an in-memory KEK standing in for OpenBao Transit.

    use std::sync::Arc;

    use kizuna_contract_conversation as conv;
    use kizuna_contract_directory as directory;
    use kizuna_contract_messaging as messaging;
    use kizuna_module_access::Access;
    use kizuna_module_crypto::testing::FakeKek;
    use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
    use kizuna_module_messaging::Anchor;

    use super::super::tests::{World, join, relay_all, service};
    use super::super::{Joined, Sent};
    use super::*;

    /// A node of its own (its caches cold) on the same database and KEK:
    /// as after a restart.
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

    async fn count(world: &World, sql: &'static str, bind: Uuid) -> i64 {
        sqlx::query_scalar(sql)
            .bind(bind)
            .fetch_one(&world.pool)
            .await
            .unwrap()
    }

    fn say(channel: Uuid, text: &str) -> messaging::SendMessage {
        messaging::SendMessage {
            channel_id: channel.as_bytes().to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        }
    }

    fn named(ws: &directory::Workspace, name: &str) -> conv::CreateChannel {
        conv::CreateChannel {
            workspace_id: ws.id.clone(),
            name: name.into(),
            ..conv::CreateChannel::default()
        }
    }

    async fn messages(world: &World, channel: Uuid) -> Vec<(i64, Uuid)> {
        kizuna_module_messaging::Messaging::new(world.pool.clone())
            .page(channel, Anchor::After(0), 500)
            .await
            .unwrap()
            .unwrap()
            .messages
            .into_iter()
            .map(|m| (m.seq, m.id))
            .collect()
    }

    /// Slice 6.3: every mutating command sent twice with one key does its
    /// work once and answers the same both times; without a key it runs
    /// each time, as before; a key reused for another command is refused,
    /// and a key that isn't 16 bytes is malformed.
    #[tokio::test]
    async fn each_command_runs_once_per_key() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let w = node(&world, &access, &kek);
        let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let k = || Some(any_key());

        // A workspace: one, both times.
        let key = k();
        let first = w
            .create_once(ada, "Studio", directory::Kind::Team, key)
            .await
            .unwrap();
        let again = w
            .create_once(ada, "Studio", directory::Kind::Team, key)
            .await
            .unwrap();
        assert!(!first.replayed && again.replayed);
        assert_eq!(again.value, first.value);
        assert_eq!(
            count(
                &world,
                "SELECT count(*) FROM directory.workspaces WHERE owner_id = $1",
                ada
            )
            .await,
            1
        );
        let made = first.value;
        let ws = uuid(&made.id);
        join(&w, &access, &made, &[bo]).await;

        // A channel: made once; the retry isn't "taken", and tells nobody.
        let key = k();
        let first = w
            .create_channel_once(ada, &named(&made, "plans"), key)
            .await
            .unwrap();
        let again = w
            .create_channel_once(ada, &named(&made, "plans"), key)
            .await
            .unwrap();
        assert!(!first.replayed && !first.audience.is_empty());
        assert!(again.replayed && again.audience.is_empty());
        assert_eq!(again.value, first.value);
        assert_eq!(
            count(
                &world,
                "SELECT count(*) FROM conversation.channels WHERE workspace_id = $1 AND name = 'plans'",
                ws
            )
            .await,
            1
        );
        // Without a key, the second is refused as taken (as before).
        assert!(matches!(
            w.create_channel_once(ada, &named(&made, "plans"), None)
                .await,
            Err(Error::Invalid(_))
        ));
        // A failed command keeps no key: fixed and sent again, it runs.
        let key = k();
        assert!(matches!(
            w.create_channel_once(ada, &named(&made, "plans"), key)
                .await,
            Err(Error::Invalid(_))
        ));
        let fixed = w
            .create_channel_once(ada, &named(&made, "plans-2"), key)
            .await
            .unwrap();
        assert!(!fixed.replayed);

        // A category.
        let key = k();
        let category = conv::CreateCategory {
            workspace_id: made.id.clone(),
            name: "Projects".into(),
        };
        let first = w.create_category_once(ada, &category, key).await.unwrap();
        let again = w.create_category_once(ada, &category, key).await.unwrap();
        assert!(again.replayed && again.audience.is_empty());
        assert_eq!(again.value, first.value);
        assert_eq!(
            count(
                &world,
                "SELECT count(*) FROM conversation.categories WHERE workspace_id = $1",
                ws
            )
            .await,
            1
        );

        // An invite: one link, not two.
        let invites = || {
            count(
                &world,
                "SELECT count(*) FROM directory.invites WHERE workspace_id = $1",
                ws,
            )
        };
        let before = invites().await;
        let key = k();
        let first = w
            .create_invite_once(ada, &made.id, 3_600, 0, key)
            .await
            .unwrap();
        let again = w
            .create_invite_once(ada, &made.id, 3_600, 0, key)
            .await
            .unwrap();
        assert!(again.replayed);
        assert_eq!(again.value, first.value);
        assert_eq!(invites().await, before + 1);
        let code = first.value.code;
        // Without a key: a second link.
        w.create_invite_once(ada, &made.id, 3_600, 0, None)
            .await
            .unwrap();
        assert_eq!(invites().await, before + 2);

        // Accepting: Cy joins once; the retry counts no second use.
        let key = k();
        let first = w.accept_invite_once(cy, &code, key).await.unwrap();
        let again = w.accept_invite_once(cy, &code, key).await.unwrap();
        assert!(first.joined && !first.replayed);
        let Joined {
            workspace,
            joined,
            posted,
            replayed,
        } = again;
        assert!(replayed && !joined && posted.is_none());
        assert_eq!(workspace, first.workspace);
        let uses: i32 = sqlx::query_scalar("SELECT uses FROM directory.invites WHERE code = $1")
            .bind(&code)
            .fetch_one(&world.pool)
            .await
            .unwrap();
        assert_eq!(uses, 1);

        // Revoking.
        let key = k();
        let first = w
            .revoke_invite_once(ada, &made.id, &code, key)
            .await
            .unwrap();
        let again = w
            .revoke_invite_once(ada, &made.id, &code, key)
            .await
            .unwrap();
        assert!(again.replayed);
        assert_eq!(again.value, first.value);

        // A message: once, with the same id and seq.
        relay_all(&access).await;
        let random = uuid(
            &w.fetch_channels(ada, &made.id)
                .await
                .unwrap()
                .channels
                .iter()
                .find(|c| c.name == "random")
                .unwrap()
                .id,
        );
        let key = k();
        let Sent::New(posted) = w
            .send_message_once(ada, &say(random, "hello"), key)
            .await
            .unwrap()
        else {
            panic!("sent")
        };
        let Sent::Again(again) = w
            .send_message_once(ada, &say(random, "hello"), key)
            .await
            .unwrap()
        else {
            panic!("answered again")
        };
        assert_eq!(again, posted.sent());
        assert_eq!(messages(&world, random).await.len(), 1);
        // The same key with another request (another body): refused, and
        // nothing written.
        let other = key.map(|k| Key { hash: [1; 32], ..k });
        assert_eq!(
            w.send_message_once(ada, &say(random, "hello!"), other)
                .await,
            Err(Error::Invalid(KEY_REUSED.into()))
        );
        let other_channel = key.map(|k| Key { hash: [2; 32], ..k });
        assert_eq!(
            w.create_channel_once(ada, &named(&made, "other"), other_channel)
                .await,
            Err(Error::Invalid(KEY_REUSED.into())),
            "another command too"
        );
        assert_eq!(messages(&world, random).await.len(), 1);

        // A key reused for another command, by its sender.
        assert_eq!(
            w.create_category_once(ada, &category, key).await,
            Err(Error::Invalid(KEY_REUSED.into()))
        );
        assert_eq!(
            w.send_message_once(
                ada,
                &say(random, "hi"),
                first_key(&world, ada, conv::CREATE_CATEGORY).await
            )
            .await,
            Err(Error::Invalid(KEY_REUSED.into()))
        );
        // Another person's same key is theirs.
        assert!(matches!(
            w.send_message_once(bo, &say(random, "mine"), key).await,
            Ok(Sent::New(_))
        ));
        // Without a key: twice.
        for _ in 0..2 {
            assert!(matches!(
                w.send_message_once(ada, &say(random, "again"), None).await,
                Ok(Sent::New(_))
            ));
        }
        assert_eq!(messages(&world, random).await.len(), 4);

        // Keys of 16 bytes, or none.
        assert_eq!(key_of_len(0), Ok(None));
        assert!(matches!(key_of_len(16), Ok(Some(_))));
        for n in [1, 15, 17, 32] {
            assert_eq!(key_of_len(n), Err(Error::Invalid(MALFORMED.into())));
        }
        world.finish().await;
    }

    fn key_of_len(n: usize) -> Result<Option<Key>, Error> {
        key(&vec![7; n], "x", b"")
    }

    /// A new key, its request hash the same each time (the same request,
    /// as far as the store can tell).
    fn any_key() -> Key {
        Key {
            id: Uuid::now_v7(),
            hash: [0; 32],
        }
    }

    /// The key `principal` sent `command` with (the only one).
    async fn first_key(world: &World, principal: Uuid, command: &str) -> Option<Key> {
        sqlx::query_scalar(
            "SELECT key FROM infra.idempotency WHERE principal_id = $1 AND command = $2",
        )
        .bind(principal)
        .bind(command)
        .fetch_optional(&world.pool)
        .await
        .unwrap()
        .map(|id| Key { id, hash: [0; 32] })
    }

    #[test]
    fn a_request_hash_covers_its_type_and_payload() {
        let id = Uuid::now_v7();
        let one = Key::new(id, "messaging.send_message", b"hello");
        assert_eq!(one, Key::new(id, "messaging.send_message", b"hello"));
        assert_ne!(
            one.hash,
            Key::new(id, "messaging.send_message", b"hello!").hash
        );
        assert_ne!(
            one.hash,
            Key::new(id, "directory.create_invite", b"hello").hash
        );
        // The type and payload don't run together.
        assert_ne!(Key::new(id, "ab", b"c").hash, Key::new(id, "a", b"bc").hash);
    }

    /// One key sent many times at once, on two nodes: one message, one
    /// channel; every answer the same.
    #[tokio::test]
    async fn the_same_key_at_once_does_its_work_once() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let (a, b) = (node(&world, &access, &kek), node(&world, &access, &kek));
        let ada = Uuid::now_v7();
        let made = a
            .create_once(ada, "Studio", directory::Kind::Team, None)
            .await
            .unwrap()
            .value;
        relay_all(&access).await;
        let general = uuid(&made.default_channel.as_ref().unwrap().id);
        // Warm both nodes' decisions and keys, so the sends race in
        // Postgres, not in SpiceDB or OpenBao.
        for w in [&a, &b] {
            w.send_message_once(ada, &say(general, "warm"), None)
                .await
                .unwrap();
        }

        let key = Some(any_key());
        let sends: Vec<_> = (0..20)
            .map(|i| {
                let w = if i % 2 == 0 { a.clone() } else { b.clone() };
                tokio::spawn(async move {
                    w.send_message_once(ada, &say(general, "once"), key)
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut answers = Vec::new();
        let mut new = 0;
        for s in sends {
            match s.await.unwrap() {
                Sent::New(posted) => {
                    new += 1;
                    answers.push(posted.sent());
                }
                Sent::Again(sent) => answers.push(sent),
                Sent::Held(_) => panic!("nothing is held here"),
            }
        }
        assert_eq!(new, 1, "one wrote it");
        assert!(answers.iter().all(|s| *s == answers[0]));
        assert_eq!(answers[0].seq, 3);
        assert_eq!(messages(&world, general).await.len(), 3);

        let key = Some(any_key());
        let makes: Vec<_> = (0..10)
            .map(|i| {
                let w = if i % 2 == 0 { a.clone() } else { b.clone() };
                let asked = named(&made, "launch");
                tokio::spawn(async move { w.create_channel_once(ada, &asked, key).await.unwrap() })
            })
            .collect();
        let mut made_channels = Vec::new();
        for m in makes {
            let m = m.await.unwrap();
            made_channels.push((m.value, m.replayed));
        }
        assert_eq!(made_channels.iter().filter(|(_, again)| !again).count(), 1);
        assert!(made_channels.iter().all(|(c, _)| *c == made_channels[0].0));
        world.finish().await;
    }

    /// Slice 6.3's done-check: the server stops between the commit and the
    /// reply (the send is committed; nothing is delivered or answered),
    /// and the app sends again with the same key to a restarted node: the
    /// same id and seq, exactly one message, which history shows once.
    #[tokio::test]
    async fn a_send_lost_between_commit_and_reply_is_not_sent_twice() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let before_crash = node(&world, &access, &kek);
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let made = before_crash
            .create_once(ada, "Studio", directory::Kind::Team, None)
            .await
            .unwrap()
            .value;
        join(&before_crash, &access, &made, &[bo]).await;
        let general = uuid(&made.default_channel.as_ref().unwrap().id);
        let key = Some(any_key());

        // Committed; then the node is gone before it answers or delivers.
        let Sent::New(committed) = before_crash
            .send_message_once(ada, &say(general, "did it send?"), key)
            .await
            .unwrap()
        else {
            panic!("sent")
        };
        drop(before_crash);

        // A new node (cold caches, OpenBao not even needed): the retry.
        let after = node(&world, &access, &kek);
        kek.set_down(true);
        let calls = kek.calls();
        let Sent::Again(answer) = after
            .send_message_once(ada, &say(general, "did it send?"), key)
            .await
            .unwrap()
        else {
            panic!("answered from the key")
        };
        assert_eq!(kek.calls(), calls, "no key was needed");
        kek.set_down(false);
        assert_eq!(answer, committed.sent());
        let sent = messages(&world, general).await;
        let ours: Vec<_> = sent
            .iter()
            .filter(|(_, id)| id.as_bytes() == answer.id.as_slice())
            .collect();
        assert_eq!(ours.len(), 1, "exactly one message");
        assert_eq!(sent.len(), 2, "Bo's joining and Ada's message");
        // Bo, reading the channel, sees it once.
        relay_all(&access).await;
        let page = after
            .fetch_history(
                bo,
                &messaging::FetchHistory {
                    channel_id: general.as_bytes().to_vec(),
                    ..messaging::FetchHistory::default()
                },
            )
            .await
            .unwrap();
        let texts: Vec<_> = page
            .messages
            .iter()
            .filter_map(|m| m.body.as_ref().map(|b| b.text.as_str()))
            .collect();
        assert_eq!(texts, ["did it send?"]);
        world.finish().await;
    }
}
