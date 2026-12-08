//! Kizuna desktop client: composition root.
//!
//! Slice 0.2: a splash window that identifies the build and shows whether the
//! server is reachable, with a live dependency checklist polled every 2 s.
//! Slice 0.3: a Diagnostics panel (client/server versions, uptime, live server
//! CPU/RSS, and the last request's trace ID, which opens the trace in OpenObserve).
//! Slice 0.5: Diagnostics → "Open-source licences" ([`licences`]).
//! Slice 1.2: every shortcut lives in the kit's registry; ⌘/ shows them all
//! (also Help → Keyboard Shortcuts); the licences list has type-ahead.
//! Slice 1.9: the main window is the app [`shell`] (rail, sidebar, main pane,
//! right panel; sizes saved between runs). The splash with the server status
//! and Diagnostics opens from Window → Server status (or `--splash`).
//! Slice 1.10: the window's root is the [`app_view::AppView`]: onboarding
//! (`features/onboarding`) until signed in, then the shell; every screen of
//! the inventory is listed in [`screens`]. The server status window stays an
//! operator's tool (Window → Server status), not part of onboarding.
//! Slice 2.2: the version handshake with the server's gateway. At start,
//! a server that won't accept this build shows "Update Kizuna"
//! ([`update`]); Diagnostics shows the negotiated protocol.

pub mod app_view;
pub mod clipboard;
/// The Developer menu: only in builds with `dev-tools` (not releases).
#[cfg(feature = "dev-tools")]
pub mod dev;
pub mod launch;
pub mod licences;
pub mod logging;
pub mod os_access;
pub mod screens;
pub mod shell;
pub mod update;

use std::time::Duration;

use gpui::{
    App, Bounds, ClipboardItem, Context, FocusHandle, KeyDownEvent, Menu, MenuItem, Role,
    ScrollStrategy, SharedString, Task, TitlebarOptions, UniformListScrollHandle, Window,
    WindowBounds, WindowOptions, actions, div, prelude::*, px, size, uniform_list,
};
use kizuna_client_core::gateway::{self, Handshake};
use kizuna_client_core::health::{
    ServerStatus, TraceRef, fetch_diagnostics, fetch_status, server_url_from_env,
};
use kizuna_contract_health::{CheckState, Diagnostics, Overall, trace_url};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{ROVING, TypeAhead, typed_letter};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{Density, list_item};
use kizuna_ui_kit::shortcut_sheet::SheetSlot;
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, FocusNext, FocusPrev, SelectFirst, SelectLast, SelectNext, SelectPrev,
    Shortcut, ShowShortcuts, SizeClass, TypographyExt, a11y, badge, card, heading, link,
    shortcuts as registry, text, typography,
};
use licences::LicencesModel;

actions!(
    kizuna,
    [
        /// Quit Kizuna.
        Quit,
        /// Open the design-system Gallery window.
        OpenGallery,
        /// Open the server status and Diagnostics window.
        OpenServerStatus
    ]
);

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const FETCH_TIMEOUT: Duration = Duration::from_millis(1_500);
/// The version handshake at start: a slow network gets longer than a poll.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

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
            name: kizuna_build_info::app_name(),
            tagline: "Deep bonds, instant conversations",
            // 0.1.0, or a dev build's 0.1.0-dev.12.
            version: kizuna_build_info::RELEASE,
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

/// Visual tone of a line: the kit's one [`Tone`](kizuna_ui_kit::badge::Tone).
pub use kizuna_ui_kit::badge::Tone;

/// One row of the dependency checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRow {
    pub mark: &'static str,
    pub tone: Tone,
    pub name: String,
    pub detail: String,
    pub latency: String,
}

