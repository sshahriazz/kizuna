//! The admin view models' tests, continued: channel access, members, moderation, invites,
//! screening, the audit log and Discover.

use super::*;

fn calendar() -> Arc<Calendar> {
    Arc::new(Calendar::default())
}

#[test]
fn channel_access_lists_roles_then_people_with_their_levels_and_mutes() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "me");
    let mut security = channel("security", None, 1);
    security.is_private = true;
    load(
        &mut e,
        &s,
        list(vec![], vec![channel("general", None, 0), security]),
    );
    roles(&mut e, &s, 2);
    let list = ChannelAccess {
        workspace: ws(),
        channel: id("security"),
        is_private: true,
        entries: vec![
            ChannelAccessEntry {
                who: Subject::Role(id("Admin")),
                level: AccessLevel::Post,
                until_ms: None,
            },
            ChannelAccessEntry {
                who: Subject::Person(id("ada")),
                level: AccessLevel::See,
                until_ms: Some(10 * MIN),
            },
        ],
        mutes: vec![ChannelMute {
            workspace: ws(),
            channel: id("security"),
            person: id("priya"),
            until_ms: Some(30 * MIN),
            reason: "spam".into(),
            set_by: None,
        }],
    };
    answer(
        &mut e,
        &s,
        Intent::Access(AccessIntent::FetchChannelAccess {
            workspace: ws(),
            channel: id("security"),
        }),
        Reply::Access(AccessReply::ChannelAccess(list)),
    );
    let model = ChannelAccessModel::build(
        &e,
        &ChannelAccessArgs {
            workspace: ws(),
            channel: Some(id("security")),
            selected: Some(Subject::Role(id("Admin"))),
            calendar: calendar(),
            now_ms: MIN,
        },
    );
    assert_eq!(model.state, Loading::Ready);
    assert_eq!(model.channel, Some(1));
    assert_eq!(model.private_line, words::PRIVATE_LINE);
    assert_eq!(model.rows[0].a11y_label, "Admin, Role, Can post");
    assert_eq!(model.rows[1].kind, "Person");
    assert_eq!(model.rows[1].until, "Until 00:10");
    assert_eq!(model.selected, Some(0));
    assert_eq!(model.mutes_title, "Muted in #security");
    assert_eq!(model.mutes[0].a11y_label, "Someone, until 00:30, spam");
    let addable: Vec<&str> = model
        .addable_roles
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(addable, ["Moderator", "Member"]);
    assert!(model.may_manage.yes && model.may_mute.yes);
}

