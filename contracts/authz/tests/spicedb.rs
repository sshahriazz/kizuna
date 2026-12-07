//! The schema against SpiceDB itself (`spicedb serve-testing`, see
//! `kizuna_contract_authz::testing`): it loads, and for many generated
//! workspaces SpiceDB answers every check exactly as the plain-Rust rules
//! (`model`) do. Skipped without the `spicedb` binary unless
//! `KIZUNA_REQUIRE_SPICEDB=1`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kizuna_contract_authz::model::{Channel, Entry, Model, Role, Workspace};
use kizuna_contract_authz::spicedb::{
    CheckBulkPermissionsRequest, CheckBulkPermissionsRequestItem, WriteRelationshipsRequest,
    WriteSchemaRequest, check_bulk_permissions_pair::Response,
    check_permission_response::Permissionship,
};
use kizuna_contract_authz::testing::TestSpiceDb;
use kizuna_contract_authz::tuple::{self, Subject};
use kizuna_contract_authz::{
    Capability, ChannelPermission, Clients, Rule, SCHEMA, fully_consistent, object, subject,
};

fn now_ms() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after 1970");
    i64::try_from(since.as_millis()).expect("ms fit")
}

async fn with_schema(db: &TestSpiceDb, key: &str) -> Clients {
    let mut c = db.clients(key);
    c.schema
        .write_schema(WriteSchemaRequest {
            schema: SCHEMA.to_owned(),
        })
        .await
        .expect("the schema loads");
    c
}

async fn write(c: &mut Clients, model: &Model) {
    let tuples = model.tuples();
    for chunk in tuples.chunks(500) {
        c.permissions
            .write_relationships(WriteRelationshipsRequest {
                updates: chunk.iter().map(tuple::Tuple::touch).collect(),
                ..Default::default()
            })
            .await
            .unwrap_or_else(|e| panic!("writing relationships: {e}"));
    }
}

/// One question: does `user` have `permission` on `kind:id`.
struct Ask {
    kind: &'static str,
    id: String,
    permission: &'static str,
    user: String,
    expected: bool,
}

/// Asks SpiceDB everything; returns the answers that differ from the model.
async fn disagreements(c: &mut Clients, asks: &[Ask]) -> Vec<String> {
    let mut wrong = Vec::new();
    for chunk in asks.chunks(100) {
        let answer = c
            .permissions
            .check_bulk_permissions(CheckBulkPermissionsRequest {
                consistency: Some(fully_consistent()),
                items: chunk
                    .iter()
                    .map(|a| CheckBulkPermissionsRequestItem {
                        resource: Some(object(a.kind, &a.id)),
                        permission: a.permission.to_owned(),
                        subject: Some(subject(tuple::USER, &a.user, "")),
                        context: None,
                    })
                    .collect(),
                with_tracing: false,
            })
            .await
            .expect("bulk check")
            .into_inner();
        assert_eq!(answer.pairs.len(), chunk.len());
        for (a, pair) in chunk.iter().zip(answer.pairs) {
            let has = match pair.response {
                Some(Response::Item(item)) => {
                    item.permissionship == Permissionship::HasPermission as i32
                }
                Some(Response::Error(e)) => panic!("check failed: {}", e.message),
                None => panic!("no answer"),
            };
            if has != a.expected {
                wrong.push(format!(
                    "{}:{} {} for {}: spicedb {has}, model {}",
                    a.kind, a.id, a.permission, a.user, a.expected
                ));
            }
        }
    }
    wrong
}

fn every_question(model: &Model, users: &[String], at: i64) -> Vec<Ask> {
    let mut asks = Vec::new();
    for user in users {
        for ws in &model.workspaces {
            for c in Capability::ALL {
                asks.push(Ask {
                    kind: tuple::WORKSPACE,
                    id: ws.id.clone(),
                    permission: c.name(),
                    user: user.clone(),
                    expected: model.can(user, c, &ws.id, at),
                });
            }
        }
        for ch in &model.channels {
            for p in ChannelPermission::ALL {
                asks.push(Ask {
                    kind: tuple::CHANNEL,
                    id: ch.id.clone(),
                    permission: p.name(),
                    user: user.clone(),
                    expected: model.allowed(user, p, &ch.id, at),
                });
            }
        }
    }
    asks
}

