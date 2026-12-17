//! Workspaces in the running server (slice 4.1): the app joins the modules
//! that making one touches, since modules never call each other.
//!
//! Creating a workspace is one transaction across three schemas: the
//! workspace, its settings and its owner's membership (directory), its
//! kind's starting channels and categories (conversation), the default
//! roles and grants and the channels' access (access), and every
//! relationship change for SpiceDB in the authz outbox. Nothing is half
//! made: it all commits, or nothing does. The kind picks the template
//! (slice 5.1; docs/design/workspace-kinds.md): a team gets #general and
//! #random and members who create channels; a community gets Information
//! (#rules: Admins post; #announcements: Moderators and Admins post) and
//! Text channels (#general), and only Admins create channels.
//!
//! The settings stored with it (`directory.workspaces.settings`):
//! `default_channel_id` (#general), `visibility` (a team private, a
//! community public; no effect until slice 4.8) and `channel_list` (a team
//! `joined`, a community `all`). Workspaces made before 5.1 have neither of
//! the last two; they read as their kind's defaults.
//!
//! Channels and categories (slice 5.1): [`channels`]. Messages and who
//! wrote them (slice 6.1): [`messages`], [`profiles`]. Reading history
//! (slice 6.2): [`history`]. Idempotency keys, so a retried command runs
//! once (slice 6.3): [`once`].
//!
//! Who may create one is the server's `[directory] workspace_creation`:
//! everyone signed in (the default; the creator owns it) or server admins
//! only (the identity server's `kizuna_admin` role). One person owns at most [`MAX_OWNED`].
//!
//! [`ModuleFacts`] gives the reconcile directory's and conversation's
//! relationships, so drift there is repaired too.

use futures_util::future::BoxFuture;
use kizuna_config::{DirectoryConfig, WorkspaceCreation};
use kizuna_contract_authz::tuple;
use kizuna_contract_conversation::{self as conv, ChannelList};
use kizuna_contract_directory as contract;
use kizuna_module_access::{Access, Change, FactSource, Facts, Store, outbox};
use kizuna_module_compliance::Compliance;
use kizuna_module_conversation::Conversation;
use kizuna_module_crypto::Keys;
use kizuna_module_directory::{Directory, NewWorkspace};
use kizuna_module_identity::Identity;
use kizuna_module_infra::Idempotency;
use kizuna_module_media::Attachments;
use kizuna_module_messaging::Messaging;
use kizuna_module_readstate::ReadStates;
use sqlx::PgPool;
use uuid::Uuid;

mod alerts;
pub mod audit;
mod audit_live;
mod audit_log;
mod automod;
mod channel_access;
mod channel_details;
mod channel_files;
mod channel_mutes;
mod channel_search;
mod channel_settings;
mod channels;
mod common;
mod default_joined;
mod deltas;
mod discover;
mod discover_hidden;
mod dms;
mod downloads;
mod drafts;
mod edits;
mod erasure;
pub mod erasure_ledger;
mod erasure_notice;
mod erasure_run;
mod files;
mod followed;
mod forum_posts;
mod forums;
mod group_dms;
mod held;
mod history;
mod inbox;
mod indexing;
pub use indexing::{INDEXER, Indexer};
mod digest;
mod digest_gather;
mod digest_snippet;
mod digest_text;
mod dnd_summary;
mod export;
mod export_build;
mod export_content;
mod export_rich;
mod export_store;
mod export_unsent;
mod invites;
mod joining;
mod leave;
mod link_cards;
mod listing;
mod members;
mod mentions;
mod message_search;
mod messages;
mod moderation;
mod mutes;
mod notify_levels;
mod once;
mod opening;
mod overview;
mod people;
mod permissions;
mod pictures;
mod pins;
mod posted;
mod previews;
mod profiles;
mod rail;
mod reactions;
mod role_grants;
mod roles;
mod saved;
mod scheduled;
mod screening;
mod search_backfill;
mod search_events;
mod send;
mod sent_keys;
mod sessions;
#[cfg(test)]
mod spec_tests;
mod status;
mod threads;
mod transfer;
mod typing;
mod unread;

pub use alerts::alert_of;
pub use channel_access::AccessChange;
pub use channel_mutes::MuteChange;
pub use default_joined::backfill_default_joined;
pub use digest::{DIGESTS_DUE, DIGESTS_DUE_CRON, EMAIL_DIGEST, digest_job_of};
pub use dnd_summary::{DND_ENDS, DND_ENDS_CRON};
pub use edits::{MessageChange, MessageChanged};
pub use erasure::{ERASE_ACCOUNT, erase_job_of};
pub use erasure_ledger::replay_erasures;
pub use erasure_run::ErasureRun;
pub use export::{DATA_EXPORT, EXPORTS_SWEEP, EXPORTS_SWEEP_CRON, export_job_of};
pub use files::Files;
pub use group_dms::GroupChange;
pub use invites::Joined;
pub use joining::{SidebarChange, backfill_joined};

pub use leave::Departed;
pub use link_cards::{CardsChanged, LINK_CARDS, link_cards_job_of};
pub use moderation::Sanctioned;
#[cfg(test)]
pub use once::KEY_REUSED;
pub use once::{Done, Key, key};
pub use overview::Updated;
pub use permissions::Affected;
pub use pins::PinUpdate;
pub use reactions::ReactionChanged;
pub use roles::Announced;
pub use saved::{REMINDER, ReminderArgs};
pub use scheduled::{Ran, SEND_SCHEDULED, SWEEP_SCHEDULED, SWEEP_SCHEDULED_CRON, job_id_of};
pub use search_backfill::{
    CATCH_UP, MARGIN_MS, PER_SECOND, REINDEX, SEARCH_CATCH_UP, SEARCH_REINDEX, begin_catch_up,
    begin_reindex,
};
pub use send::{Posted, Sent};
pub use threads::ThreadBegun;

/// The answer to a request that doesn't decode, or whose ids aren't ids
/// (every module's commands; the client sent something it shouldn't).
pub const MALFORMED: &str = "The request was malformed.";

/// The most workspaces one person may own.
pub const MAX_OWNED: i64 = 100;

/// Why a workspace request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not allowed (the server's policy, a missing capability, a ban);
    /// the message is safe to show.
    Forbidden(&'static str),
    /// No such thing (an invite, a workspace); the message is safe to show.
    NotFound(String),
    /// Not as asked; the message is safe to show.
    Invalid(String),
    /// A module or the database failed; details for the log.
    Unavailable(String),
    /// Something this needs is down or not set up (OpenBao, for
    /// messages): what to show, and details for the log.
    Down(&'static str, String),
    /// Too soon (slow mode, 10.4): what to show, and when to try again
    /// (milliseconds from now).
    Slowed(&'static str, u32),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forbidden(why) => f.write_str(why),
            Self::NotFound(why) | Self::Invalid(why) => f.write_str(why),
            Self::Unavailable(why) => write!(f, "unavailable: {why}"),
            Self::Down(shown, why) => write!(f, "{shown} ({why})"),
            Self::Slowed(why, after) => write!(f, "{why} (retry after {after} ms)"),
        }
    }
}

fn unavailable(e: impl std::fmt::Display) -> Error {
    Error::Unavailable(e.to_string())
}

