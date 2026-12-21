//! Channel access's dialogs and its mutes: Add a person and Mute someone (each finds the
//! person by name), and the list of who is muted in the channel, each with Unmute.

use std::rc::Rc;

use gpui::{Context, Window};
use kizuna_client_core::backend::{AccessLevel, MuteFor, PersonId, Subject};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::channel_access::{ChannelAccessModel, LEVELS, level_label};
use kizuna_client_view::admin::words as w;
use kizuna_session::Intent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{muted, strong};

use super::channel_access::{ChannelAccessPage, LENGTHS, MUTES, with_why};
use super::form::{self, Choices, FormSpec, Opening};
use crate::clock::Clock;

impl ChannelAccessPage {
    fn unmute(&mut self, person: PersonId, cx: &mut Context<Self>) {
        let Some(channel) = self.feed.model().channel_id() else {
            return;
        };
        let intent = Intent::Access(AccessIntent::UnmuteMember { channel, person });
        // A failure is said under the muted list, beside the Unmute pressed.
        self.changes
            .send_at("access-mutes", &self.session, intent, cx);
    }

    /// Add a person, or Mute someone (`mute`): a dialog that finds them.
    pub(super) fn ask_person(&mut self, mute: bool, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let (workspace, Some(channel)) = (model.workspace, model.channel_id()) else {
            return;
        };
        let (title, about, choices): (&str, Option<SharedString>, Choices) = if mute {
            (
                w::MUTE_SOMEONE,
                Some(w::MUTED_ABOUT.into()),
                vec![(
                    w::MUTE_FOR,
                    MUTES.iter().map(|(l, _)| (*l).into()).collect(),
                )],
            )
        } else {
            let levels = LEVELS.iter().map(|l| level_label(*l).into()).collect();
            (
                w::ADD_PERSON,
                None,
                vec![
                    (w::ACCESS, levels),
                    (
                        w::FOR_HOW_LONG,
                        LENGTHS.iter().map(|(l, _)| (*l).into()).collect(),
                    ),
                ],
            )
        };
        let opening = Opening {
            slot: |p: &mut Self| &mut p.dialog,
            asking: |p: &mut Self| &mut p.asking,
            title: title.into(),
            confirm: (
                "access-confirm",
                if mute { w::MUTE_SOMEONE } else { w::ADD_PERSON },
                ButtonStyle::Primary,
            ),
            spec: FormSpec {
                about,
                find: Some((workspace, w::FIND_PERSON)),
                choices,
                reason: mute,
                ..FormSpec::default()
            },
        };
        let send: form::Send<Self> = Rc::new(move |page, f, cx| {
            let Some(person) = f.person else {
                return Err(w::NOBODY_FOUND.into());
            };
            let pick = |n: usize| f.choices.get(n).copied().unwrap_or(0);
            let intent = if mute {
                AccessIntent::MuteMember {
                    channel,
                    person,
                    duration: MUTES.get(pick(0)).map_or(MuteFor::Hour, |(_, d)| *d),
                    reason: f.reason.clone(),
                }
            } else {
                let until_ms = LENGTHS
                    .get(pick(1))
                    .and_then(|(_, ms)| *ms)
                    .map(|ms| Clock::current(cx).now_ms() + ms);
                AccessIntent::SetChannelAccess {
                    channel,
                    to: Subject::Person(person),
                    level: LEVELS.get(pick(0)).copied().unwrap_or(AccessLevel::Post),
                    until_ms,
                }
            };
            page.changes
                .send_from_dialog(&page.session.clone(), Intent::Access(intent), cx)
        });
        form::open(self, opening, send, window, cx);
    }

    pub(super) fn mutes(&self, model: &ChannelAccessModel, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = model
            .mutes
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let person = m.person;
                let reason = if m.reason.is_empty() {
                    w::NO_REASON.to_owned()
                } else {
                    m.reason.clone()
                };
                let unmute = button(("access-unmute", i), w::UNMUTE)
                    .variant(ButtonStyle::Secondary)
                    .accessible_name(format!("{} {}", w::UNMUTE, m.name))
                    .focusable(&self.keyed.get(person, cx))
                    .on_click(cx.listener(move |p, _, _, cx| p.unmute(person, cx)));
                div()
                    .id(("access-mute", i))
                    .role(Role::Group)
                    .aria_label(SharedString::from(m.a11y_label.clone()))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(cx.theme().space.s2)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(strong(m.name.clone()))
                            .child(muted(format!("{} · {reason}", m.until))),
                    )
                    .child(with_why(unmute, &model.may_mute))
                    .into_any_element()
            })
            .collect();
        let list = if rows.is_empty() {
            muted(w::NOBODY_MUTED)
                .readable("access-nobody-muted")
                .into_any_element()
        } else {
            panel().rows().children(rows).into_any_element()
        };
        let mute = button("access-mute-someone", w::MUTE_SOMEONE)
            .icon(Icon::BellOff)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops[5])
            .on_click(cx.listener(|p, _, window, cx| p.ask_person(true, window, cx)));
        section("access-mutes", model.mutes_title.clone())
            .about(w::MUTED_ABOUT)
            .child(list)
            .children(self.changes.error_at("access-mutes", "access-mutes-failed"))
            .child(div().flex().child(with_why(mute, &model.may_mute)))
            .into_any_element()
    }
}
