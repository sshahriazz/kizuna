//! Emoji picker (§6.3 "Overlays"): the content of the popover from the
//! composer's emoji button or "Add a reaction". Search by name or keyword,
//! or browse by category; hands and people take the chosen skin tone. The
//! emoji under focus (or the pointer) is named at the bottom.
//!
//! Keys: the field (↓ goes to the grid, Enter picks the first match), the
//! category tabs (one tab stop: ← → choose), the grid (one tab stop: ← →
//! move by one, ↑ ↓ by a row, ↑ from the top row back to the field, Enter
//! picks), then the skin tone menu.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, Global, InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, actions, div,
    prelude::*, px,
};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::text_editor::MoveDown;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, Shortcut, TextEditor, TextEditorEvent, TypographyExt, typography,
};

use crate::mock::{self, EMOJI, Emoji, EmojiCategory, SkinTone};

actions!(
    overlays,
    [
        /// The emoji a row up in the picker's grid.
        EmojiRowUp,
        /// The emoji a row down in the picker's grid.
        EmojiRowDown
    ]
);

/// Key context of the emoji grid (↑ ↓ move by a row).
pub const GRID: &str = "EmojiGrid";

/// Emoji per row.
pub const COLUMNS: usize = 8;

/// Size of a cell.
const CELL: f32 = 36.0;

/// The picker's shortcuts (register them with the app's).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const LISTS: &str = "Lists, menus and options";
    vec![
        Shortcut::new::<EmojiRowUp>(
            "overlays.emoji-row-up",
            "Emoji picker: a row up",
            LISTS,
            "up",
            Some(GRID),
        ),
        Shortcut::new::<EmojiRowDown>(
            "overlays.emoji-row-down",
            "Emoji picker: a row down",
            LISTS,
            "down",
            Some(GRID),
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmojiEvent {
    /// This emoji (in the chosen skin tone) was picked.
    Pick(SharedString),
}

/// Emoji picked in this run, newest first (app-wide, so every picker's
/// Recent tab shows them).
#[derive(Default)]
struct Picked {
    recent: Vec<&'static str>,
    tone: SkinTone,
}

impl Global for Picked {}

/// The Recent tab: picked in this run, then the usual ones.
#[must_use]
pub fn recent(cx: &App) -> Vec<&'static Emoji> {
    let picked = cx.try_global::<Picked>().map(|p| p.recent.clone());
    let mut out: Vec<&'static Emoji> = Vec::new();
    for glyph in picked
        .unwrap_or_default()
        .into_iter()
        .chain(mock::RECENT_EMOJI)
    {
        if let Some(e) = mock::emoji(glyph)
            && !out.iter().any(|o| o.glyph == e.glyph)
        {
            out.push(e);
        }
    }
    out.truncate(2 * COLUMNS);
    out
}

/// The emoji whose name or keywords start with `query`'s words.
#[must_use]
pub fn find(query: &str) -> Vec<&'static Emoji> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    EMOJI
        .iter()
        .filter(|e| {
            words.iter().all(|w| {
                e.name
                    .split([' ', '-'])
                    .any(|n| n.to_lowercase().starts_with(w.as_str()))
                    || e.keywords.iter().any(|k| k.starts_with(w.as_str()))
            })
        })
        .collect()
}