/// How a workspace of `kind` lists channels: the stored setting, else the
/// kind's starting value (a team `joined`, a community `all`).
fn channel_list(kind: contract::Kind, stored: Option<&str>) -> ChannelList {
    match stored {
        Some("joined") => ChannelList::Joined,
        Some("all") => ChannelList::All,
        _ => match kind {
            contract::Kind::Community => ChannelList::All,
            contract::Kind::Team | contract::Kind::Unspecified => ChannelList::Joined,
        },
    }
}

/// As stored (`directory.workspaces.settings.channel_list`).
fn channel_list_db(list: ChannelList) -> &'static str {
    match list {
        ChannelList::All => "all",
        ChannelList::Joined | ChannelList::Unspecified => "joined",
    }
}

/// The access template of a workspace of `kind`.
fn template(kind: contract::Kind) -> kizuna_module_access::Template {
    match kind {
        contract::Kind::Community => kizuna_module_access::Template::Community,
        contract::Kind::Team | contract::Kind::Unspecified => kizuna_module_access::Template::Team,
    }
}

/// Who posts in a template channel, as access writes it.
fn posters(p: conv::Posters) -> kizuna_module_access::Posters {
    match p {
        conv::Posters::Everyone => kizuna_module_access::Posters::Everyone,
        conv::Posters::Moderators => kizuna_module_access::Posters::Moderators,
        conv::Posters::Admins => kizuna_module_access::Posters::Admins,
        conv::Posters::ModeratorsOnly => kizuna_module_access::Posters::ModeratorsOnly,
    }
}

/// The workspace service. Cheap to clone.
#[derive(Clone)]
pub struct Workspaces {
    pool: PgPool,
    identity: Identity,
    access: Access,
    directory: Directory,
    conversation: Conversation,
    /// The data keys messages are sealed with; `None`: no Transit key
    /// configured, so nothing is sent ([`Workspaces::with_keys`]).
    keys: Option<Keys>,
    /// History pages ([`history`]); sends write through [`messages`].
    messaging: Messaging,
    /// Read positions, mention counts and mutes ([`unread`]).
    readstate: ReadStates,
    /// Commands' idempotency keys ([`once`]).
    idempotency: Idempotency,
    /// Files' rows ([`files`]).
    media: Attachments,
    /// Security activity ([`audit`]).
    audit: kizuna_module_audit::Audit,
    /// Where files' bytes go; `None`: uploads refused ([`Workspaces::with_files`]).
    files: Option<Files>,
    /// The link fetcher (11.3); `None`: no message gets cards
    /// ([`Workspaces::with_link_cards`]).
    links: Option<crate::link_cards::LinkCards>,
    /// The message index (12.2); `None`: search is refused
    /// ([`Workspaces::with_search`]).
    search: Option<std::sync::Arc<dyn crate::search::MessageIndex>>,
    /// Outgoing mail (13.4); `None`: no digests go ([`Workspaces::with_mail`]).
    mail: Option<crate::mail::Mail>,
    /// Data-subject requests (14.1).
    compliance: Compliance,
    /// Keys the erasure ledger's subject hash (14.2); `None`: unkeyed
    /// ([`Workspaces::with_subject_key`]).
    subject_key: Option<erasure_ledger::SubjectKey>,
    /// Each channel's workspace (it never changes), so a send needn't ask.
    places: messages::Places,
    /// Who started typing where lately (8.2), to throttle.
    typing: typing::Throttle,
    /// Each workspace's automod rules (10.4), briefly.
    automod: automod::Rules,
    /// Woken after a commit that wrote events to the outbox
    /// ([`Workspaces::with_relay_wake`]); unheard without one.
    relay: crate::events::Wake,
    config: DirectoryConfig,
}

impl Workspaces {
    #[must_use]
    pub fn new(pool: PgPool, identity: Identity, access: Access, config: DirectoryConfig) -> Self {
        Self {
            directory: Directory::new(pool.clone()),
            conversation: Conversation::new(pool.clone()),
            messaging: Messaging::new(pool.clone()),
            readstate: ReadStates::new(pool.clone()),
            idempotency: Idempotency::new(pool.clone()),
            media: Attachments::new(pool.clone()),
            audit: kizuna_module_audit::Audit::new(pool.clone()),
            files: None,
            links: None,
            search: None,
            mail: None,
            compliance: Compliance::new(pool.clone()),
            subject_key: None,
            keys: None,
            places: messages::Places::default(),
            typing: typing::Throttle::default(),
            automod: automod::Rules::default(),
            relay: crate::events::Wake::default(),
            pool,
            identity,
            access,
            config,
        }
    }

    /// The same, sealing messages with `keys` (none: messages are refused).
    #[must_use]
    pub fn with_keys(self, keys: Option<Keys>) -> Self {
        Self { keys, ..self }
    }

    /// The same, keeping files in `files` (none: uploads are refused).
    #[must_use]
    pub fn with_files(self, files: Option<Files>) -> Self {
        Self { files, ..self }
    }

    /// The same, sending mail with `mail` (none: no digests go).
    #[must_use]
    pub fn with_mail(self, mail: Option<crate::mail::Mail>) -> Self {
        Self { mail, ..self }
    }

    /// The same, keying the erasure ledger's subject hash with `key`
    /// (none: the unkeyed SHA-256).
    #[must_use]
    pub fn with_subject_key(self, subject_key: Option<erasure_ledger::SubjectKey>) -> Self {
        Self {
            subject_key,
            ..self
        }
    }

    /// The same, waking the event relay with `relay` after each commit
    /// that wrote events.
    #[must_use]
    pub fn with_relay_wake(self, relay: crate::events::Wake) -> Self {
        Self { relay, ..self }
    }

    /// The same, searching messages in `index` (none: search is refused).
    #[must_use]
    pub fn with_search(
        self,
        search: Option<std::sync::Arc<dyn crate::search::MessageIndex>>,
    ) -> Self {
        Self { search, ..self }
    }

    /// The access module (the gateway waits on it before telling people
    /// their permissions changed, 10.3).
    #[must_use]
    pub fn access(&self) -> &Access {
        &self.access
    }

    /// The reconcile's view of directory and conversation.
    #[must_use]
    pub fn facts(&self) -> ModuleFacts {
        ModuleFacts {
            directory: self.directory.clone(),
            conversation: self.conversation.clone(),
        }
    }

