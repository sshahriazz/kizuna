//! The invite dialog's state (S12): the link (reused, made, made again
//! with other choices, revoked) and the people search (results, choosing,
//! sending and the summary).

use kizuna_client_core::backend::{
    ApiError, BackendError, DirectoryReply, ErrorCode, IdentityReply, Invite, InvitesSent,
    PersonFound, PersonId, Profile, WorkspaceKind,
};
use kizuna_client_engine::{DirectoryIntent, IdentityIntent};

use super::*;
use crate::workspaces::invite_link::{self, Ask, InviteLink, detail, lasts, works};
use crate::workspaces::invite_people::{self, Answered, InvitePeople, summary};

const SERVER: &str = "https://chat.example.org";
/// The tests' wall clock (Unix ms).
const NOW_MS: i64 = 1_000_000_000;
const DAY_MS: i64 = 86_400_000;

fn me() -> PersonId {
    id("me")
}

fn invite(code: &str, by: &str, created_at_ms: i64) -> Invite {
    Invite {
        code: code.into(),
        workspace_id: ws(),
        created_by: id(by),
        created_by_name: by.into(),
        uses: 4,
        max_uses: Some(25),
        expires_at_ms: Some(NOW_MS + 6 * DAY_MS),
        created_at_ms,
        revoked: false,
    }
}

fn directory(reply: DirectoryReply) -> Result<Reply, BackendError> {
    Ok(Reply::Directory(reply))
}

/// `link` asked `ask` and sent it as command `id`.
fn ask(link: &mut InviteLink, ask: Ask, id: CommandId) -> Intent {
    let intent = link.intent(ask).expect("something to send");
    link.sent(ask, &Outcome::Sent(id));
    intent
}

#[test]
fn opening_reuses_your_newest_working_link() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(view.status, invite_link::LOADING);
    assert_eq!((view.expiry, view.uses), (3, 4), "a team: 7 days, 25 uses");
    assert_eq!(view.create, None, "not before the links are looked at");
    assert_eq!(
        ask(&mut link, Ask::Fetch, 1),
        Intent::FetchInvites { workspace: ws() }
    );
    assert!(link.waits_for(1));
    let mut revoked = invite("REVOKEDXXXXX", "me", 30);
    revoked.revoked = true;
    let mut used_up = invite("USEDUPXXXXXX", "me", 20);
    used_up.uses = 25;
    let list = vec![
        invite("OLDERXXXXXXX", "me", 10),
        invite("NEWERXXXXXXX", "me", 15),
        invite("THEIRSXXXXXX", "someone", 40),
        revoked,
        used_up,
    ];
    assert!(link.answered(1, &directory(DirectoryReply::Invites(list)), NOW_MS));
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(
        view.value.as_deref(),
        Some("https://chat.example.org/invite/NEWE-RXXX-XXXX")
    );
    assert_eq!(view.label, invite_link::LINK);
    assert_eq!(
        view.detail.as_deref(),
        Some("Expires in 6 days · 4 / 25 uses")
    );
    assert_eq!(view.status, invite_link::ANYONE);
    assert_eq!(view.create, None, "reused as it is");
    assert!(view.can_revoke && view.busy.is_empty());
    // In the simulation there's no server address: the code alone.
    let simulated = link.view(None, NOW_MS);
    assert_eq!(simulated.value.as_deref(), Some("NEWE-RXXX-XXXX"));
    assert_eq!(simulated.label, invite_link::CODE);
}

#[test]
fn with_no_link_create_makes_one_with_the_choices_shown() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Community, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    link.answered(1, &directory(DirectoryReply::Invites(Vec::new())), NOW_MS);
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(view.value, None);
    assert_eq!(view.create, Some(invite_link::CREATE));
    assert_eq!(
        view.status,
        "Create the link, then share it. It expires after 7 days."
    );
    link.choose_expiry(4);
    link.choose_uses(2);
    let sent = ask(&mut link, Ask::Create, 2);
    assert_eq!(
        sent,
        Intent::CreateInvite {
            workspace: ws(),
            expires_in_s: 0,
            max_uses: 5
        }
    );
    assert_eq!(link.view(Some(SERVER), NOW_MS).busy, [Ask::Create]);
    let made = invite("MADEXXXXXXXX", "me", 50);
    link.answered(2, &directory(DirectoryReply::Invite(made)), NOW_MS);
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(view.create, None, "the link has the choices shown");
    // Other choices: a new link to use them.
    link.choose_uses(0);
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(view.create, Some(invite_link::CREATE_NEW));
    assert_eq!(
        view.status,
        "Create a new link to use these choices. It never expires and has no use limit."
    );
    // Out-of-range choices are ignored.
    link.choose_expiry(99);
    assert_eq!(link.view(None, NOW_MS).expiry, 4);
}

