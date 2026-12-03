//! The right panel's pinned messages and files (§6.3 Shell, "Right panel
//! (… pins, files …)") of the conversation the pane shows.
//!
//! Keys: the close button, then the list (one tab stop: ↑ ↓, Home, End).
//! Enter jumps to the message in the conversation; on a pin, Delete
//! unpins it.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

use crate::MessagePane;
use crate::model::{Attachment, Id, Message, day_label, size_text};

/// Which list the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    Pins,
    Files,
}

impl PanelKind {
    fn title(self) -> &'static str {
        match self {
            Self::Pins => "Pinned messages",
            Self::Files => "Files",
        }
    }

    /// Its screen's id.
    #[must_use]
    pub fn screen(self) -> &'static str {
        match self {
            Self::Pins => "messaging.pins",
            Self::Files => "messaging.files",
        }
    }
}

/// What the panel asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidePanelEvent {
    /// It moved the conversation to message `Id` (focus it there).
    Jumped(Id),
    Close,
}

pub struct SidePanel {
    pane: Entity<MessagePane>,
    kind: PanelKind,
    /// The messages listed, newest first.
    ids: Vec<Id>,
    list: RovingList,
    close: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SidePanelEvent> for SidePanel {}

impl Focusable for SidePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.list.is_empty() {
            self.close.clone()
        } else {
            self.list.handle(self.list.active())
        }
    }
}

impl SidePanel {
    pub fn new(pane: Entity<MessagePane>, kind: PanelKind, cx: &mut Context<Self>) -> Self {
        let changed = cx.observe(&pane, |view, _, cx| view.refresh(cx));
        let close = cx.focus_handle().tab_stop(true);
        let mut view = Self {
            pane,
            kind,
            ids: Vec::new(),
            list: RovingList::new(Vec::new(), false, cx),
            close,
            _subscriptions: vec![changed],
        };
        view.refresh(cx);
        view
    }

    #[must_use]
    pub fn kind(&self) -> PanelKind {
        self.kind
    }

    /// The messages listed, newest first.
    #[must_use]
    pub fn shown(&self) -> &[Id] {
        &self.ids
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let log = self.pane.read(cx).log();
        let ids: Vec<Id> = match self.kind {
            PanelKind::Pins => log.pinned().iter().map(|m| m.id).collect(),
            PanelKind::Files => log.with_files().iter().map(|m| m.id).collect(),
        };
        if ids != self.ids {
            let active = self.list.active().min(ids.len().saturating_sub(1));
            let labels = ids
                .iter()
                .map(|id| SharedString::from(id.to_string()))
                .collect();
            self.list = RovingList::new(labels, false, cx);
            self.list.select(active);
            self.ids = ids;
        }
        cx.notify();
    }

    /// Shows message `id` in the conversation.
    pub fn jump(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.pane.update(cx, |p, cx| p.go_to(id, window, cx));
        cx.emit(SidePanelEvent::Jumped(id));
    }

