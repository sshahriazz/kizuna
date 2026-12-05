use std::time::Duration;

use gpui::{Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use kizuna_ui_kit::focus;

use crate::join::{Parsed, parse_invite};
use crate::sign_in::BROWSER_ROUND_TRIP;
use crate::*;

fn open(cx: &mut TestAppContext, step: Step) -> (Entity<Onboarding>, &mut VisualTestContext) {
    cx.update(kizuna_ui_kit::init);
    let (view, cx) = cx.add_window_view(move |window, cx| Onboarding::at(step, window, cx));
    cx.run_until_parked();
    (view, cx)
}

fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| focus::focused_name(window, cx))
        .map_or_else(|| "nothing".into(), |n| n.to_string())
}

fn step(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> Step {
    view.read_with(cx, |v, _| v.step())
}

fn phase(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> SignInPhase {
    view.read_with(cx, |v, _| v.sign_in_phase())
}

fn join_phase(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> JoinPhase {
    view.read_with(cx, |v, _| v.join_phase())
}

fn heard(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.announcement())
        .map(|a| a.to_string())
        .unwrap_or_default()
}

/// Enter / Space click on key-up, so send both halves.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn tab_to(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..30 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        if focused(cx) == name {
            return;
        }
    }
    panic!("never reached {name}");
}

fn wait(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

fn outcome(cx: &mut VisualTestContext, outcome: SignInOutcome) {
    cx.update(|_, cx| set_sign_in_outcome(outcome, cx));
}

fn field_error(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> Option<String> {
    view.read_with(cx, |v, cx| {
        v.invite_code.read(cx).error().map(ToString::to_string)
    })
}

fn clear_invite(view: &Entity<Onboarding>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let field = view.read(cx).invite_code.clone();
        field.update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        let handle = field.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_whole_flow_works_by_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::ServerPicker);
    assert_eq!(focused(cx), "option:This computer", "starts on the list");
    // The unreachable server says so instead of continuing.
    cx.simulate_keystrokes("end");
    press(cx, "enter");
    assert_eq!(step(&view, cx), Step::ServerPicker);
    assert!(view.read_with(cx, |v, _| v.server_error.is_some()));
    cx.simulate_keystrokes("up");
    press(cx, "enter");
    assert_eq!(step(&view, cx), Step::SignIn);
    assert_eq!(phase(&view, cx), SignInPhase::Ready);
    assert_eq!(focused(cx), "button:Sign in");

    // To joining and back with Esc.
    tab_to(cx, "link:Join with an invite");
    press(cx, "enter");
    assert_eq!(step(&view, cx), Step::Join);
    assert_eq!(focused(cx), "field:Invite link or code");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::SignIn);

    // Sign in: the browser "opens", then comes back signed in.
    press(cx, "enter");
    assert_eq!(phase(&view, cx), SignInPhase::Waiting);
    assert_eq!(focused(cx), "button:Open browser again");
    assert!(heard(&view, cx).contains("idm.example.org") || heard(&view, cx).contains("localhost"));
    wait(cx, BROWSER_ROUND_TRIP);
    assert_eq!(step(&view, cx), Step::FirstRun);
    assert_eq!(focused(cx), "field:Workspace name");
    assert_eq!(heard(&view, cx), "Signed in.");

    // Create a workspace: done.
    let done = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen = done.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &OnboardingEvent, _| {
            *seen.borrow_mut() = Some(event.clone());
        })
        .detach();
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(done.borrow().is_none(), "a name is needed");
    type_in(cx, "Design guild");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        *done.borrow(),
        Some(OnboardingEvent::Done {
            workspace: "Design guild".into()
        })
    );
}

