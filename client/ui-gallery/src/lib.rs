//! The Gallery, v2 (CLIENT-WORK V1.K, K3): the UI kit's foundation, its theme and every
//! registered component, in each identity, theme, density and text size. `just gallery`.
//!
//! A sidebar of pages beside a main pane. The pages are the foundation (the press core's
//! states), the theme (colour roles, the type ramp, spacing, radii, corners and elevations, read
//! from `cx.theme()`), the registry, and one page per registered component. The registry
//! drives them: a component joins the Gallery with its registry entry and its preview, and
//! nothing here changes.
//!
//! The accessibility inspector (⌘⌥I) opens beside the main pane: the window's tree as a screen
//! reader gets it, its problems, and the settings the interface follows ([`inspector`]).
//!
//! The switches above the main pane set the kit's appearance through `theme::set_preferences`
//! and `theme::set_text_scale`, so a switch is one redraw, as it is in the app. The Gallery is
//! one of the two places allowed to name an `Identity` (the other is Settings → Appearance).
//!
//! Everything is drawn from tokens: no raw sizes, colours or durations (`cargo xtask
//! check-boundaries`). Its pressables are the kit's press specimen until the kit's buttons and
//! segmented control arrive (K12, K13).

mod chrome;
mod controls;
pub mod inspector;
mod page;
mod pages;
mod sidebar;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TitlebarOptions, Window, WindowHandle, WindowOptions, div, size,
};
use kizuna_ui_kit::theme::{self, Preferences};
use kizuna_ui_kit::tokens::Identity;
use kizuna_ui_kit::{ActiveTheme as _, TypographyExt as _, fonts};

pub use controls::{TEXT_SIZES, ThemeChoice, id as control_id};
pub use inspector::Inspector;
pub use page::Page;

gpui::actions!(
    gallery,
    [
        /// Moves keyboard focus to the next control.
        FocusNext,
        /// Moves keyboard focus to the previous control.
        FocusPrevious,
        /// Opens or closes the accessibility inspector.
        ToggleInspector,
        /// Quits the Gallery.
        Quit
    ]
);

/// Quit: ⌘Q on macOS, Ctrl+Q elsewhere (`KeyBinding::new` takes no `secondary-`).
const QUIT_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-q"
} else {
    "ctrl-q"
};

/// The accessibility inspector: ⌘⌥I on macOS, Ctrl+Alt+I elsewhere.
const INSPECTOR_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-alt-i"
} else {
    "ctrl-alt-i"
};

/// Sets the kit up (the OS appearance, the default identity) with every identity's fonts
/// registered, so switching identity never waits on unpacking a font, and binds the Gallery's
/// keys. Call once, before [`open`].
pub fn init(cx: &mut App) {
    kizuna_ui_kit::init(Preferences::default(), cx);
    for identity in Identity::ALL {
        if let Err(error) = fonts::register(identity, cx) {
            // The OS fallback still draws the text: visible, not fatal.
            eprintln!("kizuna-ui-gallery: {identity:?}'s fonts failed to register: {error:#}");
        }
    }
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new(INSPECTOR_KEY, ToggleInspector, None),
        KeyBinding::new(QUIT_KEY, Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
}

/// Opens the Gallery's window; the task fails if the platform can't open one.
pub fn open(cx: &mut App) -> Task<gpui::Result<WindowHandle<Gallery>>> {
    let layout = cx.theme().layout;
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Kizuna Gallery".into()),
            ..TitlebarOptions::default()
        }),
        window_min_size: Some(size(layout.window_min_width, layout.window_min_height)),
        ..WindowOptions::default()
    };
    cx.open_window(options, |window, cx| cx.new(|cx| Gallery::new(window, cx)))
}

/// The Gallery's window: the page shown and the focus handles of its pressables.
pub struct Gallery {
    page: Page,
    /// One per page, in [`Page::all`]'s order.
    page_focus: Vec<FocusHandle>,
    /// One per switch option, in [`controls`]' order.
    control_focus: Vec<FocusHandle>,
    /// The accessibility inspector, while it is open.
    inspector: Option<Entity<Inspector>>,
    renders: usize,
    _appearance: Subscription,
}

impl Gallery {
    /// The Gallery on its first page, following the OS appearance.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tab_stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let page_focus: Vec<FocusHandle> = Page::all().iter().map(|_| tab_stop(cx)).collect();
        let control_focus = (0..controls::COUNT).map(|_| tab_stop(cx)).collect();
        if let Some(first) = page_focus.first() {
            window.focus(first, cx);
        }
        Self {
            page: Page::Foundation,
            page_focus,
            control_focus,
            inspector: None,
            renders: 0,
            _appearance: theme::observe_system_appearance(window),
        }
    }

    /// The page shown.
    #[must_use]
    pub const fn page(&self) -> Page {
        self.page
    }

    /// Shows `page`.
    pub fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            cx.notify();
        }
    }

    /// Opens the accessibility inspector, focusing its first control, or closes it, giving
    /// focus back to the page shown.
    pub fn toggle_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inspector.take().is_none() {
            let inspector = cx.new(|cx| Inspector::new(window, cx));
            if let Some(first) = inspector.read(cx).first_focus().cloned() {
                window.focus(&first, cx);
            }
            self.inspector = Some(inspector);
        } else if let Some(page) = Page::all()
            .iter()
            .position(|p| *p == self.page)
            .and_then(|i| self.page_focus.get(i))
        {
            window.focus(page, cx);
        }
        cx.notify();
    }

    /// The accessibility inspector, while it is open.
    #[must_use]
    pub const fn inspector(&self) -> Option<&Entity<Inspector>> {
        self.inspector.as_ref()
    }

    /// How many times the window has drawn (one per switch: the tests count them).
    #[must_use]
    pub const fn renders(&self) -> usize {
        self.renders
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let sidebar = sidebar::sidebar(self.page, &self.page_focus, cx);
        let switches = controls::bar(&self.control_focus, cx);
        let content = pages::page(self.page, window, cx);
        let theme = cx.theme();
        div()
            .id("gallery")
            .key_context("Gallery")
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|gallery, _: &ToggleInspector, window, cx| {
                gallery.toggle_inspector(window, cx);
            }))
            .flex()
            .size_full()
            .bg(theme.colors.bg_app)
            .text_color(theme.colors.text_primary)
            .type_style(&theme.text.body)
            .child(sidebar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(switches)
                    .child(
                        div()
                            .id("content")
                            .flex_1()
                            .overflow_y_scroll()
                            .p(theme.space.s6)
                            .child(content),
                    ),
            )
            .children(self.inspector.clone())
    }
}