impl CheckRow {
    /// What a screen reader says for the row (the mark is a picture).
    #[must_use]
    pub fn spoken(&self) -> String {
        let state = match self.mark {
            "✓" => "ok",
            "✗" => "failing",
            "!" => "failing, optional",
            _ => "checking",
        };
        let mut out = format!("{}: {state}", self.name);
        for part in [&self.detail, &self.latency] {
            if !part.is_empty() {
                out.push_str(", ");
                out.push_str(part);
            }
        }
        out
    }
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
                tone: Tone::Neutral,
                rows: Vec::new(),
            },
            ServerStatus::Unreachable(reason) => Self {
                headline: format!("Server: unreachable · {reason}"),
                tone: Tone::Danger,
                rows: Vec::new(),
            },
            ServerStatus::Reachable(r) => {
                let (state, tone) = match r.overall {
                    Overall::Ready => ("ready", Tone::Good),
                    Overall::Degraded => ("degraded", Tone::Warning),
                    Overall::NotReady => ("not ready", Tone::Danger),
                };
                let rows = r
                    .checks
                    .iter()
                    .map(|c| {
                        let (mark, tone) = match (c.state, c.required) {
                            (CheckState::Ok, _) => ("✓", Tone::Good),
                            (CheckState::Failing, true) => ("✗", Tone::Danger),
                            (CheckState::Failing, false) => ("!", Tone::Warning),
                            (CheckState::Pending, _) => ("…", Tone::Neutral),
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

/// Everything the Diagnostics panel shows. Pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsPanel {
    /// Label/value pairs, top to bottom.
    pub rows: Vec<(&'static str, String)>,
    /// Trace ID of the last status request, if the server answered.
    pub trace_id: Option<String>,
    /// Link to that trace in OpenObserve, if the server exports telemetry.
    pub trace_url: Option<String>,
}

/// The environment badge in the header (`DEV`, `STAGING`, `PROD`). Pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentBadge {
    pub text: String,
    pub tone: Tone,
    /// What a screen reader announces.
    pub label: String,
}

impl EnvironmentBadge {
    /// `None` until the server has told us where it runs.
    #[must_use]
    pub fn from_diagnostics(diagnostics: Option<&Diagnostics>) -> Option<Self> {
        let d = diagnostics?;
        let environment = d.deployment.environment.as_str();
        if environment == "unknown" {
            return None;
        }
        // Production is the one place a mistake hurts: make it impossible to miss.
        let tone = match (environment, d.deployment.mode.as_str()) {
            ("prod" | "production", _) => Tone::Danger,
            (_, "prod") => Tone::Warning,
            _ => Tone::Neutral,
        };
        Some(Self {
            text: environment.to_ascii_uppercase(),
            tone,
            label: format!(
                "Server environment: {environment}, {} mode",
                d.deployment.mode
            ),
        })
    }
}

impl DiagnosticsPanel {
    #[must_use]
    pub fn build(
        identity: &AppIdentity,
        diagnostics: Option<&Diagnostics>,
        handshake: Option<&Handshake>,
        last_trace: Option<&TraceRef>,
    ) -> Self {
        const UNKNOWN: &str = "—";
        let client = format!("{} ({})", identity.version, identity.commit);
        let mut rows = vec![("Client", client)];
        match diagnostics {
            Some(d) => {
                rows.push(("Server", d.server_version.clone()));
                rows.push(("Uptime", format_uptime(d.uptime_secs)));
                rows.push((
                    "Server CPU",
                    d.process
                        .cpu_percent
                        .map_or_else(|| UNKNOWN.to_owned(), |c| format!("{c:.1} % of one core")),
                ));
                rows.push((
                    "Server memory",
                    d.process
                        .rss_bytes
                        .map_or_else(|| UNKNOWN.to_owned(), format_bytes),
                ));
                rows.push((
                    "Environment",
                    format!("{} ({} mode)", d.deployment.environment, d.deployment.mode),
                ));
                let s = d.secrets;
                rows.push((
                    "Secrets",
                    format!(
                        "{} from OpenBao · {} from env · {} from files",
                        s.from_openbao, s.from_env, s.from_files
                    ),
                ));
                rows.push((
                    "Telemetry",
                    if d.telemetry.exporting {
                        "exporting to OpenObserve".to_owned()
                    } else {
                        "stdout only (export off)".to_owned()
                    },
                ));
            }
            None => rows.push(("Server", UNKNOWN.to_owned())),
        }
        rows.push((
            "Protocol",
            handshake.map_or_else(|| UNKNOWN.to_owned(), Handshake::summary),
        ));
        let trace_url = match (diagnostics, last_trace) {
            (Some(d), Some(t)) => d
                .telemetry
                .trace_url_template
                .as_deref()
                .map(|template| trace_url(template, &t.trace_id, t.at_unix_us)),
            _ => None,
        };
        Self {
            rows,
            trace_id: last_trace.map(|t| t.trace_id.clone()),
            trace_url,
        }
    }
}

/// An answer worth keeping: the server accepted this build or asked for an update.
fn settled(handshake: &Handshake) -> bool {
    matches!(
        handshake,
        Handshake::Accepted { .. } | Handshake::UpdateRequired { .. }
    )
}

/// `42s`, `3m 05s`, `2h 03m`, `4d 01h`.
#[must_use]
pub fn format_uptime(secs: u64) -> String {
    let (d, h, m, s) = (secs / 86_400, secs / 3_600 % 24, secs / 60 % 60, secs % 60);
    match (d, h, m) {
        (0, 0, 0) => format!("{s}s"),
        (0, 0, _) => format!("{m}m {s:02}s"),
        (0, _, _) => format!("{h}h {m:02}m"),
        _ => format!("{d}d {h:02}h"),
    }
}

/// Binary units, one decimal: `21.4 MiB`.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Splash window: identity, live server status and diagnostics.
pub struct SplashView {
    identity: AppIdentity,
    server_url: String,
    status: ServerStatus,
    diagnostics: Option<Diagnostics>,
    /// The last version handshake with the gateway.
    handshake: Option<Handshake>,
    last_trace: Option<TraceRef>,
    root_focus: FocusHandle,
    trace_link_focus: FocusHandle,
    copy_focus: FocusHandle,
    licences_button_focus: FocusHandle,
    licences_back_focus: FocusHandle,
    licences_list_focus: FocusHandle,
    /// `Some` while the "Open-source licences" screen is shown.
    licences: Option<LicencesModel>,
    licences_scroll: UniformListScrollHandle,
    /// Typing a crate name in the licences list jumps to it.
    licence_search: TypeAhead,
    sheet: SheetSlot,
    _poll: Option<Task<()>>,
}

impl SplashView {
    /// A view that shows fixed data and does not poll (tests, previews).
    #[must_use]
    pub fn with_status(
        identity: AppIdentity,
        server_url: String,
        status: ServerStatus,
        diagnostics: Option<Diagnostics>,
        last_trace: Option<TraceRef>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            identity,
            server_url,
            status,
            diagnostics,
            handshake: None,
            last_trace,
            root_focus: cx.focus_handle().tab_stop(false),
            trace_link_focus: cx.focus_handle().tab_stop(true),
            copy_focus: cx.focus_handle().tab_stop(true),
            licences_button_focus: cx.focus_handle().tab_stop(true),
            licences_back_focus: cx.focus_handle().tab_stop(true),
            licences_list_focus: cx.focus_handle().tab_stop(true),
            licences: None,
            licences_scroll: UniformListScrollHandle::new(),
            licence_search: TypeAhead::default(),
            sheet: SheetSlot::default(),
            _poll: None,
        }
    }

    /// A view that polls the server every [`POLL_INTERVAL`] while it exists.
    pub fn polling(identity: AppIdentity, server_url: String, cx: &mut Context<Self>) -> Self {
        let url = server_url.clone();
        let poll = cx.spawn(async move |this, cx| {
            // The handshake is redone only when it didn't settle or the
            // server changed (a new version answers /diagz).
            let mut shaken: (Option<Handshake>, Option<String>) = (None, None);
            loop {
                let target = url.clone();
                let before = shaken.clone();
                let (status, trace, diagnostics, handshake) = cx
                    .background_executor()
                    .spawn(async move {
                        let (status, trace) = fetch_status(&target, FETCH_TIMEOUT);
                        let diagnostics = match status {
                            ServerStatus::Reachable(_) => {
                                fetch_diagnostics(&target, FETCH_TIMEOUT).ok()
                            }
                            _ => None,
                        };
                        let server = diagnostics.as_ref().map(|d| d.server_version.clone());
                        let handshake = match (&status, before) {
                            (ServerStatus::Reachable(_), (Some(h), seen))
                                if settled(&h) && seen == server =>
                            {
                                Some(h)
                            }
                            (ServerStatus::Reachable(_), _) => {
                                Some(gateway::handshake(&target, FETCH_TIMEOUT))
                            }
                            _ => None,
                        };
                        (status, trace, diagnostics, (handshake, server))
                    })
                    .await;
                shaken = handshake.clone();
                let alive = this.update(cx, |view, cx| {
                    view.status = status;
                    if trace.is_some() {
                        view.last_trace = trace;
                    }
                    view.diagnostics = diagnostics;
                    view.handshake = handshake.0;
                    cx.notify();
                });
                if alive.is_err() {
                    break; // view closed
                }
                cx.background_executor().timer(POLL_INTERVAL).await;
            }
        });
        let mut view =
            Self::with_status(identity, server_url, ServerStatus::Unknown, None, None, cx);
        view._poll = Some(poll);
        view
    }

    #[must_use]
    pub fn identity(&self) -> &AppIdentity {
        &self.identity
    }

    #[must_use]
    pub fn panel(&self) -> StatusPanel {
        StatusPanel::from_status(&self.server_url, &self.status)
    }

    #[must_use]
    pub fn diagnostics_panel(&self) -> DiagnosticsPanel {
        DiagnosticsPanel::build(
            &self.identity,
            self.diagnostics.as_ref(),
            self.handshake.as_ref(),
            self.last_trace.as_ref(),
        )
    }

    /// The window's root focus target (keyboard navigation starts here).
    #[must_use]
    pub fn root_focus(&self) -> &FocusHandle {
        &self.root_focus
    }

    /// The licences screen's state, while it is open.
    #[must_use]
    pub fn licences(&self) -> Option<&LicencesModel> {
        self.licences.as_ref()
    }

    /// The window's ⌘/ shortcut sheet.
    #[must_use]
    pub fn sheet(&self) -> &SheetSlot {
        &self.sheet
    }

    fn toggle_sheet(&mut self, _: &ShowShortcuts, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet.toggle(|v: &mut Self| &mut v.sheet, window, cx);
    }

    /// Type-ahead in the licences list: jump to the next crate starting with it.
    fn search_licences(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(typed), Some(model)) = (typed_letter(event), &self.licences) else {
            return;
        };
        let names: Vec<&str> = (0..model.len())
            .filter_map(|i| model.crate_at(i).map(|k| k.name.as_str()))
            .collect();
        let found =
            self.licence_search
                .find(typed, std::time::Instant::now(), &names, model.selected());
        if let Some(index) = found {
            self.select_licence(|m| m.select(index), cx);
            cx.stop_propagation();
        }
    }

    /// Opens "Open-source licences" with the crate list focused.
    pub fn open_licences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.licences = Some(LicencesModel::embedded());
        self.licences_scroll.scroll_to_item(0, ScrollStrategy::Top);
        window.focus(&self.licences_list_focus, cx);
        cx.notify();
    }

    /// Back to the splash, focus on the button that opened the licences.
    pub fn close_licences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.licences.take().is_some() {
            window.focus(&self.licences_button_focus, cx);
            cx.notify();
        }
    }

    fn select_licence(&mut self, change: impl FnOnce(&mut LicencesModel), cx: &mut Context<Self>) {
        self.licence_search.reset();
        if let Some(model) = &mut self.licences {
            change(model);
            self.licences_scroll
                .scroll_to_item(model.selected(), ScrollStrategy::Center);
            cx.notify();
        }
    }
}