#[gpui::test]
fn sign_in_can_be_cancelled_here_or_in_the_browser(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::SignIn);
    outcome(cx, SignInOutcome::NeverReturns);
    press(cx, "enter");
    assert_eq!(phase(&view, cx), SignInPhase::Waiting);
    wait(cx, Duration::from_secs(60));
    assert_eq!(phase(&view, cx), SignInPhase::Waiting, "still waiting");

    // Copy the link for a browser of your own: the button says so.
    tab_to(cx, "button:Copy sign-in link");
    press(cx, "enter");
    let clip = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
    let link = clip.text().unwrap_or_default();
    assert!(
        link.contains("/oauth/v2/authorize?") && !link.contains("prompt="),
        "{link}"
    );
    assert_eq!(focused(cx), "button:Copied");
    wait(cx, Duration::from_secs(3));
    assert_eq!(focused(cx), "button:Copy sign-in link");

    // Esc cancels the wait; "Sign in" starts again.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(phase(&view, cx), SignInPhase::Cancelled { here: true });
    assert_eq!(heard(&view, cx), "Sign-in cancelled.");
    assert_eq!(focused(cx), "button:Sign in");

    outcome(cx, SignInOutcome::Cancel);
    press(cx, "enter");
    wait(cx, BROWSER_ROUND_TRIP);
    assert_eq!(phase(&view, cx), SignInPhase::Cancelled { here: false });
    assert_eq!(heard(&view, cx), "Sign-in cancelled in your browser.");
    assert_eq!(focused(cx), "button:Sign in");
    assert_eq!(step(&view, cx), Step::SignIn);
}

#[gpui::test]
fn failed_sign_ins_say_why_and_try_again(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::SignIn);
    for failure in [
        Failure::Unreachable,
        Failure::Expired,
        Failure::Disabled,
        Failure::Refused,
    ] {
        outcome(cx, SignInOutcome::Fail(failure));
        cx.update(|window, cx| {
            let first = view.read(cx).sign_in_first_control();
            window.focus(&first, cx);
        });
        press(cx, "enter");
        wait(cx, BROWSER_ROUND_TRIP);
        assert_eq!(phase(&view, cx), SignInPhase::Failed(failure));
        assert_eq!(focused(cx), "button:Try again");
        assert!(heard(&view, cx).starts_with("Couldn't sign in."));
    }

    // Details for support, then a try that works.
    tab_to(cx, "button:Copy details");
    press(cx, "enter");
    let clip = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
    assert!(clip.text().unwrap_or_default().contains("sign_in_refused"));
    outcome(cx, SignInOutcome::Succeed);
    cx.simulate_keystrokes("shift-tab");
    press(cx, "enter");
    wait(cx, BROWSER_ROUND_TRIP);
    assert_eq!(step(&view, cx), Step::FirstRun);
}

#[gpui::test]
fn a_new_person_creates_an_account_in_the_browser(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::SignIn);
    tab_to(cx, "button:Create an account");
    press(cx, "enter");
    assert_eq!(phase(&view, cx), SignInPhase::Waiting);
    assert_eq!(
        view.read_with(cx, |v, _| v.browser_flow()),
        BrowserFlow::CreateAccount
    );
    assert!(heard(&view, cx).ends_with("Create your account there."));

    // The link asks the identity server for its sign-up page.
    tab_to(cx, "button:Copy sign-up link");
    press(cx, "enter");
    let clip = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
    let link = clip.text().unwrap_or_default();
    assert!(
        link.contains("/oauth/v2/authorize?") && link.contains("prompt=create"),
        "{link}"
    );

    // Cancelled offers both ways in again; then it works.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(phase(&view, cx), SignInPhase::Cancelled { here: true });
    assert_eq!(heard(&view, cx), "Sign-up cancelled.");
    tab_to(cx, "button:Create an account");
    press(cx, "enter");
    wait(cx, BROWSER_ROUND_TRIP);

    // A new account chooses its username first, starting from a proposal.
    assert_eq!(step(&view, cx), Step::Username);
    assert_eq!(
        heard(&view, cx),
        "Account created. Signed in. Choose your username."
    );
    assert_eq!(focused(cx), "field:Username");
    assert_eq!(username(&view, cx), "ada");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(
        step(&view, cx),
        Step::Username,
        "signed in: Esc doesn't leave it"
    );

    // Checked as it's typed (but not for length until Continue).
    set_username(&view, cx, "Ada");
    assert_eq!(
        username_error(&view, cx).as_deref(),
        Some("Use lowercase letters, digits, _ and . only.")
    );
    set_username(&view, cx, "ad");
    assert_eq!(username_error(&view, cx), None, "not finished is fine");
    press(cx, "enter");
    assert_eq!(
        username_error(&view, cx).as_deref(),
        Some("Use 3 to 32 characters.")
    );
    assert_eq!(step(&view, cx), Step::Username);
    set_username(&view, cx, "admin");
    press(cx, "enter");
    assert_eq!(
        username_error(&view, cx).as_deref(),
        Some("That name is reserved.")
    );
    set_username(&view, cx, "mei.chen");
    press(cx, "enter");
    assert_eq!(
        username_error(&view, cx).as_deref(),
        Some("That username is taken.")
    );
    assert_eq!(heard(&view, cx), "That username is taken.");

    // A leading @ is fine; then on to the first run.
    set_username(&view, cx, "@ada.o");
    tab_to(cx, "button:Continue");
    press(cx, "enter");
    assert_eq!(step(&view, cx), Step::FirstRun);
    assert_eq!(heard(&view, cx), "You're @ada.o.");
}

