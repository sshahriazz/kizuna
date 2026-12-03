//! The ⌘/ shortcut sheet (§11.2): every shortcut in the registry, grouped, with
//! key caps, in a modal over the scrim.
//!
//! It is a modal inside the window that opened it (not a separate window):
//! focus moves in, Tab stays inside, Esc (or ⌘/ again, or a click on the scrim)
//! closes it and focus goes back to where it was.

use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, deferred, div,
    prelude::*, px, relative,
};

use crate::focus::{self, Axis, FocusReturn, RovingList};
use crate::motion;
use crate::responsive::SizeClass;
use crate::shortcuts::ShortcutRegistry;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Dismiss, FocusGlow, FocusNext, FocusPrev, NextRegion, PrevRegion, ShowShortcuts};

/// Keyboard behaviour that is not a single binding, listed on the sheet too.
const HINTS: [(&str, &str, &str); 2] = [
    (
        "Lists, menus and options",
        "Jump to an item",
        "type its first letters",
    ),
    ("General", "Activate the focused control", "Enter or Space"),
];

/// One row of the sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub category: &'static str,
    pub label: SharedString,
    /// Key caps as shown (`⌘/`); several for a sequence. Empty when unbound.
    pub keys: Vec<String>,
    /// The same keys for screen readers (`Meta+/`), if bound.
    pub aria: Option<String>,
}

/// The rows of the sheet: every registered shortcut, grouped by category, plus hints.
#[must_use]
pub fn entries(cx: &App) -> Vec<Entry> {
    let os = cx.platform_info().os;
    let mut rows = Vec::new();
    if let Some(registry) = cx.try_global::<ShortcutRegistry>() {
        for (category, shortcuts) in registry.by_category() {
            for s in shortcuts {
                let keys = registry
                    .display(s.id, os)
                    .map(|k| k.split(' ').map(str::to_owned).collect())
                    .unwrap_or_default();
                rows.push(Entry {
                    category,
                    label: s.label.into(),
                    keys,
                    aria: registry.aria_keys(s.id, os),
                });
            }
            for &(_, label, keys) in HINTS.iter().filter(|(c, _, _)| *c == category) {
                rows.push(Entry {
                    category,
                    label: label.into(),
                    keys: vec![keys.to_owned()],
                    aria: None,
                });
            }
        }
    }
    rows
}

pub struct ShortcutSheet {
    container: FocusHandle,
    close: FocusHandle,
    rows: RovingList,
    entries: Vec<Entry>,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for ShortcutSheet {}

impl ShortcutSheet {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let entries = entries(cx);
        let labels = entries.iter().map(|e| e.label.clone()).collect();
        Self {
            container: cx.focus_handle(),
            close: cx.focus_handle().tab_stop(true),
            rows: RovingList::new(labels, false, cx),
            entries,
            scroll: ScrollHandle::new(),
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The dialog's container (focus inside it means focus is in the sheet).
    #[must_use]
    pub fn container(&self) -> &FocusHandle {
        &self.container
    }

    /// Which control of the sheet has focus: `"row:<label>"` or `"close"`.
    #[must_use]
    pub fn focused_name(&self, window: &Window) -> Option<String> {
        if self.close.is_focused(window) {
            return Some("close".into());
        }
        self.rows
            .focused(window)
            .map(|i| format!("row:{}", self.entries[i].label))
    }

    fn focus_first(&mut self, window: &mut Window, cx: &mut App) {
        if self.rows.is_empty() {
            window.focus(&self.close, cx);
        } else {
            self.rows.focus(0, window, cx);
        }
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }

    fn row(&self, index: usize, theme: &Theme) -> impl IntoElement + use<> {
        let c = theme.colors;
        let entry = &self.entries[index];
        let first_in_group = index == 0 || self.entries[index - 1].category != entry.category;
        let keys_text = if entry.keys.is_empty() {
            "not bound".to_owned()
        } else {
            entry.keys.join(" then ")
        };
        let caps = entry.keys.iter().map(|k| keycap(k.clone(), theme));
        div()
            .flex()
            .flex_col()
            .when(first_in_group, |d| {
                d.child(
                    div()
                        .id(("sheet-group", index))
                        .role(Role::Heading)
                        .aria_level(3)
                        .aria_label(entry.category)
                        .pt(px(if index == 0 { 0.0 } else { space::S4 }))
                        .pb(px(space::S1))
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_muted)
                        .child(entry.category),
                )
            })
            .child(
                div()
                    .id(("sheet-row", index))
                    .track_focus(&self.rows.handle(index))
                    .role(Role::ListItem)
                    .aria_label(format!("{}: {keys_text}", entry.label))
                    .when_some(entry.aria.clone(), |d, keys| d.aria_keyshortcuts(keys))
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(self.entries.len())
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(space::S2))
                    .px(px(space::S2))
                    .py(px(space::S1_5))
                    .rounded(px(radius::MD))
                    .hover(move |s| s.bg(c.bg_hover))
                    .focus_glow(theme)
                    .child(
                        div()
                            .type_style(&typography::BODY)
                            .child(entry.label.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S1))
                            .children(caps)
                            .when(entry.keys.is_empty(), |d| {
                                d.child(div().text_color(c.text_muted).child("not bound"))
                            }),
                    ),
            )
    }
}