impl SplashView {
    fn render_diagnostics(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.diagnostics_panel();
        let theme = cx.theme().clone();
        // Each row is a list item named by what it says; rows with controls
        // are named by their label and the controls speak for themselves.
        let row = |label: &'static str, spoken: String, value: gpui::AnyElement| {
            div()
                .id(label)
                .role(Role::ListItem)
                .aria_label(spoken)
                .flex()
                .items_center()
                .gap_3()
                .child(text::muted(label, &theme).flex_none().w(px(120.)))
                .child(div().flex_1().min_w_0().child(value))
        };
        let rows = panel.rows.into_iter().map(|(label, value)| {
            let spoken = format!("{label}: {value}");
            row(label, spoken, div().child(value).into_any_element())
        });

        let trace_spoken = match &panel.trace_id {
            Some(id) if panel.trace_url.is_none() => {
                format!("Last trace: {id} (telemetry export off)")
            }
            Some(_) => "Last trace".to_owned(),
            None => "Last trace: none".to_owned(),
        };
        let trace = match (panel.trace_id, panel.trace_url) {
            (Some(id), Some(url)) => {
                let copy_id = id.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        link::link("last-trace-link", format!("Open trace {id} in OpenObserve"))
                            .focusable(&self.trace_link_focus)
                            .on_click(move |_, _, cx| cx.open_url(&url))
                            .child(div().font_family(typography::MONO).child(id)),
                    )
                    .child(
                        button(
                            "copy-trace-id",
                            "Copy",
                            ButtonStyle::Ghost,
                            &self.copy_focus,
                            &theme,
                        )
                        .compact()
                        .spoken("Copy trace ID")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()));
                        }),
                    )
                    .into_any_element()
            }
            (Some(id), None) => {
                text::mono(format!("{id} (telemetry export off)"), &theme).into_any_element()
            }
            _ => text::muted("—", &theme).into_any_element(),
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .mt_4()
            // The splash's one level-1 heading is the app's name.
            .child(
                heading::section_heading("diagnostics-heading", "Diagnostics", &theme)
                    .aria_level(2),
            )
            .child(
                div()
                    .id("diagnostics")
                    .role(Role::List)
                    .aria_label("Diagnostics")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows)
                    .child(row("Last trace", trace_spoken, trace))
                    .child(row(
                        "Licences",
                        "Licences".to_owned(),
                        div()
                            .flex()
                            .child(
                                button(
                                    "open-licences",
                                    "Open-source licences…",
                                    ButtonStyle::Ghost,
                                    &self.licences_button_focus,
                                    &theme,
                                )
                                .compact()
                                .spoken("Open-source licences")
                                .on_click(cx.listener(
                                    |view, _, window, cx| {
                                        view.open_licences(window, cx);
                                    },
                                )),
                            )
                            .into_any_element(),
                    )),
            )
    }

    fn render_licences(
        &self,
        model: &LicencesModel,
        class: SizeClass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let compact = class == SizeClass::Compact;
        let count = model.len();
        let selected = model.selected();
        let (heading, body) = model.detail();
        let list = uniform_list(
            "licence-crates",
            count,
            cx.processor(move |view, range: std::ops::Range<usize>, _window, cx| {
                let Some(model) = view.licences.as_ref() else {
                    return Vec::new();
                };
                let theme = cx.theme().clone();
                range
                    .filter_map(|ix| {
                        let krate = model.crate_at(ix)?;
                        let is_selected = ix == model.selected();
                        Some(
                            list_item(
                                ("licence-crate", ix),
                                Role::ListBoxOption,
                                format!("{} {}, {}", krate.name, krate.version, krate.license),
                            )
                            .density(Density::Tall)
                            .selected(is_selected)
                            // Focus stays on the list: the selected crate is
                            // its active descendant.
                            .current(is_selected)
                            .aria_position_in_set(ix + 1)
                            .aria_size_of_set(count)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.select_licence(|m| m.select(ix), cx);
                                window.focus(&view.licences_list_focus, cx);
                            }))
                            .child(text::two_lines(
                                format!("{} {}", krate.name, krate.version),
                                krate.license.clone(),
                                &theme,
                            )),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.licences_scroll)
        .size_full();

        div()
            .id("licences-screen")
            // The kit's list keys (↑ ↓ Home End) and Esc; letters jump by name.
            .key_context(ROVING)
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| view.close_licences(window, cx)))
            .on_key_down(cx.listener(Self::search_licences))
            .on_action(cx.listener(|view, _: &SelectNext, _, cx| {
                view.select_licence(|m| m.move_by(1), cx);
            }))
            .on_action(cx.listener(|view, _: &SelectPrev, _, cx| {
                view.select_licence(|m| m.move_by(-1), cx);
            }))
            .on_action(cx.listener(|view, _: &SelectFirst, _, cx| {
                view.select_licence(|m| m.select(0), cx);
            }))
            .on_action(cx.listener(|view, _: &SelectLast, _, cx| {
                view.select_licence(|m| m.select(usize::MAX), cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        button(
                            "licences-back",
                            "Back",
                            ButtonStyle::Ghost,
                            &self.licences_back_focus,
                            &theme,
                        )
                        .compact()
                        .leading_icon(Icon::ChevronLeft)
                        .aria_keyshortcuts("Escape")
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.close_licences(window, cx);
                        })),
                    )
                    .child(
                        heading::section_heading(
                            "licences-heading",
                            "Open-source licences",
                            &theme,
                        )
                        .aria_level(1),
                    ),
            )
            .child(text::readable(
                "licences-summary",
                model.summary(),
                text::caption,
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .when(compact, |d| d.flex_col())
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(
                        card::list_box("licence-crate-list", "Third-party software", &theme)
                            // A list box: one option is selected at a time.
                            .role(Role::ListBox)
                            .track_focus(&self.licences_list_focus)
                            .flex_none()
                            // Compact windows stack the list above the text.
                            .when(compact, |d| d.w_full().h(px(180.)))
                            .when(!compact, |d| d.w(px(240.)).h_full())
                            .child(list),
                    )
                    .child(
                        // Keyed by selection, so each crate's text starts scrolled to the top.
                        card::well(&theme)
                            .id(("licence-text", selected))
                            .role(Role::Document)
                            .aria_label(heading.clone())
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .when(!compact, |d| d.h_full())
                            .overflow_y_scroll()
                            .child(
                                heading::section_heading("licence-heading", heading, &theme)
                                    .aria_level(2),
                            )
                            .child(
                                text::readable("licence-body", body, text::mono, &theme).w_full(),
                            ),
                    ),
            )
    }
}