fn username(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, cx| text(&v.username, cx))
}

fn username_error(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> Option<String> {
    view.read_with(cx, |v, cx| {
        v.username.read(cx).error().map(ToString::to_string)
    })
}

/// Replaces the username field's text, as typed, with focus in it.
fn set_username(view: &Entity<Onboarding>, cx: &mut VisualTestContext, name: &str) {
    cx.update(|window, cx| {
        let field = view.read(cx).username.clone();
        field.update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        let handle = field.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    });
    cx.run_until_parked();
    type_in(cx, name);
}

#[gpui::test]
fn a_new_person_joins_by_invite(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::SignIn);
    view.update_in(cx, |v, window, cx| v.go(Step::Join, window, cx));
    cx.run_until_parked();
    assert_eq!(focused(cx), "field:Invite link or code");

    // Checked as it's typed.
    type_in(cx, "8XK2-PQ7!");
    assert!(field_error(&view, cx).is_some(), "a wrong character");
    clear_invite(&view, cx);
    type_in(cx, "8XK2");
    assert_eq!(field_error(&view, cx), None, "not finished is fine");
    press(cx, "enter");
    assert!(field_error(&view, cx).is_some(), "but not on Enter");

    // Expired, used up, unknown.
    for (code, says) in [
        ("3RTY-EXPD", "expired"),
        ("7FUL-LUSD", "used as many times"),
        ("ZZZZ-ZZZZ", "no invite"),
    ] {
        clear_invite(&view, cx);
        type_in(cx, code);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let error = field_error(&view, cx).unwrap_or_default();
        assert!(error.contains(says), "{code}: {error}");
        assert_eq!(join_phase(&view, cx), JoinPhase::Enter);
    }

    // The whole link works too.
    clear_invite(&view, cx);
    type_in(cx, "https://chat.example.org/invite/8xk2-pq7m");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(join_phase(&view, cx), JoinPhase::Preview);
    assert_eq!(focused(cx), "button:Accept invite");
    assert_eq!(heard(&view, cx), "Invite to Design guild from Mei Chen.");

    // Accepting needs an account: make one (or sign in) in the browser.
    press(cx, "enter");
    assert_eq!(join_phase(&view, cx), JoinPhase::Account);
    assert_eq!(focused(cx), "button:Create an account");
    press(cx, "enter");
    assert_eq!(step(&view, cx), Step::SignIn);
    assert_eq!(phase(&view, cx), SignInPhase::Waiting);
    assert_eq!(
        view.read_with(cx, |v, _| v.browser_flow()),
        BrowserFlow::CreateAccount
    );

    // Back signed in: the invite's workspace opens.
    let done = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen = done.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &OnboardingEvent, _| {
            *seen.borrow_mut() = Some(event.clone());
        })
        .detach();
    });
    wait(cx, BROWSER_ROUND_TRIP);
    assert_eq!(step(&view, cx), Step::Username);
    assert_eq!(*done.borrow(), None, "the username comes first");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::Username, "Esc doesn't leave it");
    press(cx, "enter");
    assert_eq!(
        *done.borrow(),
        Some(OnboardingEvent::Done {
            workspace: "Design guild".into()
        })
    );
    assert_eq!(heard(&view, cx), "You're @ada. Joined Design guild.");
}