    /// Whether `principal` may create a workspace, and the server's setting.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn policy(&self, principal: Uuid) -> Result<contract::Policy, Error> {
        let (setting, may) = match self.config.workspace_creation {
            WorkspaceCreation::Everyone => (contract::WorkspaceCreation::Everyone, true),
            WorkspaceCreation::Admins => (
                contract::WorkspaceCreation::Admins,
                self.identity
                    .is_server_admin(principal)
                    .await
                    .map_err(unavailable)?,
            ),
        };
        Ok(contract::Policy {
            workspace_creation: setting.into(),
            may_create_workspaces: may,
        })
    }

    /// [`Workspaces::create_once`] without a key.
    #[cfg(test)]
    pub async fn create(
        &self,
        principal: Uuid,
        name: &str,
        kind: contract::Kind,
    ) -> Result<contract::Workspace, Error> {
        Ok(self.create_once(principal, name, kind, None).await?.value)
    }

    /// Makes a workspace owned by `principal` from `kind`'s template (roles,
    /// grants, channels and their access, settings), in one transaction;
    /// once for `key` ([`once`]).
    ///
    /// # Errors
    /// `Forbidden` by the server's policy; `Invalid` for a bad name, past
    /// [`MAX_OWNED`] or a key used for another command; `Unavailable` when
    /// the database fails.
    pub async fn create_once(
        &self,
        principal: Uuid,
        name: &str,
        kind: contract::Kind,
        key: Option<Key>,
    ) -> Result<Done<contract::Workspace>, Error> {
        const COMMAND: &str = contract::CREATE_WORKSPACE;
        if let Some(made) = self.replay(principal, key, COMMAND).await? {
            return Ok(Done::again(made));
        }
        let name = contract::workspace_name(name).map_err(|why| Error::Invalid(why.to_owned()))?;
        if !self.policy(principal).await?.may_create_workspaces {
            return Err(Error::Forbidden(contract::ADMINS_ONLY));
        }
        if self.directory.owned(principal).await.map_err(unavailable)? >= MAX_OWNED {
            return Err(Error::Invalid(format!(
                "You already own {MAX_OWNED} workspaces, the most one person can."
            )));
        }
        let id = Uuid::now_v7();
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Some(made) = once::claimed(&mut tx, principal, key, COMMAND).await? {
            return Ok(Done::again(made));
        }
        let made_channels = Conversation::create_defaults(&mut tx, id, kind, principal)
            .await
            .map_err(unavailable)?;
        let (mut made, facts) = Directory::create(
            &mut tx,
            &NewWorkspace {
                id,
                name: &name,
                kind,
                owner: principal,
                default_channel: made_channels.general,
                data_region: &self.config.data_region,
                visibility: contract::Visibility::default_for(kind),
                channel_list: channel_list_db(channel_list(kind, None)),
            },
        )
        .await
        .map_err(unavailable)?;
        let mut changes: Vec<Change> = facts
            .into_iter()
            .chain(made_channels.tuples)
            .map(Change::touch)
            .collect();
        let access: Vec<_> = made_channels
            .channels
            .iter()
            .map(|(c, p)| (*c, posters(*p)))
            .collect();
        changes.extend(
            Store::new_workspace(&mut tx, id, template(kind), &access, principal)
                .await
                .map_err(unavailable)?,
        );
        // A team (a JOINED list, 5.2): its creator is in every template
        // channel, #general's row included (12.2), and newcomers are put
        // in those besides #general (its default channels; admins change
        // them).
        if channel_list(kind, None) == ChannelList::Joined {
            let every: Vec<Uuid> = made_channels.channels.iter().map(|(c, _)| *c).collect();
            let others: Vec<Uuid> = every
                .iter()
                .copied()
                .filter(|c| *c != made_channels.general)
                .collect();
            Conversation::join_all_in(&mut tx, &every, &[principal])
                .await
                .map_err(unavailable)?;
            Directory::update_in(
                &mut tx,
                id,
                &kizuna_module_directory::Changes {
                    default_channels: Some(others.clone()),
                    ..Default::default()
                },
            )
            .await
            .map_err(unavailable)?;
            made.default_channel_ids = others;
        }
        let pending = outbox::record(&mut tx, id, &changes)
            .await
            .map_err(unavailable)?;
        let made = to_contract(made, Some(kizuna_module_conversation::GENERAL.to_owned()));
        once::recorded(&mut tx, principal, key, COMMAND, &made).await?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        tracing::info!(workspace = %id, owner = %principal, kind = kind.as_db(), "workspace created");
        Ok(Done::new(made))
    }

    /// Every workspace `principal` is in, and whether they may create one.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn mine(&self, principal: Uuid) -> Result<contract::MyWorkspaces, Error> {
        let list = self
            .directory
            .my_workspaces(principal)
            .await
            .map_err(unavailable)?;
        let channels: Vec<Uuid> = list.iter().filter_map(|w| w.default_channel_id).collect();
        let mut names = self
            .conversation
            .names(&channels)
            .await
            .map_err(unavailable)?;
        let workspaces = list
            .into_iter()
            .map(|w| {
                let name = w.default_channel_id.and_then(|c| names.remove(&c));
                to_contract(w, name)
            })
            .collect();
        Ok(contract::MyWorkspaces {
            workspaces,
            policy: Some(self.policy(principal).await?),
        })
    }
}

/// `kizuna migrate`'s one-off steps across modules, after their
/// migrations: slice 5.1 fills in `create_channels` (and a team Member's
/// pin and @everyone) for workspaces made before it, from their kind
/// (directory) through access's store, each grant through the authz
/// outbox (the running server's relay takes it to SpiceDB). Each workspace
/// is done once; running it again changes nothing. Returns the grants
/// written.
///
/// # Errors
/// `Unavailable` when a module fails; workspaces already done stay done.
pub async fn backfill(pool: &PgPool) -> Result<usize, Error> {
    let mut written = 0;
    for (workspace, kind) in Directory::new(pool.clone())
        .kinds()
        .await
        .map_err(unavailable)?
    {
        let n = Store::backfill_channel_creation(pool, workspace, template(kind))
            .await
            .map_err(unavailable)?;
        if n > 0 {
            tracing::info!(%workspace, grants = n, "5.1 backfill: channel creation granted");
        }
        written += n;
    }
    Ok(written)
}

/// A workspace as the contract carries it; its default channel only when
/// it (still) exists.
fn to_contract(
    w: kizuna_module_directory::Workspace,
    channel: Option<String>,
) -> contract::Workspace {
    contract::Workspace {
        id: w.id.as_bytes().to_vec(),
        slug: w.slug,
        name: w.name,
        kind: w.kind.into(),
        owner_id: w.owner_id.as_bytes().to_vec(),
        default_channel: w
            .default_channel_id
            .zip(channel)
            .map(|(id, name)| contract::Channel {
                id: id.as_bytes().to_vec(),
                name,
            }),
        member_count: u32::try_from(w.member_count).unwrap_or(0),
        me: Some(contract::Membership {
            joined_at_ms: w.joined_at_ms,
        }),
        created_at_ms: w.created_at_ms,
        visibility: w.visibility.into(),
        description: w.description,
        icon_colour: w.icon_colour.and_then(|c| u32::try_from(c).ok()),
        default_channel_ids: w
            .default_channel_ids
            .iter()
            .map(|id| id.as_bytes().to_vec())
            .collect(),
        link_cards_off: w.link_cards_off,
        icon_id: w
            .icon_id
            .map(|id| id.as_bytes().to_vec())
            .unwrap_or_default(),
        category: w.category.into(),
        language: w.language,
    }
}

/// Directory's and conversation's relationships, for the reconcile.
pub struct ModuleFacts {
    directory: Directory,
    conversation: Conversation,
}

/// What [`ModuleFacts`] is the truth for.
const RELATIONS: [(&str, &str); 5] = [
    (tuple::WORKSPACE, "owner"),
    (tuple::WORKSPACE, "member"),
    (tuple::CHANNEL, "workspace"),
    (tuple::CHANNEL, "participant"),
    (tuple::CHANNEL, "parent"),
];