impl Render for SplashView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let class = SizeClass::of(window);
        if let Some(model) = &self.licences {
            let screen = self.render_licences(model, class, cx);
            return div()
                .id("splash")
                .track_focus(&self.root_focus)
                .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
                .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
                .on_action(cx.listener(Self::toggle_sheet))
                .size_full()
                .p(px(if class == SizeClass::Compact {
                    16.
                } else {
                    24.
                }))
                .bg(c.bg_app)
                .text_color(c.text_primary)
                .type_style(&typography::BODY)
                .child(screen)
                .children(self.sheet.render())
                .into_any_element();
        }
        let panel = self.panel();
        let rows = panel.rows.into_iter().enumerate().map(|(ix, row)| {
            div()
                .id(("check", ix))
                .role(Role::ListItem)
                .aria_label(row.spoken())
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .w(px(14.))
                        .text_color(row.tone.text(&theme))
                        .child(row.mark),
                )
                .child(div().flex_none().w(px(96.)).child(row.name))
                .child(text::muted(row.detail, &theme).flex_1().min_w_0())
                .child(text::muted(row.latency, &theme).flex_none().w(px(56.)))
        });

        div()
            .id("splash")
            .track_focus(&self.root_focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(Self::toggle_sheet))
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .child(heading::title(
                "app-name",
                self.identity.name,
                1,
                &typography::DISPLAY,
                &theme,
            ))
            .child(text::readable(
                "tagline",
                self.identity.tagline,
                text::muted,
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(text::readable(
                        "version",
                        self.identity.version_line(),
                        text::caption,
                        &theme,
                    ))
                    .children(
                        EnvironmentBadge::from_diagnostics(self.diagnostics.as_ref()).map(|env| {
                            badge::pill(env.text, env.tone, &theme)
                                .id("environment-badge")
                                .role(Role::Status)
                                .aria_label(env.label)
                        }),
                    ),
            )
            .child(
                text::strong(panel.headline.clone(), &theme)
                    .id("server-status")
                    .role(Role::Status)
                    .aria_label(panel.headline.clone())
                    .mt_4()
                    .text_color(panel.tone.text(&theme)),
            )
            .child(
                div()
                    .id("server-checks")
                    .role(Role::List)
                    .aria_label("Server checks")
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .mt_2()
                    .children(rows),
            )
            .child(self.render_diagnostics(cx))
            .children(self.sheet.render())
            .into_any_element()
    }
}