pub struct EmojiPicker {
    field: Entity<TextEditor>,
    category: EmojiCategory,
    tabs: RovingList,
    shown: Vec<&'static Emoji>,
    grid: RovingList,
    scroll: ScrollHandle,
    hovered: Option<usize>,
    tone: SkinTone,
    tone_button: FocusHandle,
    tone_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EmojiEvent> for EmojiPicker {}

impl Focusable for EmojiPicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

impl EmojiPicker {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Search emoji", cx)
                .placeholder("Search emoji")
                .pass_arrows()
        });
        let typed =
            cx.subscribe_in(
                &field,
                window,
                |view, _, event: &TextEditorEvent, _, cx| match event {
                    TextEditorEvent::Changed => view.refresh(cx),
                    TextEditorEvent::Submit => view.pick(0, cx),
                },
            );
        let tabs = RovingList::new(
            EmojiCategory::ALL
                .iter()
                .map(|c| SharedString::from(c.label()))
                .collect(),
            false,
            cx,
        );
        let tone = cx
            .try_global::<Picked>()
            .map(|p| p.tone)
            .unwrap_or_default();
        let mut view = Self {
            field,
            category: EmojiCategory::Smileys,
            tabs,
            shown: Vec::new(),
            grid: RovingList::new(Vec::new(), false, cx),
            scroll: ScrollHandle::new(),
            hovered: None,
            tone,
            tone_button: cx.focus_handle().tab_stop(true),
            tone_at: TriggerBounds::default(),
            menu: Slot::default(),
            _subscriptions: vec![typed],
        };
        view.set_category(EmojiCategory::Recent, cx);
        view
    }

    /// The words typed.
    #[must_use]
    pub fn query(&self, cx: &App) -> String {
        self.field.read(cx).editor().plain_text()
    }

    #[must_use]
    pub fn category(&self) -> EmojiCategory {
        self.category
    }

    #[must_use]
    pub fn tone(&self) -> SkinTone {
        self.tone
    }

    /// The emoji in the grid, as drawn (skin tone applied).
    #[must_use]
    pub fn shown(&self) -> Vec<String> {
        self.shown.iter().map(|e| self.glyph(e)).collect()
    }

    /// The emoji named at the bottom: under focus, else under the pointer,
    /// else the first.
    #[must_use]
    pub fn active(&self, window: &Window) -> Option<&'static Emoji> {
        let ix = self
            .grid
            .focused(window)
            .or(self.hovered)
            .unwrap_or_default();
        self.shown.get(ix).copied()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn glyph(&self, e: &Emoji) -> String {
        if e.tones {
            self.tone.apply(e.glyph)
        } else {
            e.glyph.to_owned()
        }
    }

    /// Shows one category (the search clears).
    pub fn set_category(&mut self, category: EmojiCategory, cx: &mut Context<Self>) {
        self.category = category;
        if let Some(ix) = EmojiCategory::ALL.iter().position(|c| *c == category) {
            self.tabs.select(ix);
        }
        if !self.query(cx).is_empty() {
            self.field
                .update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        }
        self.refresh(cx);
    }

    pub fn set_tone(&mut self, tone: SkinTone, cx: &mut Context<Self>) {
        self.tone = tone;
        cx.default_global::<Picked>().tone = tone;
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.query(cx);
        self.shown = if query.trim().is_empty() {
            match self.category {
                EmojiCategory::Recent => recent(cx),
                category => EMOJI.iter().filter(|e| e.category == category).collect(),
            }
        } else {
            find(&query)
        };
        let labels = self
            .shown
            .iter()
            .map(|e| SharedString::from(e.name))
            .collect();
        self.grid = RovingList::new(labels, false, cx);
        self.hovered = None;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Picks the emoji at `ix` in the grid.
    pub fn pick(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(e) = self.shown.get(ix).copied() else {
            return;
        };
        let glyph = self.glyph(e);
        let picked = cx.default_global::<Picked>();
        picked.recent.retain(|g| *g != e.glyph);
        picked.recent.insert(0, e.glyph);
        cx.emit(EmojiEvent::Pick(glyph.into()));
    }

    /// ↑ ↓ in the grid: a row up or down; up from the top row: the field.
    fn row(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.grid.sync(window);
        let at = self.grid.active();
        if down {
            let next = at + COLUMNS;
            if next < self.grid.len() {
                self.grid.focus(next, window, cx);
            } else if at / COLUMNS < (self.grid.len().saturating_sub(1)) / COLUMNS {
                // The last row is short: its last emoji.
                self.grid.focus(self.grid.len() - 1, window, cx);
            }
        } else if at >= COLUMNS {
            self.grid.focus(at - COLUMNS, window, cx);
        } else {
            let field = self.field.read(cx).focus_handle().clone();
            window.focus(&field, cx);
        }
        self.reveal();
        cx.notify();
    }

    fn reveal(&self) {
        self.scroll.scroll_to_item(self.grid.active());
    }

    fn enter_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.grid.is_empty() {
            let at = self.grid.active();
            self.grid.focus(at, window, cx);
            self.reveal();
            cx.notify();
        }
    }

    fn open_tones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.tone_at.get();
        let current = self.tone;
        let items = SkinTone::ALL
            .iter()
            .map(|t| {
                MenuItem::new(t.id(), t.label())
                    .glyph(t.apply("✋"))
                    .checked(*t == current)
            })
            .collect();
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below("Skin tone", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            if let Some(t) = SkinTone::ALL.iter().find(|t| t.id() == id.as_ref()) {
                v.set_tone(*t, cx);
            }
            v.menu.close(window, cx);
        });
        self.menu.keep(picked);
    }

    fn tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let searching = !self.query(cx).trim().is_empty();
        let tabs: Vec<_> = EmojiCategory::ALL
            .iter()
            .enumerate()
            .map(|(i, cat)| {
                let on = *cat == self.category && !searching;
                let handle = self.tabs.handle(i);
                let cat = *cat;
                focus::name(&handle, format!("tab:{}", cat.label()), cx);
                div()
                    .id(("emoji-tab", i))
                    .debug_selector(move || format!("emoji-tab-{}", cat.label()))
                    .track_focus(&handle)
                    .role(Role::Tab)
                    .aria_label(cat.label())
                    .aria_selected(on)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(EmojiCategory::ALL.len())
                    .relative()
                    .flex_none()
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_t(px(radius::MD))
                    .cursor_pointer()
                    .when(!on, |d| d.opacity(0.7))
                    .hover(|s| s.bg(c.bg_hover).opacity(1.0))
                    .focus_glow(&theme)
                    .on_click(cx.listener(move |v, _, _, cx| v.set_category(cat, cx)))
                    .child(div().text_size(px(16.0)).child(cat.glyph()))
                    .when(on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left(px(space::S1))
                                .right(px(space::S1))
                                .h(px(2.0))
                                .rounded_full()
                                .bg(c.accent_solid),
                        )
                    })
            })
            .collect();
        focus::roving(
            div()
                .id("emoji-tabs")
                .role(Role::TabList)
                .aria_label("Categories")
                .flex()
                .justify_between()
                .border_b_1()
                .border_color(c.border_subtle)
                .children(tabs),
            Axis::Horizontal,
            |v: &mut Self| &mut v.tabs,
            |v, ix, _, cx| {
                if let Some(cat) = EmojiCategory::ALL.get(ix) {
                    v.set_category(*cat, cx);
                }
            },
            cx,
        )
        .into_any_element()
    }
}