#[gpui::test]
fn signing_in_for_an_invite_can_go_back_to_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::Join);
    type_in(cx, "8XK2PQ7M");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(join_phase(&view, cx), JoinPhase::Account);
    tab_to(cx, "button:Sign in");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.browser_flow()),
        BrowserFlow::SignIn
    );

    // Esc cancels the wait, Esc again goes back to the invite.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(phase(&view, cx), SignInPhase::Cancelled { here: true });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::Join);
    assert_eq!(join_phase(&view, cx), JoinPhase::Account);
    assert_eq!(focused(cx), "button:Create an account");

    // And from there, step by step, to where joining began.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(join_phase(&view, cx), JoinPhase::Preview);
}

#[gpui::test]
fn not_now_and_esc_step_back_from_a_preview(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::ServerPicker);
    tab_to(cx, "link:Join with an invite");
    press(cx, "enter");
    assert_eq!(step(&view, cx), Step::Join);
    type_in(cx, "8XK2-PQ7M");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(join_phase(&view, cx), JoinPhase::Enter);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    tab_to(cx, "button:Not now");
    press(cx, "enter");
    assert_eq!(join_phase(&view, cx), JoinPhase::Enter);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::ServerPicker, "back where it began");
}

#[gpui::test]
fn added_servers_join_the_list(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Step::ServerPicker);
    tab_to(cx, "field:Server address");
    type_in(cx, "chat");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, cx| v.add_server.read(cx).error().is_some()));
    cx.simulate_keystrokes("secondary-a backspace");
    type_in(cx, "https://kizuna.example.com");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        focused(cx),
        "option:kizuna.example.com",
        "the new server, selected"
    );
    assert_eq!(view.read_with(cx, |v, _| v.servers.len()), 4);
    assert_eq!(
        view.read_with(cx, |v, _| v.current_server().identity.clone()),
        "idm.kizuna.example.com"
    );
}

#[test]
fn invite_links_and_codes_are_read_as_typed() {
    let code = |c: &str| Parsed::Code(c.to_owned());
    assert_eq!(parse_invite("8XK2-PQ7M"), code("8XK2-PQ7M"));
    assert_eq!(parse_invite(" 8xk2pq7m "), code("8XK2-PQ7M"));
    assert_eq!(
        parse_invite("https://chat.example.org/invite/8XK2-PQ7M/"),
        code("8XK2-PQ7M")
    );
    assert!(matches!(parse_invite(""), Parsed::Incomplete(_)));
    assert!(matches!(parse_invite("8XK2"), Parsed::Incomplete(_)));
    assert!(matches!(
        parse_invite("https://chat.exa"),
        Parsed::Incomplete(_)
    ));
    assert!(matches!(parse_invite("8XK2 PQ7M"), Parsed::Wrong(_)));
    assert!(matches!(parse_invite("8XK2-PQ7M-A"), Parsed::Wrong(_)));
    assert!(matches!(
        parse_invite("https://chat.example.org/invite/8X!"),
        Parsed::Wrong(_)
    ));
}

#[test]
fn every_outcome_has_its_own_id() {
    let mut ids: Vec<_> = SignInOutcome::ALL.iter().map(|o| o.id()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), SignInOutcome::ALL.len());
}

#[test]
fn every_step_is_a_screen_once() {
    let mut ids: Vec<_> = Step::ALL.iter().map(|s| s.screen().id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), SCREENS.len());
}
