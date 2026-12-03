//! Kizuna desktop client: composition root.
//!
//! Slice 0.1: a single window that identifies the build (name, version, commit).
//! Later phases add the design system (`client/ui-kit`) and feature crates
//! (`features/*`), which this app wires together.

use gpui::{
    App, Bounds, Context, FontWeight, KeyBinding, Menu, MenuItem, SharedString, TitlebarOptions,
    Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, rgb, size,
};

actions!(kizuna, [Quit]);

/// What the build is. Pure data, so it is testable without a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIdentity {
    pub name: &'static str,
    pub tagline: &'static str,
    pub version: &'static str,
    pub commit: &'static str,
}

impl AppIdentity {
    /// Identity of the running binary.
    #[must_use]
    pub fn current() -> Self {
        Self {
            name: "Kizuna",
            tagline: "Deep bonds, instant conversations",
            version: kizuna_build_info::VERSION,
            commit: kizuna_build_info::GIT_DESCRIBE,
        }
    }

    #[must_use]
    pub fn window_title(&self) -> String {
        format!("{} {}", self.name, self.version)
    }

    #[must_use]
    pub fn version_line(&self) -> String {
        format!("Version {}", self.version)
    }

    #[must_use]
    pub fn commit_line(&self) -> String {
        format!("Commit {}", self.commit)
    }
}

/// The only view in slice 0.1.
pub struct AboutView {
    identity: AppIdentity,
}

impl AboutView {
    #[must_use]
    pub fn new(identity: AppIdentity) -> Self {
        Self { identity }
    }

    #[must_use]
    pub fn identity(&self) -> &AppIdentity {
        &self.identity
    }
}

impl Render for AboutView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // Temporary inline colours; Phase 1 replaces them with ui-kit design tokens.
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(rgb(0x0f_11_15))
            .text_color(rgb(0xe6_e8_eb))
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .child(self.identity.name),
            )
            .child(
                div()
                    .text_color(rgb(0x9a_a3_ad))
                    .child(self.identity.tagline),
            )
            .child(div().mt_4().text_sm().child(self.identity.version_line()))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x9a_a3_ad))
                    .child(self.identity.commit_line()),
            )
    }
}

/// Starts the desktop application and blocks until it quits.
pub fn run() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        cx.set_menus(vec![Menu {
            name: "Kizuna".into(),
            items: vec![MenuItem::action("Quit Kizuna", Quit)],
            disabled: false,
        }]);

        let identity = AppIdentity::current();
        let title: SharedString = identity.window_title().into();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(520.), px(340.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(title),
                ..Default::default()
            }),
            ..Default::default()
        };

        if let Err(err) = cx.open_window(options, |_, cx| cx.new(|_| AboutView::new(identity))) {
            eprintln!("kizuna-desktop: failed to open the main window: {err:#}");
            cx.quit();
            return;
        }

        // Single-window app for now: closing it quits.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_lines_contain_build_info() {
        let id = AppIdentity::current();
        assert_eq!(id.name, "Kizuna");
        assert_eq!(
            id.window_title(),
            format!("Kizuna {}", kizuna_build_info::VERSION)
        );
        assert!(id.version_line().ends_with(kizuna_build_info::VERSION));
        assert!(id.commit_line().contains(kizuna_build_info::GIT_SHA));
    }

    #[gpui::test]
    fn about_window_opens_with_the_build_identity(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| AboutView::new(AppIdentity::current()));
        cx.run_until_parked();
        window
            .update(cx, |view, _window, _cx| {
                assert_eq!(view.identity(), &AppIdentity::current());
            })
            .unwrap();
    }
}
