//! The selection toolbar (docs/04 §9.3 *Selection toolbar*; v1's, rebuilt on the press core
//! and K16's tooltips): over a selection in the rich editor, B, I, S, mono and `link` tools on
//! an overlay's fill and shadow (`bg-overlay`, `shadow-3`) with a `border-strong` edge at
//! `line-strong`, `radius-lg`, padded `space-1`; its tools `size-tool`, `space-0-5` apart,
//! `radius-icon-button`, each glyph in its own style, in `text-muted`. The formatting tools are
//! toggles, `bg-selected` with `accent-text` while on (as v1); the link tool opens the link
//! dialog and is heard as having one. It sits
//! `space-1` above the selection's first row (below when there is no room), pinned to the
//! editor so it moves with the text, and fades in and out where it is (§7.3 row 10, fade
//! only).
//!
//! It shows while a selection is in a rich, editable field that has focus (or while the
//! toolbar has it), and makes way for a composition under way, a drag, a menu, a list and the
//! link dialog. It never takes focus as it appears: Alt-F10 moves focus to its first tool
//! (WAI-ARIA, as v1), ← →
//! move between its tools, Home and End jump, Enter or Space presses, Esc goes back to the
//! editor. As v1 built it, the tool last reached is the toolbar's one Tab stop (a roving Tab
//! stop) and Tab and Shift-Tab follow the window's order from there. A tool pressed with the
//! pointer gives focus back to the editor first. Each tool's tooltip names it with its keys.

use std::sync::Arc;

use gpui::{
    A11ySubtreeBuilder, AnchoredPositionMode, AnyElement, App, AppContext as _, Bounds, ClickEvent,
    Context, Div, ElementId, Empty, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, accesskit, div,
    prelude::FluentBuilder as _,
};

use super::stacked;
use crate::button::style::quiet;
use crate::focus::{Axis, RovingList, Step};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::Toward;
use crate::motion::choreography;
use crate::motion::icon::Pose;
use crate::overlay::surface::fill;
use crate::overlay::{Kind, Shown, Side, attach, next_z, tip, tooltip};
use crate::press::{Held, Look, Looks, Press, Status, follow, picture};
use crate::shortcuts::{
    self,
    actions::{Dismiss, SelectFirst, SelectLast, SelectNext, SelectPrev},
};
use crate::text_editor::TextEditor;
use crate::text_editor::commands::{self, id};
use crate::traits::{Clickable as _, Toggleable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The tools, by command id.
const TOOLS: [&str; 5] = id::TOOLBAR;

/// The selection toolbar's view: a small view of its own, so its fade redraws only it.
pub(crate) struct SelectionToolbar {
    editor: WeakEntity<TextEditor>,
    tools: RovingList,
    /// Which tools are on at the selection.
    on: [bool; TOOLS.len()],
    /// The selection's first row, in the frame around the field.
    at: Bounds<Pixels>,
    shown: Shown,
}

impl SelectionToolbar {
    fn new(editor: WeakEntity<TextEditor>, cx: &mut Context<Self>) -> Self {
        let labels = TOOLS.iter().map(|&tool| label(tool, cx)).collect();
        Self {
            editor,
            tools: RovingList::new(labels, false, cx),
            on: [false; TOOLS.len()],
            at: Bounds::default(),
            shown: Shown::new(),
        }
    }

    /// Whether one of its tools has focus.
    pub(super) fn has_focus(&self, window: &Window) -> bool {
        self.tools.focused(window).is_some()
    }

    /// Esc: back to the editor.
    fn back_to_editor(&self, window: &mut Window, cx: &mut App) {
        if let Some(editor) = self.editor.upgrade() {
            let focus = editor.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
    }

    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.tools.go(step, window, cx);
        cx.notify();
    }

    /// Tool `i`: its glyph through the press core, with its tooltip.
    fn tool(
        &self,
        i: usize,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let command = TOOLS[i];
        let on = self.on[i];
        let label = self.tools.labels()[i].clone();
        // The active tool is the toolbar's Tab stop while it shows (v1's roving Tab stop).
        let handle = self.shown.handle(&self.tools.handle(i));
        let id: ElementId = ("selection-tool", i).into();
        let layers = quiet(theme.colors.text_muted, on, theme);
        let editor = self.editor.clone();
        let press = Press::default().focusable(&handle);
        let press = if command == id::LINK {
            // It opens the link dialog: heard as a button that has one, never as on.
            press.a11y_children(|b: &mut A11ySubtreeBuilder| {
                b.parent_node().set_has_popup(accesskit::HasPopup::Dialog);
            })
        } else {
            press.toggle_state(on)
        };
        let press = press.on_click(move |event: &ClickEvent, window, cx| {
            let mouse = matches!(event, ClickEvent::Mouse(_));
            editor
                .update(cx, |t, cx| {
                    if mouse {
                        window.focus(&t.focus, cx);
                    }
                    t.run_command(command, window, cx);
                })
                .ok();
        });
        let looks = layers.resolve(press.status(window, cx), theme);
        let mut el = frame(&id, &label, theme)
            .role(Role::Button)
            .aria_label(label.clone())
            .child(face(command, &looks, theme, cx));
        let shortcut = commands::get(command, cx).and_then(|c| c.shortcut);
        if let Some(keys) = shortcut.and_then(|s| shortcuts::aria_keys(cx, s)) {
            el = el.aria_keyshortcuts(keys);
        }
        let el = press.wire(el, &layers, window, cx);
        let says = shortcut.map_or_else(|| tip(label.clone()), |s| tip(label.clone()).shortcut(s));
        tooltip(el, &id, Some(&handle), says, window, cx).into_any_element()
    }
}

impl Render for SelectionToolbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::menu(&theme.motion, Toward::Up, true);
        let stage = self.shown.stage(Kind::Menu, &entrance, window, cx);
        if stage.is_gone() {
            return Empty.into_any_element();
        }
        self.tools.sync(window);
        let tools: Vec<AnyElement> = (0..TOOLS.len())
            .map(|i| self.tool(i, &theme, window, cx))
            .collect();
        let bar = surface(&theme)
            .id("selection-toolbar")
            .debug_selector(|| "selection-toolbar".to_owned())
            .role(Role::Toolbar)
            .aria_label("Formatting")
            .opacity(stage.opacity())
            .key_context(Axis::Horizontal.key_context())
            .on_action(cx.listener(|t, _: &SelectNext, w, cx| t.step(Step::Next, w, cx)))
            .on_action(cx.listener(|t, _: &SelectPrev, w, cx| t.step(Step::Prev, w, cx)))
            .on_action(cx.listener(|t, _: &SelectFirst, w, cx| t.step(Step::First, w, cx)))
            .on_action(cx.listener(|t, _: &SelectLast, w, cx| t.step(Step::Last, w, cx)))
            .on_action(cx.listener(|t, _: &Dismiss, w, cx| t.back_to_editor(w, cx)))
            .map(|bar| {
                if stage.open {
                    // The text under it is neither hovered nor pressed through it.
                    bar.occlude()
                } else {
                    bar.block_mouse_except_scroll().child(Shown::cover())
                }
            })
            .children(tools);
        attach(self.at, Side::Above, Pixels::ZERO, cx)
            .position_mode(AnchoredPositionMode::Local)
            .child(bar)
            .into_any_element()
    }
}