/// A key cap: `⌘/`, `Tab`, `F6`.
#[must_use]
pub fn keycap(text: impl Into<SharedString>, theme: &Theme) -> impl IntoElement {
    let c = theme.colors;
    div()
        .px(px(space::S1_5))
        .py(px(space::S0_5))
        .min_w(px(24.0))
        .flex()
        .justify_center()
        .rounded(px(radius::SM))
        .border_1()
        .border_color(c.border_strong)
        .bg(c.bg_sunken)
        .type_style(&typography::SMALL)
        .text_color(c.text_secondary)
        .child(text.into())
}

impl Render for ShortcutSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rows.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let compact = SizeClass::of(window) == SizeClass::Compact;
        let rows: Vec<_> = (0..self.entries.len())
            .map(|i| self.row(i, &theme))
            .collect();

        let list = focus::roving(
            div()
                .id("shortcut-list")
                .role(Role::List)
                .aria_label("Shortcuts")
                .track_scroll(&self.scroll)
                .overflow_y_scroll()
                .flex_1()
                .min_h_0()
                .px(px(space::S4))
                .pb(px(space::S4))
                .children(rows),
            Axis::Vertical,
            |sheet: &mut Self| &mut sheet.rows,
            |sheet, index, _, _| sheet.scroll.scroll_to_item(index),
            cx,
        );

        let close = div()
            .id("sheet-close")
            .track_focus(&self.close)
            .role(Role::Button)
            .aria_label("Close keyboard shortcuts")
            .aria_keyshortcuts("Escape")
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::S1_5))
            .px(px(space::S2))
            .py(px(space::S1))
            .rounded(px(radius::MD))
            .type_style(&typography::SMALL)
            .text_color(c.text_secondary)
            .hover(move |s| s.bg(c.bg_hover))
            .focus_glow(&theme)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child("Close")
            .child(keycap(
                crate::shortcuts::display(cx, "kit.dismiss").unwrap_or_else(|| "Esc".into()),
                &theme,
            ));

        let dialog = div()
            .id("shortcut-sheet")
            .track_focus(&self.container)
            .role(Role::Dialog)
            .aria_label("Keyboard shortcuts")
            .occlude()
            .on_action(cx.listener(|sheet, _: &FocusNext, window, cx| {
                focus::trap_next(&sheet.container, window, cx);
            }))
            .on_action(cx.listener(|sheet, _: &FocusPrev, window, cx| {
                focus::trap_prev(&sheet.container, window, cx);
            }))
            // F6 does not leave a modal.
            .on_action(|_: &NextRegion, _, _| {})
            .on_action(|_: &PrevRegion, _, _| {})
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(|_, _: &ShowShortcuts, _, cx| cx.emit(DismissEvent)))
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(560.0))
            .max_h(relative(0.85))
            .rounded(px(radius::XL))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_raised)
            .text_color(c.text_primary)
            .shadow(theme.shadow(Elevation::Modal))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(space::S3))
                    .p(px(space::S4))
                    .child(
                        div()
                            .id("sheet-title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label("Keyboard shortcuts")
                            .type_style(&typography::TITLE_2)
                            .child("Keyboard shortcuts"),
                    )
                    .child(close),
            )
            .child(list)
            .with_animation(
                "sheet-enter",
                Animation::new(motion::MODERATE).with_easing(motion::EASE_ENTER.easing()),
                |d, t| d.opacity(t).top(px(8.0 * (1.0 - t))),
            );

        div()
            .id("shortcut-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(if compact { space::S4 } else { space::S8 }))
            .bg(c.scrim)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(DismissEvent)),
            )
            .child(dialog)
    }
}

/// Where a window keeps its shortcut sheet: open or closed, and what to refocus.
#[derive(Default)]
pub struct SheetSlot {
    open: Option<(Entity<ShortcutSheet>, Subscription)>,
    focus_return: FocusReturn,
}

impl SheetSlot {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    #[must_use]
    pub fn sheet(&self) -> Option<&Entity<ShortcutSheet>> {
        self.open.as_ref().map(|(sheet, _)| sheet)
    }

    /// Opens the sheet (or closes it if open). `slot` finds this slot in the view.
    pub fn toggle<V: 'static>(
        &mut self,
        slot: fn(&mut V) -> &mut SheetSlot,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        if self.is_open() {
            self.close(window, cx);
            return;
        }
        self.focus_return.capture(window, cx);
        let sheet = cx.new(ShortcutSheet::new);
        let subscription = cx.subscribe_in(
            &sheet,
            window,
            move |view, _, _: &DismissEvent, window, cx| {
                slot(view).close(window, cx);
                cx.notify();
            },
        );
        sheet.update(cx, |sheet, cx| sheet.focus_first(window, cx));
        self.open = Some((sheet, subscription));
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut App) {
        if self.open.take().is_some() {
            self.focus_return.restore(window, cx);
        }
    }

    /// The sheet over everything else, when open. Add it as the root's last child.
    #[must_use]
    pub fn render(&self) -> Option<impl IntoElement + use<>> {
        self.sheet()
            .map(|sheet| deferred(sheet.clone()).with_priority(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn entries_cover_the_registry_and_hints(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let rows = cx.update(|cx| entries(cx));
        let registered = cx.update(|cx| cx.global::<ShortcutRegistry>().all().len());
        assert_eq!(rows.len(), registered + HINTS.len());
        let sheet = rows
            .iter()
            .find(|r| r.label == "Show keyboard shortcuts")
            .unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(sheet.keys, ["⌘/"]);
        }
        // Grouped: every category's rows are contiguous.
        let mut seen: Vec<&str> = Vec::new();
        for r in &rows {
            if seen.last() != Some(&r.category) {
                assert!(!seen.contains(&r.category), "{} split", r.category);
                seen.push(r.category);
            }
        }
    }
}