#[test]
fn revoking_asks_first_then_the_link_is_gone() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    let mine = invite("MINEXXXXXXXX", "me", 10);
    link.answered(
        1,
        &directory(DirectoryReply::Invites(vec![mine.clone()])),
        NOW_MS,
    );
    link.confirm_revoke(true);
    let view = link.view(Some(SERVER), NOW_MS);
    assert!(view.confirming);
    assert_eq!(view.status, invite_link::REVOKE_QUESTION);
    link.confirm_revoke(false);
    assert!(!link.view(Some(SERVER), NOW_MS).confirming, "kept");
    link.confirm_revoke(true);
    let sent = ask(&mut link, Ask::Revoke, 2);
    assert_eq!(
        sent,
        Intent::RevokeInvite {
            workspace: ws(),
            code: "MINEXXXXXXXX".into()
        }
    );
    let view = link.view(Some(SERVER), NOW_MS);
    assert!(view.confirming, "the question stays while revoking");
    assert_eq!(view.busy, [Ask::Revoke]);
    assert_eq!(
        link.intent(Ask::Revoke),
        None,
        "not again while on its way: the first answer would be lost"
    );
    let mut gone = mine;
    gone.revoked = true;
    link.answered(2, &directory(DirectoryReply::Invite(gone)), NOW_MS);
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(view.value, None);
    assert_eq!(view.status, invite_link::REVOKED);
    assert_eq!(view.create, Some(invite_link::CREATE));
    assert!(!view.can_revoke && !view.confirming);
    assert_eq!(link.intent(Ask::Revoke), None, "nothing to revoke");
}

#[test]
fn a_revoke_that_fails_drops_the_question_and_says_so() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    let mine = invite("MINEXXXXXXXX", "me", 10);
    link.answered(1, &directory(DirectoryReply::Invites(vec![mine])), NOW_MS);
    link.confirm_revoke(true);
    ask(&mut link, Ask::Revoke, 2);
    let busy = ApiError::new(ErrorCode::Unavailable, "The server is busy.");
    link.answered(2, &Err(busy.into()), NOW_MS);
    let view = link.view(Some(SERVER), NOW_MS);
    assert!(!view.confirming && view.busy.is_empty());
    assert_eq!(view.failure.map(|(asked, _)| asked), Some(Ask::Revoke));
    assert!(view.can_revoke, "the link still works");
    assert!(
        link.intent(Ask::Revoke).is_some(),
        "Try again can ask again"
    );
}

#[test]
fn a_reused_link_shows_its_own_choices() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    let mut never = invite("NEVERXXXXXXX", "me", 10);
    never.expires_at_ms = None;
    never.max_uses = None;
    link.answered(1, &directory(DirectoryReply::Invites(vec![never])), NOW_MS);
    let view = link.view(Some(SERVER), NOW_MS);
    assert_eq!(
        (view.expiry, view.uses),
        (4, 0),
        "Never and No limit, not the team's defaults"
    );
    assert_eq!(view.create, None);
    assert_eq!(view.status, invite_link::ANYONE);
    // A day's link with 5 uses, made a little before.
    let mut day = invite("DAYXXXXXXXXX", "me", NOW_MS - 1_000);
    day.expires_at_ms = Some(NOW_MS - 1_000 + DAY_MS);
    day.max_uses = Some(5);
    let mut other = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut other, Ask::Fetch, 1);
    other.answered(1, &directory(DirectoryReply::Invites(vec![day])), NOW_MS);
    let view = other.view(Some(SERVER), NOW_MS);
    assert_eq!(
        (
            invite_link::expiry_options()[view.expiry].as_str(),
            invite_link::uses_options()[view.uses].as_str()
        ),
        ("1 day", "5 uses")
    );
}

#[test]
fn a_link_that_stops_working_while_open_counts_as_none() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    let mine = invite("MINEXXXXXXXX", "me", 10);
    let ends = mine.expires_at_ms.expect("it expires");
    link.answered(1, &directory(DirectoryReply::Invites(vec![mine])), NOW_MS);
    assert!(link.view(Some(SERVER), NOW_MS).value.is_some());
    let view = link.view(Some(SERVER), ends);
    assert_eq!(view.value, None);
    assert_eq!(view.detail, None);
    assert_eq!(view.create, Some(invite_link::CREATE));
    assert!(!view.can_revoke);
}

