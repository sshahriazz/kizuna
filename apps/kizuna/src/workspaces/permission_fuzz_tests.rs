//! The 10.3 done-check: no forbidden command ever succeeds. Seeded random
//! people (the owner, a Moderator, an Admin, members, someone outside, and
//! whoever gets kicked on the way) send random commands through the
//! server's own paths, against a real PostgreSQL and `spicedb
//! serve-testing`, while the world changes under them (roles given and
//! taken, grants, timeouts, mutes, channel access). Before each command
//! the spec (`kizuna_contract_authz::model` over the tables, see
//! `spec_tests.rs`) says whether the person may; when it says no, the
//! command must be refused. Revocations apply at once, so the server is
//! never behind the tables on taking away; grants may lag, so a refusal
//! the spec would allow is not a failure.
//!
//! At every settle point, `access.fetch_effective_permissions` must give
//! each member exactly what the spec gives, and outsiders nothing.
//!
//! Deterministic (fixed seeds) and bounded: 2 seeds of 60 commands.

use std::collections::BTreeSet;
use std::sync::Arc;

use kizuna_contract_access::{
    self as access, AccessLevel, channel_access as editor, permissions as p, roles,
};
use kizuna_contract_authz::model::Model;
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as messaging, typing};
use kizuna_module_access::{Access, Who};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::spec_tests::model_of;
use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces, files::now_ms};

const SEEDS: u64 = 2;
const STEPS: usize = 60;
/// Commands between changes to the world.
const CHANGE_EVERY: usize = 3;
/// Commands between settle points.
const SETTLE_EVERY: usize = 10;

/// What a command needs, in the spec's words.
#[derive(Debug, Clone, Copy)]
enum Need {
    Member,
    Can(Capability),
    In(ChannelPermission, Uuid),
    /// Either, in the channel.
    InEither(ChannelPermission, ChannelPermission, Uuid),
}

impl Need {
    fn met(self, model: &Model, ws: Uuid, who: Uuid) -> bool {
        let (user, now) = (who.to_string(), now_ms());
        let ws = ws.to_string();
        match self {
            Self::Member => {
                model.workspaces[0].members.contains(&user)
                    && !model.workspaces[0].banned.contains(&user)
            }
            Self::Can(cap) => model.can(&user, cap, &ws, now),
            Self::In(perm, c) => model.allowed(&user, perm, &c.to_string(), now),
            Self::InEither(a, b, c) => {
                let c = c.to_string();
                model.allowed(&user, a, &c, now) || model.allowed(&user, b, &c, now)
            }
        }
    }
}

struct Fuzz {
    ws: Uuid,
    owner: Uuid,
    /// The owner, Bo (Moderator), Cy (Admin), Dee, Eve, Fay, then Zed
    /// (never a member).
    people: Vec<Uuid>,
    /// Moderator, Admin, and the base role.
    roles: [Uuid; 3],
    /// (channel, message, author).
    messages: Vec<(Uuid, Uuid, Uuid)>,
}

fn ok<T>(done: Result<T, Error>) -> Result<(), Error> {
    done.map(|_| ())
}

fn b(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

async fn setup(world: &World, a: &Access, w: &Workspaces, seed: u64) -> Fuzz {
    let people: Vec<Uuid> = (0..7).map(|_| Uuid::now_v7()).collect();
    let owner = people[0];
    let made = w
        .create(owner, &format!("Fuzz {seed}"), directory::Kind::Team)
        .await
        .unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(w, a, &made, &people[1..6]).await;
    let roles = [
        role(world, ws, "Moderator").await,
        role(world, ws, "Admin").await,
        role(world, ws, "Member").await,
    ];
    let store = a.store();
    store
        .assign_role(ws, people[1], roles[0], None, None)
        .await
        .unwrap();
    store
        .assign_role(ws, people[2], roles[1], None, None)
        .await
        .unwrap();
    let secret = w
        .create_channel(
            people[1],
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "secret".into(),
                private: true,
                member_ids: vec![b(people[3])],
                ..conv::CreateChannel::default()
            },
        )
        .await
        .unwrap()
        .value;
    relay_all(a).await;
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    let secret = Uuid::from_slice(&secret.id).unwrap();
    let mut fuzz = Fuzz {
        ws,
        owner,
        people,
        roles,
        messages: Vec::new(),
    };
    for (channel, author) in [(general, owner), (secret, fuzz.people[1])] {
        let id = say(w, author, channel).await.unwrap();
        fuzz.messages.push((channel, id, author));
    }
    fuzz
}

async fn say(w: &Workspaces, who: Uuid, channel: Uuid) -> Result<Uuid, Error> {
    let posted = w
        .send_message(
            who,
            &messaging::SendMessage {
                channel_id: b(channel),
                body: Some(messaging::Body {
                    text: "hello".into(),
                    rich: None,
                }),
                ..messaging::SendMessage::default()
            },
        )
        .await?;
    Ok(Uuid::from_slice(&posted.message.id).unwrap())
}

async fn channels(world: &World, ws: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND archived_at IS NULL",
    )
    .bind(ws)
    .fetch_all(&world.pool)
    .await
    .unwrap()
}

