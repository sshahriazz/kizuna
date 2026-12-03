//! Pending approvals (§6.3 "Agents"): actions agents want to take that
//! wait for a human: which agent, what, where, a preview of the content and
//! when it asked. **Approve** lets it happen; **Deny** asks for an
//! optional reason (the agent is told). Either way it moves to the
//! activity feed. The count shows in the page's navigation.
//!
//! **Keys.** Each request's **Approve** and **Deny**. In the Deny dialog,
//! the reason field (Enter denies), **Cancel** and **Deny**.

use std::collections::HashMap;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::*, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{
    ActiveTheme, TextEditor, TextEditorEvent, Theme, TypographyExt, form, typography,
};

use crate::model::{Agents, Approval, ago};

/// The Deny dialog's content: an optional reason.
pub struct DenyReason {
    field: Entity<TextEditor>,
}

impl DenyReason {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            field: cx.new(|cx| {
                TextEditor::single_line("Reason (optional)", cx).placeholder("Tell the agent why")
            }),
        }
    }

    fn text(&self, cx: &App) -> String {
        self.field.read(cx).editor().plain_text().trim().to_owned()
    }
}

impl Render for DenyReason {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        form::field("Reason (optional)", self.field.clone(), &theme)
    }
}

pub struct Approvals {
    model: Entity<Agents>,
    /// (Approve, Deny) of each request, by id.
    buttons: HashMap<u32, (FocusHandle, FocusHandle)>,
    dialog: Slot<Dialog>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Approvals {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let first = self.model.read(cx).approvals().first().map(|a| a.id);
        first
            .and_then(|id| self.buttons.get(&id))
            .map_or_else(|| cx.focus_handle(), |(approve, _)| approve.clone())
    }
}

impl Approvals {
    pub fn new(model: &Entity<Agents>, cx: &mut Context<Self>) -> Self {
        let observed = cx.observe(model, |v, _, cx| {
            v.sync_buttons(cx);
            cx.notify();
        });
        let mut view = Self {
            model: model.clone(),
            buttons: HashMap::new(),
            dialog: Slot::default(),
            _subscriptions: vec![observed],
        };
        view.sync_buttons(cx);
        view
    }

