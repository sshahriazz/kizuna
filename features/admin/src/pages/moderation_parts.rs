//! Moderation's lists: the held messages (Approve and Reject, each asking first with an
//! optional reason, which the server keeps in the audit log; once done it is said and focus
//! goes to the next line), the bans (Unban; Load more) and the timeouts (End timeout). Each line
//! is one group read as a sentence, its buttons named for whom they act on; a change that fails
//! says why under its list.

use std::rc::Rc;

use kizuna_client_core::backend::{HeldId, PersonId};
use kizuna_client_engine::{AccessIntent, MessagingIntent};
use kizuna_client_view::admin::moderation::{ModerationModel, SanctionRow};
use kizuna_client_view::admin::{Loading, May, words as w};
use kizuna_session::Intent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::KeyboardRing as _;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::{caption, muted, strong};

use super::form::{self, Filled, FormSpec, Opening};
use super::moderation::{ModerationPage, with_why};

/// Where each list's failures are said.
const AT_HELD: &str = "moderation-held";
const AT_BANS: &str = "moderation-bans";
const AT_TIMEOUTS: &str = "moderation-timeouts";

/// The list `act` belongs to (where its failure is said).
const fn place(act: Act) -> &'static str {
    match act {
        Act::Review(..) | Act::MoreHeld => AT_HELD,
        Act::Unban(_) | Act::MoreBans => AT_BANS,
        Act::EndTimeout(_) => AT_TIMEOUTS,
    }
}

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
    fn act(&mut self, act: Act, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        if let Act::Review(id, approve) = act {
            self.ask_review(id, approve, window, cx);
            return;
        }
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
            && let Some(id) = self.changes.send_at(place(act), &self.session, intent, cx)
        {
            self.acting.push((act, id));
        }
    }

    /// Approve or Reject: asked first, with an optional reason; the dialog waits for the
    /// answer and stays, saying why, if it wasn't done.
    fn ask_review(
        &mut self,
        id: HeldId,
        approve: bool,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.acting(Act::Review(id, approve)) {
            return;
        }
        let model = self.feed.model();
        let Some(author) = model
            .held
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.author.clone())
        else {
            return;
        };
        let (from, about, confirm) = if approve {
            (
                w::APPROVE_FROM,
                w::APPROVE_ABOUT,
                ("held-approve-confirm", w::APPROVE, ButtonStyle::Primary),
            )
        } else {
            (
                w::REJECT_FROM,
                w::REJECT_ABOUT,
                ("held-reject-confirm", w::REJECT, ButtonStyle::Danger),
            )
        };
        let opening = Opening {
            slot: |p: &mut Self| &mut p.dialog,
            asking: |p: &mut Self| &mut p.asking,
            title: w::question(from, &author).into(),
            confirm,
            spec: FormSpec {
                about: Some(about.into()),
                reason: true,
                ..FormSpec::default()
            },
        };
        let said = w::held_reviewed(&author, approve);
        let send: form::Send<Self> = Rc::new(move |page, f: Filled, cx| {
            let intent = Intent::Messaging(MessagingIntent::ReviewHeld {
                id,
                approve,
                reason: f.reason,
            });
            let sent = page
                .changes
                .send_from_dialog(&page.session.clone(), intent, cx);
            if let Ok(command) = sent {
                page.acting.push((Act::Review(id, approve), command));
                page.reviewing = Some((command, id, said.clone()));
            }
            sent
        });
        form::open(self, opening, send, window, cx);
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
            .on_click(cx.listener(move |p, _, window, cx| p.act(act, window, cx)));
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
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        let (gap, text) = (theme.space.s2, theme.size.label_column_medium);
        // The buttons drop under the words in a narrow pane rather than crushing them.
        div()
            .id(id)
            .role(Role::Group)
            .aria_label(SharedString::from(a11y.to_owned()))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(gap)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_grow_1()
                    .flex_basis(text)
                    .min_w_0()
                    .gap(gap)
                    .children(lines),
            )
            .child(div().flex().flex_none().gap(gap).children(buttons))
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
                        let at = self.held_lines.untabbed(h.id, cx);
                        let line = Self::line(("held", i), &h.a11y_label, lines, buttons, cx);
                        line.keyboard_ring(&at, cx.theme()).into_any_element()
                    })
                    .collect();
                panel().rows().children(rows).into_any_element()
            }
        };
        let more = model.held_more.then(|| {
            button("held-more", w::LOAD_MORE)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.stops.held_more)
                .on_click(cx.listener(|p, _, window, cx| p.act(Act::MoreHeld, window, cx)))
        });
        section(AT_HELD, model.held_title.clone())
            .child(Self::lines(
                "held-lines",
                w::HELD,
                &self.stops.held_list,
                inner,
            ))
            .children(self.changes.error_at(AT_HELD, "held-failed-change"))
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
        Self::line((id.0, id.1 + 10_000), &row.a11y_label, lines, vec![b], cx).into_any_element()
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
                .on_click(cx.listener(|p, _, window, cx| p.act(Act::MoreBans, window, cx)))
        });
        section(AT_BANS, model.bans_title.clone())
            .child(Self::lines(
                "bans-lines",
                w::BANS,
                &self.stops.bans_list,
                inner,
            ))
            .children(self.changes.error_at(AT_BANS, "bans-failed-change"))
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
        section(AT_TIMEOUTS, w::TIMEOUTS)
            .child(Self::lines(
                "timeouts-lines",
                w::TIMEOUTS,
                &self.stops.timeouts_list,
                inner,
            ))
            .children(self.changes.error_at(AT_TIMEOUTS, "timeouts-failed-change"))
            .into_any_element()
    }
}