fn member(name: &str, roles: &[&str]) -> Member {
    Member {
        person: id(name),
        username: name.into(),
        display_name: String::new(),
        nickname: String::new(),
        joined_at_ms: 1,
        roles: roles.iter().map(|r| id(r)).collect(),
        // An older server's page: no ends (`ends.rs` has a newer one's).
        role_until_ms: None,
        group: None,
        timed_out_until_ms: (name == "tom").then_some(20 * MIN),
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

fn pages(e: &Engine) -> Arc<MemberPages> {
    let _ = e;
    let mut pages = MemberPages::new(ws(), "");
    pages.asked(7);
    let page = MemberPage {
        members: vec![
            member("owner", &[]),
            member("mod", &["Moderator"]),
            member("admin", &["Admin"]),
            member("tom", &[]),
        ],
        total: 4,
        groups: Vec::new(),
    };
    assert!(pages.replied(7, &Ok(Reply::Directory(DirectoryReply::Members(page)))));
    Arc::new(pages)
}

#[test]
fn members_say_their_roles_and_what_a_moderator_may_do_to_each() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    permissions(&mut e, &s, &["kick_members", "ban_members"], 1);
    roles(&mut e, &s, 1);
    let mut args = MembersArgs {
        pages: pages(&e),
        selected: None,
        calendar: calendar(),
        now_ms: MIN,
    };
    let model = MembersModel::build(&e, &args);
    assert_eq!(model.title, "Members · 4");
    let rows: Vec<&str> = model.rows.iter().map(|r| r.a11y_label.as_str()).collect();
    assert_eq!(
        rows,
        [
            "@owner, Member, owner",
            "@mod, Moderator",
            "@admin, Admin",
            "@tom, Member, timed out until 00:20",
        ]
    );
    // Each row: the @username, the roles as chips (most senior first; the base role when
    // none), and the timeout line.
    let tom = &model.rows[3];
    let chip = |name: &str, colour: Option<u32>| members::RoleChip {
        name: name.to_owned(),
        colour,
    };
    assert_eq!(
        (tom.username.as_str(), tom.roles.as_slice()),
        ("tom", &[chip("Member", None)][..])
    );
    assert_eq!(tom.timeout_line, "Timed out until 00:20");
    // Each chip carries its role's colour.
    assert_eq!(
        model.rows[1].roles,
        [chip("Moderator", Some(super::MODERATOR_COLOUR))]
    );
    let chosen = |args: &MembersArgs, who: &str| {
        let mut args = args.clone();
        args.selected = Some(id(who));
        MembersModel::build(&e, &args).chosen.unwrap()
    };
    let owner = chosen(&args, "owner");
    assert_eq!(owner.may_kick.why, Some(OWNER_NOT_KICKED));
    let admin = chosen(&args, "admin");
    assert_eq!(admin.may_ban.why, Some(PERSON_ABOVE));
    let tom = chosen(&args, "tom");
    assert!(tom.may_kick.yes && tom.may_ban.yes && tom.timed_out);
    assert!(!tom.may_timeout.yes, "no timeout_members");
    assert!(!tom.may_roles.yes, "no manage_roles");
    // A role set here wins over the page's.
    s.say(Event::Pushed(Push::Access(
        kizuna_client_core::backend::AccessPush::RoleUnassigned(
            kizuna_client_core::backend::MemberRoles {
                workspace: ws(),
                person: id("mod"),
                roles: Vec::new(),
            },
        ),
    )));
    e.poll(now());
    args.selected = None;
    assert_eq!(MembersModel::build(&e, &args).rows[1].roles_line, "Member");
}

#[test]
fn the_owner_changes_anyones_roles() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    owner_permissions(&mut e, &s);
    roles(&mut e, &s, i32::MAX);
    let args = MembersArgs {
        pages: pages(&e),
        selected: Some(id("admin")),
        calendar: calendar(),
        now_ms: MIN,
    };
    let chosen = |e: &Engine, who: &str| {
        let mut args = args.clone();
        args.selected = Some(id(who));
        MembersModel::build(e, &args).chosen.unwrap()
    };
    // An older server: Admin's role ends aren't known, so the set can't be sent whole.
    let admin = chosen(&e, "admin");
    assert_eq!(admin.may_roles.why, Some(words::ROLE_ENDS_UNKNOWN_ACT));
    assert!(admin.roles.iter().all(|r| r.locked));
    assert!(admin.may_ban.yes && admin.may_timeout.yes);
    assert_eq!(admin.roles_title, "@admin's roles");
    // Someone holding no role has nothing to lose.
    let tom = chosen(&e, "tom");
    assert!(tom.may_roles.yes && tom.roles.iter().all(|r| !r.locked));
    // The owner's roles are never offered, not even to the owner.
    let owner = chosen(&e, "owner");
    assert_eq!(owner.may_roles.why, Some(PERSON_ABOVE));
    assert!(owner.roles.iter().all(|r| r.locked));
    // Once their roles and ends are heard, Admin's may change.
    s.say(Event::Pushed(Push::Access(
        kizuna_client_core::backend::AccessPush::RoleAssigned(
            kizuna_client_core::backend::MemberRoles {
                workspace: ws(),
                person: id("admin"),
                roles: vec![kizuna_client_core::backend::HeldRole {
                    role: id("Admin"),
                    until_ms: Some(90 * MIN),
                }],
            },
        ),
    )));
    e.poll(now());
    let admin = chosen(&e, "admin");
    assert!(admin.may_roles.yes && admin.roles.iter().all(|r| !r.locked));
}