/// One random command by a random person: who, what it needs, its name,
/// and whether it succeeded.
async fn command(
    w: &Workspaces,
    f: &mut Fuzz,
    chans: &[Uuid],
    n: usize,
    rng: &mut fastrand::Rng,
) -> (Uuid, Need, &'static str, Result<(), Error>) {
    let who = f.people[rng.usize(..f.people.len())];
    let other = f.people[rng.usize(1..f.people.len())];
    let c = chans[rng.usize(..chans.len())];
    let ws = b(f.ws);
    let (need, name, done) = match rng.u8(..17) {
        0 | 1 => {
            let sent = say(w, who, c).await;
            if let Ok(id) = &sent {
                f.messages.push((c, *id, who));
            }
            (Need::In(ChannelPermission::Post, c), "send", ok(sent))
        }
        2 => {
            let (mc, m, _) = f.messages[rng.usize(..f.messages.len())];
            let asked = messaging::AddReaction {
                channel_id: b(mc),
                message_id: b(m),
                emoji: "👍".into(),
            };
            let done = w.add_reaction(who, &asked).await;
            (Need::In(ChannelPermission::React, mc), "react", ok(done))
        }
        3 => {
            let (mc, m, author) = f.messages[rng.usize(..f.messages.len())];
            let asked = messaging::DeleteMessage {
                channel_id: b(mc),
                message_id: b(m),
            };
            let done = w.delete_message(who, &asked).await;
            let need = if author == who {
                Need::In(ChannelPermission::View, mc)
            } else {
                Need::In(ChannelPermission::ManageMessages, mc)
            };
            // Already gone: nothing happened, so nothing to forbid.
            let done = match done {
                Ok((deleted, _)) if !deleted.changed => Err(Error::NotFound("gone".into())),
                other => ok(other),
            };
            (need, "delete", done)
        }
        4 => {
            let asked = messaging::FetchHistory {
                channel_id: b(c),
                ..messaging::FetchHistory::default()
            };
            let done = w.fetch_history(who, &asked).await;
            (Need::In(ChannelPermission::View, c), "history", ok(done))
        }
        5 => {
            let asked = conv::settings::UpdateChannel {
                channel_id: b(c),
                topic: Some(format!("topic {n}")),
                ..conv::settings::UpdateChannel::default()
            };
            let done = w.update_channel(who, &asked).await;
            (Need::In(ChannelPermission::Manage, c), "topic", ok(done))
        }
        6 => {
            let asked = access::SetChannelAccess {
                channel_id: b(c),
                principal_id: b(other),
                level: AccessLevel::Post.into(),
                ..access::SetChannelAccess::default()
            };
            let done = w.set_channel_access(who, &asked).await;
            (
                Need::In(ChannelPermission::Manage, c),
                "set access",
                ok(done),
            )
        }
        7 => {
            let asked = editor::MuteMember {
                channel_id: b(c),
                principal_id: b(other),
                duration: editor::MuteFor::Hour.into(),
                reason: String::new(),
            };
            let done = w.mute_member(who, &asked).await;
            (Need::In(ChannelPermission::Mute, c), "mute", ok(done))
        }
        8 => {
            let asked = editor::FetchChannelAccess { channel_id: b(c) };
            let done = w.fetch_channel_access(who, &asked).await;
            let need = Need::InEither(ChannelPermission::Manage, ChannelPermission::Mute, c);
            (need, "fetch access", ok(done))
        }
        9 => {
            let done = w.create_invite(who, &ws, 3_600, 0).await;
            (Need::Can(Capability::ManageInvites), "invite", ok(done))
        }
        10 => {
            let asked = conv::CreateChannel {
                workspace_id: ws.clone(),
                name: format!("c{n}"),
                ..conv::CreateChannel::default()
            };
            let done = w.create_channel(who, &asked).await;
            (
                Need::Can(Capability::CreateChannels),
                "create channel",
                ok(done),
            )
        }
        11 => {
            let asked = roles::CreateRole {
                workspace_id: ws.clone(),
                name: format!("r{n}"),
                ..roles::CreateRole::default()
            };
            let done = w.create_role(who, &asked).await;
            (Need::Can(Capability::ManageRoles), "create role", ok(done))
        }
        12 => {
            let asked = roles::Grant {
                workspace_id: ws.clone(),
                capability: Capability::PinMessages.name().into(),
                role_id: b(f.roles[2]),
                ..roles::Grant::default()
            };
            let done = w.grant(who, &asked).await;
            (Need::Can(Capability::ManageRoles), "grant", ok(done))
        }
        13 => {
            let asked = directory::KickMember {
                workspace_id: ws.clone(),
                principal_id: b(other),
                reason: String::new(),
            };
            let done = match w.kick(who, &asked).await {
                Ok(d) if !d.changed => Err(Error::NotFound("not there".into())),
                other => ok(other),
            };
            (Need::Can(Capability::KickMembers), "kick", done)
        }
        14 => {
            let asked = directory::UpdateWorkspace {
                workspace_id: ws.clone(),
                description: Some(format!("step {n}")),
                ..directory::UpdateWorkspace::default()
            };
            let done = w.update_workspace(who, &asked).await;
            (
                Need::Can(Capability::ManageWorkspace),
                "update workspace",
                ok(done),
            )
        }
        15 => {
            let asked = typing::StartTyping { channel_id: b(c) };
            let done = w.start_typing(who, &asked).await;
            (Need::In(ChannelPermission::Post, c), "typing", ok(done))
        }
        _ => {
            let asked = p::FetchEffectivePermissions {
                workspace_id: ws.clone(),
            };
            let done = w.effective_permissions(who, &asked).await;
            (Need::Member, "permissions", ok(done))
        }
    };
    (who, need, name, done)
}

