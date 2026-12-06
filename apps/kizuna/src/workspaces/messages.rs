//! Messages in the running server (slice 6.1; docs/02 §9.1, docs/03
//! §5.5): the app joins conversation (where a channel is), access (who may
//! see or post), crypto (the data keys) and messaging (heads and messages),
//! since modules never call each other.
//!
//! - **Subscribing** ([`Workspaces::subscribable`]) keeps the channels the
//!   person can **see** (decision cache; fail closed) and lists the rest as
//!   refused, unknown ones included, so a channel can't be probed.
//! - **Sending** ([`Workspaces::send_message`]): the body is checked
//!   (`kizuna_contract_messaging::body`), then `post` (decision cache;
//!   fail closed; no channel and no permission get the same answer). The
//!   author's data key is got ready first, with no transaction open
//!   (OpenBao slow or down never holds a connection); then one
//!   transaction: the idempotency key first (6.3, [`super::once`]: a
//!   retry gets the first message's id and seq, and nothing is written or
//!   delivered again), the data key if new, the head bump and the message, its body
//!   (the contract's `Body`) sealed with AAD tag ‖ channel ‖ message ‖
//!   author ‖ kind ‖ key (`kizuna_module_messaging::body_aad`). After the
//!   commit the caller replies and delivers it ([`Posted`],
//!   [`Workspaces::listeners`]).
//! - **Joining by invite** (4.2) writes "joined" in #general in the
//!   joiner's transaction, a system message sealed with the workspace's
//!   key, got ready before it ([`Workspaces::joined_key`]).
//! - **No key, no message.** With no Transit key configured, or OpenBao
//!   down and the key not cached, a send is refused as unavailable; the
//!   body is never stored in the clear.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::future::join_all;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, Message as _};
use kizuna_module_access::{Question, Resource};
use kizuna_module_crypto::{Keys, Owner, Prepared};
use kizuna_module_messaging::{Head, Kind, Messaging, NewMessage, body_aad};
use moka::sync::Cache;
use sqlx::PgConnection;
use uuid::Uuid;

use super::once::{self, Key};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The server has no Transit key (or no AppRole to use it).
pub const NOT_SET_UP: &str = "This server can't send messages yet.";
/// OpenBao is down and the key isn't cached.
pub const CANT_SEND_NOW: &str = "Messages can't be sent right now. Try again shortly.";
/// Reading history with OpenBao down and a key not cached (or no Transit
/// key configured).
pub const CANT_READ_NOW: &str = "Messages can't be loaded right now. Try again shortly.";

/// Each channel's workspace, cached: it never changes. Bounded, and kept
/// 10 minutes. Who may post is checked on every send regardless.
///
/// TODO(5.3, `channel.archive`): archiving must evict the channel here
/// (`self.places.0.invalidate(&channel)` after its commit), or an archived
/// channel stays sendable on this node for up to 10 minutes. Nothing
/// archives a channel before 5.3.
#[derive(Clone)]
pub(super) struct Places(Cache<Uuid, Uuid>);

impl Default for Places {
    fn default() -> Self {
        Self(
            Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_secs(600))
                .build(),
        )
    }
}

/// A message just committed, as the contract carries it, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Posted {
    pub message: contract::ChatMessage,
    pub head: contract::ChannelHeadAdvanced,
    pub workspace: Uuid,
    pub channel: Uuid,
}

impl Posted {
    /// The sender's reply.
    #[must_use]
    pub fn sent(&self) -> contract::MessageSent {
        contract::MessageSent {
            id: self.message.id.clone(),
            seq: self.message.seq,
            created_at_ms: self.message.created_at_ms,
        }
    }
}

/// What a send did.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    /// Committed now; the caller delivers it.
    New(Box<Posted>),
    /// Sent before with this idempotency key: its answer again, and
    /// nothing to deliver.
    Again(contract::MessageSent),
}

/// What a message says, before it is sealed.
enum Content {
    Body(contract::Body),
    System(contract::SystemEvent),
}

/// A message written in a transaction that hasn't committed yet.
pub(super) struct Written {
    workspace: Uuid,
    channel: Uuid,
    id: Uuid,
    author: Uuid,
    content: Content,
    head: Head,
}

/// Unix milliseconds of a UUIDv7 (what `messages.created_at` reads).
pub(super) fn created_ms(id: Uuid) -> i64 {
    id.get_timestamp().map_or(0, |t| {
        let (secs, nanos) = t.to_unix();
        i64::try_from(secs)
            .unwrap_or(i64::MAX / 1_000)
            .saturating_mul(1_000)
            .saturating_add(i64::from(nanos / 1_000_000))
    })
}

