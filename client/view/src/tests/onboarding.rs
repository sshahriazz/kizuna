//! Onboarding (S19): the username form (the checklist, the contract's rule before anything
//! goes, the server's answers), join by invite (reading the code, the preview and its
//! problems, an answer for a code no longer typed, accepting signed in and out, the join's
//! answer, stepping back) and whether the first run is for this person.

use kizuna_client_core::backend::invites::{
    CODE_SHAPE, InviteErrorCode, InvitePreview, Problem as InviteProblem,
};
use kizuna_client_core::backend::{
    ApiError, BackendError, DirectoryReply, ErrorCode as Code, Push, WorkspaceKind, WorkspacePolicy,
};
use kizuna_client_core::invite_preview::PreviewFailure;
use kizuna_client_core::sign_in::{ApiFailure, ErrorCode, Principal};

use super::workspaces::{policy, workspace};
use super::*;
use crate::onboarding::first_run::{Choice, Need};
use crate::onboarding::invite::{self, Accept, InviteCard, JoinInvite, JoinPhase};
use crate::onboarding::username::{self, Answer, UsernameForm, chosen, rules};

const NOW_MS: i64 = 1_000_000_000;
const DAY_MS: i64 = 86_400_000;
const CODE: &str = "8XK2PQ7M4D9R";
const LINK: &str = "https://chat.example.org/invite/8xk2-pq7m-4d9r";

fn ada(confirmed: bool) -> Principal {
    Principal {
        id: "p1".into(),
        username: "ada".into(),
        username_confirmed: confirmed,
        display_name: "Ada".into(),
    }
}

fn refused(code: Option<ErrorCode>, message: &str) -> Result<Principal, ApiFailure> {
    Err(ApiFailure {
        code,
        message: message.into(),
    })
}

#[test]
fn the_checklist_ticks_as_people_type() {
    assert_eq!(chosen("  @ada.l "), "ada.l");
    assert_eq!(
        rules(""),
        [
            (username::RULE_LENGTH, false),
            (username::RULE_CHARACTERS, false)
        ]
    );
    assert_eq!(
        rules("ad"),
        [
            (username::RULE_LENGTH, false),
            (username::RULE_CHARACTERS, true)
        ]
    );
    assert_eq!(
        rules("@Ada"),
        [
            (username::RULE_LENGTH, true),
            (username::RULE_CHARACTERS, false)
        ]
    );
    assert_eq!(
        rules("ada_l.0"),
        [
            (username::RULE_LENGTH, true),
            (username::RULE_CHARACTERS, true)
        ]
    );
    assert!(!rules(&"a".repeat(33))[0].1, "33 is too long");
}

#[test]
fn continue_checks_the_contracts_rule_before_anything_goes() {
    let mut form = UsernameForm::default();
    assert_eq!(form.submit("ad"), None);
    let problem = form.problem().expect("why");
    assert_eq!(problem.text, "Use 3 to 32 characters.");
    assert!(!problem.retry, "beside the field");
    assert!(form.typed(), "typing clears it");
    assert_eq!(form.problem(), None);
    assert_eq!(form.submit("admin"), None, "reserved");
    assert_eq!(
        form.problem().map(|p| p.text.as_str()),
        Some("That name is reserved.")
    );

    assert_eq!(form.submit("@ada"), Some("ada".to_owned()));
    assert!(form.is_saving());
    assert_eq!(form.submit("ada"), None, "one at a time");
    assert_eq!(form.answered(Ok(ada(true))), Answer::Kept(ada(true)));
    assert!(!form.is_saving());
    assert_eq!(username::kept("ada"), "You're @ada.");
}

#[test]
fn the_servers_answers_say_what_to_do() {
    let mut form = UsernameForm::default();
    form.submit("ada");
    let taken = form.answered(refused(
        Some(ErrorCode::UsernameTaken),
        "That username is taken.",
    ));
    assert_eq!(taken, Answer::Refused);
    assert_eq!(
        form.problem().cloned(),
        Some(username::Problem {
            text: "That username is taken.".into(),
            retry: false,
        })
    );

    form.submit("ada");
    let down = form.answered(Err(ApiFailure::unreachable("HTTP 502")));
    assert_eq!(down, Answer::Refused);
    assert!(form.problem().is_some_and(|p| p.retry), "Try again");
    assert!(!form.typed(), "typing leaves a Try again alone");

    form.submit("ada");
    let busy = form.answered(refused(Some(ErrorCode::RateLimited), "Slow down."));
    assert_eq!(busy, Answer::Refused);
    assert!(form.problem().is_some_and(|p| p.retry));

    form.submit("ada");
    let fixed = form.answered(refused(Some(ErrorCode::UsernameFixed), "Fixed."));
    assert_eq!(fixed, Answer::Fixed, "chosen on another device: go on");

    form.submit("ada");
    let gone = form.answered(refused(Some(ErrorCode::Unauthenticated), "No session."));
    let signed_out = Answer::SignedOut {
        notice: username::SIGNED_OUT,
    };
    assert_eq!(gone, signed_out);
    assert_eq!(form.problem(), None, "not a name problem");

    form.submit("ada");
    let stale = form.answered(refused(Some(ErrorCode::InvalidToken), "Bad token."));
    assert_eq!(
        stale, signed_out,
        "a token it no longer takes: signed out too"
    );

    form.submit("ada");
    let off = form.answered(refused(Some(ErrorCode::AccountDisabled), "Suspended."));
    assert_eq!(
        off,
        Answer::SignedOut {
            notice: username::DISABLED
        },
        "its own words"
    );
    assert_eq!(form.problem(), None);
}

