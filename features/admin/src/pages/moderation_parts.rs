//! Moderation's lists: the held messages (Approve, Reject), the bans (Unban; Load more) and the
//! timeouts (End timeout). Each line is one group read as a sentence, its buttons named for
//! whom they act on.

use kizuna_client_core::backend::{HeldId, PersonId};
use kizuna_client_engine::{AccessIntent, MessagingIntent};
use kizuna_client_view::admin::moderation::{ModerationModel, SanctionRow};
use kizuna_client_view::admin::{Loading, May, words as w};
use kizuna_session::Intent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::{caption, muted, strong};

use super::moderation::{ModerationPage, with_why};

/// What a line's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Act {
    Review(HeldId, bool),
    Unban(PersonId),
    EndTimeout(PersonId),
    MoreHeld,
    MoreBans,
}

impl ModerationPage {
    fn act(&mut self, act: Act, cx: &mut gpui::Context<Self>) {
        let workspace = self.workspace();
        let intent = match act {
            Act::Review(id, approve) => Intent::Messaging(MessagingIntent::ReviewHeld {
                id,
                approve,
                reason: String::new(),
            }),
            Act::Unban(person) => Intent::Access(AccessIntent::UnbanMember { workspace, person }),
            Act::EndTimeout(person) => {
                Intent::Access(AccessIntent::EndTimeout { workspace, person })
            }
            Act::MoreHeld => Intent::Messaging(MessagingIntent::FetchMoreHeld { workspace }),
            Act::MoreBans => Intent::Access(AccessIntent::FetchMoreBans { workspace }),
        };
        if matches!(act, Act::MoreHeld | Act::MoreBans) {
            let _ = super::ask(&self.session, intent, cx);
        } else if !self.acting(act)
            && let Some(id) = self.changes.send(&self.session, intent, cx)
        {
            self.acting.push((act, id));
        }
    }

    /// Whether `act` is on its way: its line's buttons wait for it.
    fn acting(&self, act: Act) -> bool {
        let line = |a: &Act| match *a {
            Act::Review(id, _) => Some(Ok(id)),
            Act::Unban(p) => Some(Err((p, true))),
            Act::EndTimeout(p) => Some(Err((p, false))),
            Act::MoreHeld | Act::MoreBans => None,
        };
        line(&act).is_some() && self.acting.iter().any(|(a, _)| line(a) == line(&act))
    }

