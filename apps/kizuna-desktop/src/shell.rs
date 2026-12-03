//! The app shell (slice 1.9): workspace rail, sidebar, main pane and right
//! panel, laid out by `ui-kit::shell` for every window size.
//!
//! - **Resizing:** the sidebar and right panel have splitters (drag them, or
//!   focus one and use ← →, Home, End; Enter collapses the sidebar).
//! - **Showing and hiding:** ⌘⇧D shows or hides the sidebar (on compact
//!   windows it opens over the main pane), ⌘. the right panel; Esc closes
//!   whichever is over the main pane.
//! - **Saved:** sizes and what is shown are saved (shortly after a change)
//!   and restored on the next start.
//! - **F6** cycles workspaces → sidebar → messages → composer → details,
//!   skipping what is hidden; each pane remembers where focus was.
//!
//! The content is mock data until the screens arrive (slice 1.10).

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use kizuna_client_core::prefs::Prefs;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, Regions, RovingList};
use kizuna_ui_kit::gallery::history;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::tooltip;
use kizuna_ui_kit::shell::{
    self, Edge, PANEL_MAX, PANEL_MIN, PaneSizes, Placement, SIDEBAR_MAX, SIDEBAR_MIN,
    ToggleRightPanel, ToggleSidebar, splitter,
};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::virtual_list::VirtualList;
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, Elevation, FocusGlow, FocusNext, FocusPrev, NextRegion, PrevRegion,
    SizeClass, TextEditor, Theme, TypographyExt, a11y, shortcuts, typography,
};

/// The panes, in F6 order (§11.2).
pub const REGIONS: [&str; 5] = [WORKSPACES, SIDEBAR, MESSAGES, COMPOSER, DETAILS];
const WORKSPACES: &str = "Workspaces";
const SIDEBAR: &str = "Sidebar";
const MESSAGES: &str = "Messages";
const COMPOSER: &str = "Composer";
const DETAILS: &str = "Details";

/// Saved pane sizes of the main window.
pub const SIZES_KEY: &str = "shell-main";
/// A change is saved this long after the last one (a drag makes many).
pub const SAVE_DELAY: Duration = Duration::from_millis(400);

/// Made-up workspaces: name and initials.
const MOCK_WORKSPACES: [(&str, &str); 3] = [
    ("Kizuna", "K"),
    ("Design guild", "DG"),
    ("Open source", "OS"),
];
/// Made-up channels.
const MOCK_CHANNELS: [&str; 6] = ["general", "design", "dev-ops", "deploys", "music", "random"];

pub struct ShellView {
    root: FocusHandle,
    regions: Regions,
    sizes: PaneSizes,
    /// A compact window's sidebar, opened over the main pane.
    sidebar_peek: bool,
    /// A pane just opened: focus goes into it once it is drawn.
    enter: Option<&'static str>,
    workspaces: RovingList,
    channels: RovingList,
    workspace: usize,
    channel: usize,
    messages: Entity<VirtualList>,
    composer: Entity<TextEditor>,
    sidebar_splitter: FocusHandle,
    right_splitter: FocusHandle,
    show_channels: FocusHandle,
    show_details: FocusHandle,
    close_details: FocusHandle,
    prefs: Option<Prefs>,
    saving: Option<Task<()>>,
    size_class: SizeClass,
    _subscriptions: Vec<Subscription>,
}

fn labels<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<SharedString> {
    items
        .into_iter()
        .map(|s| SharedString::from(s.to_owned()))
        .collect()
}