#[test]
fn a_failure_says_so_and_whether_try_again_helps() {
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    let busy = ApiError::new(ErrorCode::Unavailable, "The server is busy.");
    assert!(
        !link.answered(9, &Err(busy.clone().into()), NOW_MS),
        "not its command"
    );
    link.answered(1, &Err(busy.into()), NOW_MS);
    let view = link.view(Some(SERVER), NOW_MS);
    let (asked, failure) = view.failure.expect("it failed");
    assert_eq!(asked, Ask::Fetch);
    assert_eq!(failure.text, "The server is busy.");
    assert!(failure.retry);
    assert_eq!(view.status, "", "the failure speaks for itself");
    let not_yours = ApiError::new(
        ErrorCode::Forbidden,
        "You can't manage invites in this workspace.",
    );
    ask(&mut link, Ask::Fetch, 2);
    assert!(
        link.view(None, NOW_MS).failure.is_none(),
        "cleared when asked again"
    );
    link.answered(2, &Err(not_yours.into()), NOW_MS);
    let (_, failure) = link.view(None, NOW_MS).failure.expect("refused");
    assert!(!failure.retry);
}

#[test]
fn the_links_words() {
    assert_eq!(
        lasts(604_800, 25),
        "It expires after 7 days or 25 uses, whichever comes first."
    );
    assert_eq!(lasts(0, 1), "It never expires and stops after 1 use.");
    assert_eq!(lasts(3_600, 0), "It expires after 1 hour.");
    let mut never = invite("NEVERXXXXXXX", "me", 1);
    never.expires_at_ms = None;
    never.max_uses = None;
    assert_eq!(detail(&never, NOW_MS), "Never expires · 4 / ∞ uses");
    let mut old = invite("OLDXXXXXXXXX", "me", 1);
    old.expires_at_ms = Some(NOW_MS - 1);
    assert_eq!(detail(&old, NOW_MS), "Expired · 4 / 25 uses");
    assert!(!works(&old, NOW_MS) && works(&never, NOW_MS));
    assert_eq!(invite_link::expiry_options()[3], "7 days");
    assert_eq!(invite_link::uses_options()[0], "No limit");
}

fn found(name: &str, member: bool, invited: bool) -> PersonFound {
    PersonFound {
        profile: Profile::new(id(name), name, name),
        member,
        invited,
    }
}

#[test]
fn the_search_lists_people_and_only_the_latest_answer_counts() {
    let mut people = InvitePeople::new(ws());
    assert_eq!(people.search("a"), None, "too short: nothing, quietly");
    assert!(people.error.is_none());
    let long = "x".repeat(65);
    assert_eq!(people.search(&long), None);
    assert_eq!(
        people.error.as_ref().map(|e| e.text.as_str()),
        Some(invite_people::QUERY_RULE)
    );
    assert_eq!(
        people.search(" @mei "),
        Some(Intent::Identity(IdentityIntent::SearchPeople {
            query: "mei".into(),
            workspace: Some(ws()),
            limit: invite_people::LIMIT,
        }))
    );
    people.sent_search(&Outcome::Sent(1));
    assert!(people.is_searching());
    people.search("@meil");
    people.sent_search(&Outcome::Sent(2));
    let old = Ok(Reply::Identity(IdentityReply::People(vec![found(
        "old", false, false,
    )])));
    assert_eq!(people.answered(1, &old), None, "an older search's answer");
    let answer = vec![
        found("mei", false, false),
        found("meili", true, false),
        found("meiko", false, true),
    ];
    let answer = Ok(Reply::Identity(IdentityReply::People(answer)));
    assert_eq!(people.answered(2, &answer), Some(Answered::Results));
    let details: Vec<_> = people.results().iter().map(|f| f.detail.as_str()).collect();
    assert_eq!(
        details,
        [
            "@mei",
            "@meili · Already a member",
            "@meiko · Invited already"
        ]
    );
    assert!(!people.choose(1) && !people.choose(2), "can't be chosen");
    assert!(people.choose(0));
    assert!(!people.choose(0), "chosen once");
    assert_eq!(people.chosen(), [(id("mei"), "mei".to_owned())]);
    people.remove(id("mei"));
    assert!(people.chosen().is_empty());
    let none = Ok(Reply::Identity(IdentityReply::People(Vec::new())));
    people.search("zz");
    people.sent_search(&Outcome::Sent(3));
    people.answered(3, &none);
    assert!(people.found_nobody());
}