impl TextEditor {
    /// Alt-F10: focus moves to the selection toolbar, if it is showing (or about to).
    pub(in crate::text_editor) fn focus_toolbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.toolbar_wanted(window, cx) {
            cx.propagate();
            return;
        }
        let view = self.ensure_toolbar(cx);
        view.update(cx, |bar, cx| {
            bar.tools.focus(0, window, cx);
            cx.notify();
        });
        cx.notify();
    }

    /// Whether the selection toolbar is showing (tests).
    #[must_use]
    pub fn toolbar_shown(&self, cx: &App) -> bool {
        self.menus
            .toolbar
            .as_ref()
            .is_some_and(|t| t.read(cx).shown.is_open())
    }

    /// Whether the toolbar is wanted now: a selection in a rich, editable field with focus (in
    /// it or in the toolbar), with nothing else in its way.
    fn toolbar_wanted(&self, window: &Window, cx: &App) -> bool {
        let e = &self.editor;
        let focused = self.focus.is_focused(window)
            || self
                .menus
                .toolbar
                .as_ref()
                .is_some_and(|t| t.read(cx).has_focus(window));
        e.config().rich
            && self.editable()
            && !e.selection().is_empty()
            && e.preedit().is_none()
            && self.drag.is_none()
            && self.menus.drag.is_none()
            && self.menus.popup.is_none()
            && !self.menus.menu.is_open()
            && !self.menus.link.is_open()
            && focused
    }

    /// The open toolbar's view, or a new one (one fading out isn't brought back).
    fn ensure_toolbar(&mut self, cx: &mut Context<Self>) -> Entity<SelectionToolbar> {
        if let Some(view) = self
            .menus
            .toolbar
            .as_ref()
            .filter(|t| t.read(cx).shown.is_open())
        {
            return view.clone();
        }
        let editor = cx.weak_entity();
        let view = cx.new(|cx| SelectionToolbar::new(editor, cx));
        self.menus.toolbar = Some(view.clone());
        self.menus.toolbar_z = next_z(cx);
        view
    }

    /// The toolbar this frame: shown over the selection with its tools' states, closing when
    /// it is no longer wanted, gone once its fade ends.
    pub(super) fn toolbar_element(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row = self
            .selection_bounds()
            .filter(|_| self.toolbar_wanted(window, cx));
        match row {
            Some(row) => {
                let at = self.in_frame(row);
                let on = TOOLS.map(|tool| self.tool_on(tool, cx));
                let view = self.ensure_toolbar(cx);
                // Read in this frame's render of the toolbar, which follows this one.
                view.update(cx, |bar, _| {
                    bar.at = at;
                    bar.on = on;
                });
            }
            None => {
                if let Some(view) = &self.menus.toolbar
                    && view.read(cx).shown.is_open()
                {
                    view.read(cx).shown.close();
                }
            }
        }
        let view = self.menus.toolbar.as_ref()?;
        if view.read(cx).shown.is_gone() {
            self.menus.toolbar = None;
            return None;
        }
        Some(stacked(view.clone(), Kind::Menu, self.menus.toolbar_z))
    }

    /// Whether tool `tool` is on at the selection: a format that is on (the link tool is no
    /// toggle).
    fn tool_on(&self, tool: &str, cx: &App) -> bool {
        commands::get(tool, cx)
            .and_then(|c| c.is_on(&self.editor))
            .unwrap_or(false)
    }
}