/// A random workspace world: owners, members, bans, timeouts, roles held
/// for good or for a while, grants to roles and people, public, private
/// and posting-restricted channels, managers, mutes, threads and DMs.
fn generate(seed: u64, users: &[String], later: i64) -> Model {
    let mut rng = fastrand::Rng::with_seed(seed);
    let mut pick = |p: u8| rng.u8(..100) < p;
    let until = |rng: &mut fastrand::Rng| rng.bool().then_some(later);
    let mut rng2 = fastrand::Rng::with_seed(seed ^ 0x5eed);
    let mut model = Model::default();
    for w in 0..2 {
        let id = format!("w{w}");
        let owner = users[rng2.usize(..users.len())].clone();
        let mut members: BTreeSet<String> = users.iter().filter(|_| pick(70)).cloned().collect();
        members.insert(owner.clone());
        let banned: BTreeSet<String> = users
            .iter()
            .filter(|u| **u != owner && pick(12))
            .cloned()
            .collect();
        let timed_out: BTreeMap<String, i64> = users
            .iter()
            .filter(|u| **u != owner && pick(12))
            .map(|u| (u.clone(), later))
            .collect();
        let awaiting_rules: BTreeSet<String> = users
            .iter()
            .filter(|u| **u != owner && pick(12))
            .cloned()
            .collect();
        let mut roles = vec![Role {
            id: format!("{id}-member"),
            base: true,
            members: BTreeMap::new(),
        }];
        for r in 0..3 {
            roles.push(Role {
                id: format!("{id}-r{r}"),
                base: false,
                members: users
                    .iter()
                    .filter(|_| pick(35))
                    .map(|u| (u.clone(), until(&mut rng2)))
                    .collect(),
            });
        }
        let role_ids: Vec<String> = roles.iter().map(|r| r.id.clone()).collect();
        let entry = |rng: &mut fastrand::Rng| Entry {
            subject: if rng.bool() {
                Subject::Role(role_ids[rng.usize(..role_ids.len())].clone())
            } else {
                Subject::User(users[rng.usize(..users.len())].clone())
            },
            until_ms: until(rng),
        };
        let mut grants = Vec::new();
        for c in Capability::ALL {
            for _ in 0..rng2.usize(..3) {
                grants.push((c, entry(&mut rng2)));
            }
        }
        for c in 0..4 {
            let mut access = Vec::new();
            for rule in Rule::ALL {
                if rule != Rule::Manager && rng2.u8(..100) < 50 {
                    // Public / everyone posts: the base role.
                    access.push((
                        rule,
                        Entry {
                            subject: Subject::Role(role_ids[0].clone()),
                            until_ms: None,
                        },
                    ));
                }
                for _ in 0..rng2.usize(..3) {
                    access.push((rule, entry(&mut rng2)));
                }
            }
            let mut seen = BTreeSet::new();
            access.retain(|(r, e)| seen.insert((*r, e.subject.clone())));
            model.channels.push(Channel {
                id: format!("{id}-c{c}"),
                workspace: Some(id.clone()),
                access,
                muted: users
                    .iter()
                    .filter(|_| rng2.u8(..100) < 12)
                    .map(|u| (u.clone(), later))
                    .collect(),
                ..Channel::default()
            });
        }
        // One entry per subject, as the tables' primary keys allow.
        let mut seen = BTreeSet::new();
        grants.retain(|(c, e)| seen.insert((*c, e.subject.clone())));
        model.workspaces.push(Workspace {
            id,
            owner,
            members,
            banned,
            timed_out,
            awaiting_rules,
            roles,
            grants,
        });
    }
    let parents: Vec<String> = model.channels.iter().map(|c| c.id.clone()).collect();
    for t in 0..3 {
        model.channels.push(Channel {
            id: format!("t{t}"),
            parent: Some(parents[rng2.usize(..parents.len())].clone()),
            ..Channel::default()
        });
    }
    for d in 0..2 {
        model.channels.push(Channel {
            id: format!("dm{d}"),
            participants: users.iter().filter(|_| rng2.bool()).cloned().collect(),
            ..Channel::default()
        });
    }
    model
}