/// The app's own shortcuts (the kit adds moving around, lists and overlays).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const APP: &str = "Application";
    #[allow(unused_mut)]
    let mut list = vec![
        Shortcut::new::<Quit>("app.quit", "Quit Kizuna", APP, "secondary-q", None),
        Shortcut::new::<OpenServerStatus>(
            "app.server-status",
            "Server status and diagnostics",
            APP,
            "",
            None,
        ),
    ];
    #[cfg(feature = "dev-tools")]
    list.insert(
        1,
        Shortcut::new::<OpenGallery>(
            "app.gallery",
            "Open the Gallery",
            APP,
            "secondary-shift-g",
            None,
        ),
    );
    list
}

/// Theme, fonts and every shortcut (kit + app) bound from the registry,
/// on the simulated server (tests, the Gallery).
pub fn init(cx: &mut App) {
    init_with_server(None, cx);
}

/// [`init`], connecting to `server` (`http(s)://…`) when there is one
/// (slice 2.3): the real connection, with the simulated server answering
/// what the server can't yet. Without one, the simulated server
/// (Developer → Network).
pub fn init_with_server(server: Option<&str>, cx: &mut App) {
    kizuna_ui_kit::init(cx);
    // The session is kept in the OS keychain (slice 3.1); `KIZUNA_NO_KEYCHAIN`
    // keeps it in memory instead (scripted runs that mustn't prompt).
    let vault: std::sync::Arc<dyn kizuna_session::Vault> =
        if std::env::var_os("KIZUNA_NO_KEYCHAIN").is_some() {
            std::sync::Arc::new(kizuna_session::MemoryVault::default())
        } else {
            std::sync::Arc::new(kizuna_session::Keychain::for_this_build())
        };
    let live = server.and_then(|url| match kizuna_session::init_live(url, vault, cx) {
        Ok(session) => {
            log::info!("connecting to {url}");
            Some(session)
        }
        Err(e) => {
            log::warn!("can't connect to {url} ({e}); using the simulated server");
            None
        }
    });
    if live.is_none() {
        kizuna_session::init_mock(cx);
    }
    kizuna_feature_people::init(cx);
    #[cfg(feature = "dev-tools")]
    dev::install(cx);
    registry::register(cx, shortcuts());
    #[cfg(feature = "dev-tools")]
    registry::register(cx, dev::shortcuts());
    registry::register(cx, shell::shortcuts());
    registry::register(cx, kizuna_feature_messaging::shortcuts());
    registry::register(cx, kizuna_feature_notifications::shortcuts());
    registry::register(cx, kizuna_feature_overlays::shortcuts());
    registry::register(cx, kizuna_feature_admin::shortcuts());
    #[cfg(feature = "dev-tools")]
    registry::register(cx, kizuna_ui_gallery::gallery_shortcuts());
    registry::apply(cx);
}