    fn sync_buttons(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u32> = self
            .model
            .read(cx)
            .approvals()
            .iter()
            .map(|a| a.id)
            .collect();
        self.buttons.retain(|id, _| ids.contains(id));
        for id in ids {
            self.buttons.entry(id).or_insert_with(|| {
                (
                    cx.focus_handle().tab_stop(true),
                    cx.focus_handle().tab_stop(true),
                )
            });
        }
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    /// After request `ix` went: focus the next one's **Approve** (or the
    /// one before).
    fn focus_near(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_buttons(cx);
        let approvals = self.model.read(cx).approvals();
        let next = approvals.get(ix).or_else(|| approvals.last()).map(|a| a.id);
        if let Some((approve, _)) = next.and_then(|id| self.buttons.get(&id)) {
            let approve = approve.clone();
            window.focus(&approve, cx);
        }
        cx.notify();
    }

    fn index_of(&self, id: u32, cx: &App) -> usize {
        self.model
            .read(cx)
            .approvals()
            .iter()
            .position(|a| a.id == id)
            .unwrap_or(0)
    }

    pub fn approve(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let ix = self.index_of(id, cx);
        self.model.update(cx, |m, cx| m.approve(id, cx));
        self.focus_near(ix, window, cx);
    }

    /// Asks for a reason, then denies request `id`.
    pub fn ask_to_deny(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self
            .model
            .read(cx)
            .approvals()
            .iter()
            .find(|a| a.id == id)
            .cloned()
        else {
            return;
        };
        let reason = cx.new(DenyReason::new);
        let field = reason.read(cx).field.clone();
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            {
                let reason = reason.clone();
                let field = field.clone();
                move |window, cx| {
                    let d = Dialog::new(format!("Deny {}'s request?", a.agent), Shape::Centre, cx)
                        .body(format!(
                            "It won't {} in {}. You can tell it why.",
                            a.action.to_lowercase(),
                            a.place
                        ))
                        .content(reason)
                        .action(
                            DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary),
                            cx,
                        )
                        .action(DialogAction::new("deny", "Deny", ButtonStyle::Primary), cx);
                    let h = field.read(cx).focus_handle().clone();
                    window.focus(&h, cx);
                    d
                }
            },
            window,
            cx,
        );
        let reason_for_action = reason.clone();
        let acted = cx.subscribe_in(&dialog, window, move |v, _, e: &DialogEvent, window, cx| {
            let DialogEvent::Action(action) = e;
            if action == "deny" {
                let why = reason_for_action.read(cx).text(cx);
                v.deny(id, &why, window, cx);
            }
        });
        let submitted = cx.subscribe_in(
            &field,
            window,
            move |v, _, e: &TextEditorEvent, window, cx| {
                if *e == TextEditorEvent::Submit {
                    let why = reason.read(cx).text(cx);
                    v.dialog.close(window, cx);
                    v.deny(id, &why, window, cx);
                }
            },
        );
        self.dialog.keep(acted);
        self.dialog.keep(submitted);
    }

    fn deny(&mut self, id: u32, reason: &str, window: &mut Window, cx: &mut Context<Self>) {
        let ix = self.index_of(id, cx);
        self.model.update(cx, |m, cx| m.deny(id, reason, cx));
        // After the dialog has given focus back.
        cx.defer_in(window, move |v, window, cx| v.focus_near(ix, window, cx));
    }

    fn card(
        &self,
        ix: usize,
        a: &Approval,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme.colors;
        let id = a.id;
        let Some((approve, deny)) = self.buttons.get(&id) else {
            return div().into_any_element();
        };
        let what = format!(
            "{} wants to {} in {}",
            a.agent,
            a.action.to_lowercase(),
            a.place
        );
        div()
            .id(("approval", ix))
            .debug_selector(move || format!("approval-{id}"))
            .role(Role::ListItem)
            .aria_label(format!(
                "{what}, asked {}: {}",
                ago(a.minutes_ago),
                a.preview
            ))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(c.border_subtle)
            .shadow(theme.shadow(Elevation::Raised))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(icon::icon(Icon::Clock, c.warning))
                    .child(
                        div()
                            .flex_1()
                            .type_style(&typography::BODY_STRONG)
                            .child(what.clone()),
                    )
                    .child(
                        div()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(format!("Asked {}", ago(a.minutes_ago))),
                    ),
            )
            .child(
                div()
                    .px(px(space::S3))
                    .py(px(space::S2))
                    .rounded(px(radius::MD))
                    .bg(c.bg_sunken)
                    .border_l_2()
                    .border_color(c.border_strong)
                    .type_style(&typography::SMALL)
                    .text_color(c.text_primary)
                    .child(a.preview.clone()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(space::S2))
                    .child(
                        button(("deny", ix), "Deny", ButtonStyle::Secondary, deny, theme)
                            .aria_label(format!("Deny: {what}"))
                            .on_click(cx.listener(move |v, _, w, cx| v.ask_to_deny(id, w, cx))),
                    )
                    .child(
                        button(
                            ("approve", ix),
                            "Approve",
                            ButtonStyle::Primary,
                            approve,
                            theme,
                        )
                        .aria_label(format!("Approve: {what}"))
                        .on_click(cx.listener(move |v, _, w, cx| v.approve(id, w, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Approvals {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let approvals: Vec<Approval> = self.model.read(cx).approvals().to_vec();
        let n = approvals.len();
        let cards: Vec<_> = approvals
            .iter()
            .enumerate()
            .map(|(i, a)| self.card(i, a, &theme, cx).into_any_element())
            .collect();
        let count = match n {
            0 => "Nothing waiting".to_owned(),
            1 => "1 waiting".to_owned(),
            n => format!("{n} waiting"),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("approvals-heading", "Pending approvals", 2, &theme).child(
                    div()
                        .id("approvals-count")
                        .role(Role::Status)
                        .aria_label(count.clone())
                        .type_style(&typography::SMALL)
                        .text_color(c.text_muted)
                        .child(count),
                ),
            )
            .child(
                screen::frame("agents.approvals", "approvals", cx)
                    .flex_1()
                    .min_h_0()
                    .empty(
                        Icon::CircleCheck,
                        "Nothing waiting",
                        "When an agent asks to do something that needs a person, it waits here.",
                    )
                    .denied(
                        "Approving agent actions is for workspace admins. Ask a workspace admin.",
                    )
                    .when(n == 0, |f| f.state(ScreenState::Empty))
                    .child(
                        div()
                            .id("approvals-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .id("approval-list")
                                    .role(Role::List)
                                    .aria_label("Pending approvals")
                                    .max_w(px(720.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S3))
                                    .p(px(space::S4))
                                    .children(cards),
                            ),
                    ),
            )
            .children(self.dialog.render())
    }
}
