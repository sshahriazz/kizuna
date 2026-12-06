//! `loadgen prepare-db` and `loadgen seed`: a test population written
//! straight into a local Postgres through the modules' own stores, so it is
//! shaped exactly like what the server writes:
//!
//! - **People** sign in through identity's store (a person, a device and a
//!   session each), as `(urn:kizuna:loadgen, loadgen-<tag>-<n>)`.
//! - **Workspaces** (teams) are made as `Workspaces::create` makes them, in
//!   one transaction: conversation's template channels (#general,
//!   #random), directory's workspace and owner, access's roles, grants and
//!   channel access, and every relationship in the authz outbox. Extra
//!   channels (`--extra-channels`) as `create_channel` makes them.
//! - **Members** join with an invite through directory's `accept`, their
//!   memberships recorded in the outbox in the same transaction.
//!
//! The running server's authz relay then takes the outbox to SpiceDB (it
//! polls every second), so members may see and post in every channel of
//! their workspace. Not written: the "joined #general" system messages,
//! which need the server's data keys (OpenBao); a server without a Transit
//! key skips them the same way.

use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context as _, Result, anyhow, bail};
use kizuna_contract_conversation::{ChannelKind, Posters};
use kizuna_contract_directory::{self as directory, Kind, Visibility, invites};
use kizuna_contract_identity::{DeviceInfo, Platform};
use kizuna_module_access::{Change, Store as AccessStore, Template, outbox};
use kizuna_module_conversation::{Conversation, NewChannel};
use kizuna_module_directory::{Directory, NewInvite, NewWorkspace};
use kizuna_module_identity::{Store as IdentityStore, Verified};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::population::{self, Person, Population, Workspace};
use crate::safety;

/// The issuer of seeded people (never a real identity server's).
pub const ISSUER: &str = "urn:kizuna:loadgen";
/// Members joined in one transaction (and one outbox change): the relay
/// sends a change in one SpiceDB write of at most 1,000 updates.
const JOIN_BATCH: usize = 400;

/// What to seed.
#[derive(Debug, Clone)]
pub struct Plan {
    pub people: usize,
    pub workspace_size: usize,
    pub extra_channels: usize,
    /// Transactions at once.
    pub concurrency: usize,
    /// `directory.workspaces.data_region` (the server's `[directory]`).
    pub data_region: String,
}

/// `prepare-db`: drops and recreates the database `url` names (connecting
/// to the `postgres` database on the same server). Local only (or
/// acknowledged).
///
/// # Errors
/// The URL is refused, or Postgres fails.
pub async fn prepare_db(url: &str, acknowledged: bool) -> Result<()> {
    safety::check(url, acknowledged)?;
    let name = safety::database_name(url)?;
    if matches!(name.as_str(), "postgres" | "template0" | "template1") {
        bail!("refusing to recreate the {name} database; name a database of its own");
    }
    let options: PgConnectOptions = url.parse().context("invalid database URL")?;
    let mut conn = options
        .database("postgres")
        .connect()
        .await
        .context("connecting to the postgres database")?;
    // `name` is checked to be [a-z0-9_]+ above.
    conn.execute(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE IF EXISTS {name} WITH (FORCE)"
    )))
    .await?;
    conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .await?;
    println!("✓ database {name} created empty: run `kizuna migrate` on it next");
    Ok(())
}

/// Connects and checks that every module's schema is up to date.
async fn pool(url: &str, size: u32) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(size)
        .connect(url)
        .await
        .context("connecting to the database")?;
    let pending = [
        kizuna_module_identity::pending_migrations(&pool).await,
        kizuna_module_access::pending_migrations(&pool).await,
        kizuna_module_directory::pending_migrations(&pool).await,
        kizuna_module_conversation::pending_migrations(&pool).await,
    ];
    for p in pending {
        if !p.context("reading the migrations")?.is_empty() {
            bail!("the database isn't migrated: run `kizuna migrate` against it first");
        }
    }
    Ok(pool)
}

