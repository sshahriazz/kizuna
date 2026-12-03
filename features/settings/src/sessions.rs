//! Settings → Sessions and devices: where you're signed in. This device
//! comes first (marked "This device"); any other can be revoked, after a
//! confirmation, and then it's gone. **Sign out of all other sessions**
//! revokes every one but this device.
//!
//! Keys: the list is one tab stop (↑ ↓ Home End; Enter revokes the
//! session, after the question); Tab reaches the active row's **Revoke**,
//! then **Sign out of all other sessions**.

use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, TypographyExt, typography};

use crate::common::{self, stop};
use crate::mock::{self, Session};

pub struct SessionSettings {
    sessions: Vec<Session>,
    list: RovingList,
    revoke_buttons: Vec<FocusHandle>,
    sign_out_all: FocusHandle,
    dialog: Slot<Dialog>,
    notice: Option<SharedString>,
}

fn label(s: &Session) -> String {
    let mut out = format!("{}, {}, {}, {}", s.device, s.app, s.place, s.active);
    if s.this_device {
        out.push_str(", this device");
    }
    out
}

impl SessionSettings {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            sessions: mock::SESSIONS.to_vec(),
            list: RovingList::new(Vec::new(), false, cx),
            revoke_buttons: Vec::new(),
            sign_out_all: stop(cx),
            dialog: Slot::default(),
            notice: None,
        };
        view.rebuild(cx);
        view
    }

    /// The sessions shown, this device first.
    #[must_use]
    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    fn rebuild(&mut self, cx: &mut App) {
        let active = self.list.active();
        let labels = self.sessions.iter().map(|s| s.device.into()).collect();
        self.list = RovingList::new(labels, false, cx);
        self.list
            .select(active.min(self.sessions.len().saturating_sub(1)));
        self.revoke_buttons = self.sessions.iter().map(|_| stop(cx)).collect();
    }

    /// Asks, then revokes session `ix` (not this device).
    pub fn confirm_revoke(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.get(ix).copied() else {
            return;
        };
        if s.this_device {
            return;
        }
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let d = Dialog::new("Revoke this session?", Shape::Centre, cx)
                    .body(format!(
                        "{} ({}, {}) will be signed out at once. Signing in there again needs your PIN.",
                        s.device, s.app, s.place
                    ))
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new("revoke", "Revoke session", ButtonStyle::Danger),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe_in(&dialog, window, move |v, _, e: &DialogEvent, window, cx| {
            let DialogEvent::Action(action) = e;
            if action == "revoke" {
                v.revoke(&[s.id], window, cx);
            }
        });
        self.dialog.keep(acted);
    }

    /// Asks, then signs out every session but this device.
    pub fn confirm_sign_out_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let others: Vec<&'static str> = self
            .sessions
            .iter()
            .filter(|s| !s.this_device)
            .map(|s| s.id)
            .collect();
        if others.is_empty() {
            return;
        }
        let n = others.len();
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let what = if n == 1 {
                    "Your other session".to_owned()
                } else {
                    format!("Your {n} other sessions")
                };
                let d = Dialog::new("Sign out of all other sessions?", Shape::Centre, cx)
                    .body(format!(
                        "{what} will be signed out at once. You stay signed in on this device."
                    ))
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new(
                            "sign-out",
                            "Sign out other sessions",
                            ButtonStyle::Danger,
                        ),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe_in(&dialog, window, move |v, _, e: &DialogEvent, window, cx| {
            let DialogEvent::Action(action) = e;
            if action == "sign-out" {
                v.revoke(&others, window, cx);
            }
        });
        self.dialog.keep(acted);
    }

    fn revoke(&mut self, ids: &[&'static str], window: &mut Window, cx: &mut Context<Self>) {
        let gone: Vec<&'static str> = self
            .sessions
            .iter()
            .filter(|s| ids.contains(&s.id) && !s.this_device)
            .map(|s| s.device)
            .collect();
        self.sessions
            .retain(|s| s.this_device || !ids.contains(&s.id));
        self.rebuild(cx);
        self.notice = Some(match gone.as_slice() {
            [one] => format!("{one} was signed out.").into(),
            _ => format!("{} sessions were signed out.", gone.len()).into(),
        });
        // After the dialog has closed (and given focus back to what is gone).
        cx.defer_in(window, |v, window, cx| {
            let at = v.list.active();
            v.list.focus(at, window, cx);
            cx.notify();
        });
        cx.notify();
    }

    fn row(
        &self,
        ix: usize,
        s: &Session,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let handle = self.list.handle(ix);
        focus::name(&handle, format!("session:{}", s.device), cx);
        let active = ix == self.list.active();
        let shown = handle.is_focused(window);
        let revoke = self.revoke_buttons[ix].clone().tab_stop(active);
        let device = s.device;
        common::list_row(("session", ix), &handle, label(s), shown, &theme)
            .debug_selector(move || format!("session-{device}"))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.sessions.len())
            .on_click(cx.listener(move |v, _, w, cx| v.confirm_revoke(ix, w, cx)))
            .child(
                div()
                    .flex_none()
                    .size(px(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::MD))
                    .bg(c.bg_sunken)
                    .child(icon::icon(Icon::Monitor, c.text_secondary)),
            )
            .child(common::two_lines(
                s.device,
                format!("{} · {} · {}", s.app, s.place, s.active),
                &theme,
            ))
            .child(if s.this_device {
                div()
                    .flex_none()
                    .px(px(space::S2))
                    .py(px(space::S0_5))
                    .rounded_full()
                    .bg(c.accent_subtle)
                    .type_style(&typography::CAPTION)
                    .text_color(c.accent_text)
                    .child("This device")
                    .into_any_element()
            } else {
                button(
                    ("revoke", ix),
                    "Revoke",
                    ButtonStyle::Secondary,
                    &revoke,
                    &theme,
                )
                .compact()
                .aria_label(format!("Revoke {}", s.device))
                .on_click(cx.listener(move |v, _, w, cx| {
                    cx.stop_propagation();
                    v.confirm_revoke(ix, w, cx);
                }))
                .into_any_element()
            })
    }
}

impl Render for SessionSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let rows: Vec<_> = self
            .sessions
            .iter()
            .enumerate()
            .map(|(ix, s)| self.row(ix, s, window, cx).into_any_element())
            .collect();
        let list = focus::roving(
            common::list_box("sessions", "Sessions", &theme).children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, cx| cx.notify(),
            cx,
        );
        let others = self.sessions.iter().filter(|s| !s.this_device).count();
        screen::frame("settings.sessions", "your sessions", cx)
            .h_auto()
            .child(
                common::body()
                    .child(
                        common::group(
                            "sessions-group",
                            "Where you're signed in",
                            Some("Revoke anything you don't recognise, then change your PIN."),
                            &theme,
                        )
                        .child(list)
                        .when_some(self.notice.clone(), |d, n| {
                            d.child(common::status_line("sessions-notice", n, c.text_secondary))
                        }),
                    )
                    .child(
                        common::group(
                            "sessions-all",
                            "Everywhere else",
                            Some("Signs out every session except this device."),
                            &theme,
                        )
                        .child(
                            div().flex().child(
                                button(
                                    "sign-out-all",
                                    "Sign out of all other sessions",
                                    ButtonStyle::Secondary,
                                    &self.sign_out_all,
                                    &theme,
                                )
                                .disabled(others == 0)
                                .on_click(cx.listener(|v, _, w, cx| v.confirm_sign_out_all(w, cx))),
                            ),
                        ),
                    ),
            )
            .children(self.dialog.render())
    }
}