impl Render for EmojiPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.grid.sync(window);
        self.tabs.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let searching = !self.query(cx).trim().is_empty();
        let heading = if searching {
            "Search results"
        } else {
            self.category.label()
        };
        let total = self.shown.len();
        let cells: Vec<_> = self
            .shown
            .clone()
            .into_iter()
            .enumerate()
            .map(|(i, e)| {
                let handle = self.grid.handle(i);
                let glyph = self.glyph(e);
                focus::name(&handle, format!("emoji:{}", e.name), cx);
                let name = e.name;
                div()
                    .id(("emoji", i))
                    .debug_selector(move || format!("emoji-{name}"))
                    .track_focus(&handle)
                    .role(Role::ListItem)
                    .aria_label(e.name)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(total)
                    .flex_none()
                    .size(px(CELL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .text_size(px(22.0))
                    .hover(|s| s.bg(c.bg_hover))
                    .focus_glow(&theme)
                    .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                        if *on {
                            v.hovered = Some(i);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |v, _, _, cx| v.pick(i, cx)))
                    .child(glyph)
            })
            .collect();
        let grid = focus::roving(
            div()
                .id("emoji-grid")
                .role(Role::List)
                .aria_label(heading)
                .child(
                    div()
                        .id("emoji-cells")
                        .key_context(GRID)
                        .on_action(cx.listener(|v, _: &EmojiRowUp, w, cx| v.row(false, w, cx)))
                        .on_action(cx.listener(|v, _: &EmojiRowDown, w, cx| v.row(true, w, cx)))
                        .h(px(5.0 * CELL + 4.0 * space::S0_5))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .flex()
                        .flex_wrap()
                        .content_start()
                        .gap(px(space::S0_5))
                        .children(cells),
                ),
            Axis::Horizontal,
            |v: &mut Self| &mut v.grid,
            |v, _, _, cx| {
                v.reveal();
                cx.notify();
            },
            cx,
        );
        let active = self.active(window);
        let tone_glyph = self.tone.apply("✋");
        let footer = div()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .pt(px(space::S2))
            .border_t_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .id("emoji-active")
                    .role(Role::Status)
                    .aria_label(active.map_or(SharedString::default(), |e| e.name.into()))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .children(
                        active.map(|e| div().flex_none().text_size(px(24.0)).child(self.glyph(e))),
                    )
                    .children(active.map(|e| {
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::SMALL)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c.text_primary)
                                    .child(e.name),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(
                                        e.keywords
                                            .iter()
                                            .map(|k| format!(":{k}:"))
                                            .collect::<Vec<_>>()
                                            .join(" "),
                                    ),
                            )
                    })),
            )
            .child(
                div()
                    .relative()
                    .child(
                        select_button(
                            "emoji-tone",
                            "Skin tone",
                            tone_glyph,
                            &self.tone_button,
                            &theme,
                        )
                        .compact()
                        .aria_label(format!("Skin tone: {}", self.tone.label()))
                        .aria_expanded(self.menu.is_open())
                        .on_click(cx.listener(|v, _, w, cx| v.open_tones(w, cx))),
                    )
                    .child(self.tone_at.track()),
            );
        let query = self.query(cx);
        div()
            .id("emoji-picker")
            .debug_selector(|| "emoji-picker".into())
            .w(px(
                COLUMNS as f32 * CELL + (COLUMNS - 1) as f32 * space::S0_5
            ))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .on_action(cx.listener(|v, _: &MoveDown, w, cx| v.enter_grid(w, cx)))
            .child(self.field.clone())
            .child(self.tabs(cx))
            .child(
                div()
                    .id("emoji-heading")
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label(heading)
                    .type_style(&typography::CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text_muted)
                    .child(heading),
            )
            .child(
                div().h(px(5.0 * CELL + 4.0 * space::S0_5)).child(
                    screen::frame("overlays.emoji", "emoji", cx)
                        .empty(
                            Icon::Smile,
                            "No emoji found",
                            format!("Nothing is called \u{201c}{}\u{201d}.", query.trim()),
                        )
                        .when(total == 0, |f| f.state(ScreenState::Empty))
                        .child(grid),
                ),
            )
            .child(footer)
            .children(self.menu.render())
    }
}
