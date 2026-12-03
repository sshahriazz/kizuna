//! Custom status editor (§6.3 "People"): the content of the "Set a status"
//! dialog. An emoji (a menu of them), a few words, when it clears (a menu)
//! and suggestions that fill all three.
//!
//! Keys: the emoji button, the field (Enter saves), "Clear after", then the
//! suggestions (one tab stop: ↑ ↓, Enter picks).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, TextEditor, TextEditorEvent, TypographyExt, form, typography,
};

use crate::presence::{MyStatus, me};
use crate::{NOW, clock};

/// When a status clears itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearAfter {
    Never,
    /// This many minutes from now.
    Minutes(u32),
    Today,
    ThisWeek,
}

impl ClearAfter {
    /// The choices offered, in order.
    pub const CHOICES: [Self; 6] = [
        Self::Never,
        Self::Minutes(30),
        Self::Minutes(60),
        Self::Minutes(240),
        Self::Today,
        Self::ThisWeek,
    ];

    /// "30 minutes", "Today"…
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Never => "Don't clear".into(),
            Self::Minutes(30) => "30 minutes".into(),
            Self::Minutes(60) => "1 hour".into(),
            Self::Minutes(240) => "4 hours".into(),
            Self::Minutes(m) => format!("Until {}", clock((NOW + m) as i32)),
            Self::Today => "Today".into(),
            Self::ThisWeek => "This week".into(),
        }
    }

    /// "until 11:50", shown after the status.
    #[must_use]
    pub fn until(self) -> Option<String> {
        match self {
            Self::Never => None,
            Self::Minutes(m) => Some(format!("until {}", clock((NOW + m) as i32))),
            Self::Today => Some("until tonight".into()),
            Self::ThisWeek => Some("until Sunday".into()),
        }
    }

    fn id(self) -> String {
        match self {
            Self::Never => "never".into(),
            Self::Minutes(m) => format!("minutes:{m}"),
            Self::Today => "today".into(),
            Self::ThisWeek => "week".into(),
        }
    }
}

/// Suggested statuses: emoji, words, when they clear.
pub const PRESETS: [(&str, &str, ClearAfter); 5] = [
    ("📅", "In a meeting", ClearAfter::Minutes(60)),
    ("🚌", "Commuting", ClearAfter::Minutes(30)),
    ("🤒", "Out sick", ClearAfter::Today),
    ("🌴", "On holiday", ClearAfter::Never),
    ("🏡", "Working remotely", ClearAfter::Today),
];

/// The emoji on offer (the full emoji picker comes with the overlays).
const EMOJI: [&str; 12] = [
    "💬", "🎧", "📅", "🚌", "🤒", "🌴", "🏡", "🍽️", "☕", "🎉", "🔕", "🚀",
];

/// The longest status, in characters.
pub const MAX_LEN: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusEditorEvent {
    /// Enter in the field: save.
    Submit,
}

pub struct StatusEditor {
    emoji: SharedString,
    field: Entity<TextEditor>,
    clear: ClearAfter,
    presets: RovingList,
    emoji_button: FocusHandle,
    emoji_at: TriggerBounds,
    clear_button: FocusHandle,
    clear_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<StatusEditorEvent> for StatusEditor {}

impl Focusable for StatusEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

impl StatusEditor {
    /// The editor, showing your status (or an empty one).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let current = me(cx).status;
        let field =
            cx.new(|cx| TextEditor::single_line("Status", cx).placeholder("What's your status?"));
        if let Some(s) = &current {
            let text = s.text.to_string();
            field.update(cx, |f, cx| f.update_editor(cx, |e| e.insert_text(&text)));
        }
        let submitted =
            cx.subscribe_in(
                &field,
                window,
                |_, _, event: &TextEditorEvent, _, cx| match event {
                    TextEditorEvent::Submit => cx.emit(StatusEditorEvent::Submit),
                    TextEditorEvent::Changed => cx.notify(),
                },
            );
        let labels = PRESETS
            .iter()
            .map(|(_, text, _)| SharedString::from(*text))
            .collect();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            emoji: current
                .as_ref()
                .map_or_else(|| SharedString::from("💬"), |s| s.emoji.clone()),
            field,
            clear: current.map_or(ClearAfter::Today, |s| s.clear),
            presets: RovingList::new(labels, false, cx),
            emoji_button: stop(cx),
            emoji_at: TriggerBounds::default(),
            clear_button: stop(cx),
            clear_at: TriggerBounds::default(),
            menu: Slot::default(),
            _subscriptions: vec![submitted],
        }
    }

    /// The words typed.
    #[must_use]
    pub fn text(&self, cx: &App) -> String {
        self.field.read(cx).editor().plain_text().trim().to_owned()
    }

    #[must_use]
    pub fn emoji(&self) -> &SharedString {
        &self.emoji
    }

    #[must_use]
    pub fn clear_after(&self) -> ClearAfter {
        self.clear
    }

    /// The status to save (`None` when there are no words: no status).
    #[must_use]
    pub fn draft(&self, cx: &App) -> Option<MyStatus> {
        let text: String = self.text(cx).chars().take(MAX_LEN).collect();
        (!text.is_empty()).then(|| MyStatus {
            emoji: self.emoji.clone(),
            text: text.into(),
            clear: self.clear,
        })
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Fills emoji, words and clearing from suggestion `ix`; focus goes to
    /// the field.
    pub fn use_preset(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&(emoji, text, clear)) = PRESETS.get(ix) else {
            return;
        };
        self.emoji = emoji.into();
        self.clear = clear;
        self.field.update(cx, |f, cx| {
            f.update_editor(cx, |e| {
                e.clear();
                e.insert_text(text);
            });
        });
        let field = self.field.read(cx).focus_handle().clone();
        window.focus(&field, cx);
        cx.notify();
    }

    fn open_emoji_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.emoji.clone();
        let items = EMOJI
            .iter()
            .map(|e| MenuItem::new(*e, *e).checked(current.as_ref() == *e))
            .collect();
        self.open_menu(
            "Emoji",
            items,
            self.emoji_at.get(),
            window,
            cx,
            |v, id, _| {
                v.emoji = id.into();
            },
        );
    }

    fn open_clear_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.clear;
        let items = ClearAfter::CHOICES
            .iter()
            .map(|c| MenuItem::new(c.id(), c.label()).checked(*c == current))
            .collect();
        self.open_menu(
            "Clear after",
            items,
            self.clear_at.get(),
            window,
            cx,
            |v, id, _| {
                if let Some(c) = ClearAfter::CHOICES.iter().find(|c| c.id() == id) {
                    v.clear = *c;
                }
            },
        );
    }

    fn open_menu(
        &mut self,
        label: &'static str,
        items: Vec<MenuItem>,
        at: gpui::Bounds<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_pick: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
    ) {
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below(label, items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            on_pick(v, id, cx);
            v.menu.close(window, cx);
            cx.notify();
        });
        self.menu.keep(picked);
    }
}