impl FactSource for ModuleFacts {
    fn relations(&self) -> &[(&'static str, &'static str)] {
        &RELATIONS
    }

    fn facts(&self, aggregate: Uuid) -> BoxFuture<'_, Result<Facts, String>> {
        Box::pin(async move {
            let mut tuples = self
                .directory
                .facts(aggregate)
                .await
                .map_err(|e| e.to_string())?;
            let channels = self
                .conversation
                .facts(aggregate)
                .await
                .map_err(|e| e.to_string())?;
            tuples.extend(channels.tuples);
            // A DM is its own aggregate (9.1): its participants.
            let participants = self
                .conversation
                .participant_facts(aggregate)
                .await
                .map_err(|e| e.to_string())?;
            let dm = !participants.is_empty();
            tuples.extend(participants);
            // Threads (9.3) in the aggregate's channels: their parents,
            // read through every channel there (and a DM itself), so a
            // thread naming the wrong one of them is found too.
            tuples.extend(
                self.conversation
                    .thread_facts(aggregate)
                    .await
                    .map_err(|e| e.to_string())?,
            );
            let mut parents = channels.channels.clone();
            if dm {
                parents.push(aggregate);
            }
            Ok(Facts {
                tuples,
                channels: channels.channels,
                parents,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    //! Against a real PostgreSQL and SpiceDB (`KIZUNA_TEST_DATABASE_URL`,
    //! `spicedb serve-testing`); without either they pass without running.

    use std::time::Duration;

    use kizuna_contract_authz::testing::TestSpiceDb;
    use kizuna_contract_authz::{Capability, ChannelPermission};
    use kizuna_contract_conversation as conv;
    use kizuna_kernel::{BreakerConfig, Kernel};
    use kizuna_module_access::{CacheConfig, Resource, SpiceDb};
    use sqlx::{ConnectOptions as _, Executor as _};

    use super::*;

    pub(super) struct World {
        admin: sqlx::postgres::PgConnectOptions,
        name: String,
        pub(super) pool: PgPool,
        spicedb: TestSpiceDb,
        kernel: Kernel,
    }

    impl World {
        pub(super) async fn new() -> Option<Self> {
            let Ok(url) = std::env::var("KIZUNA_TEST_DATABASE_URL") else {
                eprintln!("KIZUNA_TEST_DATABASE_URL not set: skipping");
                return None;
            };
            let spicedb = TestSpiceDb::start().await?;
            let admin: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
            let name = format!("kizuna_test_{}", Uuid::now_v7().simple());
            let mut conn = admin.connect().await.unwrap();
            conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
                .await
                .unwrap();
            let pool = sqlx::postgres::PgPoolOptions::new()
                .connect_with(admin.clone().database(&name))
                .await
                .unwrap();
            kizuna_module_identity::migrate(&pool).await.unwrap();
            kizuna_module_access::migrate(&pool).await.unwrap();
            kizuna_module_directory::migrate(&pool).await.unwrap();
            kizuna_module_conversation::migrate(&pool).await.unwrap();
            kizuna_module_crypto::migrate(&pool).await.unwrap();
            kizuna_module_messaging::migrate(&pool).await.unwrap();
            kizuna_module_readstate::migrate(&pool).await.unwrap();
            kizuna_module_media::migrate(&pool).await.unwrap();
            kizuna_module_compliance::migrate(&pool).await.unwrap();
            kizuna_module_infra::migrate(&pool).await.unwrap();
            kizuna_module_audit::migrate(&pool).await.unwrap();
            kizuna_module_jobs::migrate(&pool).await.unwrap();
            Some(Self {
                admin,
                name,
                pool,
                spicedb,
                kernel: Kernel::start(),
            })
        }

        pub(super) async fn access(&self) -> Access {
            let clients = kizuna_contract_authz::Clients::new(
                self.spicedb.channel(),
                kizuna_contract_authz::Bearer::new("workspaces").unwrap(),
            );
            let breaker = self.kernel.breaker(
                "spicedb",
                BreakerConfig {
                    failures_to_open: 1_000,
                    ..BreakerConfig::default()
                },
            );
            let spicedb = SpiceDb::new(clients, breaker);
            spicedb.write_schema().await.unwrap();
            let access = Access::new(self.pool.clone(), spicedb, CacheConfig::default());
            access.seed().await.unwrap();
            access
        }

        pub(super) async fn finish(self) {
            self.pool.close().await;
            let mut conn = self.admin.connect().await.unwrap();
            conn.execute(sqlx::AssertSqlSafe(format!(
                "DROP DATABASE {} WITH (FORCE)",
                self.name
            )))
            .await
            .unwrap();
        }
    }

    pub(super) async fn relay_all(access: &Access) {
        let mut relay = access.relay();
        for _ in 0..200 {
            relay.run_once().await.unwrap();
            if access.status().await.unwrap().pending == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the relay didn't finish");
    }

    /// A new workspace through Postgres, the relay and SpiceDB: the owner
    /// can do everything, members see and post in #general, nobody else
    /// sees it; the reconcile finds nothing to repair.
    #[tokio::test]
    async fn invites_bring_people_in_with_what_members_may_do() {
        use kizuna_contract_directory::invites::{self as codes, Problem};
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let identity = kizuna_module_identity::Identity::new(
            world.pool.clone(),
            std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
            kizuna_module_identity::Settings {
                issuer: kizuna_module_identity::FakeVerifier::ISSUER.into(),
                client_id: "test".into(),
            },
        );
        let workspaces = Workspaces::new(
            world.pool.clone(),
            identity,
            access.clone(),
            DirectoryConfig {
                workspace_creation: WorkspaceCreation::Everyone,
                data_region: "main".into(),
                discover: kizuna_config::DiscoverConfig::default(),
            },
        );
        let (ada, bo, cy, stranger) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let made = workspaces
            .create(ada, "Book club", contract::Kind::Community)
            .await
            .unwrap();
        let ws = Uuid::from_slice(&made.id).unwrap();
        let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
        relay_all(&access).await;

        // Only people who manage invites make them; only offered choices.
        assert_eq!(
            workspaces
                .create_invite(stranger, &made.id, 604_800, 0)
                .await,
            Err(Error::Forbidden(contract::NO_INVITES))
        );
        assert!(matches!(
            workspaces.create_invite(ada, &made.id, 123, 0).await,
            Err(Error::Invalid(_))
        ));
        let (expiry, max) = codes::defaults(contract::Kind::Community);
        let invite = workspaces
            .create_invite(ada, &made.id, expiry, max)
            .await
            .unwrap();
        assert_eq!(invite.code.len(), codes::CODE_LEN);
        assert_eq!((invite.max_uses, invite.uses), (0, 0));

        // Before signing in: where it leads. Typed with dashes, lower case.
        let shown = codes::display_code(&invite.code).to_lowercase();
        let preview = workspaces.preview_invite(&shown).await.unwrap();
        assert_eq!(
            (
                preview.workspace_name.as_str(),
                preview.member_count,
                preview.problem
            ),
            ("Book club", 1, None)
        );
        assert!(matches!(
            workspaces.preview_invite("ZZZZ-ZZZZ-ZZZZ").await,
            Err(Error::NotFound(_))
        ));

        // Bo joins: #general is his to read and post in, and (like every
        // member) he may invite others.
        let Joined {
            workspace: joined,
            joined: fresh,
            posted,
            ..
        } = workspaces.accept_invite(bo, &shown).await.unwrap();
        assert!(fresh);
        assert_eq!(posted, None, "no data keys here: joined without a message");
        assert_eq!(joined.member_count, 2);
        assert_eq!(joined.default_channel.as_ref().unwrap().name, "general");
        let again = workspaces.accept_invite(bo, &invite.code).await.unwrap();
        assert!(!again.joined, "in already: nothing changes");
        // A community: he agrees to its rules first (10.6).
        let agree = kizuna_contract_access::screening::AgreeToRules {
            workspace_id: made.id.clone(),
        };
        assert!(workspaces.agree_to_rules(bo, &agree).await.unwrap().changed);
        relay_all(&access).await;
        let a = access.authorizer();
        let d = a
            .decide(
                bo,
                Resource::Channel {
                    workspace: Some(ws),
                    channel: general,
                },
            )
            .await;
        assert!(d.allows(ChannelPermission::View) && d.allows(ChannelPermission::Post));
        let bos = workspaces
            .create_invite(bo, &made.id, 3_600, 1)
            .await
            .expect("members may invite");

        // Banned: refused, nothing counted.
        access.store().ban(ws, cy, None, ada).await.unwrap();
        assert_eq!(
            workspaces.accept_invite(cy, &invite.code).await,
            Err(Error::Forbidden(contract::BANNED))
        );
        let count: i32 =
            sqlx::query_scalar("SELECT member_count FROM directory.workspaces WHERE id = $1")
                .bind(ws)
                .fetch_one(&world.pool)
                .await
                .unwrap();
        assert_eq!(count, 2);

        // Both invites are listed, newest first; revoked, Bo's stops.
        let listed = workspaces.invites(ada, &made.id).await.unwrap().invites;
        let codes_listed: Vec<&str> = listed.iter().map(|i| i.code.as_str()).collect();
        assert_eq!(codes_listed, [bos.code.as_str(), invite.code.as_str()]);
        assert_eq!(listed[1].uses, 1);
        let revoked = workspaces
            .revoke_invite(ada, &made.id, &bos.code)
            .await
            .unwrap();
        assert!(revoked.revoked_at_ms > 0);
        assert_eq!(
            workspaces
                .invites(ada, &made.id)
                .await
                .unwrap()
                .invites
                .len(),
            1
        );
        assert_eq!(
            workspaces.accept_invite(stranger, &bos.code).await,
            Err(Error::Invalid(
                Problem::Revoked.message("the person who invited you")
            ))
        );
        assert!(matches!(
            workspaces
                .revoke_invite(stranger, &made.id, &invite.code)
                .await,
            Err(Error::Forbidden(_))
        ));
        world.finish().await;
    }

    #[tokio::test]
    async fn a_new_workspace_is_complete_in_spicedb() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let identity = kizuna_module_identity::Identity::new(
            world.pool.clone(),
            std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
            kizuna_module_identity::Settings {
                issuer: kizuna_module_identity::FakeVerifier::ISSUER.into(),
                client_id: "test".into(),
            },
        );
        let workspaces = Workspaces::new(
            world.pool.clone(),
            identity,
            access.clone(),
            DirectoryConfig {
                workspace_creation: WorkspaceCreation::Everyone,
                data_region: "main".into(),
                discover: kizuna_config::DiscoverConfig::default(),
            },
        );
        let (ada, omar, stranger) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let made = workspaces
            .create(ada, "Book club", contract::Kind::Team)
            .await
            .unwrap();
        let ws = Uuid::from_slice(&made.id).unwrap();
        let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
        // Omar joins (4.2 does this through an invite).
        access
            .store()
            .write_facts(
                ws,
                &[Change::touch(tuple::member(
                    &ws.to_string(),
                    &omar.to_string(),
                ))],
            )
            .await
            .unwrap();
        relay_all(&access).await;
        let a = access.authorizer();
        let channel = Resource::Channel {
            workspace: Some(ws),
            channel: general,
        };

        let owner = a.decide(ada, Resource::Workspace(ws)).await;
        assert_eq!(owner.capabilities().len(), Capability::ALL.len());
        let member = a.decide(omar, Resource::Workspace(ws)).await;
        // A team's members invite, create channels, pin and @everyone.
        assert_eq!(
            member.capabilities(),
            vec![
                Capability::CreateChannels,
                Capability::PinMessages,
                Capability::MentionEveryone,
                Capability::ManageInvites,
            ]
        );
        for who in [ada, omar] {
            let d = a.decide(who, channel).await;
            assert!(d.allows(ChannelPermission::View) && d.allows(ChannelPermission::Post));
        }
        assert!(
            !a.decide(stranger, channel)
                .await
                .allows(ChannelPermission::View)
        );
        assert!(
            a.decide(stranger, Resource::Workspace(ws))
                .await
                .capabilities()
                .is_empty()
        );

        let roles: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM access.roles WHERE workspace_id = $1 ORDER BY position",
        )
        .bind(ws)
        .fetch_all(&world.pool)
        .await
        .unwrap();
        assert_eq!(roles, ["Member", "Moderator", "Admin"]);

        // The reconcile reads directory and conversation: nothing to repair
        // (Omar's membership isn't in directory, so it is taken back out).
        let report = access.reconcile(&workspaces.facts()).await.unwrap();
        assert_eq!((report.compared, report.deleted, report.touched), (1, 1, 0));
        relay_all(&access).await;
        assert!(
            !a.decide(omar, channel)
                .await
                .allows(ChannelPermission::View)
        );
        let again = access.reconcile(&workspaces.facts()).await.unwrap();
        assert_eq!(again.fixed(), 0);
        world.finish().await;
    }

    pub(super) fn service(world: &World, access: &Access) -> Workspaces {
        let identity = kizuna_module_identity::Identity::new(
            world.pool.clone(),
            std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
            kizuna_module_identity::Settings {
                issuer: kizuna_module_identity::FakeVerifier::ISSUER.into(),
                client_id: "test".into(),
            },
        );
        Workspaces::new(
            world.pool.clone(),
            identity,
            access.clone(),
            DirectoryConfig {
                workspace_creation: WorkspaceCreation::Everyone,
                data_region: "main".into(),
                discover: kizuna_config::DiscoverConfig::default(),
            },
        )
    }

    /// `people` join `made` with an invite from its owner, and agree to
    /// its rules where it screens (10.6): members ready to talk.
    pub(super) async fn join(
        workspaces: &Workspaces,
        access: &Access,
        made: &contract::Workspace,
        people: &[Uuid],
    ) {
        relay_all(access).await;
        let owner = Uuid::from_slice(&made.owner_id).unwrap();
        let invite = workspaces
            .create_invite(owner, &made.id, 604_800, 0)
            .await
            .unwrap();
        let agree = kizuna_contract_access::screening::AgreeToRules {
            workspace_id: made.id.clone(),
        };
        for p in people {
            workspaces.accept_invite(*p, &invite.code).await.unwrap();
            workspaces.agree_to_rules(*p, &agree).await.unwrap();
        }
        relay_all(access).await;
    }

    pub(super) async fn role(world: &World, ws: Uuid, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM access.roles WHERE workspace_id = $1 AND name = $2")
            .bind(ws)
            .bind(name)
            .fetch_one(&world.pool)
            .await
            .unwrap()
    }

    /// (name, can_post) of each channel `who` can see, in order.
    fn posting(list: &conv::Channels) -> Vec<(&str, bool)> {
        list.channels
            .iter()
            .map(|c| (c.name.as_str(), c.can_post))
            .collect()
    }

    fn create(ws: &[u8], name: &str) -> conv::CreateChannel {
        conv::CreateChannel {
            workspace_id: ws.to_vec(),
            name: name.into(),
            ..conv::CreateChannel::default()
        }
    }

    fn category(ws: &[u8], name: &str) -> conv::CreateCategory {
        conv::CreateCategory {
            workspace_id: ws.to_vec(),
            name: name.into(),
        }
    }

    /// A community (Discord-shaped): Information (#rules: Admins post;
    /// #announcements: Moderators and Admins) and Text channels (#general);
    /// only Admins create channels and categories; strangers see nothing.
    #[tokio::test]
    async fn a_community_starts_discord_shaped() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let workspaces = service(&world, &access);
        let (ada, bo, mo, al, stranger) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let made = workspaces
            .create(ada, "Book club", contract::Kind::Community)
            .await
            .unwrap();
        assert_eq!(made.visibility(), contract::Visibility::Public);
        assert_eq!(made.default_channel.as_ref().unwrap().name, "general");
        let ws = Uuid::from_slice(&made.id).unwrap();
        join(&workspaces, &access, &made, &[bo, mo, al]).await;
        let store = access.store();
        store
            .assign_role(ws, mo, role(&world, ws, "Moderator").await, None, Some(ada))
            .await
            .unwrap();
        store
            .assign_role(ws, al, role(&world, ws, "Admin").await, None, Some(ada))
            .await
            .unwrap();
        relay_all(&access).await;

        // A member: reads everything, posts only in #general.
        let list = workspaces.fetch_channels(bo, &made.id).await.unwrap();
        let cats: Vec<&str> = list.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(cats, ["Information", "Text channels"]);
        assert_eq!(
            posting(&list),
            [
                ("rules", false),
                ("announcements", false),
                ("general", true)
            ]
        );
        assert_eq!(list.channels[0].category_id, list.categories[0].id);
        assert_eq!(list.channels[2].category_id, list.categories[1].id);
        assert!(
            list.channels.iter().all(|c| c.member_count == 4
                && !c.is_private
                && c.kind() == conv::ChannelKind::Text)
        );
        assert_eq!(list.channel_list(), conv::ChannelList::All);
        assert!(!list.may_create_channels && !list.may_create_categories);
        // A Moderator also posts in #announcements, not #rules.
        // They see the private #moderators (5.2) too.
        let list = workspaces.fetch_channels(mo, &made.id).await.unwrap();
        assert_eq!(
            posting(&list),
            [
                ("rules", false),
                ("announcements", true),
                ("general", true),
                ("moderators", true)
            ]
        );
        assert!(!list.may_create_channels);
        // An Admin and the owner post everywhere and make the structure.
        for who in [al, ada] {
            let list = workspaces.fetch_channels(who, &made.id).await.unwrap();
            assert_eq!(
                posting(&list),
                [
                    ("rules", true),
                    ("announcements", true),
                    ("general", true),
                    ("moderators", true)
                ]
            );
            assert!(list.may_create_channels && list.may_create_categories);
        }
        assert_eq!(
            workspaces.fetch_channels(stranger, &made.id).await,
            Err(Error::Forbidden(conv::NOT_A_MEMBER))
        );

        // Members don't create channels or categories here; Admins do.
        assert_eq!(
            workspaces
                .create_channel(bo, &create(&made.id, "memes"))
                .await,
            Err(Error::Forbidden(conv::NO_CHANNELS))
        );
        assert_eq!(
            workspaces
                .create_category(bo, &category(&made.id, "Fun"))
                .await,
            Err(Error::Forbidden(conv::NO_CATEGORIES))
        );
        assert_eq!(
            workspaces
                .create_category(mo, &category(&made.id, "Fun"))
                .await,
            Err(Error::Forbidden(conv::NO_CATEGORIES))
        );
        let text = list_categories(&workspaces, ada, &made.id).await[1].clone();
        let art = workspaces
            .create_channel(
                al,
                &conv::CreateChannel {
                    category_id: text.id.clone(),
                    ..create(&made.id, "art")
                },
            )
            .await
            .unwrap();
        assert_eq!(
            (art.value.position, art.value.category_id.clone()),
            (2, text.id.clone()),
            "after #general and #moderators"
        );
        let mut heard = art.audience.clone();
        heard.sort_unstable();
        let mut everyone = vec![ada, bo, mo, al];
        everyone.sort_unstable();
        assert_eq!(heard, everyone, "every member hears of a public channel");
        let fun = workspaces
            .create_category(al, &category(&made.id, "Fun"))
            .await
            .unwrap();
        assert_eq!((fun.value.name.as_str(), fun.value.position), ("Fun", 2));
        assert_eq!(fun.audience.len(), 4);
        let events = workspaces
            .create_category(ada, &category(&made.id, "Events"))
            .await
            .unwrap();
        assert_eq!(events.value.position, 3);

        // Al manages #art (and so may post); members see it and post too.
        relay_all(&access).await;
        let list = workspaces.fetch_channels(bo, &made.id).await.unwrap();
        assert_eq!(
            posting(&list),
            [
                ("rules", false),
                ("announcements", false),
                ("general", true),
                ("art", true)
            ]
        );
        let art_id = Uuid::from_slice(&art.value.id).unwrap();
        let d = access
            .authorizer()
            .decide(
                al,
                kizuna_module_access::Resource::Channel {
                    workspace: Some(ws),
                    channel: art_id,
                },
            )
            .await;
        assert!(d.allows(ChannelPermission::Manage));

        // Nothing made here is news to the reconcile.
        let report = access.reconcile(&workspaces.facts()).await.unwrap();
        assert_eq!(report.fixed(), 0, "{report:?}");
        world.finish().await;
    }

    async fn list_categories(workspaces: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<conv::Category> {
        workspaces.fetch_channels(who, ws).await.unwrap().categories
    }

    /// A team (Slack-shaped): #general and #random, no categories; members
    /// create channels and manage what they make; refusals use the
    /// contract's words; settings round-trip, and missing ones read as the
    /// kind's.
    #[tokio::test]
    async fn a_team_starts_slack_shaped_and_members_make_channels() {
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let workspaces = service(&world, &access);
        let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let made = workspaces
            .create(ada, "Studio", contract::Kind::Team)
            .await
            .unwrap();
        assert_eq!(made.visibility(), contract::Visibility::Private);
        let ws = Uuid::from_slice(&made.id).unwrap();
        join(&workspaces, &access, &made, &[bo, cy]).await;

        let list = workspaces.fetch_channels(bo, &made.id).await.unwrap();
        assert!(list.categories.is_empty());
        assert_eq!(posting(&list), [("general", true), ("random", true)]);
        assert!(list.channels.iter().all(|c| c.category_id.is_empty()));
        assert_eq!(list.channel_list(), conv::ChannelList::Joined);
        assert!(list.may_create_channels && !list.may_create_categories);
        assert_eq!(
            made.default_channel.as_ref().unwrap().id,
            list.channels[0].id,
            "new members land in #general"
        );

        // Bo makes #plans and manages it; Cy doesn't.
        let plans = workspaces
            .create_channel(
                bo,
                &conv::CreateChannel {
                    topic: "  What's next  ".into(),
                    ..create(&made.id, " plans ")
                },
            )
            .await
            .unwrap()
            .value;
        assert_eq!(
            (
                plans.name.as_str(),
                plans.topic.as_str(),
                plans.position,
                plans.member_count,
                plans.can_post,
                plans.is_private
            ),
            ("plans", "What's next", 2, 1, true, false)
        );
        assert_eq!(plans.created_by, bo.as_bytes().to_vec());
        relay_all(&access).await;
        let channel = kizuna_module_access::Resource::Channel {
            workspace: Some(ws),
            channel: Uuid::from_slice(&plans.id).unwrap(),
        };
        let a = access.authorizer();
        assert!(
            a.decide(bo, channel)
                .await
                .allows(ChannelPermission::Manage)
        );
        let theirs = a.decide(cy, channel).await;
        assert!(
            theirs.allows(ChannelPermission::Post) && !theirs.allows(ChannelPermission::Manage)
        );
        assert!(
            a.decide(ada, channel)
                .await
                .allows(ChannelPermission::Manage),
            "the owner manages every channel"
        );
        // Cy's sidebar lists what Cy joined (5.2): #plans is in the
        // browser until Cy joins it.
        let list = workspaces.fetch_channels(cy, &made.id).await.unwrap();
        assert_eq!(posting(&list), [("general", true), ("random", true)]);

        // Refusals, in the contract's words.
        let refused = |r: Result<_, Error>| r.map(|m: channels::Made<conv::Channel>| m.value.name);
        assert_eq!(
            refused(
                workspaces
                    .create_channel(cy, &create(&made.id, "plans"))
                    .await
            ),
            Err(Error::Invalid(conv::channel_taken("plans")))
        );
        assert_eq!(
            refused(
                workspaces
                    .create_channel(cy, &create(&made.id, "random"))
                    .await
            ),
            Err(Error::Invalid(conv::channel_taken("random")))
        );
        assert_eq!(
            refused(
                workspaces
                    .create_channel(cy, &create(&made.id, "Big Plans"))
                    .await
            ),
            Err(Error::Invalid(
                conv::channel_name("Big Plans").unwrap_err().to_owned()
            ))
        );
        assert_eq!(
            refused(workspaces.create_channel(cy, &create(&made.id, "")).await),
            Err(Error::Invalid(
                conv::channel_name("").unwrap_err().to_owned()
            ))
        );
        // A private channel (5.2) is made; its people must be members.
        assert_eq!(
            refused(
                workspaces
                    .create_channel(
                        cy,
                        &conv::CreateChannel {
                            private: true,
                            member_ids: vec![Uuid::now_v7().as_bytes().to_vec()],
                            ..create(&made.id, "secret")
                        }
                    )
                    .await
            ),
            Err(Error::Invalid(conv::BAD_PRIVATE_MEMBERS.into()))
        );
        // Forum is made from 9.5 (workspaces/forums_tests.rs).
        {
            let kind = conv::ChannelKind::Announcement;
            assert_eq!(
                refused(
                    workspaces
                        .create_channel(
                            cy,
                            &conv::CreateChannel {
                                kind: kind.into(),
                                ..create(&made.id, "ideas")
                            }
                        )
                        .await
                ),
                Err(Error::Invalid(conv::KIND_NOT_YET.into()))
            );
        }
        assert_eq!(
            refused(
                workspaces
                    .create_channel(
                        cy,
                        &conv::CreateChannel {
                            topic: "t".repeat(conv::TOPIC_MAX + 1),
                            category_id: vec![7; 16],
                            ..create(&made.id, "ideas")
                        }
                    )
                    .await
            ),
            Err(Error::Invalid(conv::TOPIC_TOO_LONG.into()))
        );
        // A category of another workspace.
        let other = workspaces
            .create(ada, "Elsewhere", contract::Kind::Community)
            .await
            .unwrap();
        relay_all(&access).await;
        let elsewhere = list_categories(&workspaces, ada, &other.id).await;
        assert_eq!(
            refused(
                workspaces
                    .create_channel(
                        cy,
                        &conv::CreateChannel {
                            category_id: elsewhere[0].id.clone(),
                            ..create(&made.id, "ideas")
                        }
                    )
                    .await
            ),
            Err(Error::NotFound(conv::NO_SUCH_CATEGORY.into()))
        );
        // Someone who isn't in it.
        assert_eq!(
            refused(
                workspaces
                    .create_channel(Uuid::now_v7(), &create(&made.id, "ideas"))
                    .await
            ),
            Err(Error::Forbidden(conv::NOT_A_MEMBER))
        );
        assert_eq!(
            workspaces
                .create_category(Uuid::now_v7(), &category(&made.id, "Ideas"))
                .await
                .map(|m| m.value),
            Err(Error::Forbidden(conv::NOT_A_MEMBER))
        );
        // The order: kind before private before the name; the topic before
        // the category; the category before a taken name.
        assert_eq!(
            refused(
                workspaces
                    .create_channel(
                        cy,
                        &conv::CreateChannel {
                            kind: conv::ChannelKind::Announcement.into(),
                            private: true,
                            ..create(&made.id, "Bad Name")
                        }
                    )
                    .await
            ),
            Err(Error::Invalid(conv::KIND_NOT_YET.into()))
        );
        assert_eq!(
            refused(
                workspaces
                    .create_channel(
                        cy,
                        &conv::CreateChannel {
                            private: true,
                            ..create(&made.id, "Bad Name")
                        }
                    )
                    .await
            ),
            Err(Error::Invalid(
                conv::channel_name("Bad Name").unwrap_err().to_owned()
            ))
        );
        assert_eq!(
            refused(
                workspaces
                    .create_channel(
                        cy,
                        &conv::CreateChannel {
                            category_id: elsewhere[0].id.clone(),
                            ..create(&made.id, "plans")
                        }
                    )
                    .await
            ),
            Err(Error::NotFound(conv::NO_SUCH_CATEGORY.into()))
        );
        assert!(matches!(
            workspaces
                .create_channel(cy, &create(b"nope", "ideas"))
                .await,
            Err(Error::Invalid(_))
        ));

        // Categories: Admins' (the owner here), unique whatever the case.
        assert_eq!(
            workspaces
                .create_category(bo, &category(&made.id, "Clients"))
                .await
                .map(|m| m.value),
            Err(Error::Forbidden(conv::NO_CATEGORIES))
        );
        workspaces
            .create_category(ada, &category(&made.id, "Clients"))
            .await
            .unwrap();
        assert_eq!(
            workspaces
                .create_category(ada, &category(&made.id, " clients "))
                .await
                .map(|m| m.value),
            Err(Error::Invalid(conv::category_taken("clients")))
        );
        assert!(matches!(
            workspaces
                .create_category(ada, &category(&made.id, "  "))
                .await,
            Err(Error::Invalid(_))
        ));

        // Settings: stored, and read back as the kind's when missing.
        let mine = workspaces.mine(ada).await.unwrap().workspaces;
        let kinds: Vec<_> = mine.iter().map(|w| w.visibility()).collect();
        assert_eq!(
            kinds,
            [contract::Visibility::Private, contract::Visibility::Public]
        );
        sqlx::query(
            "UPDATE directory.workspaces
             SET settings = jsonb_build_object('default_channel_id', settings -> 'default_channel_id')",
        )
        .execute(&world.pool)
        .await
        .unwrap();
        let mine = workspaces.mine(ada).await.unwrap().workspaces;
        assert_eq!(
            mine.iter().map(|w| w.visibility()).collect::<Vec<_>>(),
            kinds
        );
        assert_eq!(mine[0].default_channel, made.default_channel);
        assert_eq!(
            workspaces
                .fetch_channels(bo, &made.id)
                .await
                .unwrap()
                .channel_list(),
            conv::ChannelList::Joined
        );
        assert_eq!(
            workspaces
                .fetch_channels(ada, &other.id)
                .await
                .unwrap()
                .channel_list(),
            conv::ChannelList::All
        );

        relay_all(&access).await;
        let report = access.reconcile(&workspaces.facts()).await.unwrap();
        assert_eq!(report.fixed(), 0, "{report:?}");
        world.finish().await;
    }

    /// Slice 5.1's backfill: workspaces made with 4.1's grants (simulated
    /// by taking the new ones away, through the outbox) get them back from
    /// their kind, in Postgres and SpiceDB; a team member can then create a
    /// channel; running it again changes nothing.
    #[tokio::test]
    async fn the_backfill_gives_older_workspaces_channel_creation_once() {
        use kizuna_module_access::Who;
        let Some(world) = World::new().await else {
            return;
        };
        let access = world.access().await;
        let workspaces = service(&world, &access);
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let team = workspaces
            .create(ada, "Studio", contract::Kind::Team)
            .await
            .unwrap();
        let club = workspaces
            .create(ada, "Club", contract::Kind::Community)
            .await
            .unwrap();
        join(&workspaces, &access, &team, &[bo]).await;
        let (t, c) = (
            Uuid::from_slice(&team.id).unwrap(),
            Uuid::from_slice(&club.id).unwrap(),
        );
        // As 4.1 made them: Admin without create_channels; a team's Member
        // with manage_invites only.
        let store = access.store();
        for ws in [t, c] {
            let admin = role(&world, ws, "Admin").await;
            store
                .revoke(ws, Capability::CreateChannels, Who::Role(admin))
                .await
                .unwrap();
        }
        let member = role(&world, t, "Member").await;
        for cap in [
            Capability::CreateChannels,
            Capability::PinMessages,
            Capability::MentionEveryone,
        ] {
            store.revoke(t, cap, Who::Role(member)).await.unwrap();
        }
        relay_all(&access).await;
        assert_eq!(
            workspaces
                .create_channel(bo, &create(&team.id, "plans"))
                .await
                .map(|m| m.value.name),
            Err(Error::Forbidden(conv::NO_CHANNELS))
        );

        assert_eq!(backfill(&world.pool).await.unwrap(), 5);
        relay_all(&access).await;
        let decided = access
            .authorizer()
            .decide(bo, kizuna_module_access::Resource::Workspace(t))
            .await;
        assert_eq!(
            decided.capabilities(),
            vec![
                Capability::CreateChannels,
                Capability::PinMessages,
                Capability::MentionEveryone,
                Capability::ManageInvites,
            ]
        );
        let plans = workspaces
            .create_channel(bo, &create(&team.id, "plans"))
            .await
            .unwrap();
        assert_eq!(plans.value.name, "plans");
        let admins_create: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM access.workspace_grants g
             JOIN access.roles r ON r.id = g.subject_id
             WHERE g.capability = 'create_channels' AND r.name = 'Admin'",
        )
        .fetch_one(&world.pool)
        .await
        .unwrap();
        assert_eq!(admins_create, 2, "Admin in both kinds");

        // Done once: a grant taken away afterwards stays away, and nothing
        // is written.
        store
            .revoke(t, Capability::PinMessages, Who::Role(member))
            .await
            .unwrap();
        relay_all(&access).await;
        assert_eq!(backfill(&world.pool).await.unwrap(), 0);
        assert_eq!(access.status().await.unwrap().pending, 0);
        // A workspace made since needs nothing.
        workspaces
            .create(ada, "New", contract::Kind::Team)
            .await
            .unwrap();
        assert_eq!(backfill(&world.pool).await.unwrap(), 0);
        relay_all(&access).await;
        let report = access.reconcile(&workspaces.facts()).await.unwrap();
        assert_eq!(report.fixed(), 0, "{report:?}");
        world.finish().await;
    }

    /// With the default setting only server admins may create.
    #[tokio::test]
    async fn the_default_setting_lets_only_server_admins_create() {
        let Some(world) = World::new().await else {
            return;
        };
        let identity = kizuna_module_identity::Identity::new(
            world.pool.clone(),
            std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
            kizuna_module_identity::Settings {
                issuer: kizuna_module_identity::FakeVerifier::ISSUER.into(),
                client_id: "test".into(),
            },
        );
        let device = kizuna_contract_identity::DeviceInfo {
            name: "Test Mac".into(),
            platform: kizuna_contract_identity::Platform::Macos,
            app_version: "0.1.0".into(),
            device_id: None,
        };
        let admin = identity
            .exchange("fake:ada:ada@example.com:kizuna_admin", &device)
            .await
            .unwrap();
        let other = identity
            .exchange("fake:bo:bo@example.com", &device)
            .await
            .unwrap();
        let workspaces = Workspaces::new(
            world.pool.clone(),
            identity,
            crate::authz::access_without_spicedb(world.pool.clone()),
            DirectoryConfig {
                workspace_creation: WorkspaceCreation::Admins,
                data_region: "main".into(),
                discover: kizuna_config::DiscoverConfig::default(),
            },
        );
        let ada = Uuid::parse_str(&admin.principal.id).unwrap();
        let bo = Uuid::parse_str(&other.principal.id).unwrap();
        assert!(workspaces.policy(ada).await.unwrap().may_create_workspaces);
        assert!(!workspaces.policy(bo).await.unwrap().may_create_workspaces);
        assert_eq!(
            workspaces.create(bo, "Mine", contract::Kind::Team).await,
            Err(Error::Forbidden(contract::ADMINS_ONLY))
        );
        assert!(workspaces.mine(bo).await.unwrap().workspaces.is_empty());
        workspaces
            .create(ada, "Ours", contract::Kind::Team)
            .await
            .unwrap();
        assert_eq!(workspaces.mine(ada).await.unwrap().workspaces.len(), 1);
        world.finish().await;
    }
}
