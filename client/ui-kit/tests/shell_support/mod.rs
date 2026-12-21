//! A small fixture shell for the pane tests (moved from v1's app shell tests): a rail, the
//! sidebar and the right panel as kit [`Pane`]s, their splitters, and the main pane as a cached
//! view, arranged by `shell::arrange` each render, with F6 regions and the shell's toggles.

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Entity, KeyUpEvent, Keystroke, StyleRefinement, TestAppContext, VisualTestContext, px, size,
};
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::focus::{self, Regions};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::shell::{
    Edge, Pane, PaneFill, PaneSizes, Placement, Side, ToggleRightPanel, ToggleSidebar, arrange,
    splitter,
};
use kizuna_ui_kit::theme::{self, Mode, Preferences};

pub const SIDEBAR: &str = "sidebar";
pub const MAIN: &str = "main";
pub const DETAILS: &str = "details";

/// A region's content: its F6 container and one button, counting its renders.
pub struct Column {
    container: FocusHandle,
    button: FocusHandle,
    label: &'static str,
    pub renders: Rc<Cell<usize>>,
}

impl Render for Column {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let label = self.label;
        focus::name_with(&self.container, || format!("region:{label}"), cx);
        focus::name_with(&self.button, || format!("button:{label}"), cx);
        div().track_focus(&self.container).size_full().child(
            div()
                .id(self.label)
                .track_focus(&self.button)
                .child(self.label),
        )
    }
}

pub struct Shell {
    root: FocusHandle,
    pub sizes: PaneSizes,
    pub peek: bool,
    pub regions: Regions,
    pub sidebar: Entity<Pane>,
    pub right: Entity<Pane>,
    main: Entity<Column>,
    pub main_renders: Rc<Cell<usize>>,
    /// The panes' contents' renders: drawn once per open or close, not each frame.
    pub sidebar_renders: Rc<Cell<usize>>,
    pub details_renders: Rc<Cell<usize>>,
    sidebar_splitter: FocusHandle,
    right_splitter: FocusHandle,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let regions = Regions::new(&[SIDEBAR, MAIN, DETAILS], cx);
        let main_renders = Rc::new(Cell::new(0));
        let column = |label: &'static str, renders: Rc<Cell<usize>>, cx: &mut Context<Self>| {
            let container = regions.container(label).clone();
            cx.new(|cx| Column {
                container,
                button: cx.focus_handle().tab_stop(true),
                label,
                renders,
            })
        };
        let (sidebar_renders, details_renders) = (Rc::default(), Rc::default());
        let sidebar_column = column(SIDEBAR, Rc::clone(&sidebar_renders), cx);
        let main = column(MAIN, main_renders.clone(), cx);
        let details_column = column(DETAILS, Rc::clone(&details_renders), cx);
        let this = cx.weak_entity();
        // A pane that closes with focus in it gives it to the main pane.
        let fallback = regions.container(MAIN).clone();
        let sidebar = cx.new(|cx| {
            let this = this.clone();
            let pane = Pane::new(
                SIDEBAR,
                Side::Left,
                PaneFill::Sidebar,
                sidebar_column,
                &fallback,
                cx,
            );
            pane.on_dismiss(move |_, cx| {
                this.update(cx, |shell, cx| {
                    shell.peek = false;
                    cx.notify();
                })
                .ok();
            })
        });
        let right = cx.new(|cx| {
            let pane = Pane::new(
                DETAILS,
                Side::Right,
                PaneFill::App,
                details_column,
                &fallback,
                cx,
            );
            pane.on_dismiss(move |_, cx| {
                this.update(cx, |shell, cx| {
                    shell.sizes.right_open = false;
                    cx.notify();
                })
                .ok();
            })
        });
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Self {
            root,
            sizes: PaneSizes::default(),
            peek: false,
            regions,
            sidebar,
            right,
            main,
            main_renders,
            sidebar_renders,
            details_renders,
            sidebar_splitter: cx.focus_handle().tab_stop(true),
            right_splitter: cx.focus_handle().tab_stop(true),
        }
    }

    fn class(window: &Window, cx: &App) -> SizeClass {
        SizeClass::from_width(window.viewport_size().width, &cx.theme().layout)
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        if Self::class(window, cx) == SizeClass::Compact {
            self.peek = !self.peek;
            if self.peek {
                self.regions.focus(SIDEBAR, window, cx);
            }
        } else {
            self.sizes.sidebar_collapsed = !self.sizes.sidebar_collapsed;
        }
        cx.notify();
    }

    fn toggle_right(&mut self, _: &ToggleRightPanel, _: &mut Window, cx: &mut Context<Self>) {
        self.sizes.right_open = !self.sizes.right_open;
        cx.notify();
    }

    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        let right_over = self.right.read(cx).placement().is_over();
        if self.peek {
            self.peek = false;
        } else if right_over {
            self.sizes.right_open = false;
        } else {
            return;
        }
        self.regions.focus(MAIN, window, cx);
        cx.notify();
    }

    fn resize_sidebar(&mut self, width: Option<Pixels>, cx: &mut Context<Self>) {
        match width {
            Some(w) => {
                self.sizes.sidebar = Some(w);
                self.sizes.sidebar_collapsed = false;
            }
            None => self.sizes.sidebar_collapsed = true,
        }
        cx.notify();
    }
}