fn preview(problem: Option<InviteProblem>) -> InvitePreview {
    InvitePreview {
        code: CODE.into(),
        workspace_name: "Tea Circle".into(),
        workspace_kind: "community".into(),
        member_count: 42,
        inviter: "Mei".into(),
        expires_at_ms: Some(NOW_MS + 6 * DAY_MS),
        problem,
        icon_colour: Some(3),
    }
}

#[test]
fn an_invite_card_says_who_how_many_and_until_when() {
    let card = InviteCard::of(&preview(None), NOW_MS);
    assert_eq!(card.code, CODE);
    assert_eq!(card.shown_code, "8XK2-PQ7M-4D9R");
    assert_eq!(card.workspace, "Tea Circle");
    assert_eq!(card.kind, "Community");
    assert_eq!(card.from, "Invited by Mei");
    assert_eq!(card.facts, "42 members · Invite expires in 6 days");
    assert_eq!(card.icon_colour, Some(3), "the workspace's chosen colour");
    let one = InvitePreview {
        member_count: 1,
        expires_at_ms: None,
        workspace_kind: "team".into(),
        icon_colour: None,
        ..preview(None)
    };
    let card = InviteCard::of(&one, NOW_MS);
    assert_eq!(card.facts, "1 member · Never expires");
    assert_eq!(card.kind, "Team");
    assert_eq!(card.icon_colour, None, "the default colour");
    assert_eq!(invite::shown(&card), "Invite to Tea Circle from Mei.");
}

#[test]
fn a_link_is_read_then_looked_up_once() {
    let mut join = JoinInvite::default();
    assert_eq!(
        JoinInvite::check("8XK2"),
        None,
        "unfinished is fine while typing"
    );
    assert_eq!(join.look_up("8XK2"), None);
    assert_eq!(
        join.error.as_ref().map(|e| (e.text.as_str(), e.invalid)),
        Some((CODE_SHAPE, true))
    );
    assert_eq!(join.look_up(LINK), Some(CODE.to_owned()));
    assert!(join.is_looking_up());
    assert_eq!(join.error, None);
    assert_eq!(join.look_up(LINK), None, "asked once");

    assert!(join.found(CODE, Ok(preview(None)), LINK, NOW_MS));
    assert_eq!(join.phase(), JoinPhase::Preview);
    assert_eq!(
        join.card().map(|c| c.workspace.as_str()),
        Some("Tea Circle")
    );
    assert!(
        !join.found(CODE, Ok(preview(None)), LINK, NOW_MS),
        "not asked"
    );
}

#[test]
fn an_unusable_invite_says_why_beside_the_field() {
    let mut join = JoinInvite::default();
    join.look_up(CODE);
    join.found(
        CODE,
        Ok(preview(Some(InviteProblem::Expired))),
        CODE,
        NOW_MS,
    );
    assert_eq!(join.phase(), JoinPhase::Enter);
    let error = join.error.clone().expect("why");
    assert_eq!(
        error.text,
        "This invite has expired. Ask Mei for a new one."
    );
    assert!(error.invalid);

    join.look_up(CODE);
    let unknown = PreviewFailure {
        code: Some(InviteErrorCode::Unknown),
        message: "There's no invite with that code.".into(),
    };
    join.found(CODE, Err(unknown), CODE, NOW_MS);
    assert!(join.error.as_ref().is_some_and(|e| e.invalid && !e.retry));

    join.look_up(CODE);
    join.found(CODE, Err(PreviewFailure::unreachable()), CODE, NOW_MS);
    assert!(
        join.error.as_ref().is_some_and(|e| e.retry && !e.invalid),
        "the server down: Try again"
    );
    assert_eq!(
        join.look_up(CODE),
        Some(CODE.to_owned()),
        "Try again asks again"
    );
}

#[test]
fn an_answer_for_a_code_no_longer_typed_is_dropped() {
    let mut join = JoinInvite::default();
    join.look_up(CODE);
    assert!(join.found(CODE, Ok(preview(None)), "8XK2-PQ", NOW_MS));
    assert_eq!(join.phase(), JoinPhase::Enter, "typed over meanwhile");
    assert_eq!(join.card(), None);
    assert!(!join.is_looking_up());
}