#[test]
fn moderation_reads_slow_mode_automod_bans_and_timeouts() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "me");
    let mut general = channel("general", None, 0);
    general.slowmode_seconds = 30;
    load(&mut e, &s, list(vec![], vec![general]));
    answer(
        &mut e,
        &s,
        Intent::Access(AccessIntent::FetchAutomodRules { workspace: ws() }),
        Reply::Access(AccessReply::Automod(AutomodRules {
            workspace: ws(),
            block_links_from_new_members: true,
            new_member_minutes: 10,
            word_filter_enabled: true,
            words: vec!["free".into(), "promo".into()],
        })),
    );
    answer(
        &mut e,
        &s,
        Intent::Access(AccessIntent::FetchBans { workspace: ws() }),
        Reply::Access(AccessReply::Bans(Bans {
            workspace: ws(),
            bans: vec![Ban {
                workspace: ws(),
                person: id("promo"),
                reason: "spam links".into(),
                banned_by: None,
                banned_at_ms: 1,
                lifted_at_ms: None,
                username: "promo.deals".into(),
                display_name: String::new(),
                deleted_messages: 0,
            }],
            more: false,
            total: 3,
            timeouts: vec![Timeout {
                workspace: ws(),
                person: id("tom"),
                until_ms: Some(20 * MIN),
                reason: String::new(),
                set_by: None,
            }],
        })),
    );
    let model = ModerationModel::build(
        &e,
        &ModerationArgs {
            workspace: ws(),
            calendar: calendar(),
            now_ms: MIN,
        },
    );
    assert_eq!(model.slow[0].a11y_label, "Slow mode in #general: 30 s");
    assert_eq!(model.slow[0].choice, 3);
    let automod = model.automod.unwrap();
    assert!(automod.block_links && automod.word_filter);
    assert_eq!(automod.words, "free\npromo");
    assert_eq!(model.bans_title, "Bans · 3");
    assert_eq!(model.bans[0].a11y_label, "promo.deals, spam links");
    assert_eq!(model.bans[0].handle, "@promo.deals");
    assert_eq!(model.timeouts[0].detail, "Until 00:20");
    assert_eq!(model.held_state, Loading::Loading);
}

#[test]
fn invites_list_the_links_that_work() {
    use kizuna_client_core::backend::Invite;
    let (mut e, s) = engine();
    joined(&mut e, &s, "me");
    let invite = |code: &str, revoked| Invite {
        code: code.into(),
        workspace_id: ws(),
        created_by: id("ada"),
        created_by_name: "Ada Okafor".into(),
        uses: 4,
        max_uses: Some(25),
        expires_at_ms: None,
        created_at_ms: 1,
        revoked,
    };
    let model = InvitesModel::build(
        &e,
        &InvitesArgs {
            workspace: ws(),
            invites: Answer::Got(vec![
                invite("ABCDEFGHJKMN", false),
                invite("PQRSTVWXYZ23", true),
            ]),
            calendar: calendar(),
            now_ms: MIN,
        },
    );
    assert_eq!(model.title, "Invites · 1");
    assert_eq!(model.rows[0].shown, "ABCD-EFGH-JKMN");
    assert_eq!(
        model.rows[0].a11y_label,
        "Invite ABCD-EFGH-JKMN by Ada Okafor, 4 / 25 uses, expires never"
    );
}

#[test]
fn screening_offers_the_rules_channel_named_rules_first() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "me");
    load(&mut e, &s, list(vec![], vec![channel("rules", None, 0)]));
    let model = ScreeningModel::build(&e, &ScreeningArgs { workspace: ws() });
    assert_eq!(model.state, Loading::Loading);
    assert_eq!(model.channels[0].1, words::RULES_NAMED);
    assert_eq!(model.channels[1].1, "#rules");
    assert_eq!(model.chosen, 0);
}

