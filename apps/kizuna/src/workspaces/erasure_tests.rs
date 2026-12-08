//! "Delete my account" (slice 14.2) end to end against a real PostgreSQL
//! and SpiceDB, files and the search index in memory: the words, the
//! grace period and its Undo, the erasure, search forgetting them, and
//! the done-check: what they wrote stays unreadable even after a restore
//! of a database copy taken before the erasure.

use std::collections::HashSet;
use std::sync::Arc;

use bytes::Bytes;
use kizuna_contract_compliance::{CONFIRM_WORDS, DataRequestStatus, GRACE_DAYS};
use kizuna_contract_conversation as conv;
use kizuna_contract_messaging::{self as contract, search};
use kizuna_module_crypto::{KeyCacheConfig, Keys};
use kizuna_module_identity::FakeDirectory;
use uuid::Uuid;

use super::super::erasure_ledger::{
    SubjectKey, object_of, replay_erasures, replay_from_dir, subject_ref,
};
use super::super::files::tests::Team;
use super::super::indexing::Indexer;
use super::super::tests::relay_all;
use super::super::{Error, Workspaces};
use crate::events::{Delivered, Handler as _};
use crate::mail::{FakeMailer, Links, Mail};
use crate::search::memory::Memory;

/// Feeds the indexer every messaging event in the outbox not fed yet.
async fn index_all(t: &Team, indexer: &Indexer, fed: &mut HashSet<Uuid>) {
    let rows: Vec<(Uuid, String, Vec<u8>)> =
        sqlx::query_as("SELECT id, subject, payload FROM infra.outbox ORDER BY created_at, id")
            .fetch_all(&t.world.pool)
            .await
            .unwrap();
    for (id, subject, payload) in rows {
        if subject.starts_with("evt.messaging.") && fed.insert(id) {
            let event = Delivered {
                subject,
                payload: Bytes::from(payload),
            };
            indexer.handle(&event).await.unwrap();
        }
    }
}

async fn found(w: &Workspaces, who: Uuid, query: &str) -> usize {
    w.search_messages(
        who,
        &search::SearchMessages {
            query: query.into(),
            ..search::SearchMessages::default()
        },
    )
    .await
    .unwrap()
    .hits
    .len()
}

async fn page(w: &Workspaces, who: Uuid, channel: &[u8]) -> Vec<contract::ChatMessage> {
    w.fetch_history(
        who,
        &contract::FetchHistory {
            channel_id: channel.to_vec(),
            ..contract::FetchHistory::default()
        },
    )
    .await
    .unwrap()
    .messages
}

async fn send(w: &Workspaces, who: Uuid, channel: &[u8], text: &str, files: &[Vec<u8>]) -> Vec<u8> {
    w.send_message(
        who,
        &contract::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
            attachment_ids: files.to_vec(),
            ..contract::SendMessage::default()
        },
    )
    .await
    .unwrap()
    .message
    .id
}

/// Whether each of `ids` in `channel` is unreadable to `who`.
async fn unreadable(w: &Workspaces, who: Uuid, channel: &[u8], ids: &[&Vec<u8>]) -> Vec<bool> {
    let seen = page(w, who, channel).await;
    ids.iter()
        .map(|id| {
            let m = seen.iter().find(|m| &&m.id == id).expect("in the page");
            m.unreadable && m.body.is_none()
        })
        .collect()
}

/// The grace period is over (as if 30 days had passed).
async fn grace_over(t: &Team, id: Uuid) {
    sqlx::query(
        "UPDATE compliance.dsr_requests SET grace_ends_at = now() - interval '1 second' WHERE id = $1",
    )
    .bind(id)
    .execute(&t.world.pool)
    .await
    .unwrap();
}