    /// A button acting on a line.
    fn act_button(
        &self,
        id: (&'static str, usize),
        (label, name): (&'static str, String),
        style: ButtonStyle,
        act: Act,
        may: &May,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let b = button(id, label)
            .variant(style)
            .accessible_name(name)
            .disabled(self.acting(act))
            .focusable(&self.keyed.get(act, cx))
            .on_click(cx.listener(move |p, _, _, cx| p.act(act, cx)));
        with_why(b, may).into_any_element()
    }

    /// A list's lines, in a group that takes focus when the line holding it leaves.
    fn lines(
        id: &'static str,
        label: &'static str,
        focus: &gpui::FocusHandle,
        inner: AnyElement,
    ) -> AnyElement {
        div()
            .id(id)
            .track_focus(focus)
            .role(Role::Group)
            .aria_label(SharedString::new_static(label))
            .child(inner)
            .into_any_element()
    }

    /// A line: what it says, then its buttons.
    fn line(
        id: impl Into<ElementId>,
        a11y: &str,
        lines: Vec<AnyElement>,
        buttons: Vec<AnyElement>,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let gap = cx.theme().space.s2;
        div()
            .id(id)
            .role(Role::Group)
            .aria_label(SharedString::from(a11y.to_owned()))
            .flex()
            .items_center()
            .justify_between()
            .gap(gap)
            .child(div().flex().flex_col().flex_1().gap(gap).children(lines))
            .child(div().flex().gap(gap).children(buttons))
            .into_any_element()
    }

    pub(super) fn held(
        &mut self,
        model: &ModerationModel,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let inner = match model.held_state {
            Loading::Loading => {
                skeleton("held-loading", w::HELD, SkeletonShape::Rows(2)).into_any_element()
            }
            Loading::Failed => inline_error("held-failed", w::LOADING_FAILED)
                .focusable(&self.stops.retry_held)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
            Loading::Ready if model.held.is_empty() => muted(w::NOTHING_HELD)
                .readable("held-none")
                .into_any_element(),
            Loading::Ready => {
                let rows: Vec<AnyElement> = model
                    .held
                    .iter()
                    .enumerate()
                    .map(|(i, h)| {
                        let lines = vec![
                            strong(format!("{} · {}", h.author, h.channel)).into_any_element(),
                            div().child(h.text.clone()).into_any_element(),
                            caption(format!("{} · {}", h.matched, h.held_at)).into_any_element(),
                        ];
                        let buttons = vec![
                            self.act_button(
                                ("held-approve", i),
                                (w::APPROVE, format!("{} {}", w::APPROVE, h.author)),
                                ButtonStyle::Primary,
                                Act::Review(h.id, true),
                                &model.may_review,
                                cx,
                            ),
                            self.act_button(
                                ("held-reject", i),
                                (w::REJECT, format!("{} {}", w::REJECT, h.author)),
                                ButtonStyle::Danger,
                                Act::Review(h.id, false),
                                &model.may_review,
                                cx,
                            ),
                        ];
                        Self::line(("held", i), &h.a11y_label, lines, buttons, cx)
                    })
                    .collect();
                panel().rows().children(rows).into_any_element()
            }
        };
        let more = model.held_more.then(|| {
            button("held-more", w::LOAD_MORE)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.stops.held_more)
                .on_click(cx.listener(|p, _, _, cx| p.act(Act::MoreHeld, cx)))
        });
        section("moderation-held", model.held_title.clone())
            .child(Self::lines(
                "held-lines",
                w::HELD,
                &self.stops.held_list,
                inner,
            ))
            .children(more.map(|m| div().flex().child(m)))
            .into_any_element()
    }

    /// A banned or timed-out person's line.
    fn sanction(
        &self,
        id: (&'static str, usize),
        row: &SanctionRow,
        button: (&'static str, Act, &May),
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let mut lines = vec![strong(row.name.clone()).into_any_element()];
        let detail = [row.handle.as_str(), row.detail.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        if !detail.is_empty() {
            lines.push(muted(detail).into_any_element());
        }
        let (label, act, may) = button;
        let b = self.act_button(
            (id.0, id.1),
            (label, format!("{label} {}", row.name)),
            ButtonStyle::Secondary,
            act,
            may,
            cx,
        );
        Self::line((id.0, id.1 + 10_000), &row.a11y_label, lines, vec![b], cx)
    }

    pub(super) fn bans(
        &mut self,
        model: &ModerationModel,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let inner = match model.bans_state {
            Loading::Loading => {
                skeleton("bans-loading", w::BANS, SkeletonShape::Rows(2)).into_any_element()
            }
            Loading::Failed => inline_error("bans-failed", w::LOADING_FAILED)
                .focusable(&self.stops.retry_bans)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
            Loading::Ready if model.bans.is_empty() => muted(w::NOBODY_BANNED)
                .readable("bans-none")
                .into_any_element(),
            Loading::Ready => {
                let rows: Vec<AnyElement> = model
                    .bans
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        self.sanction(
                            ("ban-unban", i),
                            b,
                            (w::UNBAN, Act::Unban(b.person), &model.may_unban),
                            cx,
                        )
                    })
                    .collect();
                panel().rows().children(rows).into_any_element()
            }
        };
        let more = model.bans_more.then(|| {
            button("bans-more", w::LOAD_MORE)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.stops.bans_more)
                .on_click(cx.listener(|p, _, _, cx| p.act(Act::MoreBans, cx)))
        });
        section("moderation-bans", model.bans_title.clone())
            .child(Self::lines(
                "bans-lines",
                w::BANS,
                &self.stops.bans_list,
                inner,
            ))
            .children(more.map(|m| div().flex().child(m)))
            .into_any_element()
    }

    pub(super) fn timeouts(
        &mut self,
        model: &ModerationModel,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let inner = if model.timeouts.is_empty() {
            muted(w::NOBODY_TIMED_OUT)
                .readable("timeouts-none")
                .into_any_element()
        } else {
            let rows: Vec<AnyElement> = model
                .timeouts
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    self.sanction(
                        ("timeout-end", i),
                        t,
                        (
                            w::END_TIMEOUT,
                            Act::EndTimeout(t.person),
                            &model.may_end_timeout,
                        ),
                        cx,
                    )
                })
                .collect();
            panel().rows().children(rows).into_any_element()
        };
        section("moderation-timeouts", w::TIMEOUTS)
            .child(Self::lines(
                "timeouts-lines",
                w::TIMEOUTS,
                &self.stops.timeouts_list,
                inner,
            ))
            .into_any_element()
    }
}
