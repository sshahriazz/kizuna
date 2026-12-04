//! The accessibility inspector (§11.3, slice 1.3): a pane that shows what a
//! screen reader gets from its window (each element's role, name and state,
//! where keyboard focus is, and anything a screen-reader user would trip
//! over), plus the OS settings the UI follows and the text size.
//!
//! Any window can host it (the Gallery does, ⌘⌥I). It reads the previous
//! frame's tree after each frame and redraws only when the tree changed, so it
//! settles one frame after the window does. It leaves its own subtree out.

use std::time::Duration;

use gpui::{Context, FocusHandle, Render, Role, ScrollHandle, Task, Window, div, prelude::*, px};

use crate::{caption, control, heading, item, list, para, subheading};
use kizuna_ui_kit::a11y::{self, Snapshot};
use kizuna_ui_kit::shortcuts;
use kizuna_ui_kit::theme::ActiveTheme;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::typography::{self, TypographyExt};

/// The inspector's landmark name (it is a `Complementary` region).
pub const LANDMARK: &str = "Accessibility inspector";

/// How often, and how many times, to look again while the tree is turning on.
const WAIT_STEP: Duration = Duration::from_millis(200);
const WAIT_STEPS: usize = 15;

pub struct Inspector {
    smaller: FocusHandle,
    bigger: FocusHandle,
    reset: FocusHandle,
    turn_on: FocusHandle,
    /// The window's tree without the inspector; `None` while it is off.
    tree: Option<Snapshot>,
    problems: Vec<String>,
    /// The platform could not turn the tree on (tests, or no activator).
    cannot_activate: bool,
    scroll: ScrollHandle,
    _waiting: Option<Task<()>>,
}

impl Inspector {
    /// Creates the inspector and turns the window's tree on.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut this = Self {
            smaller: stop(cx),
            bigger: stop(cx),
            reset: stop(cx),
            turn_on: stop(cx),
            tree: None,
            problems: Vec::new(),
            cannot_activate: false,
            scroll: ScrollHandle::new(),
            _waiting: None,
        };
        this.activate(window, cx);
        this
    }

    /// The first control, focused when the pane opens.
    #[must_use]
    pub fn first_focus(&self) -> &FocusHandle {
        &self.smaller
    }

    /// A stable name for the focused control (`"smaller"`, `"bigger"`, …).
    #[must_use]
    pub fn focused_name(&self, window: &Window) -> Option<&'static str> {
        [
            ("smaller", &self.smaller),
            ("bigger", &self.bigger),
            ("reset", &self.reset),
            ("turn-on", &self.turn_on),
        ]
        .into_iter()
        .find(|(_, h)| h.is_focused(window))
        .map(|(name, _)| name)
    }

    /// The tree on show (without the inspector), if it is on.
    #[must_use]
    pub fn tree(&self) -> Option<&Snapshot> {
        self.tree.as_ref()
    }

    /// Asks the platform for the tree, then looks for it for a few frames
    /// (it turns on asynchronously).
    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_a11y_active() {
            return;
        }
        self.cannot_activate = !a11y::activate(window, cx);
        if self.cannot_activate {
            return;
        }
        window.refresh();
        self._waiting = Some(cx.spawn_in(window, async move |this, cx| {
            for _ in 0..WAIT_STEPS {
                cx.background_executor().timer(WAIT_STEP).await;
                let found = this
                    .update_in(cx, |view, window, cx| {
                        window.refresh();
                        view.inspect(window, cx);
                        view.tree.is_some()
                    })
                    .unwrap_or(true);
                if found {
                    break;
                }
            }
        }));
    }

    /// Reads the last frame's tree; redraws if it changed.
    fn inspect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tree = window
            .debug_a11y_tree_json()
            .and_then(|json| Snapshot::parse(&json).ok())
            .map(|s| s.without(is_inspector));
        if tree != self.tree {
            self.problems = tree.as_ref().map(Snapshot::problems).unwrap_or_default();
            self.tree = tree;
            cx.notify();
        }
    }
}

