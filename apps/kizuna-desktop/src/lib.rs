//! Kizuna desktop client: composition root.
//!
//! Slice 0.2: a splash window that identifies the build and shows whether the
//! server is reachable, with a live dependency checklist polled every 2 s.
//! Phase 1 moves this into `features/onboarding` on top of `client/ui-kit`.

use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, Hsla, KeyBinding, Menu, MenuItem, SharedString, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, rgb, size,
};
use kizuna_client_core::health::{ServerStatus, fetch_status, server_url_from_env};
use kizuna_contract_health::{CheckState, Overall};

actions!(kizuna, [Quit]);

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const FETCH_TIMEOUT: Duration = Duration::from_millis(1_500);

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
        format!("Version {} · Commit {}", self.version, self.commit)
    }
}

/// Visual tone of a line, mapped to colours at render time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Muted,
}

/// One row of the dependency checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRow {
    pub mark: &'static str,
    pub tone: Tone,
    pub name: String,
    pub detail: String,
    pub latency: String,
}

/// Everything the status panel shows, derived from [`ServerStatus`]. Pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusPanel {
    pub headline: String,
    pub tone: Tone,
    pub rows: Vec<CheckRow>,
}

impl StatusPanel {
    #[must_use]
    pub fn from_status(server_url: &str, status: &ServerStatus) -> Self {
        match status {
            ServerStatus::Unknown => Self {
                headline: format!("Server: checking {server_url} …"),
                tone: Tone::Muted,
                rows: Vec::new(),
            },
            ServerStatus::Unreachable(reason) => Self {
                headline: format!("Server: unreachable · {reason}"),
                tone: Tone::Bad,
                rows: Vec::new(),
            },
            ServerStatus::Reachable(r) => {
                let (state, tone) = match r.overall {
                    Overall::Ready => ("ready", Tone::Good),
                    Overall::Degraded => ("degraded", Tone::Warn),
                    Overall::NotReady => ("not ready", Tone::Bad),
                };
                let rows = r
                    .checks
                    .iter()
                    .map(|c| {
                        let (mark, tone) = match (c.state, c.required) {
                            (CheckState::Ok, _) => ("✓", Tone::Good),
                            (CheckState::Failing, true) => ("✗", Tone::Bad),
                            (CheckState::Failing, false) => ("!", Tone::Warn),
                            (CheckState::Pending, _) => ("…", Tone::Muted),
                        };
                        CheckRow {
                            mark,
                            tone,
                            name: c.name.clone(),
                            detail: c.detail.clone(),
                            latency: c
                                .latency_ms
                                .map_or_else(String::new, |ms| format!("{ms} ms")),
                        }
                    })
                    .collect();
                Self {
                    headline: format!("Server: reachable · {state} · kizuna {}", r.server_version),
                    tone,
                    rows,
                }
            }
        }
    }
}

/// Splash window: identity + live server status.
pub struct SplashView {
    identity: AppIdentity,
    server_url: String,
    status: ServerStatus,
    _poll: Option<Task<()>>,
}

impl SplashView {
    /// A view that shows `status` and does not poll (tests, previews).
    #[must_use]
    pub fn with_status(identity: AppIdentity, server_url: String, status: ServerStatus) -> Self {
        Self {
            identity,
            server_url,
            status,
            _poll: None,
        }
    }

    /// A view that polls the server every [`POLL_INTERVAL`] while it exists.
    pub fn polling(identity: AppIdentity, server_url: String, cx: &mut Context<Self>) -> Self {
        let url = server_url.clone();
        let poll = cx.spawn(async move |this, cx| {
            loop {
                let target = url.clone();
                let status = cx
                    .background_executor()
                    .spawn(async move { fetch_status(&target, FETCH_TIMEOUT) })
                    .await;
                let alive = this.update(cx, |view, cx| {
                    view.status = status;
                    cx.notify();
                });
                if alive.is_err() {
                    break; // view closed
                }
                cx.background_executor().timer(POLL_INTERVAL).await;
            }
        });
        Self {
            identity,
            server_url,
            status: ServerStatus::Unknown,
            _poll: Some(poll),
        }
    }

    #[must_use]
    pub fn identity(&self) -> &AppIdentity {
        &self.identity
    }

    #[must_use]
    pub fn panel(&self) -> StatusPanel {
        StatusPanel::from_status(&self.server_url, &self.status)
    }
}