#[test]
fn the_audit_log_shows_only_this_workspaces_log() {
    let (e, _s) = engine();
    let model = AuditModel::build(
        &e,
        &AuditArgs {
            workspace: ws(),
            actor: None,
            action: Some("role.updated"),
            open: None,
            calendar: calendar(),
            now_ms: MIN,
        },
    );
    assert_eq!(model.state, Loading::Loading);
    assert!(model.rows.is_empty());
    assert_eq!(model.actions.len(), 31);
    assert_eq!(model.actions[model.action].label, "Updated role");
    assert_eq!(model.actors[model.actor].label, words::ANYONE);
}

#[test]
fn an_audit_change_reads_from_before_to_after_and_shows_the_same() {
    use kizuna_client_core::backend::AuditReply;
    use kizuna_client_core::backend::audit::WorkspaceLogFilter;
    use kizuna_client_core::backend::audit::{AuditChange, AuditEntry, AuditPage, AuditTarget};
    let (mut e, s) = engine();
    let mut entry = AuditEntry::new(id("e1"), MIN, "role.updated");
    entry.target = Some(AuditTarget::Role(id("Moderator")));
    entry.target_label = "Moderators".into();
    entry.changes = vec![AuditChange {
        field: "name".into(),
        before: "Mods".into(),
        after: "Moderators".into(),
    }];
    entry.reason = "tidy".into();
    let filter = WorkspaceLogFilter {
        workspace: ws(),
        actor: None,
        actions: Vec::new(),
        since_ms: None,
        until_ms: None,
    };
    answer(
        &mut e,
        &s,
        Intent::Compliance(kizuna_client_engine::ComplianceIntent::FetchAuditLog { filter }),
        Reply::Audit(AuditReply::Events(AuditPage {
            entries: vec![entry],
            more: false,
            total: 1,
        })),
    );
    let model = AuditModel::build(
        &e,
        &AuditArgs {
            workspace: ws(),
            actor: None,
            action: None,
            open: Some(id("e1")),
            calendar: calendar(),
            now_ms: MIN,
        },
    );
    let row = &model.rows[0];
    assert_eq!(
        row.changes[0].a11y_label,
        "Name changed from Mods to Moderators"
    );
    assert_eq!(row.reason, "Reason: tidy");
}

fn listing(name: &str, members: u32) -> DiscoverListing {
    DiscoverListing {
        id: id(name),
        name: name.into(),
        description: String::new(),
        icon_colour: None,
        member_count: members,
        created_at_ms: 1,
        joined: false,
        category: WorkspaceCategory::Gaming,
        language: "en".into(),
    }
}

#[test]
fn discover_pages_add_up_and_cards_say_what_they_are() {
    let (mut e, s) = engine();
    let mut pages = DiscoverPages::new("  books ", WorkspaceCategory::Gaming, "en");
    let first = pages.next().unwrap();
    assert_eq!(first.query, "books");
    assert_eq!(first.category, WorkspaceCategory::Gaming);
    pages.asked(3);
    assert!(pages.next().is_none(), "one on its way");
    let reply = Ok(Reply::Directory(DirectoryReply::Discovered {
        listings: vec![listing("team", 1_284), listing("chess", 1)],
        total: 3,
    }));
    assert!(!pages.replied(2, &reply), "not ours");
    assert!(pages.replied(3, &reply));
    assert_eq!(pages.next().unwrap().offset, 2);
    joined(&mut e, &s, "me");
    let args = DiscoverArgs {
        pages: Arc::new(pages),
        preview: Some((id("chess"), Answer::Waiting)),
        joining: None,
    };
    let model = DiscoverModel::build(&e, &args);
    assert_eq!(model.count, "3 communities");
    assert_eq!(
        model.cards[0].a11y_label,
        "team, 1,284 members, Gaming · English, joined"
    );
    assert!(!model.cards[1].joined);
    assert_eq!(model.categories[model.category].1, "Gaming");
    assert_eq!(model.languages[model.language].1, "English");
    let preview = model.preview.unwrap();
    assert_eq!(preview.state, Loading::Loading);
    assert_eq!(preview.card.unwrap().members, "1 member");
    assert!(model.more);
}