    fn unpin_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.kind != PanelKind::Pins {
            return;
        }
        let Some(&id) = self.ids.get(self.list.active()) else {
            return;
        };
        self.pane.update(cx, |p, cx| p.toggle_pin(id, cx));
        self.refresh(cx);
        if self.list.is_empty() {
            window.focus(&self.close, cx);
        } else {
            let at = self.list.active();
            self.list.focus(at, window, cx);
        }
    }

    fn label(&self, m: &Message) -> String {
        let who = mock::person_by_id(m.author).name;
        let when = format!("{}, {}", day_label(m.day), m.time());
        match self.kind {
            PanelKind::Pins => format!("{who}, {when}: {}", m.plain_text()),
            PanelKind::Files => {
                let files: Vec<String> = m.attachments.iter().map(describe).collect();
                format!("{}, from {who}, {when}", files.join(", "))
            }
        }
    }

    fn card(
        &self,
        ix: usize,
        m: &Message,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme.colors;
        let handle = self.list.handle(ix);
        let p = mock::person_by_id(m.author);
        let id = m.id;
        focus::name(&handle, format!("{}:{id}", self.kind.screen()), cx);
        let body: gpui::AnyElement = match self.kind {
            PanelKind::Pins => div()
                .type_style(&typography::SMALL)
                .text_color(c.text_primary)
                .line_clamp(3)
                .child(m.plain_text())
                .into_any_element(),
            PanelKind::Files => div()
                .flex()
                .flex_col()
                .gap(px(space::S1))
                .children(m.attachments.iter().map(|a| {
                    let (glyph, name, detail) = match a {
                        Attachment::Image {
                            name,
                            width,
                            height,
                        } => (
                            Icon::Image,
                            name.clone(),
                            format!("Image, {width} × {height}"),
                        ),
                        Attachment::File { name, bytes } => {
                            (Icon::File, name.clone(), size_text(*bytes))
                        }
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S2))
                        .child(icon::icon(glyph, c.text_secondary))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .type_style(&typography::SMALL)
                                .font_weight(FontWeight::MEDIUM)
                                .child(name),
                        )
                        .child(
                            div()
                                .type_style(&typography::CAPTION)
                                .text_color(c.text_muted)
                                .child(detail),
                        )
                }))
                .into_any_element(),
        };
        div()
            .id(("panel-item", ix))
            .debug_selector(move || format!("panel-item-{id}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(self.label(m))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.ids.len())
            .flex()
            .flex_col()
            .gap(px(space::S1_5))
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_app)
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(theme)
            .on_click(cx.listener(move |v, _, w, cx| v.jump(id, w, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(avatar(("panel-avatar", ix), p.id, p.name, 20.0).decorative())
                    .child(
                        div()
                            .flex_1()
                            .type_style(&typography::SMALL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.name),
                    )
                    .child(
                        div()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(format!("{} · {}", day_label(m.day), m.time())),
                    ),
            )
            .child(body)
    }
}

/// "rail-spec.pdf, 2.4 MB".
fn describe(a: &Attachment) -> String {
    match a {
        Attachment::Image { name, .. } => format!("image {name}"),
        Attachment::File { name, bytes } => format!("{name}, {}", size_text(*bytes)),
    }
}

impl Render for SidePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let kind = self.kind;
        let ids = self.ids.clone();
        let cards: Vec<_> = {
            let pane = self.pane.read(cx);
            let messages: Vec<Message> = ids
                .iter()
                .filter_map(|id| pane.log().message(*id).cloned())
                .collect();
            let _ = pane;
            messages
        }
        .iter()
        .enumerate()
        .map(|(i, m)| self.card(i, m, &theme, cx).into_any_element())
        .collect();
        let list = focus::roving(
            div()
                .id("panel-list")
                .role(Role::List)
                .aria_label(kind.title())
                .flex()
                .flex_col()
                .gap(px(space::S2))
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                    if matches!(e.keystroke.key.as_str(), "delete" | "backspace") {
                        v.unpin_active(w, cx);
                        cx.stop_propagation();
                    }
                }))
                .children(cards),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, _| {},
            cx,
        );
        let (empty_title, empty_text) = match kind {
            PanelKind::Pins => (
                "No pinned messages",
                "Pin a message (P, or its menu) to keep it here for everyone.",
            ),
            PanelKind::Files => (
                "No files yet",
                "Images and files shared in this conversation show here.",
            ),
        };
        let none = self.ids.is_empty();
        let close_label = format!("Close {}", kind.title().to_lowercase());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .h(px(layout::HEADER))
                    .px(px(space::S4))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .id("panel-heading")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(format!("{}, {}", kind.title(), self.ids.len()))
                            .flex_1()
                            .flex()
                            .items_baseline()
                            .gap(px(space::S2))
                            .child(div().type_style(&typography::TITLE_3).child(kind.title()))
                            .child(
                                div()
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_muted)
                                    .child(self.ids.len().to_string()),
                            ),
                    )
                    .child(
                        icon_button("close-panel", Icon::X, close_label, &self.close, &theme)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidePanelEvent::Close))),
                    ),
            )
            .child(
                div()
                    .id("panel-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        screen::frame(kind.screen(), kind.title().to_lowercase(), cx)
                            .h_auto()
                            .p(px(space::S3))
                            .empty(
                                match kind {
                                    PanelKind::Pins => Icon::Pin,
                                    PanelKind::Files => Icon::File,
                                },
                                empty_title,
                                empty_text,
                            )
                            .when(none, |f| f.state(screen::ScreenState::Empty))
                            .child(list),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, div};

    use super::*;
    use crate::Conversation;

    struct Host {
        pane: Entity<MessagePane>,
        panel: Entity<SidePanel>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.panel.clone())
        }
    }

    fn open(kind: PanelKind, cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
        cx.update(kizuna_ui_kit::init);
        let (host, cx) = cx.add_window_view(move |window, cx| {
            let pane = cx.new(|cx| MessagePane::new(Conversation::Channel("design"), window, cx));
            let panel = cx.new(|cx| SidePanel::new(pane.clone(), kind, cx));
            Host { pane, panel }
        });
        cx.update(|window, cx| {
            let h = host.read(cx).panel.read(cx).focus_handle(cx);
            window.focus(&h, cx);
        });
        cx.run_until_parked();
        (host, cx)
    }

    fn press(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn pins_jump_and_unpin(cx: &mut TestAppContext) {
        let (host, cx) = open(PanelKind::Pins, cx);
        let panel = host.read_with(cx, |h, _| h.panel.clone());
        let pane = host.read_with(cx, |h, _| h.pane.clone());
        let shown = panel.read_with(cx, |p, _| p.shown().to_vec());
        assert_eq!(shown.len(), mock::channel_by_id("design").pins as usize);
        assert!(cx.debug_bounds("messaging.pins:populated").is_some());
        let first = shown[0];
        assert!(
            pane.read_with(cx, |p, _| p.log().message(first).unwrap().thread.is_some()),
            "Priya's message, newest"
        );

        // ↓ Enter: the second pin, shown in the conversation.
        cx.simulate_keystrokes("down");
        press(cx, "enter");
        assert_eq!(
            pane.read_with(cx, |p, cx| p.active_message(cx)),
            Some(shown[1])
        );

        // Delete unpins the focused one.
        cx.update(|window, cx| {
            let h = panel.read(cx).focus_handle(cx);
            window.focus(&h, cx);
        });
        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        assert_eq!(panel.read_with(cx, |p, _| p.shown().len()), shown.len() - 1);
        assert!(!pane.read_with(cx, |p, _| p.log().message(shown[1]).unwrap().pinned));
    }

    #[gpui::test]
    fn files_list_what_was_shared(cx: &mut TestAppContext) {
        let (host, cx) = open(PanelKind::Files, cx);
        let panel = host.read_with(cx, |h, _| h.panel.clone());
        assert_eq!(
            panel.read_with(cx, |p, _| p.shown().len()),
            2,
            "the spec and the images"
        );
        assert!(cx.debug_bounds("messaging.files:populated").is_some());
        let pane = host.read_with(cx, |h, _| h.pane.clone());
        pane.update(cx, |p, cx| p.show(Conversation::Channel("random"), cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("messaging.files:empty").is_some());
    }
}