/// Starts the desktop application and blocks until it quits.
/// `--gallery` opens the design-system Gallery instead of the shell,
/// `--splash` the server status window, `--onboarding` starts signed out,
/// `--launch=<slow|stuck|offline>` simulates a hard start (slice 1.12).
pub fn run() {
    launch::mark_process_start();
    let launch_outcome = launch::Outcome::from_args(std::env::args().skip(1));
    let gallery_only = std::env::args().skip(1).any(|a| a == "--gallery");
    let splash_only = std::env::args().skip(1).any(|a| a == "--splash");
    let signed_out = std::env::args().skip(1).any(|a| a == "--onboarding");
    logging::init();
    gpui_platform::application().run(move |cx: &mut App| {
        // A GPUI build without a real text system (e.g. `font-kit` off on macOS)
        // draws every window without any text. Refuse to start instead.
        if cx.text_system().all_font_names().is_empty() {
            log::error!("no fonts available: GPUI was built without a text system");
            eprintln!("kizuna-desktop: cannot render text (GPUI text system missing); exiting");
            std::process::exit(1);
        }
        init_with_server(
            kizuna_client_core::health::configured_server_url().as_deref(),
            cx,
        );
        if let Some(outcome) = launch_outcome {
            launch::set_outcome(outcome, cx);
        }
        os_access::install(cx);
        clipboard::install(cx);
        let missing = kizuna_ui_kit::fonts::missing_families(cx);
        if !missing.is_empty() {
            log::warn!("bundled fonts not available: {missing:?}; falling back to system fonts");
        }
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        #[cfg(feature = "dev-tools")]
        cx.on_action(|_: &OpenGallery, cx: &mut App| {
            let opening = kizuna_ui_gallery::open(cx);
            cx.spawn(async move |_| {
                if let Err(err) = opening.await {
                    log::error!("opening the Gallery: {err:#}");
                }
            })
            .detach();
        });
        cx.on_action(|_: &OpenServerStatus, cx: &mut App| {
            let opening = open_splash(cx);
            cx.spawn(async move |_| {
                if let Err(err) = opening.await {
                    log::error!("opening the server status: {err:#}");
                }
            })
            .detach();
        });
        #[allow(unused_mut)]
        let mut menus = vec![
            Menu {
                name: kizuna_build_info::app_name().into(),
                items: vec![
                    MenuItem::action("Settings…", shell::ShowSettings),
                    MenuItem::separator(),
                    MenuItem::action("Quit Kizuna", Quit),
                ],
                disabled: false,
            },
            Menu {
                name: "Window".into(),
                items: [
                    Some(MenuItem::action("Server status", OpenServerStatus)),
                    cfg!(feature = "dev-tools").then(|| MenuItem::action("Gallery", OpenGallery)),
                ]
                .into_iter()
                .flatten()
                .collect(),
                disabled: false,
            },
            // Menus show each action's keys from the registry's bindings.
            Menu {
                name: "Help".into(),
                items: vec![MenuItem::action("Keyboard Shortcuts", ShowShortcuts)],
                disabled: false,
            },
        ];
        // Before Help, as macOS orders them.
        #[cfg(feature = "dev-tools")]
        menus.insert(menus.len() - 1, dev::menu());
        cx.set_menus(menus);
        // Single-window app for now: closing the last window quits.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        if gallery_only {
            #[cfg(feature = "dev-tools")]
            {
                let opening = kizuna_ui_gallery::open(cx);
                cx.spawn(async move |cx| {
                    if let Err(err) = opening.await {
                        eprintln!("kizuna-desktop: failed to open the Gallery: {err:#}");
                        cx.update(|cx| cx.quit());
                    }
                })
                .detach();
            }
            #[cfg(not(feature = "dev-tools"))]
            {
                eprintln!("kizuna-desktop: this build has no Gallery (built without `dev-tools`)");
                cx.quit();
            }
            cx.activate(true);
            return;
        }

        let opened = if splash_only {
            open_splash(cx)
        } else {
            open_main(!signed_out, cx)
        };
        cx.spawn(async move |cx| {
            if let Err(err) = opened.await {
                eprintln!("kizuna-desktop: failed to open the main window: {err:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// The main window: the launch screen while the app gets ready, then the
/// app shell (signed in) or onboarding, with pane sizes from the last run.
///
/// The window opens when the returned task runs (GPUI 0.3.16); dropping
/// the task before then cancels it.
///
/// # Errors
/// The task fails if the window can't be opened.
pub fn open_main(signed_in: bool, cx: &mut App) -> gpui::Task<gpui::Result<()>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1200.), px(800.)),
            cx,
        ))),
        window_min_size: Some(kizuna_ui_kit::responsive::window_min_size()),
        app_id: Some(kizuna_build_info::app_id().to_owned()),
        titlebar: Some(TitlebarOptions {
            title: Some(AppIdentity::current().name.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let prefs = kizuna_client_core::prefs::Prefs::app();
    if prefs.is_none() {
        log::warn!("no home folder: pane sizes won't be saved");
    }
    // Live (slice 3.1): signed in only if the keychain kept a session.
    let session = kizuna_session::session(cx).filter(|s| s.read(cx).is_live());
    let live = session.is_some();
    let signed_in = signed_in
        && session
            .as_ref()
            .is_none_or(|s| s.read(cx).account().is_some());
    let main = cx.open_window(options, move |window, cx| {
        cx.new(|cx| app_view::AppView::launching(prefs, signed_in, window, cx))
    });
    cx.spawn(async move |cx| {
        let main = main.await?;
        // A live connection says whether it accepts this build itself.
        if !live {
            cx.update(|cx| check_version(main, cx));
        }
        Ok(())
    })
}

/// Says hello to the server's gateway once (slice 2.2) when on the
/// simulated server: if it won't accept this build, the main window shows
/// "Update Kizuna". No server, or any other answer, changes nothing (the
/// app works on what it has).
fn check_version(main: gpui::WindowHandle<app_view::AppView>, cx: &mut App) {
    let url = server_url_from_env();
    cx.spawn(async move |cx| {
        let handshake = cx
            .background_executor()
            .spawn(async move { gateway::handshake(&url, HANDSHAKE_TIMEOUT) })
            .await;
        log::info!("gateway handshake: {}", handshake.summary());
        if let Some(notice) = update::UpdateNotice::from_handshake(&handshake) {
            let _ = main.update(cx, |view, window, cx| {
                view.require_update(notice, window, cx)
            });
        }
    })
    .detach();
}

/// The server status window (the splash, with Diagnostics).
///
/// The window opens when the returned task runs (GPUI 0.3.16); dropping
/// the task before then cancels it.
///
/// # Errors
/// The task fails if the window can't be opened.
pub fn open_splash(cx: &mut App) -> gpui::Task<gpui::Result<()>> {
    let identity = AppIdentity::current();
    let title: SharedString = identity.window_title().into();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(640.), px(640.)),
            cx,
        ))),
        window_min_size: Some(kizuna_ui_kit::responsive::window_min_size()),
        app_id: Some(kizuna_build_info::app_id().to_owned()),
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            ..Default::default()
        }),
        ..Default::default()
    };

    let server_url = server_url_from_env();
    let window = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| SplashView::polling(identity, server_url, cx));
        // Follow the OS light/dark appearance for as long as the window lives.
        // …and the OS accessibility settings and text size (⌘+ / ⌘−).
        view.update(cx, |_, cx| {
            kizuna_ui_kit::theme::follow_system_appearance(window, cx).detach();
            a11y::follow(window, cx).detach();
        });
        // Keyboard navigation (Tab / Shift-Tab) starts from the window root.
        let root = view.read(cx).root_focus().clone();
        window.focus(&root, cx);
        view
    });
    cx.spawn(async move |_| window.await.map(|_| ()))
}