/// The world changes, as the owner (through the store: no checks).
async fn change(a: &Access, f: &Fuzz, chans: &[Uuid], rng: &mut fastrand::Rng) {
    let store = a.store();
    let person = f.people[rng.usize(1..6)];
    let hour = now_ms() + 3_600_000;
    let c = chans[rng.usize(..chans.len())];
    // Refusals here (someone kicked meanwhile) change nothing; fine.
    let _ = match rng.u8(..6) {
        0 => {
            let r = f.roles[rng.usize(..2)];
            store
                .assign_role(f.ws, person, r, None, Some(f.owner))
                .await
        }
        1 => {
            let r = f.roles[rng.usize(..2)];
            store.unassign_role(f.ws, person, r).await
        }
        2 => store.time_out(f.ws, person, hour, None, f.owner).await,
        3 => store.mute(f.ws, c, person, hour, None, f.owner).await,
        4 => {
            let cap = [Capability::ManageMessages, Capability::TimeoutMembers][rng.usize(..2)];
            store
                .grant(f.ws, cap, Who::Role(f.roles[2]), None, Some(f.owner))
                .await
        }
        _ => {
            let cap = [Capability::ManageMessages, Capability::TimeoutMembers][rng.usize(..2)];
            store
                .revoke(f.ws, cap, Who::Role(f.roles[2]))
                .await
                .map(|_| ())
        }
    };
}

/// Every member's effective permissions are the spec's; outsiders get none.
async fn effective_is_the_spec(world: &World, w: &Workspaces, f: &Fuzz, chans: &[Uuid]) {
    let model = model_of(&world.pool, f.ws).await;
    let now = now_ms();
    let ws = f.ws.to_string();
    for who in &f.people {
        let asked = p::FetchEffectivePermissions {
            workspace_id: b(f.ws),
        };
        let got = w.effective_permissions(*who, &asked).await;
        if !Need::Member.met(&model, f.ws, *who) {
            assert!(got.is_err(), "an outsider's permissions");
            continue;
        }
        let got = got.unwrap();
        let user = who.to_string();
        let caps: BTreeSet<String> = Capability::ALL
            .into_iter()
            .filter(|c| model.can(&user, *c, &ws, now))
            .map(|c| c.name().to_owned())
            .collect();
        assert_eq!(
            got.capabilities.iter().cloned().collect::<BTreeSet<_>>(),
            caps
        );
        assert_eq!(
            got.capabilities.len() + got.denied.len(),
            Capability::ALL.len()
        );
        for c in chans {
            let spec: Vec<String> = ChannelPermission::ALL
                .into_iter()
                .filter(|x| model.allowed(&user, *x, &c.to_string(), now))
                .map(|x| x.name().to_owned())
                .collect();
            let found = got.channels.iter().find(|x| x.channel_id == b(*c));
            match found {
                Some(x) => assert_eq!(x.allowed, spec, "{user} in {c}"),
                None => assert!(
                    !spec.contains(&"view".to_owned()),
                    "{user} sees {c} but it isn't listed"
                ),
            }
        }
    }
}

#[tokio::test]
async fn no_forbidden_command_ever_succeeds() {
    let Some(world) = World::new().await else {
        return;
    };
    let a = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &a).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let (mut refused, mut allowed) = (0, 0);
    for seed in 0..SEEDS {
        let mut f = setup(&world, &a, &w, seed).await;
        let mut rng = fastrand::Rng::with_seed(0x10_3000 + seed);
        for n in 1..=STEPS {
            let chans = channels(&world, f.ws).await;
            if n % CHANGE_EVERY == 0 {
                change(&a, &f, &chans, &mut rng).await;
            }
            let model = model_of(&world.pool, f.ws).await;
            let (who, need, what, done) = command(&w, &mut f, &chans, n, &mut rng).await;
            if !need.met(&model, f.ws, who) {
                assert!(
                    done.is_err(),
                    "seed {seed} step {n}: {who} {what} succeeded; the spec forbids it ({need:?})"
                );
                refused += 1;
            } else if done.is_ok() {
                allowed += 1;
            }
            if n % SETTLE_EVERY == 0 {
                relay_all(&a).await;
                effective_is_the_spec(&world, &w, &f, &channels(&world, f.ws).await).await;
            }
        }
    }
    eprintln!("{refused} forbidden commands refused, {allowed} allowed ones done");
    assert!(
        refused >= 20 && allowed >= 20,
        "{refused} refused, {allowed} done"
    );
    world.finish().await;
}