impl ShellView {
    /// The shell, with sizes from `prefs` (none: defaults, nothing saved).
    pub fn new(prefs: Option<Prefs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sizes = prefs
            .as_ref()
            .and_then(|p| p.load::<PaneSizes>(SIZES_KEY))
            .unwrap_or_default()
            .sanitized();
        let (messages, older) = history::channel(cx);
        let composer = cx.new(|cx| {
            TextEditor::rich("Message", cx)
                .placeholder("Message #design")
                .submit_on_enter(true)
        });
        // The Messages region holds just the list (the channel header is
        // outside it), so entering it lands on the list.
        let regions = Regions::new(&REGIONS, cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut workspaces = RovingList::new(labels(MOCK_WORKSPACES.map(|w| w.0)), false, cx);
        workspaces.select(0);
        let mut channels = RovingList::new(labels(MOCK_CHANNELS), false, cx);
        channels.select(1);
        let subscriptions = vec![
            older,
            // A pane vanished with focus in it: continue in the messages.
            cx.on_focus_lost(window, |view, window, cx| {
                view.regions.focus(MESSAGES, window, cx);
            }),
            kizuna_ui_kit::theme::follow_system_appearance(window, cx),
            a11y::follow(window, cx),
        ];
        Self {
            root: cx.focus_handle(),
            regions,
            sizes,
            sidebar_peek: false,
            enter: None,
            workspaces,
            channels,
            workspace: 0,
            channel: 1,
            messages,
            composer,
            sidebar_splitter: stop(cx),
            right_splitter: stop(cx),
            show_channels: stop(cx),
            show_details: stop(cx),
            close_details: stop(cx),
            prefs,
            saving: None,
            size_class: SizeClass::of(window),
            _subscriptions: subscriptions,
        }
    }

    #[must_use]
    pub fn root_focus(&self) -> &FocusHandle {
        &self.root
    }

    #[must_use]
    pub fn sizes(&self) -> PaneSizes {
        self.sizes
    }

    #[must_use]
    pub fn sidebar_peek(&self) -> bool {
        self.sidebar_peek
    }

    /// The pane holding focus.
    #[must_use]
    pub fn current_region(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.regions.current(window, cx)
    }

    /// What has focus, for tests: `"channel:design"`, `"splitter:Sidebar"`…
    #[must_use]
    pub fn focused_name(&self, window: &Window, cx: &App) -> Option<String> {
        for (kind, list) in [("workspace", &self.workspaces), ("channel", &self.channels)] {
            if let Some(i) = list.focused(window) {
                return Some(format!("{kind}:{}", list.labels()[i]));
            }
        }
        let named = [
            ("splitter:Sidebar", &self.sidebar_splitter),
            ("splitter:Details", &self.right_splitter),
            ("button:Channels", &self.show_channels),
            ("button:Channel details", &self.show_details),
            ("button:Close details", &self.close_details),
        ];
        if let Some((name, _)) = named.iter().find(|(_, h)| h.is_focused(window)) {
            return Some((*name).to_owned());
        }
        if self.messages.read(cx).focus_handle(cx).is_focused(window) {
            return Some("messages".into());
        }
        if self.composer.read(cx).focus_handle().is_focused(window) {
            return Some("composer".into());
        }
        None
    }

    /// Applies a change to the sizes and saves it shortly after.
    fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut PaneSizes)) {
        let before = self.sizes;
        f(&mut self.sizes);
        self.sizes = self.sizes.sanitized();
        if self.sizes == before {
            return;
        }
        cx.notify();
        let Some(prefs) = self.prefs.clone() else {
            return;
        };
        let sizes = self.sizes;
        // Replacing the task cancels the save of the previous change.
        self.saving = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            if let Err(err) = prefs.save(SIZES_KEY, &sizes) {
                log::warn!("saving pane sizes: {err}");
            }
        }));
    }

    /// ⌘⇧D: a compact window opens the sidebar over the main pane; wider
    /// ones collapse or restore it.
    pub fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.size_class == SizeClass::Compact {
            self.sidebar_peek = !self.sidebar_peek;
            if self.sidebar_peek {
                self.enter_after_render(SIDEBAR, window, cx);
            }
            cx.notify();
        } else {
            self.change(cx, |s| s.sidebar_collapsed = !s.sidebar_collapsed);
        }
    }

    /// ⌘.: opens the right panel (focus goes in) or closes it.
    pub fn toggle_right_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = !self.sizes.right_open;
        self.change(cx, |s| s.right_open = open);
        if open {
            self.enter_after_render(DETAILS, window, cx);
        }
    }

    /// Focuses region `name` once it is drawn.
    fn enter_after_render(&mut self, name: &'static str, _: &mut Window, cx: &mut Context<Self>) {
        self.enter = Some(name);
        cx.notify();
    }

    /// Esc: closes what is over the main pane.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let arrangement = self.arrangement(window);
        if self.sidebar_peek {
            self.sidebar_peek = false;
            self.regions.focus(MESSAGES, window, cx);
            cx.notify();
        } else if matches!(arrangement.right, Placement::Overlay(_)) {
            self.change(cx, |s| s.right_open = false);
            self.regions.focus(MESSAGES, window, cx);
        } else {
            cx.propagate();
        }
    }

    fn arrangement(&self, window: &Window) -> shell::Arrangement {
        shell::arrange(
            self.sizes,
            f32::from(window.viewport_size().width),
            SizeClass::of(window),
            self.sidebar_peek,
        )
    }

    // ── panes ───────────────────────────────────────────────────────────

    fn rail(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let current = self.workspace;
        let list = div()
            .id("workspaces")
            .role(Role::ListBox)
            .aria_label("Workspaces")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::S2))
            .children(
                MOCK_WORKSPACES
                    .iter()
                    .enumerate()
                    .map(|(i, &(name, initials))| {
                        let selected = i == current;
                        div()
                            .id(("workspace", i))
                            .relative()
                            .flex()
                            .justify_center()
                            .w(px(layout::RAIL))
                            // The active workspace: a 4-px accent pill on the left.
                            .when(selected, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(px(8.0))
                                        .w(px(4.0))
                                        .h(px(24.0))
                                        .rounded_r(px(radius::SM))
                                        .bg(c.accent_solid),
                                )
                            })
                            .child(
                                div()
                                    .id(("workspace-button", i))
                                    .track_focus(&self.workspaces.handle(i))
                                    .role(Role::ListBoxOption)
                                    .aria_label(name)
                                    .aria_selected(selected)
                                    .aria_position_in_set(i + 1)
                                    .aria_size_of_set(MOCK_WORKSPACES.len())
                                    .size(px(40.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(radius::LG))
                                    .bg(if selected { c.accent_solid } else { c.bg_hover })
                                    .text_color(if selected {
                                        c.text_on_accent
                                    } else {
                                        c.text_primary
                                    })
                                    .type_style(&typography::BODY_STRONG)
                                    .cursor_pointer()
                                    .focus_glow_on(
                                        theme,
                                        if selected { c.accent_solid } else { c.bg_hover },
                                    )
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.workspace = i;
                                        cx.notify();
                                    }))
                                    .child(initials),
                            )
                    }),
            );
        let list = focus::roving(
            list,
            Axis::Vertical,
            |v: &mut Self| &mut v.workspaces,
            |_, _, _, _| {},
            cx,
        );
        div()
            .id("rail")
            .debug_selector(|| "rail".into())
            .track_focus(self.regions.container(WORKSPACES))
            .role(Role::Navigation)
            .aria_label("Workspaces")
            .flex_none()
            .w(px(layout::RAIL))
            .h_full()
            .pt(px(space::S3))
            .bg(c.bg_sidebar)
            .border_r_1()
            .border_color(c.border_subtle)
            .child(list)
    }

    fn sidebar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let current = self.channel;
        let list = div()
            .id("channels")
            .role(Role::ListBox)
            .aria_label("Channels")
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .px(px(space::S2))
            .children(MOCK_CHANNELS.iter().enumerate().map(|(i, &name)| {
                let selected = i == current;
                div()
                    .id(("channel", i))
                    .track_focus(&self.channels.handle(i))
                    .role(Role::ListBoxOption)
                    .aria_label(format!("# {name}"))
                    .aria_selected(selected)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(MOCK_CHANNELS.len())
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .h(px(32.0))
                    .px(px(space::S2))
                    .rounded(px(radius::MD))
                    .type_style(&typography::SMALL)
                    .text_color(if selected {
                        c.text_primary
                    } else {
                        c.text_secondary
                    })
                    .when(selected, |d| d.bg(c.bg_selected))
                    .hover(move |s| s.bg(if selected { c.bg_selected } else { c.bg_hover }))
                    .focus_glow_on(theme, if selected { c.bg_selected } else { c.bg_hover })
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.channel = i;
                        cx.notify();
                    }))
                    .child(kizuna_ui_kit::icon::icon(Icon::Hash, c.text_muted))
                    .child(name)
            }));
        let list = focus::roving(
            list,
            Axis::Vertical,
            |v: &mut Self| &mut v.channels,
            |_, _, _, _| {},
            cx,
        );
        div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .track_focus(self.regions.container(SIDEBAR))
            .role(Role::Navigation)
            .aria_label("Sidebar")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .bg(c.bg_sidebar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(layout::HEADER))
                    .px(px(space::S4))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .type_style(&typography::TITLE_3)
                    .child(MOCK_WORKSPACES[self.workspace].0),
            )
            .child(list)
    }

    fn main_pane(
        &self,
        theme: &Theme,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme.colors;
        let channel = MOCK_CHANNELS[self.channel];
        let keys = |id: &str, cx: &App| shortcuts::display(cx, id).map(SharedString::from);
        let channels_button = compact.then(|| {
            tooltip(
                "tip-channels",
                "Channels",
                keys("shell.toggle-sidebar", cx),
                &self.show_channels,
                icon_button(
                    "show-channels",
                    Icon::Hash,
                    "Channels",
                    &self.show_channels,
                    theme,
                )
                .aria_expanded(self.sidebar_peek)
                .on_click(cx.listener(|view, _, window, cx| view.toggle_sidebar(window, cx))),
            )
        });
        let details_button = tooltip(
            "tip-details",
            "Channel details",
            keys("shell.toggle-right-panel", cx),
            &self.show_details,
            icon_button(
                "show-details",
                Icon::Info,
                "Channel details",
                &self.show_details,
                theme,
            )
            .aria_expanded(self.sizes.right_open)
            .when(self.sizes.right_open, |b| b.bg(c.bg_selected))
            .on_click(cx.listener(|view, _, window, cx| view.toggle_right_panel(window, cx))),
        );
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .h(px(layout::HEADER))
            .px(px(space::S4))
            .border_b_1()
            .border_color(c.border_subtle)
            .children(channels_button)
            .child(
                div()
                    .id("channel-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(format!("# {channel}"))
                    .type_style(&typography::TITLE_3)
                    .child(format!("# {channel}")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_muted)
                    .child(a11y::text(
                        "channel-topic",
                        "Made-up messages for the shell",
                    )),
            )
            .child(details_button);
        div()
            .id("main")
            .debug_selector(|| "main".into())
            .role(Role::Main)
            .aria_label(format!("# {channel}"))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .child(header)
            .child(
                div()
                    .id("messages-region")
                    .track_focus(self.regions.container(MESSAGES))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .size_full()
                            .max_w(px(layout::READING_MAX))
                            .child(self.messages.clone()),
                    ),
            )
            .child(
                div()
                    .id("composer-region")
                    .track_focus(self.regions.container(COMPOSER))
                    .flex_none()
                    .p(px(space::S4))
                    .child(self.composer.clone()),
            )
    }

    fn details(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let channel = MOCK_CHANNELS[self.channel];
        div()
            .id("details")
            .debug_selector(|| "details".into())
            .track_focus(self.regions.container(DETAILS))
            .role(Role::Complementary)
            .aria_label("Channel details")
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_raised)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(layout::HEADER))
                    .px(px(space::S4))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .id("details-title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label("Channel details")
                            .type_style(&typography::TITLE_3)
                            .child("Channel details"),
                    )
                    .child(tooltip(
                        "tip-close-details",
                        "Close details",
                        shortcuts::display(cx, "shell.toggle-right-panel").map(Into::into),
                        &self.close_details,
                        icon_button(
                            "close-details",
                            Icon::X,
                            "Close details",
                            &self.close_details,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.change(cx, |s| s.right_open = false);
                            view.regions.focus(MESSAGES, window, cx);
                        })),
                    )),
            )
            .child(
                div()
                    .p(px(space::S4))
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .type_style(&typography::BODY)
                    .child(a11y::text("details-name", format!("# {channel}")))
                    .child(
                        div()
                            .text_color(c.text_secondary)
                            .child(a11y::text("details-members", "8 members · made up")),
                    ),
            )
    }

    fn sidebar_splitter(&self, width: Option<f32>, this: WeakEntity<Self>) -> AnyElement {
        splitter(
            "sidebar-splitter",
            "Sidebar width",
            &self.sidebar_splitter,
            Edge::Right,
            width,
            self.sizes.sidebar,
            (SIDEBAR_MIN, SIDEBAR_MAX, layout::SIDEBAR),
            move |width, _, cx| {
                this.update(cx, |view, cx| {
                    view.change(cx, |s| match width {
                        Some(w) => {
                            s.sidebar = w;
                            s.sidebar_collapsed = false;
                        }
                        None => s.sidebar_collapsed = true,
                    });
                })
                .ok();
            },
        )
        .collapsible()
        .into_any_element()
    }

    fn right_splitter(&self, width: f32, this: WeakEntity<Self>) -> AnyElement {
        splitter(
            "right-splitter",
            "Details width",
            &self.right_splitter,
            Edge::Left,
            Some(width),
            self.sizes.right,
            (PANEL_MIN, PANEL_MAX, layout::PANEL),
            move |width, _, cx| {
                if let Some(w) = width {
                    this.update(cx, |view, cx| view.change(cx, |s| s.right = w))
                        .ok();
                }
            },
        )
        .into_any_element()
    }
}