pub(super) fn bytes(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

/// A data-key failure as the sender sees it.
fn key_error(e: kizuna_module_crypto::Error) -> Error {
    match e {
        kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_SEND_NOW, why),
        other => unavailable(other),
    }
}

/// Seals `content` with `key` (got ready before the transaction) and
/// writes it as `channel`'s next message `id`, in the caller's transaction
/// (`conn`): the key first if new, then the head and the message.
async fn write(
    keys: &Keys,
    conn: &mut PgConnection,
    key: Prepared,
    (workspace, channel, id): (Uuid, Uuid, Uuid),
    author: Uuid,
    content: Content,
) -> Result<Written, Error> {
    let key = keys.settle(&mut *conn, key).await.map_err(key_error)?;
    let (kind, plain) = match &content {
        Content::Body(b) => (Kind::Default, b.encode_to_vec()),
        Content::System(e) => (Kind::System, e.encode_to_vec()),
    };
    let sealed = key
        .seal(&plain, &body_aad(channel, id, author, kind, key.id()))
        .map_err(unavailable)?;
    let head = Messaging::post(
        conn,
        &NewMessage {
            channel,
            workspace,
            id,
            author,
            kind,
            key_id: key.id(),
            body_ct: &sealed.ciphertext,
            body_nonce: &sealed.nonce,
        },
    )
    .await
    .map_err(unavailable)?;
    Ok(Written {
        workspace,
        channel,
        id,
        author,
        content,
        head,
    })
}

impl Workspaces {
    /// The workspace of each of `channels` that exists (and isn't
    /// archived).
    pub(super) async fn places(&self, channels: &[Uuid]) -> Result<HashMap<Uuid, Uuid>, Error> {
        let mut out = HashMap::with_capacity(channels.len());
        let mut ask = Vec::new();
        for &c in channels {
            match self.places.0.get(&c) {
                Some(ws) => {
                    out.insert(c, ws);
                }
                None => ask.push(c),
            }
        }
        if !ask.is_empty() {
            for (c, ws) in self
                .conversation
                .workspaces_of(&ask)
                .await
                .map_err(unavailable)?
            {
                self.places.0.insert(c, ws);
                out.insert(c, ws);
            }
        }
        Ok(out)
    }

    /// Whether `principal` can see each of `channels` (in order): `see` from
    /// the decision cache, SpiceDB on a miss (fail closed); a channel with
    /// no workspace known is not seen. Subscribing and resync share this.
    ///
    /// # Errors
    /// `Unavailable` when the channels' workspaces can't be read.
    pub(super) async fn can_see(
        &self,
        principal: Uuid,
        channels: &[Uuid],
    ) -> Result<Vec<bool>, Error> {
        let places = self.places(channels).await?;
        let a = self.access.authorizer();
        Ok(join_all(channels.iter().map(|c| {
            let ws = places.get(c).copied();
            async move {
                match ws {
                    Some(ws) => a
                        .decide(
                            principal,
                            Resource::Channel {
                                workspace: Some(ws),
                                channel: *c,
                            },
                        )
                        .await
                        .allows(ChannelPermission::View),
                    None => false,
                }
            }
        }))
        .await)
    }

