//! The 10.2 done-check: a property test against the SpiceDB schema
//! (`spicedb serve-testing`) and a real PostgreSQL. Seeded random runs of
//! channel access changes (roles and people, every level, for good or for
//! a while), mutes, roles held and grants go through the server's own
//! paths (Postgres, the authz outbox, the relay, SpiceDB, the decision
//! cache), and after each one every answer is compared with the spec
//! (docs/03 §5.3; `kizuna_contract_authz::model` over the tables, see
//! `spec_tests.rs`):
//!
//! - before the relay has a change, nothing is allowed that the spec
//!   forbids (revocations deny at once; grants may lag);
//! - once it has, every answer is the spec's.
//!
//! A role's revocation denies everyone until the relay has it (docs/02
//! §9.35), the owner included, so a change refused then waits for the
//! relay and is made again.
//!
//! Deterministic (fixed seeds) and bounded: 3 seeds of 20 steps, about
//! 17,000 answers in all.

use kizuna_contract_access::{self as contract, AccessLevel, channel_access as editor};
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use kizuna_module_access::{Access, Resource, Who};
use uuid::Uuid;

use super::super::spec_tests::model_of;
use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Workspaces, files::now_ms};

const SEEDS: u64 = 3;
const STEPS: usize = 20;
/// Steps between full checks (after the relay).
const SETTLE_EVERY: usize = 5;

/// The capabilities the runs grant and take.
const CAPS: [Capability; 5] = [
    Capability::ManageChannels,
    Capability::ManageMessages,
    Capability::TimeoutMembers,
    Capability::PinMessages,
    Capability::MentionEveryone,
];

struct Run {
    ws: Uuid,
    owner: Uuid,
    /// Members (the owner first), then someone who isn't one.
    people: Vec<Uuid>,
    /// The base role first.
    roles: Vec<Uuid>,
    channels: Vec<Uuid>,
}

async fn setup(world: &World, access: &Access, w: &Workspaces, seed: u64) -> Run {
    let (owner, others) = (
        Uuid::now_v7(),
        [
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        ],
    );
    let made = w
        .create(owner, &format!("Run {seed}"), Kind::Team)
        .await
        .unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(w, access, &made, &others).await;
    let design = access
        .store()
        .add_role(ws, "Design", None, false, false, 250)
        .await
        .unwrap()
        .id;
    let secret = w
        .create_channel(
            others[0],
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "secret".into(),
                private: true,
                member_ids: vec![others[1].as_bytes().to_vec()],
                ..conv::CreateChannel::default()
            },
        )
        .await
        .unwrap()
        .value;
    relay_all(access).await;
    let channels: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM conversation.channels WHERE workspace_id = $1")
            .bind(ws)
            .fetch_all(&world.pool)
            .await
            .unwrap();
    assert!(channels.contains(&Uuid::from_slice(&secret.id).unwrap()));
    let mut people = vec![owner];
    people.extend(others);
    people.push(Uuid::now_v7());
    Run {
        ws,
        owner,
        people,
        roles: vec![
            role(world, ws, "Member").await,
            role(world, ws, "Moderator").await,
            role(world, ws, "Admin").await,
            design,
        ],
        channels,
    }
}

/// Every answer for `run`'s people against the spec: equal (`settled`),
/// or never more than it allows. The number of answers compared.
async fn agree(world: &World, access: &Access, run: &Run, settled: bool, what: &str) -> usize {
    let model = model_of(&world.pool, run.ws).await;
    let now = now_ms();
    let a = access.authorizer();
    let mut compared = 0;
    for person in &run.people {
        let user = person.to_string();
        let d = a.decide(*person, Resource::Workspace(run.ws)).await;
        for cap in Capability::ALL {
            let (got, spec) = (d.can(cap), model.can(&user, cap, &run.ws.to_string(), now));
            check(settled, got, spec, what, &format!("{user} {cap}"));
            compared += 1;
        }
        for channel in &run.channels {
            let d = a
                .decide(
                    *person,
                    Resource::Channel {
                        workspace: Some(run.ws),
                        channel: *channel,
                    },
                )
                .await;
            for p in ChannelPermission::ALL {
                let spec = model.allowed(&user, p, &channel.to_string(), now);
                check(
                    settled,
                    d.allows(p),
                    spec,
                    what,
                    &format!("{user} {p:?} {channel}"),
                );
                compared += 1;
            }
        }
    }
    compared
}

fn check(settled: bool, got: bool, spec: bool, what: &str, question: &str) {
    if settled {
        assert_eq!(got, spec, "after {what}: {question}");
    } else {
        assert!(
            !got || spec,
            "before the relay, after {what}: {question} allowed"
        );
    }
}

