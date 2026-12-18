//! Members' role ends (O8): the member page says when each role ends, so a member's roles
//! can be sent back whole; an older server's page doesn't, and the roles stay locked.

use kizuna_client_core::backend::HeldRole;

use super::*;
use crate::admin::members::Chosen;

/// The page as the server sends it: Admin holds Admin until `90 min` and Moderator for good;
/// `ends: false` is an older server's page, with no ends.
fn pages(ends: bool) -> Arc<MemberPages> {
    let admin = Member {
        person: id("admin"),
        username: "admin".into(),
        display_name: String::new(),
        nickname: String::new(),
        joined_at_ms: 1,
        roles: vec![id("Admin"), id("Moderator")],
        role_until_ms: ends.then(|| vec![Some(90 * MIN), None]),
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    };
    let mut pages = MemberPages::new(ws(), "");
    pages.asked(7);
    let page = MemberPage {
        members: vec![admin],
        total: 1,
        groups: Vec::new(),
    };
    assert!(pages.replied(7, &Ok(Reply::Directory(DirectoryReply::Members(page)))));
    Arc::new(pages)
}

fn chosen(ends: bool) -> Chosen {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    owner_permissions(&mut e, &s);
    roles(&mut e, &s, i32::MAX);
    let args = MembersArgs {
        pages: pages(ends),
        selected: Some(id("admin")),
        calendar: Arc::new(Calendar::default()),
        now_ms: MIN,
    };
    MembersModel::build(&e, &args).chosen.unwrap()
}

fn held(role: &str, until_ms: Option<i64>) -> HeldRole {
    HeldRole {
        role: id(role),
        until_ms,
    }
}

#[test]
fn a_timed_role_on_a_fresh_page_is_editable_and_goes_back_with_its_end() {
    let admin = chosen(true);
    assert!(admin.may_roles.yes, "{:?}", admin.may_roles.why);
    assert!(admin.roles.iter().all(|r| !r.locked));
    assert_eq!(
        admin.held,
        [held("Admin", Some(90 * MIN)), held("Moderator", None)]
    );
    // Moderator taken: Admin goes back until its end, not for good.
    assert_eq!(
        admin.roles_with(id("Moderator"), false, MIN),
        [held("Admin", Some(90 * MIN))]
    );
    // Admin taken and given again here: for good now.
    assert_eq!(
        admin.roles_with(id("Admin"), true, MIN),
        [held("Admin", None), held("Moderator", None)]
    );
}

#[test]
fn an_older_servers_page_without_ends_stays_locked() {
    let admin = chosen(false);
    assert_eq!(admin.may_roles.why, Some(words::ROLE_ENDS_UNKNOWN_ACT));
    assert!(admin.roles.iter().all(|r| r.locked));
    assert!(admin.held.is_empty());
}

#[test]
fn a_role_that_lapsed_before_the_save_is_left_out_of_the_set() {
    let admin = chosen(true);
    // Admin ended at 90 min; the save comes at 90 min (at its end) and later.
    for now_ms in [90 * MIN, 91 * MIN] {
        assert_eq!(
            admin.roles_with(id("Moderator"), true, now_ms),
            [held("Moderator", None)]
        );
    }
    // A minute before, it is still theirs.
    assert_eq!(
        admin.roles_with(id("Moderator"), true, 89 * MIN),
        [held("Admin", Some(90 * MIN)), held("Moderator", None)]
    );
}