    /// Which of `asked` `principal` may hear live (those they can see), in
    /// the order asked, duplicates once; the rest are refused (unknown,
    /// malformed, or not theirs to see: one answer for all).
    ///
    /// # Errors
    /// `Invalid` past `SUBSCRIBE_MAX`; `Unavailable` when a module fails.
    pub async fn subscribable(
        &self,
        principal: Uuid,
        asked: &[Vec<u8>],
    ) -> Result<(Vec<Uuid>, contract::Subscribed), Error> {
        if asked.len() > contract::SUBSCRIBE_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_CHANNELS.into()));
        }
        let mut ids = Vec::with_capacity(asked.len());
        let mut refused = Vec::new();
        for raw in asked {
            match Uuid::from_slice(raw) {
                Ok(id) if !ids.contains(&id) => ids.push(id),
                Ok(_) => {}
                Err(_) => refused.push(raw.clone()),
            }
        }
        let seen = self.can_see(principal, &ids).await?;
        let mut allowed = Vec::with_capacity(ids.len());
        for (c, ok) in ids.into_iter().zip(seen) {
            if ok {
                allowed.push(c);
            } else {
                refused.push(bytes(c));
            }
        }
        let reply = contract::Subscribed {
            channel_ids: allowed.iter().map(|c| bytes(*c)).collect(),
            refused,
        };
        Ok((allowed, reply))
    }

    /// [`Workspaces::send_message_once`] without a key.
    #[cfg(test)]
    pub async fn send_message(
        &self,
        principal: Uuid,
        asked: &contract::SendMessage,
    ) -> Result<Posted, Error> {
        match self.send_message_once(principal, asked, None).await? {
            Sent::New(posted) => Ok(*posted),
            Sent::Again(_) => Err(Error::Unavailable("replayed without a key".into())),
        }
    }

    /// Sends `asked` as `principal`: checked, sealed with their data key
    /// and committed as the channel's next message. Delivering it is the
    /// caller's, after this returns.
    ///
    /// Once for `key` (docs/03 §5.5): its row goes first in the
    /// transaction, and the message only for a new key; a retry gets the
    /// first message's id and seq ([`Sent::Again`]) and nothing is written
    /// or delivered again.
    ///
    /// # Errors
    /// `Invalid` for a bad body or id, or a key used for another command;
    /// `Forbidden` (`CANNOT_POST`) without post or for no such channel;
    /// `Down` when messages can't be sealed (not set up, or OpenBao down
    /// and the key not cached); `Unavailable` when a module fails.
    pub async fn send_message_once(
        &self,
        principal: Uuid,
        asked: &contract::SendMessage,
        idem: Option<Key>,
    ) -> Result<Sent, Error> {
        const COMMAND: &str = contract::SEND_MESSAGE;
        if let Some(sent) = self.replay_send(principal, idem, COMMAND).await? {
            return self.sent_before(sent).await;
        }
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let text = contract::body(asked.body.as_ref().map_or("", |b| b.text.as_str()))
            .map_err(|why| Error::Invalid(why.into()))?;
        let Some(&ws) = self.places(&[channel]).await?.get(&channel) else {
            return Err(Error::Forbidden(contract::CANNOT_POST));
        };
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace: Some(ws),
                    channel,
                    permission: ChannelPermission::Post,
                },
            )
            .await;
        if !may {
            return Err(Error::Forbidden(contract::CANNOT_POST));
        }
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(NOT_SET_UP, "no [openbao] transit_key".into()))?;
        // Before the transaction: OpenBao is never waited on with a
        // connection held.
        let key = keys
            .prepare(Owner::Author {
                workspace: ws,
                principal,
            })
            .await
            .map_err(key_error)?;
        let id = Uuid::now_v7();
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        // The key first: the message only for a new one (docs/03 §5.5).
        if let Some(sent) =
            once::claimed_send(&mut tx, principal, idem, COMMAND, channel, id).await?
        {
            drop(tx);
            return self.sent_before(sent).await;
        }
        let written = write(
            keys,
            &mut tx,
            key,
            (ws, channel, id),
            principal,
            Content::Body(contract::Body { text }),
        )
        .await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(Sent::New(Box::new(published(written))))
    }

    /// The answer to a send that ran before with its key: message
    /// `(channel, id)`, read again.
    async fn sent_before(&self, (channel, id): (Uuid, Uuid)) -> Result<Sent, Error> {
        let seq = self
            .messaging
            .seq_of(channel, id)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(contract::NO_SUCH_MESSAGE.into()))?;
        Ok(Sent::Again(contract::MessageSent {
            id: bytes(id),
            seq: u64::try_from(seq).unwrap_or(0),
            created_at_ms: created_ms(id),
        }))
    }

    /// Before a join's transaction: the key "joined" would be sealed with
    /// in `workspace` (its own), if it can be had now. `None` (logged): no
    /// Transit key configured, or OpenBao down and the key not cached; the
    /// join goes ahead without the message.
    pub(super) async fn joined_key(&self, workspace: Uuid) -> Option<Prepared> {
        let Some(keys) = &self.keys else {
            tracing::warn!(%workspace, "no data keys: joining without a message");
            return None;
        };
        match keys.prepare(Owner::Workspace(workspace)).await {
            Ok(key) => Some(key),
            Err(e) => {
                tracing::warn!(%workspace, error = %e, "no data key: joining without a message");
                None
            }
        }
    }

    /// In the joiner's transaction (`conn`): "joined" in `channel` (the
    /// workspace's #general), a system message by `joiner` sealed with
    /// `key` ([`Workspaces::joined_key`]).
    ///
    /// # Errors
    /// `Unavailable` when the database fails (the join fails with it).
    pub(super) async fn write_joined(
        &self,
        conn: &mut PgConnection,
        key: Prepared,
        (workspace, channel): (Uuid, Uuid),
        joiner: Uuid,
    ) -> Result<Option<Written>, Error> {
        let Some(keys) = &self.keys else {
            return Ok(None);
        };
        let joined = contract::SystemEvent {
            event: Some(contract::system_event::Event::Joined(contract::Joined {})),
        };
        match write(
            keys,
            conn,
            key,
            (workspace, channel, Uuid::now_v7()),
            joiner,
            Content::System(joined),
        )
        .await
        {
            Ok(written) => Ok(Some(written)),
            // Only when racing another node for the workspace's first key.
            Err(Error::Down(_, why)) => {
                tracing::warn!(%workspace, error = %why, "OpenBao down: joined without a message");
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Who of `online` (the people signed in on this node) may hear
    /// `channel`'s messages now: its workspace's members among them whose
    /// check says they can see it (decision cache; fail closed). Checked
    /// for every message, public channel or not, so a ban or a lost role
    /// stops delivery at once. One query and at most one check per person
    /// connected here, however large the workspace.
    pub async fn listeners(&self, workspace: Uuid, channel: Uuid, online: &[Uuid]) -> Vec<Uuid> {
        let members = match self.directory.members_among(workspace, online).await {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(error = %e, %workspace, "members not readable: nobody told");
                return Vec::new();
            }
        };
        self.who_see(members, workspace, channel, true).await
    }
}

/// A committed message as the contract carries it.
pub(super) fn published(w: Written) -> Posted {
    let created_at_ms = created_ms(w.id);
    let (kind, body, system) = match w.content {
        Content::Body(b) => (contract::MessageKind::Default, Some(b), None),
        Content::System(e) => (contract::MessageKind::System, None, Some(e)),
    };
    let seq = u64::try_from(w.head.last_seq).unwrap_or(0);
    let message = contract::ChatMessage {
        channel_id: bytes(w.channel),
        id: bytes(w.id),
        seq,
        author_id: bytes(w.author),
        kind: kind.into(),
        body,
        system,
        created_at_ms,
        unreadable: false,
    };
    let head = contract::ChannelHeadAdvanced {
        workspace_id: bytes(w.workspace),
        channel_id: bytes(w.channel),
        last_seq: seq,
        last_message_seq: u64::try_from(w.head.last_message_seq).unwrap_or(0),
        last_message_id: bytes(w.id),
        last_message_at_ms: created_at_ms,
    };
    Posted {
        message,
        head,
        workspace: w.workspace,
        channel: w.channel,
    }
}

#[cfg(test)]
mod tests {
    //! Against a real PostgreSQL and SpiceDB, as the workspace tests, with
    //! an in-memory KEK standing in for OpenBao Transit.

    use std::sync::Arc;

    use kizuna_contract_conversation as conv;
    use kizuna_contract_directory as directory;
    use kizuna_module_crypto::testing::FakeKek;
    use kizuna_module_crypto::{Kek, KeyCacheConfig};
    use kizuna_module_messaging::Stored;
    use std::time::Duration;

    use super::super::tests::{World, join, relay_all, service};
    use super::*;

    #[test]
    fn a_message_time_comes_from_its_id() {
        let before = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let ms = u128::try_from(created_ms(Uuid::now_v7())).unwrap();
        assert!(ms >= before && ms < before + 1_000, "{ms} vs {before}");
        assert_eq!(created_ms(Uuid::nil()), 0);
    }

    fn keys(world: &World, kek: &Arc<FakeKek>) -> Keys {
        let kek: Arc<dyn Kek> = kek.clone();
        Keys::new(world.pool.clone(), kek, KeyCacheConfig::default())
    }

    fn id(c: &conv::Channel) -> Uuid {
        Uuid::from_slice(&c.id).unwrap()
    }

    fn general(made: &directory::Workspace) -> Uuid {
        Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap()
    }

    /// The channel named `name` in `made`, as its owner sees the list
    /// (once SpiceDB has the workspace).
    async fn channel(w: &Workspaces, made: &directory::Workspace, name: &str) -> Uuid {
        let owner = Uuid::from_slice(&made.owner_id).unwrap();
        let list = w.fetch_channels(owner, &made.id).await.unwrap();
        id(list.channels.iter().find(|c| c.name == name).unwrap())
    }

    async fn send(w: &Workspaces, who: Uuid, channel: Uuid, text: &str) -> Result<Posted, Error> {
        w.send_message(
            who,
            &contract::SendMessage {
                channel_id: bytes(channel),
                body: Some(contract::Body { text: text.into() }),
            },
        )
        .await
    }

    async fn stored(world: &World, channel: Uuid) -> Vec<Stored> {
        Messaging::new(world.pool.clone())
            .page(channel, kizuna_module_messaging::Anchor::After(0), 500)
            .await
            .unwrap()
            .unwrap()
            .messages
    }

    async fn count(world: &World, sql: &str, bind: Uuid) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
            .bind(bind)
            .fetch_one(&world.pool)
            .await
            .unwrap()
    }

    /// Opens a stored body with its key and the AAD it was sealed with,
    /// as the row says: its channel, id, author and kind.
    async fn open(keys: &Keys, m: &Stored) -> Option<Vec<u8>> {
        open_as(keys, m, m.channel_id, m.id, m.author_id, m.kind).await
    }

    /// The same, claiming another channel, id, author or kind.
    async fn open_as(
        keys: &Keys,
        m: &Stored,
        channel: Uuid,
        id: Uuid,
        author: Uuid,
        kind: Kind,
    ) -> Option<Vec<u8>> {
        let key = keys.load(&[m.key_id]).await.unwrap().remove(&m.key_id)?;
        key.open(
            &m.body_ct,
            &m.body_nonce,
            &body_aad(channel, id, author, kind, m.key_id),
        )
        .ok()
    }

    /// Slice 6.1's done-checks on the server: "joined" once per new
    /// member, sealed with the workspace's key; 50 sends at once get seqs
    /// 1..=50; bodies are stored sealed to their channel, id and key; one
    /// key per author however many first sends race; subscribing keeps
    /// what the person can see.
    #[tokio::test]
    async fn messages_are_sealed_sequenced_and_joins_announced_once() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let keys = keys(&world, &kek);
        let w = service(&world, &access).with_keys(Some(keys.clone()));
        let (ada, bo, cy, stranger) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let made = w
            .create(ada, "Studio", directory::Kind::Team)
            .await
            .unwrap();
        let ws = Uuid::from_slice(&made.id).unwrap();
        let general = general(&made);

        // Bo joins: one system message in #general, by him, sealed with
        // the workspace's key, saying he joined.
        join(&w, &access, &made, &[bo]).await;
        let random = channel(&w, &made, "random").await;
        let joined = stored(&world, general).await;
        assert_eq!(joined.len(), 1);
        let m = &joined[0];
        assert_eq!((m.kind, m.author_id, m.seq), (Kind::System, bo, 1));
        let scope: i16 = sqlx::query_scalar("SELECT scope FROM crypto.data_keys WHERE id = $1")
            .bind(m.key_id)
            .fetch_one(&world.pool)
            .await
            .unwrap();
        assert_eq!(scope, 3, "the workspace's key");
        let plain = open(&keys, m).await.expect("opens");
        assert_eq!(
            open_as(&keys, m, general, m.id, m.author_id, Kind::Default).await,
            None,
            "not as a person's message"
        );
        assert_eq!(
            contract::SystemEvent::decode(plain.as_slice())
                .unwrap()
                .event,
            Some(contract::system_event::Event::Joined(contract::Joined {}))
        );

        // Joining again writes nothing; Cy joining is heard by everyone
        // who can see #general.
        let invite = w.create_invite(ada, &made.id, 3_600, 0).await.unwrap();
        let again = w.accept_invite(bo, &invite.code).await.unwrap();
        assert!(!again.joined && again.posted.is_none());
        let cy_joined = w.accept_invite(cy, &invite.code).await.unwrap();
        let posted = cy_joined.posted.expect("announced");
        assert_eq!(
            (posted.message.seq, posted.message.kind()),
            (2, contract::MessageKind::System)
        );
        assert_eq!((posted.workspace, posted.channel), (ws, general));
        assert_eq!(posted.head.last_seq, 2);
        assert_eq!(posted.head.workspace_id, bytes(ws));
        assert_eq!(stored(&world, general).await.len(), 2, "one each");
        relay_all(&access).await;
        // Who hears #general: the members among those asked about.
        let mut members = vec![ada, bo, cy];
        members.sort_unstable();
        let mut heard = w.listeners(ws, general, &[cy, stranger, bo, ada]).await;
        heard.sort_unstable();
        assert_eq!(heard, members);

        // 50 sends at once to #random, half by Ada and half by Bo, all
        // first sends racing for their author's key. (Their permission is
        // asked first, so 50 SpiceDB checks at once on a busy test machine
        // don't make this a test of SpiceDB.)
        for who in [ada, bo] {
            assert!(
                access
                    .authorizer()
                    .check(
                        who,
                        Question::Channel {
                            workspace: Some(ws),
                            channel: random,
                            permission: ChannelPermission::Post,
                        },
                    )
                    .await
            );
        }
        let sends: Vec<_> = (0..50)
            .map(|i| {
                let w = w.clone();
                let who = if i % 2 == 0 { ada } else { bo };
                tokio::spawn(async move { send(&w, who, random, &format!("m{i}")).await })
            })
            .collect();
        let mut seqs = Vec::new();
        for s in sends {
            let posted = s.await.unwrap().unwrap();
            assert_eq!(posted.sent().seq, posted.message.seq);
            assert_eq!((posted.workspace, posted.channel), (ws, random));
            seqs.push(posted.message.seq);
        }
        seqs.sort_unstable();
        assert_eq!(seqs, (1..=50).collect::<Vec<u64>>());
        let one_key_each: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM crypto.data_keys WHERE scope = 1 AND workspace_id = $1",
        )
        .bind(ws)
        .fetch_one(&world.pool)
        .await
        .unwrap();
        assert_eq!(one_key_each, 2, "Ada's and Bo's");

        // Stored sealed: each opens with its channel, id and key, and not
        // as another channel's or another message's.
        let all = stored(&world, random).await;
        assert_eq!(all.len(), 50);
        let mut texts = Vec::new();
        for m in &all {
            let plain = open(&keys, m).await.expect("opens");
            // The whole stored plaintext isn't in the ciphertext. (Not a
            // search for the text alone: "m1" is 2 bytes, which random
            // ciphertext contains by chance in about one run in fifty.)
            assert!(
                !m.body_ct
                    .windows(plain.len())
                    .any(|w| w == plain.as_slice()),
                "not in the clear"
            );
            texts.push(contract::Body::decode(plain.as_slice()).unwrap().text);
            let (c, id, a, k) = (m.channel_id, m.id, m.author_id, m.kind);
            assert_eq!(
                open_as(&keys, m, general, id, a, k).await,
                None,
                "another channel"
            );
            let other = if a == ada { bo } else { ada };
            assert_eq!(
                open_as(&keys, m, c, id, other, k).await,
                None,
                "another author"
            );
            assert_eq!(
                open_as(&keys, m, c, id, a, Kind::System).await,
                None,
                "another kind"
            );
            if m.id != all[0].id {
                assert_eq!(
                    open_as(&keys, m, c, all[0].id, a, k).await,
                    None,
                    "another message"
                );
            }
        }
        texts.sort_unstable();
        let mut expected: Vec<String> = (0..50).map(|i| format!("m{i}")).collect();
        expected.sort_unstable();
        assert_eq!(texts, expected);
        // A body moved to another row doesn't open there either.
        let (a, b) = (&all[0], &all[1]);
        let moved = Stored {
            body_ct: a.body_ct.clone(),
            body_nonce: a.body_nonce.clone(),
            key_id: a.key_id,
            ..b.clone()
        };
        assert_eq!(open(&keys, &moved).await, None);

        // Subscribing: what each can see; the rest refused, unknown and
        // malformed alike; duplicates once.
        let unknown = Uuid::now_v7();
        let asked = vec![
            bytes(general),
            bytes(random),
            bytes(unknown),
            vec![1, 2, 3],
            bytes(general),
        ];
        let (allowed, reply) = w.subscribable(bo, &asked).await.unwrap();
        assert_eq!(allowed, [general, random]);
        assert_eq!(reply.channel_ids, [bytes(general), bytes(random)]);
        assert_eq!(reply.refused, [vec![1, 2, 3], bytes(unknown)]);
        let (allowed, reply) = w.subscribable(stranger, &asked[..2]).await.unwrap();
        assert!(allowed.is_empty());
        assert_eq!(reply.refused, [bytes(general), bytes(random)]);
        let too_many: Vec<Vec<u8>> = (0..=contract::SUBSCRIBE_MAX)
            .map(|_| bytes(Uuid::now_v7()))
            .collect();
        assert_eq!(
            w.subscribable(bo, &too_many).await,
            Err(Error::Invalid(contract::TOO_MANY_CHANNELS.into()))
        );

        // Someone outside can't post, and nothing is written for them.
        assert_eq!(
            send(&w, stranger, general, "hi").await,
            Err(Error::Forbidden(contract::CANNOT_POST))
        );
        // Banned, Cy stops hearing the channel (and can't post) at once.
        access.store().ban(ws, cy, None, ada).await.unwrap();
        relay_all(&access).await;
        let mut heard = w.listeners(ws, general, &[ada, bo, cy]).await;
        heard.sort_unstable();
        let mut left = vec![ada, bo];
        left.sort_unstable();
        assert_eq!(heard, left);
        assert_eq!(
            send(&w, cy, general, "still here?").await,
            Err(Error::Forbidden(contract::CANNOT_POST))
        );
        assert_eq!(
            count(
                &world,
                "SELECT count(*) FROM crypto.data_keys WHERE principal_id = $1",
                stranger
            )
            .await,
            0
        );
        world.finish().await;
    }

    /// Who can't post is refused with the contract's words and nothing is
    /// written; bad bodies are refused before anything else; a server with
    /// no Transit key refuses to send at all.
    #[tokio::test]
    async fn who_cannot_post_is_refused_and_nothing_is_written() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let w = service(&world, &access).with_keys(Some(keys(&world, &kek)));
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let made = w
            .create(ada, "Book club", directory::Kind::Community)
            .await
            .unwrap();
        join(&w, &access, &made, &[bo]).await;
        let rules = channel(&w, &made, "rules").await;
        let general = general(&made);

        // #rules is Admins'.
        assert_eq!(
            send(&w, bo, rules, "my rule").await,
            Err(Error::Forbidden(contract::CANNOT_POST))
        );
        assert!(stored(&world, rules).await.is_empty());
        assert_eq!(
            count(
                &world,
                "SELECT count(*) FROM crypto.data_keys WHERE principal_id = $1",
                bo
            )
            .await,
            0,
            "no key made for a refused send"
        );
        // No such channel: the same answer.
        assert_eq!(
            send(&w, bo, Uuid::now_v7(), "hi").await,
            Err(Error::Forbidden(contract::CANNOT_POST))
        );
        // Bad bodies and ids.
        assert_eq!(
            send(&w, bo, general, "  \n ").await,
            Err(Error::Invalid(contract::EMPTY_BODY.into()))
        );
        assert_eq!(
            send(&w, bo, general, &"x".repeat(contract::BODY_MAX + 1)).await,
            Err(Error::Invalid(contract::BODY_TOO_LONG.into()))
        );
        assert!(matches!(
            w.send_message(
                bo,
                &contract::SendMessage {
                    channel_id: vec![9; 3],
                    body: Some(contract::Body { text: "hi".into() }),
                },
            )
            .await,
            Err(Error::Invalid(_))
        ));
        // The owner posts in #rules; the text is kept trimmed.
        let posted = send(&w, ada, rules, "  Be kind.\n").await.unwrap();
        assert_eq!(posted.message.body.unwrap().text, "Be kind.");

        // A server with no Transit key: refused, plainly, after the checks.
        let unkeyed = service(&world, &access);
        let refused = send(&unkeyed, bo, general, "hi").await;
        assert!(
            matches!(refused, Err(Error::Down(NOT_SET_UP, _))),
            "{refused:?}"
        );
        assert_eq!(
            send(&unkeyed, bo, rules, "hi").await,
            Err(Error::Forbidden(contract::CANNOT_POST)),
            "the permission first"
        );
        assert_eq!(stored(&world, general).await.len(), 1, "only Bo's joining");
        world.finish().await;
    }

    /// OpenBao down: a cached key still seals; a key that isn't cached
    /// (another author, or another node) is refused as unavailable and
    /// nothing is written; a join goes ahead without its message; back
    /// up, everyone sends.
    #[tokio::test]
    async fn with_openbao_down_only_cached_keys_send() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let w = service(&world, &access).with_keys(Some(keys(&world, &kek)));
        let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let made = w
            .create(ada, "Studio", directory::Kind::Team)
            .await
            .unwrap();
        join(&w, &access, &made, &[bo]).await;
        let random = channel(&w, &made, "random").await;
        send(&w, ada, random, "before").await.unwrap();

        kek.set_down(true);
        let calls = kek.calls();
        send(&w, ada, random, "cached")
            .await
            .expect("Ada's key is cached");
        assert_eq!(kek.calls(), calls, "OpenBao not asked");
        assert!(matches!(
            send(&w, bo, random, "not cached").await,
            Err(Error::Down(CANT_SEND_NOW, _))
        ));
        let other_node = service(&world, &access).with_keys(Some(keys(&world, &kek)));
        assert!(matches!(
            send(&other_node, ada, random, "cold cache").await,
            Err(Error::Down(CANT_SEND_NOW, _))
        ));
        assert_eq!(stored(&world, random).await.len(), 2);
        assert_eq!(
            count(
                &world,
                "SELECT count(*) FROM crypto.data_keys WHERE principal_id = $1",
                bo
            )
            .await,
            0
        );
        // Cy joins through the cold node: in, without a message.
        let invite = w.create_invite(ada, &made.id, 3_600, 0).await.unwrap();
        let general = general(&made);
        let joined = other_node.accept_invite(cy, &invite.code).await.unwrap();
        assert!(joined.joined && joined.posted.is_none());
        assert_eq!(stored(&world, general).await.len(), 1, "Bo's only");

        kek.set_down(false);
        send(&w, bo, random, "back").await.unwrap();
        send(&other_node, ada, random, "back too").await.unwrap();
        let seqs: Vec<i64> = stored(&world, random).await.iter().map(|m| m.seq).collect();
        assert_eq!(seqs, [1, 2, 3, 4], "no gaps from the refusals");
        world.finish().await;
    }

    /// OpenBao hung: sends whose key isn't cached wait on it without a
    /// database connection, so the pool (10 connections) still serves
    /// everything else, a send with a cached key included; released, they
    /// all go through.
    #[tokio::test]
    async fn a_hung_openbao_holds_no_connection() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let kek = Arc::new(FakeKek::new());
        let w = service(&world, &access).with_keys(Some(keys(&world, &kek)));
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let made = w
            .create(ada, "Studio", directory::Kind::Team)
            .await
            .unwrap();
        join(&w, &access, &made, &[bo]).await;
        let random = channel(&w, &made, "random").await;
        send(&w, ada, random, "warm").await.unwrap();
        send(&w, bo, random, "warm too").await.unwrap();

        // Another node, its cache cold: every send there needs OpenBao.
        let cold = service(&world, &access).with_keys(Some(keys(&world, &kek)));
        kek.set_stalled(true);
        let before = kek.calls().1;
        let stuck: Vec<_> = (0..30)
            .map(|i| {
                let cold = cold.clone();
                let who = if i % 2 == 0 { ada } else { bo };
                tokio::spawn(async move { send(&cold, who, random, &format!("s{i}")).await })
            })
            .collect();
        for _ in 0..300 {
            if kek.calls().1 - before >= 30 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(kek.calls().1 - before, 30, "all waiting on OpenBao");
        let quick = Duration::from_secs(2);
        let one: i32 =
            tokio::time::timeout(quick, sqlx::query_scalar("SELECT 1").fetch_one(&world.pool))
                .await
                .expect("a connection is free")
                .unwrap();
        assert_eq!(one, 1);
        tokio::time::timeout(quick, send(&w, ada, random, "meanwhile"))
            .await
            .expect("not stuck behind them")
            .unwrap();
        kek.set_stalled(false);
        for s in stuck {
            s.await.unwrap().unwrap();
        }
        assert_eq!(stored(&world, random).await.len(), 33);
        world.finish().await;
    }

    /// Profiles: of people who share a workspace with the asker, and the
    /// asker; anyone else left out like an unknown id; in the order asked.
    #[tokio::test]
    async fn profiles_are_only_of_people_who_share_a_workspace() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let w = service(&world, &access);
        let device = kizuna_contract_identity::DeviceInfo {
            name: "Test Mac".into(),
            platform: kizuna_contract_identity::Platform::Macos,
            app_version: "0.1.0".into(),
            device_id: None,
        };
        let mut people = Vec::new();
        for who in ["ada", "bo", "cy"] {
            let s = w
                .identity
                .exchange(&format!("fake:{who}:{who}@example.com"), &device)
                .await
                .unwrap();
            people.push(Uuid::parse_str(&s.principal.id).unwrap());
        }
        let [ada, bo, cy] = people[..] else {
            unreachable!()
        };
        let made = w
            .create(ada, "Studio", directory::Kind::Team)
            .await
            .unwrap();
        join(&w, &access, &made, &[bo]).await;

        let ids = |found: &kizuna_contract_identity::profiles::Profiles| -> Vec<Uuid> {
            found
                .profiles
                .iter()
                .map(|p| Uuid::from_slice(&p.principal_id).unwrap())
                .collect()
        };
        let asked = [cy, bo, ada, bo, Uuid::now_v7()].map(bytes);
        let found = w.fetch_profiles(ada, &asked).await.unwrap();
        assert_eq!(ids(&found), [bo, ada]);
        assert!(found.profiles.iter().all(|p| !p.display_name.is_empty()));
        assert!(
            ids(&w
                .fetch_profiles(cy, &[bytes(ada), bytes(bo)])
                .await
                .unwrap())
            .is_empty(),
            "Cy shares nothing with them"
        );
        assert_eq!(
            ids(&w.fetch_profiles(cy, &[bytes(cy)]).await.unwrap()),
            [cy]
        );
        let too_many: Vec<Vec<u8>> = (0..=kizuna_contract_identity::profiles::PROFILES_MAX)
            .map(|_| bytes(Uuid::now_v7()))
            .collect();
        assert_eq!(
            w.fetch_profiles(ada, &too_many).await,
            Err(Error::Invalid(
                kizuna_contract_identity::profiles::TOO_MANY_PROFILES.into()
            ))
        );
        assert!(matches!(
            w.fetch_profiles(ada, &[vec![1]]).await,
            Err(Error::Invalid(_))
        ));
        world.finish().await;
    }
}