/// One random change, made by the owner through the server's paths.
async fn step(
    w: &Workspaces,
    access: &Access,
    run: &Run,
    rng: &mut fastrand::Rng,
) -> Result<String, String> {
    let e = |e: &dyn std::fmt::Debug| format!("{e:?}");
    let members = &run.people[1..run.people.len() - 1];
    let channel = run.channels[rng.usize(..run.channels.len())];
    let person = members[rng.usize(..members.len())];
    let pick_who = |rng: &mut fastrand::Rng| {
        if rng.bool() {
            Who::Role(run.roles[rng.usize(..run.roles.len())])
        } else {
            Who::Person(members[rng.usize(..members.len())])
        }
    };
    let until = |rng: &mut fastrand::Rng| {
        if rng.bool() { 0 } else { now_ms() + 3_600_000 }
    };
    let ids = |who: Who| match who {
        Who::Role(r) => (Vec::new(), r.as_bytes().to_vec()),
        Who::Person(p) => (p.as_bytes().to_vec(), Vec::new()),
    };
    let store = access.store();
    match rng.u8(..7) {
        0 | 1 => {
            let who = pick_who(rng);
            let (principal_id, role_id) = ids(who);
            let level = [AccessLevel::See, AccessLevel::Post, AccessLevel::Manage][rng.usize(..3)];
            w.set_channel_access(
                run.owner,
                &contract::SetChannelAccess {
                    channel_id: channel.as_bytes().to_vec(),
                    principal_id,
                    role_id,
                    level: level.into(),
                    until_ms: until(rng),
                    only_add: rng.usize(..4) == 0,
                },
            )
            .await
            .map_err(|x| e(&x))?;
            Ok(format!("set {who:?} {level:?} on {channel}"))
        }
        2 => {
            let who = pick_who(rng);
            let (principal_id, role_id) = ids(who);
            w.remove_channel_access(
                run.owner,
                &contract::RemoveChannelAccess {
                    channel_id: channel.as_bytes().to_vec(),
                    principal_id,
                    role_id,
                },
            )
            .await
            .map_err(|x| e(&x))?;
            Ok(format!("removed {who:?} from {channel}"))
        }
        3 => {
            let asked = editor::MuteMember {
                channel_id: channel.as_bytes().to_vec(),
                principal_id: person.as_bytes().to_vec(),
                duration: editor::MuteFor::Hour.into(),
                reason: String::new(),
            };
            w.mute_member(run.owner, &asked).await.map_err(|x| e(&x))?;
            Ok(format!("muted {person} in {channel}"))
        }
        4 => {
            let asked = editor::UnmuteMember {
                channel_id: channel.as_bytes().to_vec(),
                principal_id: person.as_bytes().to_vec(),
            };
            w.unmute_member(run.owner, &asked)
                .await
                .map_err(|x| e(&x))?;
            Ok(format!("unmuted {person} in {channel}"))
        }
        5 => {
            let role = run.roles[1 + rng.usize(..run.roles.len() - 1)];
            if rng.bool() {
                let end = until(rng);
                let end = (end != 0).then_some(end);
                store
                    .assign_role(run.ws, person, role, end, Some(run.owner))
                    .await
                    .map_err(|x| e(&x))?;
                Ok(format!("{person} holds {role}"))
            } else {
                store
                    .unassign_role(run.ws, person, role)
                    .await
                    .map_err(|x| e(&x))?;
                Ok(format!("{person} no longer holds {role}"))
            }
        }
        _ => {
            let cap = CAPS[rng.usize(..CAPS.len())];
            let who = pick_who(rng);
            if rng.bool() {
                let end = until(rng);
                store
                    .grant(run.ws, cap, who, (end != 0).then_some(end), Some(run.owner))
                    .await
                    .map_err(|x| e(&x))?;
                Ok(format!("granted {cap} to {who:?}"))
            } else {
                store.revoke(run.ws, cap, who).await.map_err(|x| e(&x))?;
                Ok(format!("revoked {cap} from {who:?}"))
            }
        }
    }
}

#[tokio::test]
async fn channel_access_decisions_match_the_spec() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let mut compared = 0;
    for seed in 0..SEEDS {
        let run = setup(&world, &access, &w, seed).await;
        compared += agree(&world, &access, &run, true, "setup").await;
        let mut rng = fastrand::Rng::with_seed(0x10_2000 + seed);
        for n in 1..=STEPS {
            // A role's revocation denies everyone in the workspace (the
            // owner too) until the relay has it: the change waits for it,
            // as a client would retry.
            let before = rng.clone();
            let what = match step(&w, &access, &run, &mut rng).await {
                Ok(what) => what,
                Err(_) => {
                    relay_all(&access).await;
                    rng = before;
                    step(&w, &access, &run, &mut rng).await.unwrap()
                }
            };
            let what = format!("seed {seed} step {n}: {what}");
            compared += agree(&world, &access, &run, false, &what).await;
            if n % SETTLE_EVERY == 0 {
                relay_all(&access).await;
                compared += agree(&world, &access, &run, true, &what).await;
            }
        }
    }
    assert!(compared > 1_000, "{compared} answers compared");
    eprintln!("{compared} answers compared with the spec");
    world.finish().await;
}
