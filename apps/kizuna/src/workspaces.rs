//! Workspaces in the running server (slice 4.1): the app joins the modules
//! that making one touches, since modules never call each other.
//!
//! Creating a workspace is one transaction across three schemas: the
//! workspace and its owner's membership (directory), #general
//! (conversation), the default roles (Member, the base role; Moderator;
//! Admin) and #general's access for everyone (access), and every
//! relationship change for SpiceDB in the authz outbox. Nothing is half
//! made: it all commits, or nothing does.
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
use kizuna_contract_directory as contract;
use kizuna_module_access::{Access, Change, FactSource, Facts, Store, outbox};
use kizuna_module_conversation::Conversation;
use kizuna_module_directory::{Directory, NewWorkspace};
use kizuna_module_identity::Identity;
use sqlx::PgPool;
use uuid::Uuid;

mod invites;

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
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forbidden(why) => f.write_str(why),
            Self::NotFound(why) | Self::Invalid(why) => f.write_str(why),
            Self::Unavailable(why) => write!(f, "unavailable: {why}"),
        }
    }
}

fn unavailable(e: impl std::fmt::Display) -> Error {
    Error::Unavailable(e.to_string())
}

/// The workspace service. Cheap to clone.
#[derive(Clone)]
pub struct Workspaces {
    pool: PgPool,
    identity: Identity,
    access: Access,
    directory: Directory,
    conversation: Conversation,
    config: DirectoryConfig,
}

impl Workspaces {
    #[must_use]
    pub fn new(pool: PgPool, identity: Identity, access: Access, config: DirectoryConfig) -> Self {
        Self {
            directory: Directory::new(pool.clone()),
            conversation: Conversation::new(pool.clone()),
            pool,
            identity,
            access,
            config,
        }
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

    /// Makes a workspace owned by `principal`, with the default roles and
    /// #general (everyone there can see and post), in one transaction.
    ///
    /// # Errors
    /// `Forbidden` by the server's policy; `Invalid` for a bad name or past
    /// [`MAX_OWNED`]; `Unavailable` when the database fails.
    pub async fn create(
        &self,
        principal: Uuid,
        name: &str,
        kind: contract::Kind,
    ) -> Result<contract::Workspace, Error> {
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
        let (general, channel) = Conversation::create_general(&mut tx, id, principal)
            .await
            .map_err(unavailable)?;
        let (made, facts) = Directory::create(
            &mut tx,
            &NewWorkspace {
                id,
                name: &name,
                kind,
                owner: principal,
                default_channel: general,
                data_region: &self.config.data_region,
            },
        )
        .await
        .map_err(unavailable)?;
        let mut changes: Vec<Change> = facts
            .into_iter()
            .chain([channel])
            .map(Change::touch)
            .collect();
        changes.extend(
            Store::new_workspace(&mut tx, id, general, principal)
                .await
                .map_err(unavailable)?,
        );
        let pending = outbox::record(&mut tx, id, &changes)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        tracing::info!(workspace = %id, owner = %principal, kind = kind.as_db(), "workspace created");
        Ok(to_contract(
            made,
            Some(kizuna_module_conversation::GENERAL.to_owned()),
        ))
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
    }
}

/// Directory's and conversation's relationships, for the reconcile.
pub struct ModuleFacts {
    directory: Directory,
    conversation: Conversation,
}

/// What [`ModuleFacts`] is the truth for. Thread parents and DM
/// participants join with 5.x and 9.x; until then they aren't compared.
const RELATIONS: [(&str, &str); 3] = [
    (tuple::WORKSPACE, "owner"),
    (tuple::WORKSPACE, "member"),
    (tuple::CHANNEL, "workspace"),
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
            Ok(Facts {
                tuples,
                channels: channels.channels,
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
    use kizuna_kernel::{BreakerConfig, Kernel};
    use kizuna_module_access::{CacheConfig, Resource, SpiceDb};
    use sqlx::{ConnectOptions as _, Executor as _};

    use super::*;

    struct World {
        admin: sqlx::postgres::PgConnectOptions,
        name: String,
        pool: PgPool,
        spicedb: TestSpiceDb,
        kernel: Kernel,
    }

    impl World {
        async fn new() -> Option<Self> {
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
            Some(Self {
                admin,
                name,
                pool,
                spicedb,
                kernel: Kernel::start(),
            })
        }

        async fn access(&self) -> Access {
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

        async fn finish(self) {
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

    async fn relay_all(access: &Access) {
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
        let (joined, fresh) = workspaces.accept_invite(bo, &shown).await.unwrap();
        assert!(fresh);
        assert_eq!(joined.member_count, 2);
        assert_eq!(joined.default_channel.as_ref().unwrap().name, "general");
        let (_, again) = workspaces.accept_invite(bo, &invite.code).await.unwrap();
        assert!(!again, "in already: nothing changes");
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
        assert_eq!(member.capabilities(), vec![Capability::ManageInvites]);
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