#[test]
fn accepting_signed_out_asks_for_an_account_first() {
    let mut join = JoinInvite::default();
    assert_eq!(join.accept(false), Accept::Nothing, "nothing to accept yet");
    join.look_up(CODE);
    join.found(CODE, Ok(preview(None)), CODE, NOW_MS);
    assert_eq!(join.accept(false), Accept::NeedsAccount);
    assert_eq!(join.phase(), JoinPhase::Account);
    assert!(join.back(), "Not now: back to the invite");
    assert_eq!(join.phase(), JoinPhase::Preview);
    assert!(join.back());
    assert_eq!(join.phase(), JoinPhase::Enter);
    assert_eq!(join.card(), None);
    assert!(!join.back(), "the host goes back from here");
}

#[test]
fn accepting_signed_in_joins_and_opens_the_workspace() {
    let card = InviteCard::of(&preview(None), NOW_MS);
    let mut join = JoinInvite::with(card);
    assert_eq!(join.phase(), JoinPhase::Preview);
    let Accept::Send(intent) = join.accept(true) else {
        panic!("signed in: it goes");
    };
    assert_eq!(intent, Intent::AcceptInvite { code: CODE.into() });
    join.sent(&Outcome::Sent(7));
    assert!(join.is_joining() && join.waits_for(7));
    assert_eq!(join.accept(true), Accept::Nothing, "one at a time");
    assert!(join.back(), "Not now waits while joining");
    assert_eq!(join.phase(), JoinPhase::Preview);

    let expired = ApiError::new(Code::NotFound, "There's no invite with that code.");
    let failed: Result<Reply, BackendError> = Err(BackendError::Api(expired));
    assert_eq!(join.answered(7, &failed), None);
    assert!(join.error.is_some(), "the failure shows");
    assert!(!join.is_joining());

    let Accept::Send(_) = join.accept(true) else {
        panic!("again");
    };
    join.sent(&Outcome::Sent(8));
    let tea = workspace("tea", WorkspaceKind::Community);
    let joined = Ok(Reply::Directory(DirectoryReply::Joined(tea)));
    assert_eq!(
        join.answered(8, &joined),
        Some((id("tea"), "tea".to_owned()))
    );
    assert_eq!(invite::joining("Tea Circle"), "Joining Tea Circle…");
}

#[test]
fn leaving_a_refused_invite_takes_one_step() {
    let card = InviteCard::of(&preview(None), NOW_MS);
    let mut join = JoinInvite::with(card);
    let Accept::Send(_) = join.accept(true) else {
        panic!("signed in: it goes");
    };
    join.sent(&Outcome::Sent(7));
    let banned = ApiError::new(Code::Forbidden, "You can't join this workspace.");
    assert_eq!(join.answered(7, &Err(BackendError::Api(banned))), None);
    assert!(join.error.as_ref().is_some_and(|e| !e.retry));
    assert!(!join.back(), "refused: Not now leaves at once (G133)");
    assert_eq!((join.phase(), join.card()), (JoinPhase::Enter, None));
    assert!(join.error.is_none());
}

#[test]
fn an_invite_for_another_server_says_whose_it_is() {
    let mut join = JoinInvite::default();
    join.elsewhere(crate::onboarding::link::elsewhere("a.org", "b.org"));
    let error = join.error.clone().expect("said");
    assert!(
        !error.invalid && !error.retry,
        "under the field, no Try again"
    );
    assert!(error.text.starts_with("This invite is for a.org"));
}

#[test]
fn the_choices_are_create_join_and_discover() {
    let titles: Vec<&str> = Choice::ALL.iter().map(|c| c.title()).collect();
    assert_eq!(
        titles,
        [
            "Create a workspace",
            "Join with an invite",
            "Discover communities"
        ]
    );
    assert!(
        Choice::ALL.iter().all(|c| c.ready()),
        "Discover is live (G73)"
    );
    assert_eq!(Choice::at(1), Choice::Join);
    assert_eq!(Choice::at(9), Choice::Create);
    assert_eq!(Choice::Discover.index(), 2);
}

#[test]
fn the_first_run_is_for_someone_with_no_workspace() {
    let (mut engine, script) = live_engine();
    assert_eq!(Need::of(engine.workspaces()), Need::Unknown, "not in yet");
    let everyone = WorkspacePolicy {
        admins_only: false,
        may_create: true,
    };
    policy(&mut engine, &script, Ok(everyone));
    assert_eq!(Need::of(engine.workspaces()), Need::FirstRun);
    script.say(Event::Pushed(Push::WorkspaceCreated(workspace(
        "tea",
        WorkspaceKind::Team,
    ))));
    engine.poll(now());
    assert_eq!(Need::of(engine.workspaces()), Need::Workspaces);
}