#[cfg(test)]
mod launch_tests;
#[cfg(test)]
mod update_tests;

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
            format!(
                "{} {}",
                kizuna_build_info::app_name(),
                kizuna_build_info::RELEASE
            )
        );
        assert!(id.version_line().contains(kizuna_build_info::GIT_SHA));
    }

    #[test]
    fn unknown_and_unreachable_have_no_rows() {
        let p = StatusPanel::from_status(URL, &ServerStatus::Unknown);
        assert_eq!((p.tone, p.rows.len()), (Tone::Neutral, 0));
        let p =
            StatusPanel::from_status(URL, &ServerStatus::Unreachable("connection refused".into()));
        assert_eq!(p.tone, Tone::Danger);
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
                ("opensearch", "!", Tone::Warning),
                ("nats", "…", Tone::Neutral)
            ]
        );
        assert_eq!(p.rows[0].latency, "4 ms");
    }

    #[gpui::test]
    fn splash_window_renders_server_status(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let readiness = Readiness::new("0.1.0", vec![check("postgres", true, CheckState::Ok)]);
        let window = cx.add_window(|_, cx| {
            SplashView::with_status(
                AppIdentity::current(),
                URL.into(),
                ServerStatus::Reachable(readiness),
                Some(diagnostics(true)),
                Some(trace()),
                cx,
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
                assert!(view.diagnostics_panel().trace_url.is_some());
            })
            .unwrap();
    }

    fn diagnostics(exporting: bool) -> Diagnostics {
        Diagnostics {
            schema: 1,
            server_version: "0.1.0 (abc)".into(),
            uptime_secs: 3_725,
            process: kizuna_contract_health::ProcessInfo {
                cpu_percent: Some(0.42),
                rss_bytes: Some(22_400_000),
            },
            telemetry: kizuna_contract_health::TelemetryInfo {
                exporting,
                trace_url_template: exporting.then(|| {
                    "https://o/web/traces/trace-details?trace_id={trace_id}&from={from_us}&to={to_us}"
                        .to_owned()
                }),
            },
            deployment: kizuna_contract_health::DeploymentInfo {
                environment: "dev".into(),
                mode: "dev".into(),
            },
            secrets: kizuna_contract_health::SecretsInfo {
                from_openbao: 5,
                from_env: 0,
                from_files: 1,
            },
        }
    }

    fn deployed(environment: &str, mode: &str) -> Diagnostics {
        let mut d = diagnostics(true);
        d.deployment = kizuna_contract_health::DeploymentInfo {
            environment: environment.into(),
            mode: mode.into(),
        };
        d
    }

    #[test]
    fn environment_badge_makes_production_unmissable() {
        let badge = |e, m| EnvironmentBadge::from_diagnostics(Some(&deployed(e, m))).unwrap();
        assert_eq!(
            (badge("dev", "dev").text.as_str(), badge("dev", "dev").tone),
            ("DEV", Tone::Neutral)
        );
        assert_eq!(badge("staging", "prod").tone, Tone::Warning);
        assert_eq!(badge("prod", "prod").tone, Tone::Danger);
        assert_eq!(
            badge("prod", "prod").label,
            "Server environment: prod, prod mode"
        );
        assert!(EnvironmentBadge::from_diagnostics(None).is_none());
        assert!(
            EnvironmentBadge::from_diagnostics(Some(&deployed("unknown", "unknown"))).is_none()
        );
    }

    fn trace() -> TraceRef {
        TraceRef {
            trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".into(),
            at_unix_us: 1_000_000_000_000,
        }
    }

    #[test]
    fn diagnostics_panel_shows_versions_live_stats_and_a_trace_link() {
        let accepted = Handshake::Accepted {
            protocol: 0,
            server_version: "0.1.0 (abc)".into(),
            min_client_version: "0.1.0".into(),
            heartbeat_interval_ms: 25_000,
        };
        let p = DiagnosticsPanel::build(
            &AppIdentity::current(),
            Some(&diagnostics(true)),
            Some(&accepted),
            Some(&trace()),
        );
        let get = |label| {
            p.rows
                .iter()
                .find(|(l, _)| *l == label)
                .map(|(_, v)| v.as_str())
        };
        assert!(
            get("Client")
                .unwrap()
                .starts_with(kizuna_build_info::VERSION)
        );
        assert_eq!(get("Server"), Some("0.1.0 (abc)"));
        assert_eq!(get("Uptime"), Some("1h 02m"));
        assert_eq!(get("Server CPU"), Some("0.4 % of one core"));
        assert_eq!(get("Server memory"), Some("21.4 MiB"));
        assert_eq!(get("Environment"), Some("dev (dev mode)"));
        assert_eq!(get("Protocol"), Some("v0 (accepted)"));
        assert_eq!(
            get("Secrets"),
            Some("5 from OpenBao · 0 from env · 1 from files")
        );
        assert_eq!(
            p.trace_url.as_deref(),
            Some(
                "https://o/web/traces/trace-details?trace_id=4bf92f3577b34da6a3ce929d0e0e4736&from=999100000000&to=1000900000000"
            )
        );
    }

    #[test]
    fn no_link_without_export_and_no_rows_without_a_server() {
        let p = DiagnosticsPanel::build(
            &AppIdentity::current(),
            Some(&diagnostics(false)),
            None,
            Some(&trace()),
        );
        assert!(p.trace_id.is_some() && p.trace_url.is_none());
        let p = DiagnosticsPanel::build(&AppIdentity::current(), None, None, None);
        assert_eq!(p.rows.len(), 3, "client, unknown server, unknown protocol");
        assert_eq!(p.rows[2], ("Protocol", "—".to_owned()));
        assert!(p.trace_id.is_none());
    }

    #[gpui::test]
    fn tab_reaches_the_trace_link_then_copy(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let (view, cx) = cx.add_window_view(|_, cx| {
            SplashView::with_status(
                AppIdentity::current(),
                URL.into(),
                ServerStatus::Unknown,
                Some(diagnostics(true)),
                Some(trace()),
                cx,
            )
        });
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| {
            assert!(
                view.read(cx).trace_link_focus.is_focused(window),
                "tab → trace link"
            );
        });
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| {
            assert!(view.read(cx).copy_focus.is_focused(window), "tab → copy");
        });
        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, cx| {
            assert!(
                view.read(cx).trace_link_focus.is_focused(window),
                "shift-tab → back"
            );
        });
    }

    #[gpui::test]
    fn licences_screen_opens_from_the_keyboard_and_esc_goes_back(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let (view, cx) = cx.add_window_view(|_, cx| {
            SplashView::with_status(
                AppIdentity::current(),
                URL.into(),
                ServerStatus::Unknown,
                Some(diagnostics(true)),
                Some(trace()),
                cx,
            )
        });
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();

        // Trace link → Copy → Open-source licences, then Enter opens the screen.
        cx.simulate_keystrokes("tab tab tab");
        cx.update(|window, cx| {
            assert!(view.read(cx).licences_button_focus.is_focused(window));
        });
        // A keyboard click fires on key-up; `simulate_keystrokes` only sends key-down.
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            let v = view.read(cx);
            assert_eq!(v.licences().map(LicencesModel::selected), Some(0));
            assert!(v.licences_list_focus.is_focused(window), "list has focus");
        });

        cx.simulate_keystrokes("down down up end");
        cx.update(|_, cx| {
            let model = view.read(cx).licences().unwrap();
            assert_eq!(model.selected(), model.len() - 1);
        });
        cx.simulate_keystrokes("home down");
        cx.update(|_, cx| assert_eq!(view.read(cx).licences().unwrap().selected(), 1));

        // Type-ahead: a letter jumps to the next crate whose name starts with it.
        cx.simulate_keystrokes("s");
        cx.update(|_, cx| {
            let model = view.read(cx).licences().unwrap();
            let name = &model.crate_at(model.selected()).unwrap().name;
            assert!(name.starts_with('s'), "jumped to {name}");
        });

        // The Back button is a tab stop before the list.
        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, cx| {
            assert!(view.read(cx).licences_back_focus.is_focused(window));
        });
        cx.simulate_keystrokes("tab");

        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            let v = view.read(cx);
            assert!(v.licences().is_none(), "Esc closes the screen");
            assert!(v.licences_button_focus.is_focused(window), "focus returns");
        });
    }

    #[gpui::test]
    fn every_shortcut_is_free_of_conflicts_on_every_os(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        cx.update(|cx| {
            let registry = cx.global::<kizuna_ui_kit::shortcuts::ShortcutRegistry>();
            for os in [
                gpui::OperatingSystem::Mac,
                gpui::OperatingSystem::Windows,
                gpui::OperatingSystem::Linux,
            ] {
                assert_eq!(registry.conflicts(os), [], "{os:?}");
            }
            assert!(registry.get("app.quit").is_some());
            assert!(registry.get("kit.shortcuts").is_some());
        });
    }

    #[gpui::test]
    fn the_shortcut_sheet_opens_over_the_splash_and_esc_restores_focus(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(init);
        let (view, cx) = cx.add_window_view(|_, cx| {
            SplashView::with_status(
                AppIdentity::current(),
                URL.into(),
                ServerStatus::Unknown,
                Some(diagnostics(true)),
                Some(trace()),
                cx,
            )
        });
        cx.update(|window, cx| {
            let copy = view.read(cx).copy_focus.clone();
            window.focus(&copy, cx);
        });
        cx.run_until_parked();
        let sheet_keys = if cfg!(target_os = "macos") {
            "cmd-/"
        } else {
            "ctrl-/"
        };
        cx.simulate_keystrokes(sheet_keys);
        cx.update(|window, cx| {
            let v = view.read(cx);
            let sheet = v.sheet().sheet().expect("sheet open");
            assert!(sheet.read(cx).container().contains_focused(window, cx));
            let labels: Vec<_> = sheet
                .read(cx)
                .entries()
                .iter()
                .map(|e| e.label.clone())
                .collect();
            assert!(
                labels.iter().any(|l| l == "Quit Kizuna"),
                "app shortcuts listed"
            );
        });
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            let v = view.read(cx);
            assert!(!v.sheet().is_open());
            assert!(v.copy_focus.is_focused(window), "focus returns to Copy");
        });
    }

    /// The test platform renders no text, so only the manifest can catch this.
    #[test]
    fn macos_text_rendering_is_enabled() {
        let manifest: toml::Table = include_str!("../Cargo.toml").parse().unwrap();
        let features = manifest["dependencies"]["gpui_platform"]["features"]
            .as_array()
            .expect("gpui_platform must list features");
        assert!(
            features.iter().any(|f| f.as_str() == Some("font-kit")),
            "gpui_platform needs the `font-kit` feature or macOS windows show no text"
        );
    }

    #[test]
    fn uptime_and_bytes_read_naturally() {
        assert_eq!(format_uptime(42), "42s");
        assert_eq!(format_uptime(185), "3m 05s");
        assert_eq!(format_uptime(90_061), "1d 01h");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
    }
}