// Temporary inline palette; Phase 1 replaces it with ui-kit design tokens.
fn color(tone: Tone) -> Hsla {
    match tone {
        Tone::Good => rgb(0x3f_b9_50).into(),
        Tone::Warn => rgb(0xe3_b3_41).into(),
        Tone::Bad => rgb(0xf8_51_49).into(),
        Tone::Muted => rgb(0x9a_a3_ad).into(),
    }
}

impl Render for SplashView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel();
        let rows = panel.rows.into_iter().map(|row| {
            div()
                .flex()
                .gap_3()
                .text_sm()
                .child(div().w(px(14.)).text_color(color(row.tone)).child(row.mark))
                .child(div().w(px(96.)).child(row.name))
                .child(
                    div()
                        .flex_1()
                        .text_color(color(Tone::Muted))
                        .child(row.detail),
                )
                .child(
                    div()
                        .w(px(56.))
                        .text_color(color(Tone::Muted))
                        .child(row.latency),
                )
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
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
                    .text_color(color(Tone::Muted))
                    .child(self.identity.tagline),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(color(Tone::Muted))
                    .child(self.identity.version_line()),
            )
            .child(
                div()
                    .mt_4()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(panel.tone))
                    .child(panel.headline),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .mt_2()
                    .children(rows),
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
                size(px(640.), px(460.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(title),
                ..Default::default()
            }),
            ..Default::default()
        };

        let server_url = server_url_from_env();
        let opened = cx.open_window(options, |_, cx| {
            cx.new(|cx| SplashView::polling(identity, server_url, cx))
        });
        if let Err(err) = opened {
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
    use kizuna_contract_health::{DependencyCheck, Readiness};

    const URL: &str = "http://127.0.0.1:7400";

    fn check(name: &str, required: bool, state: CheckState) -> DependencyCheck {
        DependencyCheck {
            name: name.into(),
            required,
            state,
            latency_ms: Some(4),
            detail: format!("{name} detail"),
        }
    }

    #[test]
    fn identity_lines_contain_build_info() {
        let id = AppIdentity::current();
        assert_eq!(
            id.window_title(),
            format!("Kizuna {}", kizuna_build_info::VERSION)
        );
        assert!(id.version_line().contains(kizuna_build_info::GIT_SHA));
    }

    #[test]
    fn unknown_and_unreachable_have_no_rows() {
        let p = StatusPanel::from_status(URL, &ServerStatus::Unknown);
        assert_eq!((p.tone, p.rows.len()), (Tone::Muted, 0));
        let p =
            StatusPanel::from_status(URL, &ServerStatus::Unreachable("connection refused".into()));
        assert_eq!(p.tone, Tone::Bad);
        assert!(p.headline.contains("unreachable") && p.headline.contains("connection refused"));
    }

    #[test]
    fn degraded_server_shows_each_dependency_with_its_mark() {
        let readiness = Readiness::new(
            "0.1.0 (abc)",
            vec![
                check("postgres", true, CheckState::Ok),
                check("opensearch", false, CheckState::Failing),
                check("nats", true, CheckState::Pending),
            ],
        );
        let p = StatusPanel::from_status(URL, &ServerStatus::Reachable(readiness));
        // nats is required + pending → not ready
        assert!(p.headline.contains("reachable · not ready"));
        let marks: Vec<_> = p
            .rows
            .iter()
            .map(|r| (r.name.as_str(), r.mark, r.tone))
            .collect();
        assert_eq!(
            marks,
            [
                ("postgres", "✓", Tone::Good),
                ("opensearch", "!", Tone::Warn),
                ("nats", "…", Tone::Muted)
            ]
        );
        assert_eq!(p.rows[0].latency, "4 ms");
    }

    #[gpui::test]
    fn splash_window_renders_server_status(cx: &mut gpui::TestAppContext) {
        let readiness = Readiness::new("0.1.0", vec![check("postgres", true, CheckState::Ok)]);
        let window = cx.add_window(|_, _| {
            SplashView::with_status(
                AppIdentity::current(),
                URL.into(),
                ServerStatus::Reachable(readiness),
            )
        });
        cx.run_until_parked();
        window
            .update(cx, |view, _window, _cx| {
                assert_eq!(view.identity(), &AppIdentity::current());
                assert!(
                    view.panel()
                        .headline
                        .starts_with("Server: reachable · ready")
                );
            })
            .unwrap();
    }
}