fn is_inspector(node: &a11y::Node) -> bool {
    node.role == "Complementary" && node.label.as_deref() == Some(LANDMARK)
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // After this frame is drawn, see whether the window's tree changed.
        cx.on_next_frame(window, |view, window, cx| view.inspect(window, cx));

        let theme = cx.theme().clone();
        let c = theme.colors;
        let prefs = a11y::prefs(cx);
        let scale = prefs.text_scale();
        let percent = (scale * 100.0).round();
        let whose = if prefs.text_scale_override.is_some() {
            "yours"
        } else {
            "the system's"
        };
        let settings = [
            format!("Reduce motion: {}", on_off(prefs.os.reduce_motion)),
            format!(
                "Increase contrast: {}{}",
                on_off(prefs.os.increase_contrast),
                if prefs.os.increase_contrast {
                    " (Follow system uses High contrast)"
                } else {
                    ""
                }
            ),
            format!(
                "Reduce transparency: {} (recorded; nothing is translucent yet)",
                on_off(prefs.os.reduce_transparency)
            ),
            format!("Text size: {percent:.0} % ({whose})"),
        ];

        let keys = |id: &str| shortcuts::aria_keys(cx, id).unwrap_or_default();
        let size_button = |id: &'static str,
                           focus: &FocusHandle,
                           label: &'static str,
                           text: &'static str,
                           shortcut: &str| {
            control(id, focus, Role::Button, &theme)
                .aria_label(label)
                .aria_keyshortcuts(keys(shortcut))
                .bg(c.bg_hover)
                .child(text)
        };
        let text_size = div()
            .id("text-size")
            .role(Role::Toolbar)
            .aria_label("Text size")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(space::S2))
            .child(
                size_button(
                    "text-smaller",
                    &self.smaller,
                    "Smaller text",
                    "A−",
                    "kit.text-smaller",
                )
                .cursor_pointer()
                .on_click(|_, _, cx| a11y::step_text_scale(-1, cx)),
            )
            .child(
                size_button(
                    "text-bigger",
                    &self.bigger,
                    "Bigger text",
                    "A+",
                    "kit.text-bigger",
                )
                .cursor_pointer()
                .on_click(|_, _, cx| a11y::step_text_scale(1, cx)),
            )
            .child(
                size_button(
                    "text-reset",
                    &self.reset,
                    "Text size as the system's",
                    "Reset",
                    "kit.text-reset",
                )
                .cursor_pointer()
                .on_click(|_, _, cx| a11y::set_text_scale(None, cx)),
            )
            .child(caption(format!("{percent:.0} %"), c.text_muted));

        let tree: gpui::AnyElement = match &self.tree {
            Some(tree) => {
                let nodes = tree.root.walk();
                let summary = format!(
                    "{} nodes · {} tab stops · focus: {}",
                    nodes.len(),
                    tree.tab_stops,
                    tree.focused.as_deref().unwrap_or("outside this tree")
                );
                let problems = if self.problems.is_empty() {
                    para("no-problems", "No problems found.", c.success_text).into_any_element()
                } else {
                    list("problems", format!("{} problems", self.problems.len()))
                        .flex()
                        .flex_col()
                        .gap(px(space::S1))
                        .children(self.problems.iter().enumerate().map(|(i, p)| {
                            item(("problem", i), p.clone())
                                .type_style(&typography::CAPTION)
                                .text_color(c.danger_text)
                                .child(p.clone())
                        }))
                        .into_any_element()
                };
                let rows = nodes.into_iter().enumerate().map(|(i, (depth, node))| {
                    let line = node.describe();
                    let spoken = if node.focused {
                        format!("{line}, has focus")
                    } else {
                        line.clone()
                    };
                    #[allow(clippy::cast_precision_loss)]
                    let indent = depth as f32 * space::S3;
                    item(("node", i), spoken)
                        .pl(px(indent + space::S1))
                        .pr(px(space::S1))
                        .rounded(px(radius::SM))
                        .font_family(typography::MONO)
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_secondary)
                        .when(node.focused, |d| {
                            d.bg(c.bg_selected).text_color(c.text_primary)
                        })
                        .child(line)
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(para("tree-summary", summary, c.text_muted))
                    .child(problems)
                    .child(
                        list("a11y-tree", "Accessibility tree")
                            .flex()
                            .flex_col()
                            .children(rows),
                    )
                    .into_any_element()
            }
            None if self.cannot_activate => para(
                "tree-off",
                "The tree is off: GPUI builds it only while a screen reader asks for it, \
                 and this platform cannot ask from here. Turn on VoiceOver, NVDA or Orca.",
                c.text_muted,
            )
            .into_any_element(),
            None => div()
                .flex()
                .flex_col()
                .gap(px(space::S2))
                .child(para("tree-waiting", "Turning the tree on…", c.text_muted))
                .child(
                    control("tree-turn-on", &self.turn_on, Role::Button, &theme)
                        .aria_label("Turn the tree on")
                        .bg(c.bg_hover)
                        .active(|s| s.opacity(0.75))
                        .cursor_pointer()
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.activate(window, cx);
                            cx.notify();
                        }))
                        .child("Turn the tree on"),
                )
                .into_any_element(),
        };

        div()
            .id("a11y-inspector")
            .role(Role::Complementary)
            .aria_label(LANDMARK)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .p(px(space::S4))
            .bg(c.bg_sidebar)
            .text_color(c.text_primary)
            .child(heading("Accessibility", "inspector-heading"))
            .child(
                list("a11y-settings", "Settings the interface follows")
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .children(settings.into_iter().enumerate().map(|(i, s)| {
                        item(("setting", i), s.clone())
                            .type_style(&typography::SMALL)
                            .child(s)
                    })),
            )
            .child(text_size)
            .child(subheading("tree-heading", "What a screen reader gets"))
            .child(tree)
    }
}