fn regions(shell: &mut Shell) -> &mut Regions {
    &mut shell.regions
}

/// F6 landed in the hidden compact sidebar: open it over the main pane.
fn reveal(shell: &mut Shell, name: &'static str, _: &mut Window, cx: &mut Context<Shell>) {
    if name == SIDEBAR {
        shell.peek = true;
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let l = &theme.layout;
        let width = window.viewport_size().width;
        let class = SizeClass::from_width(width, l);
        let a = arrange(self.sizes, width, class, self.peek, &theme);
        self.sidebar.update(cx, |p, _| p.set_placement(a.sidebar));
        self.right.update(cx, |p, _| p.set_placement(a.right));
        self.regions
            .set_revealable(SIDEBAR, class == SizeClass::Compact);
        let this = cx.weak_entity();
        let root = div()
            .id("shell")
            .track_focus(&self.root)
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::toggle_right))
            .on_action(cx.listener(Self::dismiss));
        let root = focus::region_keys(root, regions, reveal, cx);
        let mut row = focus::window_keys(root)
            .relative()
            .flex()
            .size_full()
            .bg(theme.colors.bg_app)
            .child(div().flex_none().h_full().w(l.rail))
            .child(self.sidebar.clone());
        if a.sidebar_splitter {
            let docked = match a.sidebar {
                Placement::Docked(w) => Some(w),
                _ => None,
            };
            let this = this.clone();
            row = row.child(
                splitter(
                    "sidebar-splitter",
                    "Sidebar width",
                    &self.sidebar_splitter,
                    Edge::Right,
                    docked,
                    l,
                    move |w, _, cx| {
                        this.update(cx, |shell, cx| shell.resize_sidebar(w, cx))
                            .ok();
                    },
                )
                .collapsible(self.sizes.sidebar_width(l))
                .line(self.sidebar.read(cx).settled()),
            );
        }
        row = row.child(
            div()
                .id(MAIN)
                .debug_selector(|| MAIN.into())
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    self.main
                        .clone()
                        .cached(StyleRefinement::default().size_full()),
                ),
        );
        if let Placement::Docked(w) = a.right {
            row = row.child(
                splitter(
                    "right-splitter",
                    "Details width",
                    &self.right_splitter,
                    Edge::Left,
                    Some(w),
                    l,
                    move |w, _, cx| {
                        this.update(cx, |shell, cx| {
                            if let Some(w) = w {
                                shell.sizes.right = Some(w);
                                cx.notify();
                            }
                        })
                        .ok();
                    },
                )
                .panel(l)
                .line(self.right.read(cx).settled()),
            );
        }
        row.child(self.right.clone())
    }
}

/// A shell `width` px wide in a headless window, with the kit and its shortcuts set up
/// (light, so the theme is fixed). `zeroed`: motion zeroed, so panes open and shut at once.
pub fn open(
    cx: &mut TestAppContext,
    width: f32,
    zeroed: bool,
) -> (Entity<Shell>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        // The kit's init registers the shell's shortcuts too.
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(zeroed, cx);
    });
    let (view, cx) = cx.add_window_view(Shell::new);
    cx.simulate_resize(size(px(width), px(800.0)));
    cx.run_until_parked();
    (view, cx)
}

/// The focus name of what has focus, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` and returns what has focus.
pub fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    focused(cx)
}

/// Enter or Space: a control clicks on key-up, so send both halves.
pub fn activate(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("a key GPUI knows");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// Tabs until `name` has focus.
pub fn tab_to(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..20 {
        if press(cx, "tab") == name {
            return;
        }
    }
    panic!("never reached {name}");
}

pub fn sizes(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PaneSizes {
    shell.read_with(cx, |s, _| s.sizes)
}

/// How wide the element `selector` was drawn, if it was.
pub fn width(cx: &mut VisualTestContext, selector: &'static str) -> Option<Pixels> {
    cx.debug_bounds(selector).map(|b| b.size.width)
}

/// The window's layout tokens.
pub fn layout(cx: &mut VisualTestContext) -> kizuna_ui_kit::tokens::Layout {
    cx.update(|_, cx| cx.theme().layout)
}

/// The width of a splitter's line.
pub fn line(cx: &mut VisualTestContext) -> Pixels {
    cx.update(|_, cx| cx.theme().line.divider)
}

/// One frame `ms` after the last: clock, frame callbacks, renders. Returns the callbacks run.
pub fn frame(cx: &mut VisualTestContext, ms: u64) -> usize {
    cx.executor().advance_clock(Duration::from_millis(ms));
    let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    ran
}

/// Resizes the window to `width` px.
pub fn resize(cx: &mut VisualTestContext, width: Pixels) {
    cx.simulate_resize(size(width, px(800.0)));
    cx.run_until_parked();
}
