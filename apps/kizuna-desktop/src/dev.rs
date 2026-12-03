//! The Developer menu (slice 1.10): until the backend drives them, show
//! every screen in any of its seven states, and go straight to any screen.
//!
//! - **Screen state** (menu bar → Developer, or your menu on the rail →
//!   Developer): loading, empty, populated, error, offline, reconnecting or
//!   permission denied, for every screen at once (`ui-kit::screen::set_state`).
//! - **Go to a screen…** (⌘⌥O): every screen of the inventory, by area; type
//!   to filter, ↑ ↓, Enter goes there (`AppView::show_screen`).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, Menu, MenuItem as OsMenuItem, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, div, prelude::*, px,
};
use kizuna_ui_kit::focus::Step;
use kizuna_ui_kit::menu::{ListBox, MenuItem};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, Shortcut, TextEditor, TextEditorEvent, TypographyExt, shortcuts as registry,
    typography,
};

actions!(
    developer,
    [
        /// Go to any screen of the inventory.
        GoToScreen,
        /// Show every screen loading.
        ShowLoading,
        /// Show every screen empty.
        ShowEmpty,
        /// Show every screen with its content.
        ShowPopulated,
        /// Show every screen failing to load.
        ShowError,
        /// Show every screen offline.
        ShowOffline,
        /// Show every screen reconnecting.
        ShowReconnecting,
        /// Show every screen without permission.
        ShowPermissionDenied
    ]
);

const DEVELOPER: &str = "Developer";

#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<GoToScreen>(
        "dev.go-to-screen",
        "Go to a screen",
        DEVELOPER,
        "secondary-alt-o",
        None,
    )]
}

/// Shows every screen in `state` from the menu bar's actions.
pub fn install(cx: &mut App) {
    cx.on_action(|_: &ShowLoading, cx: &mut App| screen::set_state(ScreenState::Loading, cx));
    cx.on_action(|_: &ShowEmpty, cx: &mut App| screen::set_state(ScreenState::Empty, cx));
    cx.on_action(|_: &ShowPopulated, cx: &mut App| {
        screen::set_state(ScreenState::Populated, cx);
    });
    cx.on_action(|_: &ShowError, cx: &mut App| screen::set_state(ScreenState::Error, cx));
    cx.on_action(|_: &ShowOffline, cx: &mut App| screen::set_state(ScreenState::Offline, cx));
    cx.on_action(|_: &ShowReconnecting, cx: &mut App| {
        screen::set_state(ScreenState::Reconnecting, cx);
    });
    cx.on_action(|_: &ShowPermissionDenied, cx: &mut App| {
        screen::set_state(ScreenState::PermissionDenied, cx);
    });
}

/// The menu bar's Developer menu.
#[must_use]
pub fn menu() -> Menu {
    Menu {
        name: "Developer".into(),
        items: vec![
            OsMenuItem::action("Go to a Screen…", GoToScreen),
            OsMenuItem::separator(),
            OsMenuItem::submenu(Menu {
                name: "Screen State".into(),
                items: vec![
                    OsMenuItem::action("Loading", ShowLoading),
                    OsMenuItem::action("Empty", ShowEmpty),
                    OsMenuItem::action("Populated", ShowPopulated),
                    OsMenuItem::action("Error", ShowError),
                    OsMenuItem::action("Offline", ShowOffline),
                    OsMenuItem::action("Reconnecting", ShowReconnecting),
                    OsMenuItem::action("Permission Denied", ShowPermissionDenied),
                ],
                disabled: false,
            }),
        ],
        disabled: false,
    }
}

/// The Developer items of your menu on the rail (ids `dev:…`).
#[must_use]
pub fn menu_items(cx: &App) -> Vec<MenuItem> {
    let now = screen::state(cx);
    vec![
        MenuItem::new("dev:screens", "Go to a screen…")
            .keys(registry::display(cx, "dev.go-to-screen"))
            .group(DEVELOPER),
        MenuItem::new("dev:state", "Screen state")
            .detail(now.label())
            .group(DEVELOPER)
            .submenu(
                ScreenState::ALL
                    .iter()
                    .map(|s| {
                        MenuItem::new(format!("dev:state:{}", s.id()), s.label()).checked(*s == now)
                    })
                    .collect(),
            ),
    ]
}

