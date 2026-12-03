//! The DM list (§6.3 "Threads & DMs"): every direct conversation, newest
//! first, with presence, the last message and what's unread. A field finds
//! one by name; "New message" starts one.
//!
//! Keys: the field, then the list (one tab stop: ↑ ↓, typing jumps, Enter
//! opens). ↓ in the field goes to the list.

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::{avatar, unread_pill};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, TextEditor, TextEditorEvent, Theme, TypographyExt, typography,
};

use crate::presence;

/// What the list asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmListEvent {
    /// Open the DM with this id.
    Open(&'static str),
    /// Start a new DM or group DM.
    NewMessage,
}

pub struct DmList {
    search: Entity<TextEditor>,
    /// The DMs shown (matching the search).
    dms: Vec<&'static mock::Dm>,
    list: RovingList,
    new_button: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DmListEvent> for DmList {}

impl Focusable for DmList {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle().clone()
    }
}

impl DmList {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextEditor::single_line("Find a conversation", cx)
                .placeholder("Find a conversation")
                .pass_arrows()
        });
        let changed = cx.subscribe_in(
            &search,
            window,
            |view, _, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Changed => view.refresh(cx),
                // Enter opens the first match.
                TextEditorEvent::Submit => {
                    if let Some(dm) = view.dms.first() {
                        cx.emit(DmListEvent::Open(dm.id));
                    }
                    let _ = window;
                }
            },
        );
        let mut view = Self {
            search,
            dms: Vec::new(),
            list: RovingList::new(Vec::new(), false, cx),
            new_button: cx.focus_handle().tab_stop(true),
            _subscriptions: vec![changed],
        };
        view.refresh(cx);
        view
    }

    /// The DMs shown, top first.
    #[must_use]
    pub fn shown(&self) -> &[&'static mock::Dm] {
        &self.dms
    }

    /// Filters by the search and lays out the list again (new DMs too).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).editor().plain_text().to_lowercase();
        let query = query.trim();
        self.dms = mock::dms()
            .into_iter()
            .filter(|d| query.is_empty() || mock::dm_title(d).to_lowercase().contains(query))
            .collect();
        let labels = self
            .dms
            .iter()
            .map(|d| SharedString::from(mock::dm_title(d)))
            .collect();
        self.list = RovingList::new(labels, false, cx);
        cx.notify();
    }

    fn label(dm: &mock::Dm) -> String {
        let title = mock::dm_title(dm);
        let presence = match dm.with {
            [one] => format!(", {}", presence(mock::person_by_id(one).presence).label()),
            many => format!(", group of {}", many.len() + 1),
        };
        let unread = match dm.unread {
            0 => String::new(),
            1 => ", 1 unread".to_owned(),
            n => format!(", {n} unread"),
        };
        let last = if dm.last.is_empty() {
            "No messages yet".to_owned()
        } else {
            format!("{}, {}", dm.last, dm.when)
        };
        format!("{title}{presence}{unread}: {last}")
    }

    fn item(
        &self,
        ix: usize,
        dm: &'static mock::Dm,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme.colors;
        let handle = self.list.handle(ix);
        let title = mock::dm_title(dm);
        let id = dm.id;
        focus::name(&handle, format!("dm:{title}"), cx);
        let picture = match dm.with {
            [one] => {
                let p = mock::person_by_id(one);
                div().child(
                    avatar(("dm-avatar", ix), p.id, p.name, 36.0)
                        .presence(presence(p.presence))
                        .on_surface(c.bg_app)
                        .decorative(),
                )
            }
            many => div()
                .relative()
                .size(px(36.0))
                .children(many.iter().take(2).enumerate().map(|(i, id)| {
                    let p = mock::person_by_id(id);
                    let at = if i == 0 { 0.0 } else { 12.0 };
                    div().absolute().top(px(at)).left(px(at)).child(
                        avatar(
                            gpui::ElementId::Name(format!("dm-{ix}-{i}").into()),
                            p.id,
                            p.name,
                            24.0,
                        )
                        .on_surface(c.bg_app)
                        .decorative(),
                    )
                })),
        };
        let last = if dm.last.is_empty() {
            "No messages yet".to_owned()
        } else {
            dm.last.to_owned()
        };
        div()
            .id(("dm", ix))
            .debug_selector(move || format!("dm-item-{id}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(Self::label(dm))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.dms.len())
            .flex()
            .items_center()
            .gap(px(space::S3))
            .px(px(space::S3))
            .py(px(space::S2))
            .rounded(px(radius::LG))
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(theme)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(DmListEvent::Open(id))))
            .child(picture.flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(space::S2))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .type_style(&typography::BODY_STRONG)
                                    .when(dm.unread == 0, |d| d.font_weight(FontWeight::MEDIUM))
                                    .text_color(c.text_primary)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(dm.when),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .type_style(&typography::SMALL)
                                    .text_color(if dm.unread > 0 {
                                        c.text_primary
                                    } else {
                                        c.text_secondary
                                    })
                                    .child(last),
                            )
                            .when(dm.unread > 0, |d| {
                                d.child(unread_pill(("dm-unread", ix), dm.unread as usize, theme))
                            }),
                    ),
            )
    }
}

impl Render for DmList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let items: Vec<_> = self
            .dms
            .clone()
            .into_iter()
            .enumerate()
            .map(|(i, dm)| self.item(i, dm, &theme, cx).into_any_element())
            .collect();
        let list = focus::roving(
            div()
                .id("dm-list")
                .role(Role::List)
                .aria_label("Direct messages")
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .children(items),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, _| {},
            cx,
        );
        let none = self.dms.is_empty();
        div()
            .id("dm-page")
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
                            .id("dm-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label("Direct messages")
                            .flex_1()
                            .type_style(&typography::TITLE_3)
                            .child("Direct messages"),
                    )
                    .child(
                        button(
                            "new-message",
                            "New message",
                            ButtonStyle::Primary,
                            &self.new_button,
                            &theme,
                        )
                        .compact()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DmListEvent::NewMessage))),
                    ),
            )
            .child(
                div()
                    .id("dm-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(layout::READING_MAX))
                            .p(px(space::S4))
                            .flex()
                            .flex_col()
                            .gap(px(space::S3))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S2))
                                    .child(icon::icon(Icon::Search, c.text_muted))
                                    .child(
                                        div()
                                            .flex_1()
                                            // ↓ from the field: into the list.
                                            .on_action(cx.listener(|v, _: &MoveDown, w, cx| {
                                                if !v.list.is_empty() {
                                                    v.list.focus(v.list.active(), w, cx);
                                                }
                                            }))
                                            .on_action(cx.listener(|_, _: &MoveUp, _, _| {}))
                                            .child(self.search.clone()),
                                    ),
                            )
                            .child(
                                screen::frame("conversations.dm-list", "conversations", cx)
                                    .h_auto()
                                    .empty(
                                        Icon::MessageSquare,
                                        "No conversations found",
                                        "Try another name, or start a new message.",
                                    )
                                    .when(none, |f| f.state(screen::ScreenState::Empty))
                                    .child(list),
                            ),
                    ),
            )
    }
}