/// `seed`: the people, their workspaces and memberships; writes the
/// population to `out`.
///
/// # Errors
/// The URL is refused, the database isn't migrated, or a module fails.
pub async fn seed(url: &str, acknowledged: bool, plan: &Plan, out: &std::path::Path) -> Result<()> {
    safety::check(url, acknowledged)?;
    if plan.people == 0 || plan.workspace_size == 0 {
        bail!("--people and --workspace-size must be at least 1");
    }
    let size = u32::try_from(plan.concurrency.clamp(1, 32))? + 1;
    let pool = pool(url, size).await?;
    let tag = format!("{:08x}", fastrand::u32(..));
    let started = Instant::now();

    let people = sign_in_everyone(&pool, &tag, plan).await?;
    println!(
        "  {} people signed in ({:.1?})",
        people.len(),
        started.elapsed()
    );

    let mut workspaces = Vec::new();
    let mut set = JoinSet::new();
    let gate = Arc::new(Semaphore::new(plan.concurrency.max(1)));
    for (n, first) in (0..people.len()).step_by(plan.workspace_size).enumerate() {
        let members: Vec<Uuid> = people[first..(first + plan.workspace_size).min(people.len())]
            .iter()
            .map(|p| p.principal)
            .collect();
        let (pool, gate, plan) = (pool.clone(), gate.clone(), plan.clone());
        set.spawn(async move {
            let _permit = gate.acquire_owned().await?;
            let (id, channels) = workspace(&pool, n, &members, &plan).await?;
            Ok::<_, anyhow::Error>(Workspace {
                id,
                channels,
                first,
                members: members.len(),
            })
        });
    }
    while let Some(made) = set.join_next().await {
        workspaces.push(made??);
    }
    workspaces.sort_by_key(|w| w.first);
    println!(
        "  {} workspaces with {} channels each ({:.1?})",
        workspaces.len(),
        workspaces.first().map_or(0, |w| w.channels.len()),
        started.elapsed()
    );
    pool.close().await;

    let population = Population {
        version: population::VERSION,
        tag,
        people,
        workspaces,
    };
    population.write(out)?;
    println!(
        "✓ seeded in {:.1?}: {} (session tokens of test people; keep it out of the repo)",
        started.elapsed(),
        out.display()
    );
    Ok(())
}

/// Everyone, signed in through identity's store: a person, a device and a
/// session each.
async fn sign_in_everyone(pool: &PgPool, tag: &str, plan: &Plan) -> Result<Vec<Person>> {
    let store = IdentityStore::new(pool.clone());
    let gate = Arc::new(Semaphore::new(plan.concurrency.max(1)));
    let mut set = JoinSet::new();
    for i in 0..plan.people {
        let (store, gate) = (store.clone(), gate.clone());
        let who = Verified {
            issuer: ISSUER.to_owned(),
            subject: format!("loadgen-{tag}-{i}"),
            preferred_username: Some(format!("lg{tag}{i}")),
            name: Some(format!("Load {i}")),
            roles: Vec::new(),
        };
        set.spawn(async move {
            let _permit = gate.acquire_owned().await?;
            let device = DeviceInfo {
                name: "loadgen".to_owned(),
                platform: Platform::Other,
                app_version: kizuna_build_info::RELEASE.to_owned(),
                device_id: None,
            };
            let session = store
                .sign_in(&who, &device, None)
                .await
                .map_err(|e| anyhow!("signing in {}: {e}", who.subject))?;
            Ok::<_, anyhow::Error>((
                i,
                Person {
                    principal: session.principal.id_uuid()?,
                    token: session.token,
                },
            ))
        });
    }
    let mut people = vec![None; plan.people];
    while let Some(done) = set.join_next().await {
        let (i, person) = done??;
        people[i] = Some(person);
    }
    people
        .into_iter()
        .map(|p| p.context("a person went missing"))
        .collect()
}

/// A principal's id as a UUID (the contract carries it as text).
trait PrincipalId {
    fn id_uuid(&self) -> Result<Uuid>;
}

impl PrincipalId for kizuna_contract_identity::Principal {
    fn id_uuid(&self) -> Result<Uuid> {
        self.id
            .parse()
            .with_context(|| format!("principal id {:?}", self.id))
    }
}