/// A pane drawn over the main pane: from `left` px, or against the right edge.
fn overlay(id: &'static str, theme: &Theme, width: f32, left: Option<f32>) -> Stateful<Div> {
    let base = div()
        .id(id)
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(width))
        .shadow(theme.shadow(Elevation::Overlay))
        .border_color(theme.colors.border_subtle);
    match left {
        Some(x) => base.left(px(x)).border_r_1(),
        None => base.right_0().border_l_1(),
    }
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.size_class = SizeClass::of(window);
        if self.size_class != SizeClass::Compact {
            self.sidebar_peek = false;
        }
        self.workspaces.sync(window);
        self.channels.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let arrangement = self.arrangement(window);
        let this = cx.entity().downgrade();
        if let Some(name) = self.enter.take() {
            // After this frame, which draws the pane.
            cx.defer_in(window, move |view, window, cx| {
                view.regions.focus(name, window, cx);
            });
        }

        let mut row = div()
            .relative()
            .flex()
            .size_full()
            .child(self.rail(&theme, cx));
        if let Placement::Docked(w) = arrangement.sidebar {
            row = row.child(
                div()
                    .flex_none()
                    .w(px(w))
                    .h_full()
                    .child(self.sidebar(&theme, cx)),
            );
        }
        if arrangement.sidebar_splitter {
            let width = match arrangement.sidebar {
                Placement::Docked(w) => Some(w),
                _ => None,
            };
            row = row.child(self.sidebar_splitter(width, this.clone()));
        }
        let compact = self.size_class == SizeClass::Compact;
        row = row.child(self.main_pane(&theme, compact, cx));
        if let Placement::Docked(w) = arrangement.right {
            row = row.child(self.right_splitter(w, this.clone())).child(
                div()
                    .flex_none()
                    .w(px(w))
                    .h_full()
                    .child(self.details(&theme, cx)),
            );
        }
        // Panes over the main pane come last, so they are on top.
        if let Placement::Overlay(w) = arrangement.sidebar {
            row = row.child(
                overlay("sidebar-overlay", &theme, w, Some(layout::RAIL))
                    .child(self.sidebar(&theme, cx)),
            );
        }
        if let Placement::Overlay(w) = arrangement.right {
            row = row
                .child(overlay("details-overlay", &theme, w, None).child(self.details(&theme, cx)));
        }

        div()
            .id("shell")
            .key_context("Shell")
            .track_focus(&self.root)
            .size_full()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|view, _: &NextRegion, window, cx| {
                view.regions.cycle(true, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &PrevRegion, window, cx| {
                view.regions.cycle(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &ToggleSidebar, window, cx| {
                view.toggle_sidebar(window, cx);
            }))
            .on_action(cx.listener(|view, _: &ToggleRightPanel, window, cx| {
                view.toggle_right_panel(window, cx);
            }))
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| view.dismiss(window, cx)))
            .child(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        KeyUpEvent, Keystroke, Modifiers, MouseButton, TestAppContext, VisualTestContext, point,
        size,
    };

    fn temp_prefs(name: &str) -> Prefs {
        let dir = std::env::temp_dir().join(format!("kizuna-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Prefs::at(dir)
    }

    fn open(
        cx: &mut TestAppContext,
        width: f32,
        prefs: Option<Prefs>,
    ) -> (Entity<ShellView>, &mut VisualTestContext) {
        cx.update(crate::init);
        reopen(cx, width, prefs)
    }

    /// Another window in the same app (as after a restart).
    fn reopen(
        cx: &mut TestAppContext,
        width: f32,
        prefs: Option<Prefs>,
    ) -> (Entity<ShellView>, &mut VisualTestContext) {
        let (view, cx) = cx.add_window_view(move |window, cx| ShellView::new(prefs, window, cx));
        cx.simulate_resize(size(px(width), px(800.0)));
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn focused(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| view.read(cx).focused_name(window, cx))
            .unwrap_or_else(|| "nothing".into())
    }

    fn key(view: &Entity<ShellView>, cx: &mut VisualTestContext, keys: &str) -> String {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        focused(view, cx)
    }

    fn region(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| view.read(cx).current_region(window, cx))
            .unwrap_or("none")
            .to_owned()
    }

    /// Enter / Space click on key-up, so send both halves.
    fn activate(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    fn tab_to(view: &Entity<ShellView>, cx: &mut VisualTestContext, name: &str) {
        for _ in 0..40 {
            if key(view, cx, "tab") == name {
                return;
            }
        }
        panic!("never reached {name}");
    }

    fn sizes(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> PaneSizes {
        view.read_with(cx, |v, _| v.sizes())
    }

    fn width(cx: &mut VisualTestContext, selector: &'static str) -> Option<f32> {
        cx.debug_bounds(selector).map(|b| f32::from(b.size.width))
    }

    #[gpui::test]
    fn f6_cycles_the_panes_of_the_real_shell(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0, None);
        let walk = |view: &Entity<ShellView>, cx: &mut VisualTestContext, k: &str| {
            let name = key(view, cx, k);
            (region(view, cx), name)
        };
        let s = |r: &str, n: &str| (r.to_owned(), n.to_owned());
        assert_eq!(walk(&view, cx, "f6"), s(WORKSPACES, "workspace:Kizuna"));
        assert_eq!(walk(&view, cx, "f6"), s(SIDEBAR, "channel:design"));
        assert_eq!(
            walk(&view, cx, "f6"),
            s(MESSAGES, "messages"),
            "the list, not the header"
        );
        assert_eq!(walk(&view, cx, "f6"), s(COMPOSER, "composer"));
        // The right panel is closed: skipped.
        assert_eq!(walk(&view, cx, "f6"), s(WORKSPACES, "workspace:Kizuna"));
        assert_eq!(walk(&view, cx, "shift-f6"), s(COMPOSER, "composer"));

        // Each pane remembers where focus was.
        assert_eq!(walk(&view, cx, "shift-f6"), s(MESSAGES, "messages"));
        assert_eq!(walk(&view, cx, "shift-f6"), s(SIDEBAR, "channel:design"));
        assert_eq!(key(&view, cx, "down"), "channel:dev-ops");
        assert_eq!(walk(&view, cx, "f6"), s(MESSAGES, "messages"));
        assert_eq!(walk(&view, cx, "shift-f6"), s(SIDEBAR, "channel:dev-ops"));

        // ⌘. opens the right panel and goes into it; F6 includes it.
        cx.simulate_keystrokes("cmd-.");
        cx.run_until_parked();
        assert!(sizes(&view, cx).right_open);
        assert_eq!(region(&view, cx), DETAILS);
        assert_eq!(focused(&view, cx), "button:Close details");
        assert_eq!(walk(&view, cx, "f6"), s(WORKSPACES, "workspace:Kizuna"));
        assert_eq!(
            walk(&view, cx, "shift-f6"),
            s(DETAILS, "button:Close details")
        );
        // Closing it with focus inside lands in the messages.
        activate(cx, "enter");
        assert!(!sizes(&view, cx).right_open);
        assert_eq!(region(&view, cx), MESSAGES);
    }

    #[gpui::test]
    fn compact_windows_hide_the_sidebar_until_asked(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 500.0, None);
        assert!(width(cx, "sidebar").is_none(), "behind the rail");
        assert_eq!(key(&view, cx, "f6"), "workspace:Kizuna");
        assert_eq!(
            key(&view, cx, "f6"),
            "messages",
            "the hidden sidebar is skipped"
        );
        assert_eq!(key(&view, cx, "f6"), "composer");

        // ⌘⇧D opens it over the main pane and goes into it; Esc closes it.
        cx.simulate_keystrokes("cmd-shift-d");
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.sidebar_peek()));
        assert_eq!(region(&view, cx), SIDEBAR);
        let main = cx.debug_bounds("main").expect("main");
        let sidebar = cx.debug_bounds("sidebar").expect("sidebar shows");
        assert!(
            sidebar.left() < main.right() && sidebar.right() > main.left(),
            "over the main pane"
        );
        assert_eq!(
            sizes(&view, cx),
            PaneSizes::default(),
            "peeking is not a saved choice"
        );
        key(&view, cx, "escape");
        assert!(!view.read_with(cx, |v, _| v.sidebar_peek()));
        assert_eq!(region(&view, cx), MESSAGES);

        // The header's Channels button does the same.
        tab_to(&view, cx, "button:Channels");
        activate(cx, "enter");
        assert!(view.read_with(cx, |v, _| v.sidebar_peek()));
        // The right panel opens full width.
        cx.simulate_keystrokes("cmd-.");
        cx.run_until_parked();
        assert_eq!(
            width(cx, "details"),
            Some(500.0 - 1.0),
            "full width, less its rule"
        );
    }

    #[gpui::test]
    fn splitters_resize_by_keyboard_and_the_sidebar_collapses_with_enter(cx: &mut TestAppContext) {
        // Wide enough for the widest sidebar and the panel side by side.
        let (view, cx) = open(cx, 1400.0, None);
        tab_to(&view, cx, "splitter:Sidebar");
        key(&view, cx, "right");
        assert_eq!(sizes(&view, cx).sidebar, layout::SIDEBAR + shell::STEP);
        assert_eq!(width(cx, "sidebar"), Some(layout::SIDEBAR + shell::STEP));
        key(&view, cx, "left");
        key(&view, cx, "left");
        assert_eq!(sizes(&view, cx).sidebar, layout::SIDEBAR - shell::STEP);
        key(&view, cx, "home");
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MIN);
        key(&view, cx, "end");
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MAX);

        // Enter collapses it; the splitter stays (and keeps focus) to bring
        // it back, at the width it had.
        activate(cx, "enter");
        assert!(sizes(&view, cx).sidebar_collapsed);
        assert!(width(cx, "sidebar").is_none());
        assert_eq!(focused(&view, cx), "splitter:Sidebar");
        activate(cx, "enter");
        assert!(!sizes(&view, cx).sidebar_collapsed);
        assert_eq!(width(cx, "sidebar"), Some(SIDEBAR_MAX));
        // ⌘⇧D collapses and restores too.
        cx.simulate_keystrokes("cmd-shift-d");
        cx.run_until_parked();
        assert!(width(cx, "sidebar").is_none());
        cx.simulate_keystrokes("cmd-shift-d");
        cx.run_until_parked();
        assert_eq!(width(cx, "sidebar"), Some(SIDEBAR_MAX));

        // The right panel's splitter is on its left edge: ← widens it.
        cx.simulate_keystrokes("cmd-.");
        cx.run_until_parked();
        tab_to(&view, cx, "splitter:Details");
        key(&view, cx, "left");
        assert_eq!(sizes(&view, cx).right, layout::PANEL + shell::STEP);
        key(&view, cx, "end");
        assert_eq!(
            sizes(&view, cx).right,
            PANEL_MIN,
            "End: the splitter's far end"
        );
        activate(cx, "enter");
        assert!(sizes(&view, cx).right_open, "the panel isn't collapsible");
    }

    #[gpui::test]
    fn dragging_a_splitter_resizes_and_snaps_the_sidebar_shut(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0, None);
        let grab = |cx: &mut VisualTestContext| {
            cx.debug_bounds("sidebar-splitter")
                .expect("splitter")
                .center()
        };
        let drag = |cx: &mut VisualTestContext, dx: f32| {
            let from = grab(cx);
            let to = point(from.x + px(dx), from.y);
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
        };
        drag(cx, 40.0);
        assert_eq!(sizes(&view, cx).sidebar, layout::SIDEBAR + 40.0);
        assert_eq!(width(cx, "sidebar"), Some(layout::SIDEBAR + 40.0));
        drag(cx, 500.0);
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MAX, "held to its range");
        drag(cx, -300.0);
        assert!(sizes(&view, cx).sidebar_collapsed, "dragged shut");
        assert!(width(cx, "sidebar").is_none());
        drag(cx, 150.0);
        assert!(!sizes(&view, cx).sidebar_collapsed, "dragged back out");
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MIN);
    }

    #[gpui::test]
    fn the_main_pane_stays_readable_at_every_width(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1400.0, None);
        view.update(cx, |v, cx| {
            v.change(cx, |s| {
                s.sidebar = SIDEBAR_MAX;
                s.right = PANEL_MAX;
                s.right_open = true;
            });
        });
        for w in [1400.0, 1250.0, 1150.0, 1050.0, 950.0, 900.0, 800.0, 700.0] {
            cx.simulate_resize(size(px(w), px(800.0)));
            cx.run_until_parked();
            let main = width(cx, "main").expect("main");
            // Medium windows can't always fit 480 beside the narrowest
            // sidebar: then the main pane gets everything else.
            let best = (w - layout::RAIL - shell::LINE - SIDEBAR_MIN).min(layout::MAIN_MIN);
            assert!(main >= best - 0.5, "{w} px window: main pane {main}");
            let details = cx.debug_bounds("details").expect("panel shows");
            assert!(
                details.right() <= px(w + 0.5),
                "{w} px: panel inside the window"
            );
        }
        // The chosen sizes never change by themselves.
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MAX);
        assert_eq!(sizes(&view, cx).right, PANEL_MAX);
    }

    #[gpui::test]
    fn sizes_are_restored_after_a_restart(cx: &mut TestAppContext) {
        let prefs = temp_prefs("restart");
        {
            let (view, cx) = open(cx, 1200.0, Some(prefs.clone()));
            tab_to(&view, cx, "splitter:Sidebar");
            key(&view, cx, "home");
            key(&view, cx, "right");
            cx.simulate_keystrokes("cmd-.");
            cx.run_until_parked();
            tab_to(&view, cx, "splitter:Details");
            key(&view, cx, "left");
            // Saved shortly after, not on every step.
            assert_eq!(prefs.load::<PaneSizes>(SIZES_KEY), None);
            cx.executor().advance_clock(SAVE_DELAY);
            cx.run_until_parked();
            assert_eq!(prefs.load::<PaneSizes>(SIZES_KEY), Some(sizes(&view, cx)));
            cx.update(|window, _| window.remove_window());
            cx.run_until_parked();
        }
        // A new window (as after a restart) reads them back.
        let (view, cx) = reopen(cx, 1200.0, Some(prefs.clone()));
        let restored = sizes(&view, cx);
        assert_eq!(restored.sidebar, SIDEBAR_MIN + shell::STEP);
        assert_eq!(restored.right, layout::PANEL + shell::STEP);
        assert!(restored.right_open);
        assert_eq!(width(cx, "sidebar"), Some(SIDEBAR_MIN + shell::STEP));
        assert_eq!(width(cx, "details"), Some(layout::PANEL + shell::STEP));
        let _ = std::fs::remove_dir_all(prefs.dir());
    }
}
