//! An account erasure and the workspaces the person owns (follow-up of
//! 14.2; owner decision 2026-12-08) against a real PostgreSQL and SpiceDB:
//! refused while they own one someone else is in, naming it; stopped when
//! it comes to run if they own one again; and the ones they are alone in
//! deleted with them.

use std::sync::Arc;

use kizuna_contract_compliance::{CONFIRM_WORDS, DataRequestStatus, owner_first};
use kizuna_contract_directory::{self as directory, Kind};
use kizuna_module_identity::FakeDirectory;
use uuid::Uuid;

use super::super::erasure_ledger::subject_ref;
use super::super::files::tests::Team;
use super::super::tests::{join, relay_all};
use super::super::{ErasureRun, Error};
use super::tests::{count, grace_over};

fn id(raw: &[u8]) -> Uuid {
    Uuid::from_slice(raw).unwrap()
}

async fn deleted(t: &Team, workspace: Uuid) -> bool {
    sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM directory.workspaces WHERE id = $1")
        .bind(workspace)
        .fetch_one(&t.world.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn an_owner_hands_over_first_and_their_own_workspaces_go_with_them() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    relay_all(&t.access).await;
    let idp = Arc::new(FakeDirectory::default());
    idp.refuse_deletes(true);
    t.w.identity.recheck_with(idp.clone());
    let studio = id(&t.workspace);
    let sketches = t.w.create(t.ada, "Sketches", Kind::Team).await.unwrap();

    // Ada owns Studio, which Bo is in: refused, naming it (not Sketches,
    // where she is alone).
    assert_eq!(
        t.w.request_account_erasure(t.ada, CONFIRM_WORDS).await,
        Err(Error::Invalid(owner_first(&["Studio"])))
    );

    // Bo leaves: she may ask.
    let leave = directory::LeaveWorkspace {
        workspace_id: t.workspace.clone(),
    };
    t.w.leave(t.bo, &leave).await.unwrap();
    let asked =
        t.w.request_account_erasure(t.ada, CONFIRM_WORDS)
            .await
            .unwrap();
    let first = id(&asked.id);

    // In the grace period Bo joins again: when it runs, it is stopped.
    let made = directory::Workspace {
        id: t.workspace.clone(),
        owner_id: t.ada.as_bytes().to_vec(),
        ..directory::Workspace::default()
    };
    join(&t.w, &t.access, &made, &[t.bo]).await;
    grace_over(&t, first).await;
    let Some(ErasureRun::Refused {
        principal,
        request,
        workspaces,
    }) = t.w.run_erasure(first, false).await.unwrap()
    else {
        panic!("refused");
    };
    assert_eq!((principal, workspaces), (t.ada, vec!["Studio".to_owned()]));
    assert_eq!(request.status(), DataRequestStatus::Failed);
    assert!(
        t.w.run_erasure(first, false).await.unwrap().is_none(),
        "once"
    );
    let status: String = sqlx::query_scalar("SELECT status FROM identity.principals WHERE id = $1")
        .bind(t.ada)
        .fetch_one(&t.world.pool)
        .await
        .unwrap();
    assert_eq!(status, "active", "nothing erased");
    assert!(!deleted(&t, id(&sketches.id)).await);
    let refused = count(
        &t,
        "SELECT count(*) FROM audit.events
         WHERE actor_id = $1 AND action = 'privacy.erasure_refused'",
        t.ada,
    )
    .await;
    assert_eq!(refused, 1);

    // Bo leaves again; asked again, it runs: Studio and Sketches, where
    // she is alone now, are deleted with her.
    t.w.leave(t.bo, &leave).await.unwrap();
    let asked =
        t.w.request_account_erasure(t.ada, CONFIRM_WORDS)
            .await
            .unwrap();
    let id2 = id(&asked.id);
    assert_ne!(id2, first);
    grace_over(&t, id2).await;
    let Some(ErasureRun::Erased(erased)) = t.w.run_erasure(id2, false).await.unwrap() else {
        panic!("erased");
    };
    assert_eq!(
        (
            erased.workspaces_left,
            erased.workspaces_deleted,
            erased.workspaces_kept
        ),
        (0, 2, 0)
    );
    assert!(deleted(&t, studio).await && deleted(&t, id(&sketches.id)).await);
    assert_eq!(t.w.directory.owned(t.ada).await.unwrap(), 0);
    assert!(
        t.w.directory
            .membership(studio, t.ada)
            .await
            .unwrap()
            .is_none()
    );
    // An identity server that refuses to delete accounts doesn't stop it;
    // no relay: no notice, erased all the same.
    assert_eq!(erased.idp_account, "not_allowed");
    assert!(idp.deleted().is_empty());
    assert_eq!(erased.notice, "no_mail");
    // No subject key: the ledger says its hash is the unkeyed one.
    let entry = t.w.compliance.ledger_entry(id2).await.unwrap().unwrap();
    assert_eq!(entry.subject_form, "sha256");
    assert_eq!(entry.subject_ref, subject_ref(None, t.ada).0);
}