#[test]
fn a_search_on_its_way_says_searching_then_still_looking() {
    let mut people = InvitePeople::new(ws());
    assert_eq!(people.search_status(), None);
    people.went_slow();
    assert_eq!(
        people.search_status(),
        None,
        "nothing on its way: nothing slow"
    );
    people.search("mei");
    people.sent_search(&Outcome::Sent(1));
    assert_eq!(people.search_status(), Some(invite_people::SEARCHING));
    people.went_slow();
    assert_eq!(people.search_status(), Some(invite_people::STILL_LOOKING));
    // A new query starts over.
    people.search("meil");
    people.sent_search(&Outcome::Sent(2));
    assert_eq!(people.search_status(), Some(invite_people::SEARCHING));
    let none = Ok(Reply::Identity(IdentityReply::People(Vec::new())));
    people.answered(2, &none);
    assert_eq!(people.search_status(), None);
}

#[test]
fn sending_invites_sums_up_the_answer() {
    let mut people = InvitePeople::new(ws());
    assert_eq!(people.send(), None);
    assert_eq!(
        people.error.as_ref().map(|e| e.text.as_str()),
        Some(invite_people::CHOOSE_FIRST)
    );
    people.search("mei");
    people.sent_search(&Outcome::Sent(1));
    let answer = vec![found("mei", false, false), found("bo", false, false)];
    people.answered(1, &Ok(Reply::Identity(IdentityReply::People(answer))));
    people.choose(0);
    people.choose(1);
    assert_eq!(
        people.send(),
        Some(Intent::Directory(DirectoryIntent::InviteMembers {
            workspace: ws(),
            people: vec![id("mei"), id("bo")],
        }))
    );
    people.sent_invites(&Outcome::Sent(2));
    assert!(people.is_sending());
    let sent = InvitesSent {
        invited: vec![id("mei")],
        members: Vec::new(),
        invited_before: vec![id("bo")],
        not_invited: Vec::new(),
    };
    let reply = directory(DirectoryReply::InvitesSent(sent));
    assert_eq!(
        people.answered(2, &reply),
        Some(Answered::Sent("Invite sent. Invited already: bo.".into()))
    );
    assert!(people.chosen().is_empty() && !people.is_sending());
}

#[test]
fn the_summarys_words() {
    let name = |id: PersonId| {
        if id == super::id("ada") {
            "Ada".into()
        } else {
            "Bo".into()
        }
    };
    let all = InvitesSent {
        invited: vec![id("ada"), id("bo")],
        members: Vec::new(),
        invited_before: Vec::new(),
        not_invited: Vec::new(),
    };
    assert_eq!(summary(&all, name), "Invites sent.");
    let none = InvitesSent {
        invited: Vec::new(),
        members: vec![id("ada")],
        invited_before: Vec::new(),
        not_invited: vec![id("bo")],
    };
    assert_eq!(
        summary(&none, name),
        "Already a member: Ada. Couldn't invite: Bo."
    );
}

#[test]
fn asks_on_their_way_together_each_get_their_answer() {
    // G134: a fetch still on its way as Create goes: both answers count.
    let mut link = InviteLink::new(ws(), WorkspaceKind::Team, Some(me()));
    ask(&mut link, Ask::Fetch, 1);
    ask(&mut link, Ask::Create, 2);
    assert!(link.waits_for(1) && link.waits_for(2));
    assert_eq!(
        link.view(Some(SERVER), NOW_MS).busy,
        [Ask::Fetch, Ask::Create]
    );
    assert!(link.intent(Ask::Create).is_none(), "the same ask goes once");
    let made = invite("MADEXXXXXXXX", "me", 50);
    assert!(link.answered(2, &directory(DirectoryReply::Invite(made)), NOW_MS));
    assert_eq!(link.view(Some(SERVER), NOW_MS).busy, [Ask::Fetch]);
    assert!(link.answered(1, &directory(DirectoryReply::Invites(Vec::new())), NOW_MS));
    assert!(!link.waits_for(1) && !link.waits_for(2));
    let shown = link.invite().map(|i| i.code.as_str());
    assert_eq!(
        shown,
        Some("MADEXXXXXXXX"),
        "the late list keeps the link made"
    );
    assert_eq!(link.asked(2), None);
}