#[tokio::test]
async fn spicedb_answers_as_the_rules_do() {
    let Some(db) = TestSpiceDb::start().await else {
        return;
    };
    let users: Vec<String> = (0..7).map(|i| format!("u{i}")).collect();
    let at = now_ms();
    let later = at + 3_600_000;
    let (mut checked, mut allowed) = (0, 0);
    for seed in 0..10 {
        let model = generate(seed, &users, later);
        let mut c = with_schema(&db, &format!("agree-{seed}")).await;
        write(&mut c, &model).await;
        let asks = every_question(&model, &users, at);
        checked += asks.len();
        allowed += asks.iter().filter(|a| a.expected).count();
        let wrong = disagreements(&mut c, &asks).await;
        assert!(
            wrong.is_empty(),
            "seed {seed}: {} disagreement(s), e.g.\n{}",
            wrong.len(),
            wrong
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    assert!(checked > 5_000, "{checked} checks");
    // A world where everything (or nothing) is allowed would prove little.
    assert!(
        allowed * 10 > checked && allowed * 10 < checked * 9,
        "{allowed} of {checked} allowed"
    );
    eprintln!("{allowed} of {checked} checks allowed, all as the rules say");
}

/// A share, a mute and a timeout with an end: SpiceDB drops each on time,
/// with nothing to clean up.
#[tokio::test]
async fn shares_and_sanctions_end_on_time() {
    let Some(db) = TestSpiceDb::start().await else {
        return;
    };
    let mut c = with_schema(&db, "ends").await;
    let soon = now_ms() + 1_500;
    let model = Model {
        workspaces: vec![Workspace {
            id: "w".into(),
            owner: "olu".into(),
            members: ["olu", "lina", "bo"].map(String::from).into(),
            banned: BTreeSet::new(),
            timed_out: BTreeMap::from([("bo".into(), soon)]),
            awaiting_rules: BTreeSet::new(),
            roles: vec![Role {
                id: "member".into(),
                base: true,
                members: BTreeMap::new(),
            }],
            grants: vec![],
        }],
        channels: vec![Channel {
            id: "secret".into(),
            workspace: Some("w".into()),
            access: vec![
                (
                    Rule::Viewer,
                    Entry {
                        subject: Subject::User("lina".into()),
                        until_ms: Some(soon),
                    },
                ),
                (
                    Rule::Viewer,
                    Entry {
                        subject: Subject::Role("member".into()),
                        until_ms: None,
                    },
                ),
                (
                    Rule::Poster,
                    Entry {
                        subject: Subject::Role("member".into()),
                        until_ms: None,
                    },
                ),
            ],
            muted: BTreeMap::from([("lina".into(), soon)]),
            ..Channel::default()
        }],
    };
    write(&mut c, &model).await;
    let ask = |user: &str, permission: ChannelPermission, at: i64| Ask {
        kind: tuple::CHANNEL,
        id: "secret".into(),
        permission: permission.name(),
        user: user.into(),
        expected: model.allowed(user, permission, "secret", at),
    };
    let before = now_ms();
    let asks = [
        ask("lina", ChannelPermission::Post, before),
        ask("bo", ChannelPermission::Post, before),
    ];
    assert!(asks.iter().all(|a| !a.expected), "muted and timed out");
    assert!(disagreements(&mut c, &asks).await.is_empty());
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let after = now_ms();
    let asks = [
        ask("lina", ChannelPermission::Post, after),
        ask("bo", ChannelPermission::Post, after),
    ];
    assert!(asks.iter().all(|a| a.expected), "both ended");
    assert!(disagreements(&mut c, &asks).await.is_empty());
}

/// Measures how often Watch says it's caught up while nothing changes
/// (checkpoints), which `kizuna-module-access` counts on to keep decisions.
/// A measurement, not a check (it depends on the datastore; 25 s): run it by
/// hand with `--run-ignored only`. 2026-12-06, v1.57.1: Postgres datastore
/// every 5.0 s; in memory none (only one right after each change).
#[tokio::test]
#[ignore = "a measurement: run by hand"]
async fn watch_checkpoints_while_nothing_changes() {
    use kizuna_contract_authz::spicedb::{WatchKind, WatchRequest};
    let Some(db) = TestSpiceDb::start().await else {
        return;
    };
    let mut c = with_schema(&db, "quiet-watch").await;
    let started = std::time::Instant::now();
    // SpiceDB answers the call itself with its first message.
    let opened = tokio::time::timeout(
        Duration::from_secs(20),
        c.watch.watch(WatchRequest {
            optional_object_types: vec![tuple::WORKSPACE.to_owned()],
            optional_update_kinds: vec![
                WatchKind::IncludeRelationshipUpdates as i32,
                WatchKind::IncludeCheckpoints as i32,
            ],
            ..Default::default()
        }),
    )
    .await;
    let Ok(opened) = opened else {
        eprintln!("WATCH: no first message within 20 s");
        return;
    };
    eprintln!("WATCH: opened after {} ms", started.elapsed().as_millis());
    let mut stream = opened.expect("watch opens").into_inner();
    let mut last = std::time::Instant::now();
    let mut gaps = Vec::new();
    while started.elapsed() < Duration::from_secs(25) {
        match tokio::time::timeout(Duration::from_secs(20), stream.message()).await {
            Ok(Ok(Some(_))) => {
                gaps.push(last.elapsed().as_millis());
                last = std::time::Instant::now();
            }
            Ok(other) => panic!("stream ended: {other:?}"),
            Err(_) => {
                eprintln!("WATCH: nothing for 20 s");
                break;
            }
        }
    }
    eprintln!("WATCH: gaps between messages (ms): {gaps:?}");
}

/// How long after its end SpiceDB may still count a relationship, read the
/// way kizuna reads (at least as fresh as the write), with a cached answer
/// from before the end: `kizuna-module-access` asks again 1 s after an end
/// (`END_MARGIN`), and once more 15 s after (`SETTLE`). Measured 2026-12-06:
/// 16 ms in memory, 37 ms on Postgres.
#[tokio::test]
async fn an_ended_share_stops_counting_well_within_the_settle_time() {
    use kizuna_contract_authz::spicedb::{CheckPermissionRequest, Consistency, consistency};
    let Some(db) = TestSpiceDb::start().await else {
        return;
    };
    let mut c = with_schema(&db, "settle").await;
    let end = now_ms() + 3_000;
    let model = Model {
        workspaces: vec![Workspace {
            id: "w".into(),
            owner: "olu".into(),
            members: ["olu", "lina"].map(String::from).into(),
            banned: BTreeSet::new(),
            timed_out: BTreeMap::new(),
            awaiting_rules: BTreeSet::new(),
            roles: vec![],
            grants: vec![],
        }],
        channels: vec![Channel {
            id: "secret".into(),
            workspace: Some("w".into()),
            access: vec![(
                Rule::Viewer,
                Entry {
                    subject: Subject::User("lina".into()),
                    until_ms: Some(end),
                },
            )],
            ..Channel::default()
        }],
    };
    // As kizuna reads: at least as fresh as the write it knows of.
    let token = c
        .permissions
        .write_relationships(WriteRelationshipsRequest {
            updates: model.tuples().iter().map(tuple::Tuple::touch).collect(),
            ..Default::default()
        })
        .await
        .expect("writing relationships")
        .into_inner()
        .written_at
        .expect("a token")
        .token;
    let views = || {
        let mut p = c.permissions.clone();
        let token = token.clone();
        async move {
            let r = p
                .check_permission(CheckPermissionRequest {
                    consistency: Some(Consistency {
                        requirement: Some(consistency::Requirement::AtLeastAsFresh(
                            kizuna_contract_authz::spicedb::ZedToken { token },
                        )),
                    }),
                    resource: Some(object(tuple::CHANNEL, "secret")),
                    permission: ChannelPermission::View.name().to_owned(),
                    subject: Some(subject(tuple::USER, "lina", "")),
                    ..Default::default()
                })
                .await
                .expect("check");
            r.into_inner().permissionship == Permissionship::HasPermission as i32
        }
    };
    // The latest cached revision may be from before the write: wait until
    // it counts (so an answer from before the end is cached), then keep
    // asking past the end.
    let mut seen = None;
    while now_ms() < end - 1_000 {
        if views().await {
            seen = Some(now_ms());
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    seen.expect("the share counts before its end");
    let mut stopped = None;
    while now_ms() < end + 15_000 {
        let allowed = views().await;
        if !allowed {
            stopped = Some(now_ms() - end);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let after = stopped.expect("it stops counting within 15 s of its end");
    assert!(
        after < 1_000,
        "within END_MARGIN (1 s) of its end: {after} ms"
    );
}
