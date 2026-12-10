//! The accessibility inspector (docs/04 §11.4, item 3), ported from v1 onto K5's
//! [`a11y::Snapshot`]: a pane beside the main pane that shows what a screen reader gets from
//! the Gallery's window (each element's role, name and state, where keyboard focus is, and what
//! a screen-reader user would trip over, [`Snapshot::problems`]), the settings the interface
//! follows, and text-size controls.
//!
//! ⌘⌥I (Ctrl+Alt+I elsewhere) opens and closes it. It turns the window's tree on the way
//! VoiceOver does ([`a11y::activate`]; the Gallery registers the platform's way at start), then
//! reads the last frame's tree after each frame and redraws only when the tree changed, so it
//! settles one frame after the window does. It leaves its own subtree out
//! ([`Snapshot::without`]).

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Div, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use kizuna_ui_kit::a11y::{self, Node, Snapshot};
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::prelude::Clickable as _;
use kizuna_ui_kit::{ActiveTheme as _, Theme, TypographyExt as _};

/// The inspector's landmark name (a `Complementary` region).
pub const LANDMARK: &str = "Accessibility inspector";

/// How many frames to look for the tree after asking for it: it turns on asynchronously.
const WAIT_FRAMES: usize = 60;

/// The text-size controls: id, name, the step (0 goes back to the system's size) and the
/// shortcut that does the same.
const TEXT_SIZE: [(&str, &str, i8, &str); 3] = [
    ("text-smaller", "Smaller text", -1, "kit.text-smaller"),
    ("text-bigger", "Bigger text", 1, "kit.text-bigger"),
    ("text-reset", "System text size", 0, "kit.text-reset"),
];

/// What the inspector says while the platform can't turn the tree on.
const OFF: &str = "The tree is off: GPUI builds it only while a screen reader asks for it, and \
    this platform cannot ask from here. Turn on VoiceOver, NVDA or Orca.";

pub struct Inspector {
    /// One per text-size control, then "Turn the tree on".
    focus: Vec<FocusHandle>,
    /// The window's tree without the inspector; `None` while it is off.
    tree: Option<Snapshot>,
    problems: Vec<String>,
    /// The platform could not turn the tree on (no activator registered: tests).
    cannot_activate: bool,
    /// Frames left to look for the tree after asking for it.
    frames_left: usize,
}

impl Inspector {
    /// Creates the inspector and turns the window's tree on.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = (0..=TEXT_SIZE.len())
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        let mut this = Self {
            focus,
            tree: None,
            problems: Vec::new(),
            cannot_activate: false,
            frames_left: 0,
        };
        this.activate(window, cx);
        this
    }

    /// The first control, focused when the pane opens.
    #[must_use]
    pub fn first_focus(&self) -> Option<&FocusHandle> {
        self.focus.first()
    }

    /// The tree on show (without the inspector), if it is on.
    #[must_use]
    pub const fn tree(&self) -> Option<&Snapshot> {
        self.tree.as_ref()
    }

    /// What a screen-reader user would trip over in the tree on show.
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Asks the platform for the tree (unless a screen reader already did), then looks for it
    /// for a few frames.
    fn activate(&mut self, window: &mut Window, cx: &App) {
        self.cannot_activate = !window.is_a11y_active() && !a11y::activate(window, cx);
        if !self.cannot_activate {
            self.frames_left = WAIT_FRAMES;
            window.refresh();
        }
    }

    /// Reads the last frame's tree; redraws if it changed. It runs after every frame; headless
    /// test windows run no frame callbacks, so tests call it themselves.
    pub fn read_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tree = window
            .debug_a11y_tree_json()
            .and_then(|json| Snapshot::parse(&json).ok())
            .map(|tree| tree.without(is_inspector));
        if tree.is_none() && self.frames_left > 0 {
            // Not there yet: draw again, and look again after that frame.
            self.frames_left -= 1;
            window.refresh();
        }
        if tree != self.tree {
            self.problems = tree.as_ref().map(Snapshot::problems).unwrap_or_default();
            self.tree = tree;
            cx.notify();
        }
    }

    /// Smaller, bigger, the system's size, and the size now.
    fn text_size(&self, theme: &Theme, cx: &App) -> Stateful<Div> {
        let percent = (a11y::prefs(cx).text_scale() * 100.0).round();
        let controls = TEXT_SIZE
            .iter()
            .zip(&self.focus)
            .map(|(&(id, name, step, keys), focus)| {
                button(id, name)
                    .shortcut(keys)
                    .focusable(focus)
                    .on_click(move |_, _, cx| {
                        if step == 0 {
                            a11y::set_text_scale(None, cx);
                        } else {
                            a11y::step_text_scale(step, cx);
                        }
                    })
            });
        div()
            .id("text-size")
            .role(Role::Toolbar)
            .aria_label("Text size")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space.s2)
            .children(controls)
            .child(para("text-size-now", format!("{percent:.0} %"), theme))
    }

    /// The tree, its summary and its problems; or why it isn't there.
    fn tree_view(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(tree) = &self.tree else {
            if self.cannot_activate {
                return para("tree-off", OFF, theme).into_any_element();
            }
            let turn_on = self.focus.last().map(|focus| {
                button("tree-turn-on", "Turn the tree on")
                    .focusable(focus)
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.activate(window, cx);
                        cx.notify();
                    }))
            });
            return div()
                .flex()
                .flex_col()
                .gap(theme.space.s2)
                .child(para("tree-waiting", "Turning the tree on…", theme))
                .children(turn_on)
                .into_any_element();
        };
        let nodes = tree.root.walk();
        let summary = format!(
            "{} nodes · {} tab stops · focus: {}",
            nodes.len(),
            tree.tab_stops,
            tree.focused.as_deref().unwrap_or("outside this tree")
        );
        let problems = if self.problems.is_empty() {
            para("no-problems", "No problems found.", theme).into_any_element()
        } else {
            let label = format!("{} problems", self.problems.len());
            list("problems", label, theme)
                .children(self.problems.iter().enumerate().map(|(i, problem)| {
                    item(("problem", i), problem.clone())
                        .type_style(&theme.text.caption)
                        .text_color(theme.colors.danger_text)
                        .child(problem.clone())
                }))
                .into_any_element()
        };
        let rows = nodes
            .into_iter()
            .enumerate()
            .map(|(i, (depth, node))| row(i, depth, node, theme));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .child(para("tree-summary", summary, theme))
            .child(problems)
            .child(list("a11y-tree", "Accessibility tree", theme).children(rows))
            .into_any_element()
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // After this frame is drawn, see whether the window's tree changed.
        cx.on_next_frame(window, |view, window, cx| view.read_tree(window, cx));
        let theme = Arc::clone(cx.theme());
        let settings = settings(cx);
        div()
            .id("a11y-inspector")
            .role(Role::Complementary)
            .aria_label(LANDMARK)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme.space.s3)
            .w(theme.layout.panel)
            .h_full()
            .p(theme.space.s4)
            .bg(theme.colors.bg_sidebar)
            .border_l(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .child(heading("inspector-heading", "Accessibility", 2, &theme))
            .child(
                list("a11y-settings", "Settings the interface follows", &theme).children(
                    settings.into_iter().enumerate().map(|(i, setting)| {
                        item(("setting", i), setting.clone())
                            .type_style(&theme.text.small)
                            .child(setting)
                    }),
                ),
            )
            .child(self.text_size(&theme, cx))
            .child(heading(
                "tree-heading",
                "What a screen reader gets",
                3,
                &theme,
            ))
            .child(self.tree_view(&theme, cx))
    }
}