/// Applies a Developer pick from your menu; false if `id` isn't one.
pub fn pick(id: &str, cx: &mut App) -> bool {
    let Some(state) = id.strip_prefix("dev:state:") else {
        return false;
    };
    if let Some(s) = ScreenState::ALL.iter().find(|s| s.id() == state) {
        screen::set_state(*s, cx);
    }
    true
}

// ── "Go to a screen" ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenPickerEvent {
    Go(&'static str),
}

/// Every screen, by area: type to filter, ↑ ↓, Enter goes there.
pub struct ScreenPicker {
    field: Entity<TextEditor>,
    options: ListBox,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ScreenPickerEvent> for ScreenPicker {}

impl Focusable for ScreenPicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

impl ScreenPicker {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Screen", cx)
                .placeholder("Find a screen")
                .pass_arrows()
        });
        let typed = cx.subscribe_in(
            &field,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let query = field.read(cx).editor().plain_text();
                    view.options.set_query(&query);
                    cx.notify();
                }
                TextEditorEvent::Submit => view.go(cx),
            },
        );
        let items = crate::screens::all()
            .into_iter()
            .map(|s| {
                MenuItem::new(s.id, s.name)
                    .detail(format!("{} · {}", s.place.label(), s.path))
                    .group(s.area)
            })
            .collect();
        Self {
            field,
            options: ListBox::new(items, ""),
            _subscriptions: vec![typed],
        }
    }

    /// The highlighted screen's id.
    #[must_use]
    pub fn active(&self) -> Option<&'static str> {
        let id = self.options.active()?.id.clone();
        crate::screens::by_id(&id).map(|s| s.id)
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.active() {
            cx.emit(ScreenPickerEvent::Go(id));
        }
    }
}

impl Render for ScreenPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let active = self.options.active_pos();
        let mut rows = Vec::new();
        let mut group = None;
        for (pos, item) in self.options.shown().enumerate() {
            if item.group != group {
                group.clone_from(&item.group);
                rows.push(
                    div()
                        .pt(px(space::S2))
                        .px(px(space::S2))
                        .type_style(&typography::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text_muted)
                        .child(item.group.clone().unwrap_or_default())
                        .into_any_element(),
                );
            }
            let id = item.id.clone();
            rows.push(
                div()
                    .id(("screen-option", pos))
                    .role(Role::ListBoxOption)
                    .aria_label(item.label.clone())
                    .aria_selected(pos == active)
                    .when(pos == active, |d| d.aria_active_descendant().bg(c.bg_hover))
                    .flex()
                    .flex_col()
                    .px(px(space::S2))
                    .py(px(space::S1))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(c.bg_hover))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(s) = crate::screens::by_id(&id) {
                            cx.emit(ScreenPickerEvent::Go(s.id));
                        }
                    }))
                    .child(
                        div()
                            .type_style(&typography::BODY)
                            .text_color(c.text_primary)
                            .child(item.label.clone()),
                    )
                    .children(item.detail.clone().map(|d| {
                        div()
                            .truncate()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(d)
                    }))
                    .into_any_element(),
            );
        }
        div()
            .id("screen-picker")
            .debug_selector(|| "screen-picker".into())
            .w(px(520.0))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .on_action(cx.listener(|v, _: &MoveDown, _, cx| {
                v.options.step(Step::Next);
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &MoveUp, _, cx| {
                v.options.step(Step::Prev);
                cx.notify();
            }))
            .child(self.field.clone())
            .child(
                div()
                    .id("screens")
                    .role(Role::ListBox)
                    .aria_label("Screens")
                    .h(px(360.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }
}
