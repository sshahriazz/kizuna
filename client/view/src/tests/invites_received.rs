//! Invites received (G27): the Inbox row's line, each invite's row, the OS notification, and
//! Accept and Decline waiting on the server row by row.

use kizuna_client_core::backend::{
    AlertKind, ApiError, DirectoryReply, ErrorCode, PersonalInvite, WorkspaceKind,
};
use kizuna_client_engine::DirectoryIntent;

use super::workspaces::workspace;
use super::*;
use crate::inbox::invites::{
    self, Act, Answered, InviteActions, InviteRow, NOTICE_BODY, after_decline, declined, notice,
    summary,
};

const NOW_MS: i64 = 1_000_000_000;
const DAY_MS: i64 = 86_400_000;

fn personal(code: &str, workspace: &str, by: &str) -> PersonalInvite {
    PersonalInvite {
        code: code.into(),
        workspace: id(workspace),
        workspace_name: workspace.into(),
        kind: WorkspaceKind::Community,
        member_count: 42,
        icon_colour: None,
        invited_by: id(by),
        invited_by_name: by.into(),
        created_at_ms: NOW_MS - 10,
        expires_at_ms: Some(NOW_MS + 6 * DAY_MS),
    }
}

#[test]
fn the_inbox_row_names_one_invite_or_counts_several() {
    assert_eq!(summary(&[]), None);
    let one = personal("AAAAAAAAAAAA", "Tea Circle", "Mei Chen");
    assert_eq!(
        summary(std::slice::from_ref(&one)).as_deref(),
        Some("Mei Chen invited you to Tea Circle")
    );
    let two = [one, personal("BBBBBBBBBBBB", "Book club", "Ada")];
    assert_eq!(summary(&two).as_deref(), Some("2 invites to workspaces"));
}

#[test]
fn a_row_says_who_invited_you_and_how_long_it_works() {
    let row = InviteRow::of(&personal("AAAAAAAAAAAA", "Tea Circle", "Mei Chen"), NOW_MS);
    assert_eq!(row.workspace, "Tea Circle");
    assert_eq!(row.kind, "Community");
    assert_eq!(row.from, "Invited by Mei Chen");
    assert_eq!(row.facts, "42 members · Expires in 6 days");
    assert_eq!(row.label, "Invite to Tea Circle from Mei Chen");
    let mut forever = personal("AAAAAAAAAAAA", "Tea Circle", "Mei Chen");
    forever.expires_at_ms = None;
    forever.member_count = 1;
    assert_eq!(
        InviteRow::of(&forever, NOW_MS).facts,
        "1 member · Never expires"
    );
}

#[test]
fn an_invite_is_posted_through_the_os_like_an_alert() {
    let invite = personal("AAAAAAAAAAAA", "Tea Circle", "Mei Chen");
    let (alert, notice) = notice(&invite);
    assert_eq!(alert.kind, AlertKind::Invite);
    assert_eq!(alert.channel, None, "no conversation: never focused");
    assert!(!alert.urgent, "do not disturb holds it");
    assert_eq!(notice.tag, "kizuna-invite-AAAAAAAAAAAA");
    assert_eq!(notice.title, "Mei Chen invited you to Tea Circle");
    assert_eq!(notice.body, NOTICE_BODY);
    assert_eq!(notice.target, None, "opening it shows the Inbox");
    assert!(!notice.mark_read && !notice.reply);
}

#[test]
fn accepting_waits_on_its_row_and_opens_the_workspace() {
    let row = InviteRow::of(&personal("AAAAAAAAAAAA", "Tea Circle", "Mei"), NOW_MS);
    let mut acts = InviteActions::default();
    assert_eq!(
        acts.intent(Act::Accept, &row),
        Some(Intent::AcceptInvite {
            code: "AAAAAAAAAAAA".into()
        })
    );
    acts.sent(Act::Accept, &row, &Outcome::Sent(7));
    assert_eq!(acts.busy(&row.code), Some(Act::Accept));
    assert_eq!(
        acts.intent(Act::Decline, &row),
        None,
        "one answer at a time"
    );
    assert_eq!(
        acts.answered(8, &Ok(Reply::Directory(DirectoryReply::MyInvites(vec![])))),
        None
    );
    let tea = workspace("Tea Circle", WorkspaceKind::Community);
    let joined = Ok(Reply::Directory(DirectoryReply::Joined(tea.clone())));
    assert_eq!(
        acts.answered(7, &joined),
        Some(Answered::Joined(tea.id, "Tea Circle".into()))
    );
    assert_eq!(acts.busy(&row.code), None);
}

#[test]
fn an_accept_answered_without_the_join_says_so_beside_its_row() {
    let row = InviteRow::of(&personal("AAAAAAAAAAAA", "Tea Circle", "Mei"), NOW_MS);
    let mut acts = InviteActions::default();
    acts.sent(Act::Accept, &row, &Outcome::Sent(5));
    let odd = Ok(Reply::Directory(DirectoryReply::MyInvites(vec![])));
    assert_eq!(acts.answered(5, &odd), Some(Answered::Failed));
    let failure = acts.error(&row.code).expect("said beside the row");
    assert_eq!(failure.text, invites::NOT_JOINED);
    assert!(failure.retry);
}

#[test]
fn after_a_decline_keys_go_to_the_next_card_then_the_one_before() {
    let codes: Vec<String> = ["A", "B", "C"].map(str::to_owned).to_vec();
    assert_eq!(after_decline(&codes, "A").as_deref(), Some("B"));
    assert_eq!(after_decline(&codes, "B").as_deref(), Some("C"));
    assert_eq!(
        after_decline(&codes, "C").as_deref(),
        Some("B"),
        "the last: the one before"
    );
    assert_eq!(after_decline(&codes[..1], "A"), None, "none left: the ×");
    assert_eq!(after_decline(&codes, "Z"), None);
}

#[test]
fn declining_says_so_and_a_failure_stays_beside_its_row() {
    let row = InviteRow::of(&personal("AAAAAAAAAAAA", "Tea Circle", "Mei"), NOW_MS);
    let mut acts = InviteActions::default();
    assert_eq!(
        acts.intent(Act::Decline, &row),
        Some(Intent::Directory(DirectoryIntent::DeclineInvite {
            code: "AAAAAAAAAAAA".into()
        }))
    );
    acts.sent(Act::Decline, &row, &Outcome::Sent(3));
    let busy = ApiError::new(ErrorCode::Unavailable, "The server is busy.");
    assert_eq!(acts.answered(3, &Err(busy.into())), Some(Answered::Failed));
    let failure = acts.error(&row.code).expect("said beside the row");
    assert!(failure.retry && failure.text == "The server is busy.");
    // Trying again clears it.
    acts.sent(Act::Decline, &row, &Outcome::Sent(4));
    assert!(acts.error(&row.code).is_none());
    let left = Ok(Reply::Directory(DirectoryReply::MyInvites(vec![])));
    assert_eq!(
        acts.answered(4, &left),
        Some(Answered::Declined {
            code: "AAAAAAAAAAAA".into(),
            workspace: "Tea Circle".into()
        })
    );
    assert_eq!(declined("Tea Circle"), "Declined the invite to Tea Circle.");
}