/// Who posts in a template channel, as access writes it (as the server's
/// `workspaces::posters`).
fn posters(p: Posters) -> kizuna_module_access::Posters {
    match p {
        Posters::Everyone => kizuna_module_access::Posters::Everyone,
        Posters::Moderators => kizuna_module_access::Posters::Moderators,
        Posters::Admins => kizuna_module_access::Posters::Admins,
        Posters::ModeratorsOnly => kizuna_module_access::Posters::ModeratorsOnly,
    }
}

/// Workspace `n`, owned by `members[0]`, with everyone else joined by
/// invite. Returns its id and channels (#general first).
async fn workspace(
    pool: &PgPool,
    n: usize,
    members: &[Uuid],
    plan: &Plan,
) -> Result<(Uuid, Vec<Uuid>)> {
    let owner = *members.first().context("a workspace needs an owner")?;
    let id = Uuid::now_v7();
    let name = directory::workspace_name(&format!("Load {n}")).map_err(|e| anyhow!(e))?;

    // As `Workspaces::create`: one transaction across the three schemas.
    let mut tx = pool.begin().await?;
    let made = Conversation::create_defaults(&mut tx, id, Kind::Team, owner).await?;
    let (_, facts) = Directory::create(
        &mut tx,
        &NewWorkspace {
            id,
            name: &name,
            kind: Kind::Team,
            owner,
            default_channel: made.general,
            data_region: &plan.data_region,
            visibility: Visibility::default_for(Kind::Team),
            // A team lists the channels its members joined (the server's
            // `channel_list_db` for a team).
            channel_list: "joined",
        },
    )
    .await?;
    let mut changes: Vec<Change> = facts
        .into_iter()
        .chain(made.tuples)
        .map(Change::touch)
        .collect();
    let access: Vec<_> = made
        .channels
        .iter()
        .map(|(c, p)| (*c, posters(*p)))
        .collect();
    changes.extend(AccessStore::new_workspace(&mut tx, id, Template::Team, &access, owner).await?);
    // `Pending` tells an in-process relay to wake; the relay that applies
    // these is the running server's, which polls the outbox every second.
    let _pending = outbox::record(&mut tx, id, &changes).await?;
    tx.commit().await?;

    let mut channels: Vec<Uuid> = std::iter::once(made.general)
        .chain(
            made.channels
                .iter()
                .map(|(c, _)| *c)
                .filter(|c| *c != made.general),
        )
        .collect();

    // As `Workspaces::create_channel`, by the owner.
    for k in 0..plan.extra_channels {
        let name = format!("load-{k}");
        let mut tx = pool.begin().await?;
        let (channel, fact) = Conversation::create_channel(
            &mut tx,
            &NewChannel {
                workspace: id,
                name: &name,
                kind: ChannelKind::Text,
                category: None,
                topic: "",
                by: owner,
            },
        )
        .await?;
        let mut changes = vec![Change::touch(fact)];
        changes.extend(AccessStore::new_channel(&mut tx, id, channel.id, owner).await?);
        let _pending = outbox::record(&mut tx, id, &changes).await?;
        tx.commit().await?;
        channels.push(channel.id);
    }

    // As `Workspaces::accept_invite`, a batch of joiners per transaction.
    if members.len() > 1 {
        let code = invites::code_from(fastrand::u64(..).to_le_bytes());
        Directory::new(pool.clone())
            .create_invite(&NewInvite {
                code: &code,
                workspace: id,
                by: owner,
                expires_in_s: Some(86_400),
                max_uses: None,
            })
            .await?
            .context("the invite code was taken; seed again")?;
        for batch in members[1..].chunks(JOIN_BATCH) {
            let mut tx = pool.begin().await?;
            let mut changes = Vec::with_capacity(batch.len());
            for &p in batch {
                let accepted = Directory::accept(&mut tx, &code, p)
                    .await
                    .map_err(|e| anyhow!("joining {p}: {e:?}"))?;
                changes.extend(accepted.facts.into_iter().map(Change::touch));
            }
            let _pending = outbox::record(&mut tx, id, &changes).await?;
            tx.commit().await?;
        }
    }
    Ok((id, channels))
}