async fn count(t: &Team, sql: &str, who: Uuid) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .bind(who)
        .fetch_one(&t.world.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn deleting_my_account_waits_out_its_grace_then_erases_me_for_good() {
    let blobs = kizuna_module_media::Blobs::in_memory();
    let Some(t) = Team::with_blobs(2, blobs.clone()).await else {
        return;
    };
    relay_all(&t.access).await;
    let index = Arc::new(Memory::default());
    let mailer = Arc::new(FakeMailer::default());
    let mail = Mail {
        mailer: mailer.clone(),
        links: Links::new("https://kizuna.example.org", &[1; 32]),
    };
    let w =
        t.w.clone()
            .with_search(Some(index.clone()))
            .with_mail(Some(mail))
            .with_subject_key(Some(SubjectKey::new(&[9; 32])));
    let indexer = Indexer::new(w.clone(), index.clone());
    let idp = Arc::new(FakeDirectory::default());
    idp.set_email("bo", "bo@example.org");
    w.identity.recheck_with(idp.clone());
    let mut fed = HashSet::new();

    // What Bo has: a message with a file, a DM, and Ada's words beside.
    let begun = t.begin(t.bo, "plan.txt", 12).await.unwrap();
    let file = t.put(&begun, b"the plan 123", 1000).await.unwrap();
    let bos = send(
        &w,
        t.bo,
        &t.general,
        "quarterly secret plan",
        std::slice::from_ref(&file.id),
    )
    .await;
    let adas = send(&w, t.ada, &t.general, "quarterly review by ada", &[]).await;
    let dm = w
        .open_dm(
            t.bo,
            &conv::OpenDm {
                principal_ids: vec![t.ada.as_bytes().to_vec()],
            },
        )
        .await
        .unwrap();
    relay_all(&t.access).await;
    let private = send(&w, t.bo, &dm.channel_id, "a private quarterly word", &[]).await;
    index_all(&t, &indexer, &mut fed).await;
    assert_eq!(found(&w, t.ada, "quarterly").await, 3);

    // The words, or nothing happens.
    assert!(matches!(
        w.request_account_erasure(t.bo, "delete my acount").await,
        Err(Error::Invalid(_))
    ));
    let asked = w
        .request_account_erasure(t.bo, &format!(" {} ", CONFIRM_WORDS.to_uppercase()))
        .await
        .unwrap();
    assert_eq!(asked.status(), DataRequestStatus::Scheduled);
    let grace_ms = asked.grace_ends_at_ms - asked.requested_at_ms;
    assert!((grace_ms - GRACE_DAYS * 86_400_000).abs() < 60_000);
    let again = w
        .request_account_erasure(t.bo, CONFIRM_WORDS)
        .await
        .unwrap();
    assert_eq!(again.id, asked.id);
    let first = Uuid::from_slice(&asked.id).unwrap();
    // Its job waits for the end of the grace period.
    let waits: bool = sqlx::query_scalar(
        "SELECT run_at > now() + interval '29 days' FROM jobs.jobs
         WHERE kind = 'compliance.erase_account' AND state = 'available'",
    )
    .fetch_one(&t.world.pool)
    .await
    .unwrap();
    assert!(waits);
    // Not due: the job does nothing.
    assert!(w.run_erasure(first, false).await.unwrap().is_none());

    // Undo, twice: the same answer; the job is cancelled with it.
    let undone = w.cancel_account_erasure(t.bo).await.unwrap();
    assert_eq!(undone.status(), DataRequestStatus::Cancelled);
    let undone_again = w.cancel_account_erasure(t.bo).await.unwrap();
    assert_eq!(undone_again.id, undone.id);
    assert_eq!(
        count(
            &t,
            "SELECT count(*) FROM jobs.jobs WHERE kind = 'compliance.erase_account'
             AND state = 'available' AND $1::uuid IS NOT NULL",
            t.bo
        )
        .await,
        0
    );
    grace_over(&t, first).await;
    assert!(w.run_erasure(first, false).await.unwrap().is_none());
    assert!(matches!(
        w.cancel_account_erasure(t.ada).await,
        Err(Error::NotFound(_))
    ));

    // Asked again; the grace period passes.
    let asked = w
        .request_account_erasure(t.bo, CONFIRM_WORDS)
        .await
        .unwrap();
    let id = Uuid::from_slice(&asked.id).unwrap();
    assert_ne!(id, first);
    grace_over(&t, id).await;
    let keys_before: Vec<(Uuid, Vec<u8>, bool)> = sqlx::query_as(
        "SELECT id, wrapped_dek, active FROM crypto.data_keys WHERE principal_id = $1",
    )
    .bind(t.bo)
    .fetch_all(&t.world.pool)
    .await
    .unwrap();
    assert!(keys_before.len() >= 2, "a workspace key and a personal key");
    let key_ids: Vec<Uuid> = keys_before.iter().map(|k| k.0).collect();

    // The job carries it out; a repeat does nothing.
    let erased = w.run_erasure(id, false).await.unwrap().unwrap();
    assert_eq!(erased.principal, t.bo);
    assert_eq!(erased.keys_destroyed, keys_before.len());
    assert_eq!(erased.files_deleted, 1);
    assert_eq!((erased.workspaces_left, erased.workspaces_kept), (1, 0));
    assert_eq!(erased.idp_account, "deleted");
    assert_eq!(idp.deleted(), ["bo"]);
    // Told, at the address asked for before the account went; no link.
    assert_eq!(erased.notice, "sent");
    let sent = mailer.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "bo@example.org");
    assert_eq!(sent[0].subject, "Your Kizuna account was deleted");
    assert!(sent[0].text.contains("nobody can read them"));
    assert_eq!(sent[0].unsubscribe, None);
    assert!(w.run_erasure(id, false).await.unwrap().is_none());
    assert_eq!(mailer.sent().len(), 1, "told once");
    let done = w.compliance.request(id).await.unwrap().unwrap();
    assert_eq!(done.status, kizuna_module_compliance::Status::Completed);

    // Their keys are tombstones; what they wrote is unreadable to Ada.
    let left: i64 = count(
        &t,
        "SELECT count(*) FROM crypto.data_keys
         WHERE principal_id = $1 AND (wrapped_dek IS NOT NULL OR active)",
        t.bo,
    )
    .await;
    assert_eq!(left, 0);
    assert_eq!(
        unreadable(&w, t.ada, &t.general, &[&bos, &adas]).await,
        [true, false]
    );
    assert_eq!(
        unreadable(&w, t.ada, &dm.channel_id, &[&private]).await,
        [true]
    );
    assert!(t.read(t.ada, &file.id).await.is_err());

    // A "Deleted user" shell: no sign-in, sessions, devices or settings.
    let (status, username): (String, String) =
        sqlx::query_as("SELECT status, username FROM identity.principals WHERE id = $1")
            .bind(t.bo)
            .fetch_one(&t.world.pool)
            .await
            .unwrap();
    assert_eq!(status, "erased");
    assert!(username.starts_with("deleted."));
    let name: String =
        sqlx::query_scalar("SELECT display_name FROM identity.profiles WHERE principal_id = $1")
            .bind(t.bo)
            .fetch_one(&t.world.pool)
            .await
            .unwrap();
    assert_eq!(name, "Deleted user");
    for table in [
        "identity.sessions",
        "identity.devices",
        "identity.external_identities",
        "identity.user_preferences",
        "readstate.read_states",
    ] {
        let sql = format!("SELECT count(*) FROM {table} WHERE principal_id = $1");
        assert_eq!(count(&t, &sql, t.bo).await, 0, "{table}");
    }
    let active: i64 = count(
        &t,
        "SELECT count(*) FROM directory.members WHERE principal_id = $1 AND status = 'active'",
        t.bo,
    )
    .await;
    assert_eq!(active, 0);
    let file_left: i64 = count(
        &t,
        "SELECT count(*) FROM media.attachments
         WHERE uploader_id = $1 AND (state <> 'deleted' OR object_key IS NOT NULL)",
        t.bo,
    )
    .await;
    assert_eq!(file_left, 0);

    // Search forgets them through the event path; Ada's words stay.
    index_all(&t, &indexer, &mut fed).await;
    assert_eq!(found(&w, t.ada, "quarterly").await, 1);
    assert_eq!(found(&w, t.ada, "secret").await, 0);

    // Audited, with the evidence.
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit.events WHERE actor_id = $1 AND action LIKE 'privacy.%'
         ORDER BY occurred_at, id",
    )
    .bind(t.bo)
    .fetch_all(&t.world.pool)
    .await
    .unwrap();
    assert_eq!(
        actions,
        [
            "privacy.erasure_requested",
            "privacy.erasure_cancelled",
            "privacy.erasure_requested",
            "privacy.account_erased"
        ]
    );

    // The ledger: in Postgres and copied to object storage, naming Bo by
    // a keyed hash only.
    let entry = w.compliance.ledger_entry(id).await.unwrap().unwrap();
    let keyed = subject_ref(Some(&SubjectKey::new(&[9; 32])), t.bo);
    assert_eq!(entry.subject_ref, keyed.0);
    assert_eq!(entry.subject_form, "hmac-sha256");
    let mut listed = entry.key_ids.clone();
    listed.sort();
    let mut expected = key_ids.clone();
    expected.sort();
    assert_eq!(listed, expected);
    assert!(blobs.get_small(&object_of(id)).await.is_ok());

    // The done-check: a database copy from before the erasure is restored
    // (its keys back, its ledger without the entry)…
    restore_before(&t.world.pool, &keys_before, id).await;
    let fresh = || {
        Keys::new(
            t.world.pool.clone(),
            t.kek.clone(),
            KeyCacheConfig::default(),
        )
    };
    assert_eq!(
        fresh().load(&key_ids).await.unwrap().len(),
        key_ids.len(),
        "the restored copy could open them again"
    );
    // …and `kizuna migrate` replays the ledger from object storage:
    let replayed = replay_erasures(&t.world.pool, Some(&blobs)).await.unwrap();
    assert_eq!(replayed.destroyed, key_ids.len());
    assert_eq!(replayed.restored, 1);
    assert!(fresh().load(&key_ids).await.unwrap().is_empty());
    let reader = t.w.clone().with_keys(Some(fresh()));
    assert_eq!(
        unreadable(&reader, t.ada, &t.general, &[&bos, &adas]).await,
        [true, false]
    );
    assert!(w.compliance.ledger_entry(id).await.unwrap().is_some());
    // Replaying again changes nothing.
    let again = replay_erasures(&t.world.pool, Some(&blobs)).await.unwrap();
    assert_eq!((again.destroyed, again.restored, again.copied), (0, 0, 0));

    // The restore drill: the same restore, with the bucket lost and its
    // copies fetched into a directory (`kizuna migrate --ledger-dir`).
    restore_before(&t.world.pool, &keys_before, id).await;
    assert_eq!(fresh().load(&key_ids).await.unwrap().len(), key_ids.len());
    let dir = std::env::temp_dir().join(format!("kizuna-ledger-{}", Uuid::new_v4()));
    let nested = dir.join("erasure-ledger");
    std::fs::create_dir_all(&nested).unwrap();
    let copy = blobs.get_small(&object_of(id)).await.unwrap();
    std::fs::write(nested.join(format!("{id}.json")), &copy).unwrap();
    std::fs::write(dir.join("README.txt"), b"not an entry").unwrap();
    let from_dir = replay_from_dir(&t.world.pool, &dir).await;
    // A file that isn't an entry fails the replay, as a bad copy does.
    std::fs::write(dir.join("broken.json"), b"{}").unwrap();
    let broken = replay_from_dir(&t.world.pool, &dir).await;
    std::fs::remove_dir_all(&dir).unwrap();
    let from_dir = from_dir.unwrap();
    assert_eq!(
        (
            from_dir.entries,
            from_dir.destroyed,
            from_dir.restored,
            from_dir.copied
        ),
        (1, key_ids.len(), 1, 0)
    );
    assert!(fresh().load(&key_ids).await.unwrap().is_empty());
    assert!(w.compliance.ledger_entry(id).await.unwrap().is_some());
    assert!(broken.unwrap_err().contains("isn't a ledger entry"));
}