/// Tool `tool`'s name (its command's label, without the dialog's ellipsis).
fn label(tool: &str, cx: &App) -> SharedString {
    match commands::get(tool, cx) {
        Some(c) => c.label.trim_end_matches('…').to_owned().into(),
        None => tool.to_owned().into(),
    }
}

/// The toolbar's surface (an overlay's fill and level-3 shadow, a `border-strong` edge), its
/// tools in a row.
fn surface(theme: &Theme) -> Div {
    let (c, s) = (&theme.colors, &theme.space);
    fill(Kind::Menu, theme)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(s.s0_5)
        .p(s.s1)
        .border(theme.line.strong)
        .border_color(c.border_strong)
        .rounded(theme.radius.lg)
}

/// A tool's box: `size-tool` square, `radius-icon-button`, its glyph centred.
fn frame(id: &ElementId, label: &SharedString, theme: &Theme) -> Stateful<Div> {
    let selector = format!("tool:{label}");
    div()
        .id(id.clone())
        .debug_selector(move || selector)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(theme.size.tool)
        .rounded(theme.radius.icon_button)
}

/// A tool's glyph in its own style (bold, italic, struck through, the code face), or the
/// `link` icon, in the tool's colour.
fn face(tool: &str, looks: &Looks, theme: &Theme, cx: &App) -> AnyElement {
    let colour = looks.rest.content.unwrap_or(theme.colors.text_muted);
    if tool == id::LINK {
        let svg = glyph(
            Icon::Link,
            false,
            IconSize::Md.of(theme),
            colour,
            Pose::REST,
            theme,
        );
        return follow(svg, looks, colour).into_any_element();
    }
    let text = &theme.text;
    let style = match tool {
        id::BOLD => text.body_strong.clone(),
        id::ITALIC => text.body.italic(),
        id::CODE => text.code.clone(),
        _ => text.body.clone(),
    };
    let glyph = commands::get(tool, cx).map_or_else(SharedString::default, |c| c.glyph);
    div()
        .type_style(&style)
        .when(tool == id::STRIKE, |d| d.line_through())
        .child(glyph)
        .into_any_element()
}

/// The toolbar held still for the Gallery: B on, I hovered, S with the focus ring, the rest at
/// rest.
pub(super) fn still(theme: &Theme, cx: &App) -> AnyElement {
    let held = [None, Some(Held::Hover), Some(Held::Focus), None, None];
    let tools = TOOLS.iter().enumerate().map(|(i, &tool)| {
        let on = i == 0;
        let name = label(tool, cx);
        let layers = quiet(theme.colors.text_muted, on, theme);
        let id: ElementId = ("still-tool", i).into();
        let el = frame(&id, &name, theme);
        let (el, look) = match held[i] {
            Some(held) => picture(el, &name, &layers, held, false, theme),
            None => {
                let look = layers.resolve(Status::Ready, theme).rest;
                let heard: SharedString = if on {
                    format!("{name}, on").into()
                } else {
                    name.clone()
                };
                let el = el
                    .role(Role::Image)
                    .aria_label(heard)
                    .when_some(look.fill, |el, fill| el.bg(fill))
                    .when_some(look.content, |el, content| el.text_color(content));
                (el, look)
            }
        };
        let looks = still_looks(look);
        el.child(face(tool, &looks, theme, cx)).into_any_element()
    });
    surface(theme)
        .id("selection-toolbar-still")
        .role(Role::Toolbar)
        .aria_label("Formatting")
        .children(tools)
        .into_any_element()
}

/// A look held still: no hover, press or focus of its own.
const fn still_looks(rest: Look) -> Looks {
    Looks {
        rest,
        hover: None,
        pressed: None,
        focus: None,
    }
}