impl Render for StatusEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.presets.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let emoji = self.emoji.clone();
        focus::name(&self.emoji_button, format!("button:Emoji {emoji}"), cx);
        let emoji_button = div()
            .id("status-emoji")
            .debug_selector(|| "status-emoji".into())
            .track_focus(&self.emoji_button)
            .role(Role::Button)
            .aria_label(format!("Emoji: {emoji}"))
            .aria_expanded(self.menu.is_open())
            .relative()
            .flex_none()
            .size(px(36.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(c.border_control)
            .bg(c.bg_raised)
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(&theme)
            .text_size(px(18.0))
            .on_click(cx.listener(|v, _, w, cx| v.open_emoji_menu(w, cx)))
            .child(emoji)
            .child(self.emoji_at.track());
        let length = self.text(cx).chars().count();
        let clear_label = self.clear.label();
        let presets: Vec<_> = PRESETS
            .iter()
            .enumerate()
            .map(|(i, (emoji, text, clear))| {
                let handle = self.presets.handle(i);
                focus::name(&handle, format!("preset:{text}"), cx);
                div()
                    .id(("preset", i))
                    .debug_selector(move || format!("preset-{i}"))
                    .track_focus(&handle)
                    .role(Role::ListItem)
                    .aria_label(format!("{emoji} {text}, clears: {}", clear.label()))
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(PRESETS.len())
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S2))
                    .py(px(space::S1_5))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(c.bg_hover))
                    .focus_glow(&theme)
                    .on_click(cx.listener(move |v, _, w, cx| v.use_preset(i, w, cx)))
                    .child(div().flex_none().w(px(24.0)).child(*emoji))
                    .child(
                        div()
                            .flex_1()
                            .type_style(&typography::BODY)
                            .text_color(c.text_primary)
                            .child(*text),
                    )
                    .child(
                        div()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(clear.label()),
                    )
            })
            .collect();
        let presets = focus::roving(
            div()
                .id("presets")
                .role(Role::List)
                .aria_label("Suggestions")
                .flex()
                .flex_col()
                .children(presets),
            Axis::Vertical,
            |v: &mut Self| &mut v.presets,
            |_, _, _, _| {},
            cx,
        );
        screen::frame("people.status", "status", cx)
            .h_auto()
            .child(
                div()
                    .w(px(440.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(emoji_button)
                            .child(div().flex_1().child(self.field.clone())),
                    )
                    .child(
                        div()
                            .id("status-length")
                            .type_style(&typography::CAPTION)
                            .text_color(if length > MAX_LEN {
                                c.danger_text
                            } else {
                                c.text_muted
                            })
                            .child(format!("{length} / {MAX_LEN}")),
                    )
                    .child(form::field(
                        "Clear after",
                        div()
                            .relative()
                            .child(
                                select_button(
                                    "clear-after",
                                    "Clear after",
                                    clear_label,
                                    &self.clear_button,
                                    &theme,
                                )
                                .aria_expanded(self.menu.is_open())
                                .on_click(cx.listener(|v, _, w, cx| v.open_clear_menu(w, cx))),
                            )
                            .child(self.clear_at.track()),
                        &theme,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(
                                div()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child("Suggestions"),
                            )
                            .child(presets),
                    ),
            )
            .children(self.menu.render())
    }
}