/// Puts a database copy from before erasure `ledger_id` back: its keys
/// as they were, its ledger without the entry.
async fn restore_before(pool: &sqlx::PgPool, keys: &[(Uuid, Vec<u8>, bool)], ledger_id: Uuid) {
    for (key, wrapped, was_active) in keys {
        sqlx::query(
            "UPDATE crypto.data_keys SET wrapped_dek = $2, destroyed_at = NULL, active = $3
             WHERE id = $1",
        )
        .bind(key)
        .bind(wrapped)
        .bind(was_active)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query("DELETE FROM compliance.erasure_ledger WHERE id = $1")
        .bind(ledger_id)
        .execute(pool)
        .await
        .unwrap();
}

/// The owner of a workspace keeps it, as a "Deleted user", and an identity
/// server that refuses to delete accounts doesn't stop the erasure.
#[tokio::test]
async fn an_owner_is_erased_and_their_workspace_kept() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    relay_all(&t.access).await;
    let idp = Arc::new(FakeDirectory::default());
    idp.refuse_deletes(true);
    t.w.identity.recheck_with(idp.clone());
    let before = t.send(t.ada, "before", &[]).await.unwrap().id;
    let asked =
        t.w.request_account_erasure(t.ada, CONFIRM_WORDS)
            .await
            .unwrap();
    let id = Uuid::from_slice(&asked.id).unwrap();
    grace_over(&t, id).await;
    let erased = t.w.run_erasure(id, false).await.unwrap().unwrap();
    assert_eq!((erased.workspaces_left, erased.workspaces_kept), (0, 1));
    assert_eq!(erased.idp_account, "not_allowed");
    assert_eq!(
        erased.notice, "no_mail",
        "no relay: no notice, erased all the same"
    );
    // No subject key: the ledger says its hash is the unkeyed one.
    let entry = t.w.compliance.ledger_entry(id).await.unwrap().unwrap();
    assert_eq!(entry.subject_form, "sha256");
    assert_eq!(entry.subject_ref, subject_ref(None, t.ada).0);
    assert!(idp.deleted().is_empty());
    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM directory.workspaces WHERE id = $1")
        .bind(Uuid::from_slice(&t.workspace).unwrap())
        .fetch_one(&t.world.pool)
        .await
        .unwrap();
    assert_eq!(owner, t.ada);
    // Bo still reads the channel; Ada's words are unreadable.
    assert_eq!(unreadable(&t.w, t.bo, &t.general, &[&before]).await, [true]);
}
