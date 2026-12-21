//! The members page's dialogs: Time out, Kick and Ban the chosen member, each with a reason
//! (and for how long, or which of their messages go). The dialog waits for the answer; a kick
//! or a ban takes the member off the list in place once done.

use gpui::{Context, Window};
use kizuna_client_core::backend::{DeleteWindow, TimeoutFor};
use kizuna_client_engine::{AccessIntent, DirectoryIntent};
use kizuna_client_view::admin::members::Chosen;
use kizuna_client_view::admin::words as w;
use kizuna_session::Intent;
use kizuna_ui_kit::button::ButtonStyle;

use super::form::{self, Choices, Filled, FormSpec, Opening};
use super::members::MembersPage;

impl MembersPage {
    /// Time out, Kick or Ban `chosen`, after a dialog.
    pub(super) fn ask(
        &mut self,
        what: Sanction,
        chosen: &Chosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (workspace, person) = (self.workspace(), chosen.person);
        let said = w::member_removed(&chosen.name, what == Sanction::Ban);
        let (verb, about, choices, style): (_, _, Choices, _) = match what {
            Sanction::Timeout => (
                w::TIME_OUT,
                w::TIMEOUT_ABOUT,
                vec![(
                    w::TIMEOUT_FOR,
                    TIMEOUTS.iter().map(|(l, _)| (*l).into()).collect(),
                )],
                ButtonStyle::Primary,
            ),
            Sanction::Kick => (w::KICK, w::KICK_ABOUT, Vec::new(), ButtonStyle::Danger),
            Sanction::Ban => (
                w::BAN,
                w::BAN_ABOUT,
                vec![(
                    w::DELETE_MESSAGES,
                    WINDOWS.iter().map(|(l, _)| (*l).into()).collect(),
                )],
                ButtonStyle::Danger,
            ),
        };
        let opening = Opening {
            slot: |p: &mut Self| &mut p.dialog,
            asking: |p: &mut Self| &mut p.asking,
            title: w::question(verb, &chosen.name).into(),
            confirm: ("member-confirm", verb, style),
            spec: FormSpec {
                about: Some(about.into()),
                choices,
                reason: true,
                ..FormSpec::default()
            },
        };
        let send: form::Send<Self> = std::rc::Rc::new(move |page, f: Filled, cx| {
            let choice = f.choices.first().copied().unwrap_or(0);
            let intent = match what {
                Sanction::Timeout => Intent::Access(AccessIntent::TimeoutMember {
                    workspace,
                    person,
                    duration: TIMEOUTS.get(choice).map_or(TimeoutFor::Hour, |(_, d)| *d),
                    reason: f.reason,
                }),
                Sanction::Kick => Intent::Directory(DirectoryIntent::KickMember {
                    workspace,
                    person,
                    reason: f.reason,
                }),
                Sanction::Ban => Intent::Access(AccessIntent::BanMember {
                    workspace,
                    person,
                    reason: f.reason,
                    delete_messages: WINDOWS.get(choice).map_or(DeleteWindow::None, |(_, d)| *d),
                }),
            };
            let sent = page
                .changes
                .send_from_dialog(&page.session.clone(), intent, cx);
            if what != Sanction::Timeout {
                // Gone from the workspace: off the list in place once the change is done.
                page.removing = sent.as_ref().ok().map(|id| (*id, person, said.clone()));
            }
            sent
        });
        form::open(self, opening, send, window, cx);
    }
}

/// What a dialog does to a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sanction {
    Timeout,
    Kick,
    Ban,
}

/// "Time out for": the contract's lengths.
const TIMEOUTS: [(&str, TimeoutFor); 5] = [
    (w::ONE_MINUTE, TimeoutFor::Minute),
    (w::FIVE_MINUTES, TimeoutFor::FiveMinutes),
    (w::ONE_HOUR, TimeoutFor::Hour),
    (w::ONE_DAY, TimeoutFor::Day),
    (w::ONE_WEEK, TimeoutFor::Week),
];

/// "Delete their messages from".
const WINDOWS: [(&str, DeleteWindow); 4] = [
    (w::DELETE_NONE, DeleteWindow::None),
    (w::LAST_HOUR, DeleteWindow::Hour),
    (w::LAST_DAY, DeleteWindow::Day),
    (w::LAST_WEEK, DeleteWindow::Week),
];