/// The inspector's own subtree, which it leaves out of the tree it shows.
fn is_inspector(node: &Node) -> bool {
    node.role == "Complementary" && node.label.as_deref() == Some(LANDMARK)
}

/// The settings the interface follows, as lines.
fn settings(cx: &App) -> Vec<String> {
    let prefs = a11y::prefs(cx);
    let on_off = |on: bool| if on { "on" } else { "off" };
    let whose = if prefs.text_scale_override.is_some() {
        "yours"
    } else {
        "the system's"
    };
    vec![
        format!("Reduce motion: {}", on_off(prefs.reduces_motion())),
        format!("Increase contrast: {}", on_off(prefs.os.increase_contrast)),
        format!(
            "Text size: {:.0} % ({whose})",
            (prefs.text_scale() * 100.0).round()
        ),
    ]
}

/// One node of the tree: its line, indented by depth, the focused one marked.
fn row(i: usize, depth: usize, node: &Node, theme: &Theme) -> Stateful<Div> {
    let line = node.describe();
    let spoken = if node.focused {
        format!("{line}, has focus")
    } else {
        line.clone()
    };
    #[allow(clippy::cast_precision_loss)]
    let indent = theme.space.s3 * depth as f32;
    item(("node", i), spoken)
        .pl(theme.space.s1 + indent)
        .pr(theme.space.s1)
        .rounded(theme.radius.sm)
        .type_style(&theme.text.code)
        .text_color(theme.colors.text_secondary)
        .when(node.focused, |row| {
            row.bg(theme.colors.bg_selected)
                .text_color(theme.colors.text_primary)
        })
        .child(line)
}

/// A heading at `level`.
fn heading(id: &'static str, text: &'static str, level: usize, theme: &Theme) -> Stateful<Div> {
    let style = if level <= 2 {
        &theme.text.heading
    } else {
        &theme.text.label
    };
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(text)
        .type_style(style)
        .text_color(theme.colors.text_primary)
        .child(text)
}

/// Text a screen reader reads on its own.
fn para(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&theme.text.caption)
        .text_color(theme.colors.text_muted)
        .child(a11y::text(id, text))
}

/// A list a screen reader announces with its name and size.
fn list(id: &'static str, label: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::List)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(theme.space.s1)
}

/// One entry of a [`list`], named by what it says.
fn item(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div().id(id).role(Role::ListItem).aria_label(label)
}
