//! Accessibility-tree snapshots from real windows (slice 1.3).
//!
//! GPUI's test platform never activates accessibility, so this test opens real
//! macOS windows, turns their AccessKit tree on the way VoiceOver does, and
//! reads `Window::debug_a11y_tree_json()`. For each screen it
//!
//! 1. fails on anything a screen-reader user would trip over (a control or a
//!    named container without a name, a tab stop missing from the tree), and
//! 2. compares the tree's outline with `tests/a11y/<screen>.txt`, so any change
//!    to roles, names or states shows up in review.
//!
//! Besides the shell, Gallery and splash windows, every screen of the
//! inventory (slice 1.10, `kizuna_desktop::screens::all()`) gets its own
//! snapshot, `tests/a11y/screens/<id>.txt`: the app window goes to it the way
//! the Developer menu's "Go to a screen" does (`AppView::show_screen`).
//! `ONLY=screens/people just a11y` checks only the snapshots whose name
//! starts with that.
//!
//! `UPDATE=1 just a11y` (or `KIZUNA_UPDATE_SNAPSHOTS=1 cargo test -p
//! kizuna-desktop --test a11y_tree`) rewrites the snapshots. Not run by
//! nextest (it needs the main thread and a display): `just a11y` runs it, on a
//! Mac.

// Elsewhere only `main` (a skip notice) is built; the helpers are macOS's.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::path::PathBuf;
use std::time::Duration;

#[cfg(not(target_os = "macos"))]
fn main() {
    // Test runners list tests first (`--list`): there are none here.
    if !std::env::args().any(|a| a == "--list") {
        println!("a11y_tree: skipped (real-window accessibility snapshots run on macOS)");
    }
}

#[cfg(target_os = "macos")]
fn main() {
    // Test runners list tests first (`--list`); there is nothing to list.
    if std::env::args().any(|a| a == "--list") {
        return;
    }
    macos::run();
}

/// Where the outline snapshots live.
fn snapshot_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/a11y")
}

/// Makes an outline stable across machines and dependency updates: window
/// sizes depend on the OS title-bar height, and the licences screen lists
/// whatever crates the build has (only the bundled fonts are ours to pin).
fn normalise(outline: &str, screen: &str) -> String {
    let licences = screen == "licences";
    let mut out = String::with_capacity(outline.len());
    // The inspector mirrors the window's tree; the other screens check that.
    let mut mirror: Option<usize> = None;
    for line in outline.lines() {
        let indent = line.len() - line.trim_start().len();
        if let Some(depth) = mirror {
            if indent > depth {
                continue;
            }
            mirror = None;
        }
        if line.trim_start().starts_with("List \"Accessibility tree\"") {
            mirror = Some(indent);
            out.push_str(line.trim_end());
            out.push('\n');
            out.push_str(&" ".repeat(indent + 2));
            out.push_str("… the window's tree\n");
            continue;
        }
        let mut line = line.to_owned();
        if let Some(start) = line.find(" window (")
            && let Some(end) = line[start..].find(')')
        {
            line.replace_range(start + 9..start + end, "W × H");
        }
        if let Some(start) = line.find("Label \"").filter(|_| licences)
            && line[start..].contains(" components · ")
        {
            line.replace_range(start.., "Label \"<n> components · <licences>\"");
        }
        if licences && line.trim_start().starts_with("ListBoxOption \"") {
            if !line.contains("(font)") {
                mask_crate(&mut line);
            }
            mask_set_size(&mut line);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// `ListBoxOption "accesskit 0.25.2, MIT"` → `ListBoxOption "<crate>"`.
fn mask_crate(line: &mut String) {
    let Some(open) = line.find('"') else { return };
    let Some(close) = line[open + 1..].find('"') else {
        return;
    };
    line.replace_range(open + 1..open + 1 + close, "<crate>");
}

/// `· 3 of 411` → `· 3 of <n>` (the number of crates changes with the build).
fn mask_set_size(line: &mut String) {
    if let Some(at) = line.find(" of ") {
        let digits = line[at + 4..]
            .chars()
            .take_while(char::is_ascii_digit)
            .count();
        if digits > 0 {
            line.replace_range(at + 4..at + 4 + digits, "<n>");
        }
    }
}

const SETTLE: Duration = Duration::from_millis(400);

#[cfg(target_os = "macos")]
mod macos {
    use super::{PathBuf, SETTLE, normalise, snapshot_dir};
    use gpui::{
        AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Task, TitlebarOptions, WindowBounds,
        WindowHandle, WindowOptions, px, size,
    };
    use kizuna_client_core::health::ServerStatus;
    use kizuna_desktop::app_view::AppView;
    use kizuna_desktop::shell::ShellView;
    use kizuna_desktop::{AppIdentity, SplashView};
    use kizuna_ui_gallery::Gallery;
    use kizuna_ui_kit::a11y::{self, Snapshot};
    use kizuna_ui_kit::{ThemePreference, theme};

    /// A fixed build identity, so the splash snapshot does not change per commit.
    const IDENTITY: AppIdentity = AppIdentity {
        name: "Kizuna",
        tagline: "Chat that respects your time",
        version: "0.0.0",
        commit: "snapshot",
    };

    fn options(title: &'static str, width: f32, height: f32, cx: &App) -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(width), px(height)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    pub fn run() {
        gpui_platform::application().run(|cx: &mut App| {
            kizuna_desktop::init(cx);
            // The real activator, but no OS settings: snapshots must not depend
            // on how this machine is set up.
            a11y::set_activator(kizuna_desktop::os_access::activate, cx);
            theme::set_preference(ThemePreference::Light, cx);

            cx.activate(true);
            cx.spawn(async move |cx: &mut AsyncApp| {
                let update =
                    std::env::var_os("KIZUNA_UPDATE_SNAPSHOTS").is_some_and(|v| !v.is_empty());
                let only = std::env::var("KIZUNA_A11Y_ONLY").unwrap_or_default();
                let names: Vec<String> = screens()
                    .into_iter()
                    .filter(|n| n.starts_with(only.as_str()))
                    .collect();
                let mut failures = Vec::new();
                // One window at a time: macOS stops drawing covered windows.
                for name in &names {
                    let name = name.as_str();
                    let json = match capture(name, cx).await {
                        Ok(json) => json,
                        Err(err) => {
                            failures.push(format!("{name}: {err}"));
                            continue;
                        }
                    };
                    let snapshot = match Snapshot::parse(&json) {
                        Ok(s) => s,
                        Err(err) => {
                            failures.push(format!("{name}: unreadable dump: {err:#}"));
                            continue;
                        }
                    };
                    for problem in snapshot.problems() {
                        failures.push(format!("{name}: {problem}"));
                    }
                    let outline = normalise(&snapshot.root.outline(), name);
                    let path = snapshot_dir().join(format!("{name}.txt"));
                    if update {
                        let dir = path.parent().map_or_else(snapshot_dir, PathBuf::from);
                        if let Err(err) = std::fs::create_dir_all(dir)
                            .and_then(|()| std::fs::write(&path, &outline))
                        {
                            failures.push(format!("{name}: writing {}: {err}", path.display()));
                        }
                        println!("updated {}", path.display());
                    } else {
                        match std::fs::read_to_string(&path) {
                            Ok(expected) if expected == outline => println!("ok     {name}"),
                            Ok(expected) => failures.push(format!(
                                "{name}: tree differs from {}\n{}",
                                path.display(),
                                diff(&expected, &outline)
                            )),
                            Err(_) => failures.push(format!(
                                "{name}: no snapshot at {} (run with KIZUNA_UPDATE_SNAPSHOTS=1)",
                                path.display()
                            )),
                        }
                    }
                }
                if failures.is_empty() {
                    println!("a11y_tree: {} screens ok", names.len());
                    std::process::exit(0);
                }
                for f in &failures {
                    eprintln!("FAIL {f}");
                }
                std::process::exit(1);
            })
            .detach();
        });
    }

    /// Every snapshot: the fixed windows, then one per inventory screen.
    fn screens() -> Vec<String> {
        FIXED
            .iter()
            .map(|s| (*s).to_owned())
            .chain(
                kizuna_desktop::screens::all()
                    .into_iter()
                    .map(|s| format!("{SCREEN_PREFIX}{}", s.id)),
            )
            .collect()
    }

    /// Where an inventory screen's snapshot lives, under the snapshot dir.
    const SCREEN_PREFIX: &str = "screens/";

    const FIXED: [&str; 8] = [
        "shell",
        "shell-details",
        "splash",
        "licences",
        "gallery-wide",
        "gallery-compact",
        "shortcut-sheet",
        "inspector",
    ];

    fn splash(cx: &mut gpui::Context<SplashView>) -> SplashView {
        SplashView::with_status(
            IDENTITY,
            "http://127.0.0.1:7400".into(),
            ServerStatus::Unknown,
            None,
            None,
            cx,
        )
    }

    /// The size (in points) of `name`'s window. Every snapshot depends on
    /// it: the layout (whether the right panel docks needs at least 1,086
    /// wide) and how many rows a list shows. At most 640 high, so the
    /// windows fit CI's virtual display (about 645 points of content).
    fn window_size(name: &str) -> (f32, f32) {
        const HEIGHT: f32 = 640.0;
        match name {
            "splash" | "licences" => (640.0, HEIGHT),
            "gallery-wide" | "inspector" => (1100.0, HEIGHT),
            "gallery-compact" => (380.0, HEIGHT),
            "shortcut-sheet" => (900.0, HEIGHT),
            // The app shell and every inventory screen.
            _ => (1200.0, HEIGHT),
        }
    }

    /// Erases the view type of a window being opened (GPUI 0.3.16 opens
    /// windows in a task).
    fn any_window<V: 'static>(
        window: Task<gpui::Result<WindowHandle<V>>>,
        cx: &App,
    ) -> Task<gpui::Result<AnyWindowHandle>> {
        cx.spawn(async move |_| Ok(window.await?.into()))
    }

    fn open_screen(name: &str, cx: &mut App) -> Task<gpui::Result<AnyWindowHandle>> {
        let (width, height) = window_size(name);
        if name.starts_with(SCREEN_PREFIX) {
            // Signed in, default sizes; `capture` goes to the screen once
            // the window is drawn (some screens open from what it drew).
            let window = cx.open_window(options("Kizuna", width, height, cx), |window, cx| {
                cx.new(|cx| AppView::new(None, true, window, cx))
            });
            return any_window(window, cx);
        }
        match name {
            "splash" => {
                let window =
                    cx.open_window(options("Kizuna", width, height, cx), |_, cx| cx.new(splash));
                any_window(window, cx)
            }
            "licences" => {
                let window = cx.open_window(options("Kizuna", width, height, cx), |window, cx| {
                    let view = cx.new(splash);
                    view.update(cx, |v, cx| v.open_licences(window, cx));
                    view
                });
                any_window(window, cx)
            }
            "gallery-wide" | "gallery-compact" => {
                let window = cx.open_window(
                    options("Kizuna Gallery", width, height, cx),
                    |window, cx| cx.new(|cx| Gallery::new(window, cx)),
                );
                any_window(window, cx)
            }
            // The app shell, with default sizes (no saved state, so the
            // snapshot is the same on every machine); then with the right
            // panel open.
            "shell" | "shell-details" => {
                let details = name == "shell-details";
                let window =
                    cx.open_window(options("Kizuna", width, height, cx), move |window, cx| {
                        let view = cx.new(|cx| ShellView::new(None, window, cx));
                        if details {
                            view.update(cx, |v, cx| v.toggle_right_panel(window, cx));
                        }
                        view
                    });
                any_window(window, cx)
            }
            "inspector" => {
                let window = cx.open_window(
                    options("Kizuna Gallery", width, height, cx),
                    |window, cx| {
                        let view = cx.new(|cx| Gallery::new(window, cx));
                        view.update(cx, |g, cx| g.toggle_inspector(window, cx));
                        view
                    },
                );
                any_window(window, cx)
            }
            _ => {
                let window = cx.open_window(
                    options("Kizuna Gallery", width, height, cx),
                    |window, cx| {
                        let view = cx.new(|cx| Gallery::new(window, cx));
                        view.update(cx, |g, cx| g.toggle_sheet(window, cx));
                        view
                    },
                );
                any_window(window, cx)
            }
        }
    }

    /// Opens `name` in front, turns its accessibility tree on, returns the dump.
    async fn capture(name: &str, cx: &mut AsyncApp) -> Result<String, String> {
        let handle = cx
            .update(|cx| open_screen(name, cx))
            .await
            .map_err(|e| format!("could not open a window: {e:#}"))?;
        let _ = handle.update(cx, |_, window, _| window.activate_window());
        cx.background_executor().timer(SETTLE).await;
        ensure_size(name, handle, cx).await?;
        if let Some(id) = name.strip_prefix(SCREEN_PREFIX) {
            let app = handle
                .downcast::<AppView>()
                .ok_or("the app window holds no AppView")?;
            let shown = app
                .update(cx, |view, window, cx| view.show_screen(id, window, cx))
                .map_err(|e| format!("window closed: {e:#}"))?;
            if !shown {
                return Err(format!("AppView::show_screen does not know {id}"));
            }
            cx.background_executor().timer(SETTLE).await;
        }
        let activated = handle
            .update(cx, |_, window, cx| {
                let ok = a11y::activate(window, cx);
                window.refresh();
                ok
            })
            .unwrap_or(false);
        if !activated {
            return Err("this platform cannot activate the accessibility tree".into());
        }
        // Activation arrives asynchronously; let GPUI draw a few frames.
        for _ in 0..3 {
            cx.background_executor().timer(SETTLE).await;
            let _ = handle.update(cx, |_, window, _| window.refresh());
        }
        cx.background_executor().timer(SETTLE).await;
        let json = handle
            .update(cx, |_, window, _| window.debug_a11y_tree_json())
            .ok()
            .flatten();
        let _ = handle.update(cx, |_, window, _| window.remove_window());
        json.ok_or_else(|| "no accessibility tree (activation did not take)".into())
    }

    /// Makes `name`'s window the size the snapshot was taken at. macOS
    /// shrinks a new window to fit the screen (CI's virtual display is
    /// small), which would change the layout and the rows a list shows, so
    /// the window is resized once it is on screen; if it still doesn't fit,
    /// the snapshot fails with the reason instead of a confusing diff.
    async fn ensure_size(
        name: &str,
        handle: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        let (width, height) = window_size(name);
        let viewport = |cx: &mut AsyncApp| {
            handle
                .update(cx, |_, window, _| {
                    let s = window.viewport_size();
                    (f32::from(s.width), f32::from(s.height))
                })
                .map_err(|e| format!("window closed: {e:#}"))
        };
        let fits = |(w, h): (f32, f32)| (w - width).abs() < 0.5 && (h - height).abs() < 0.5;
        if fits(viewport(cx)?) {
            return Ok(());
        }
        let _ = handle.update(cx, |_, window, _| {
            window.resize(size(px(width), px(height)));
        });
        cx.background_executor().timer(SETTLE).await;
        let (w, h) = viewport(cx)?;
        if fits((w, h)) {
            Ok(())
        } else {
            Err(format!(
                "the window should be {width} × {height} but is {w} × {h} \
                 (the screen is too small?), so the layout would differ"
            ))
        }
    }

    /// The first lines that differ, with context, for the failure message.
    fn diff(expected: &str, actual: &str) -> String {
        let e: Vec<&str> = expected.lines().collect();
        let a: Vec<&str> = actual.lines().collect();
        let first = e
            .iter()
            .zip(&a)
            .position(|(x, y)| x != y)
            .unwrap_or_else(|| e.len().min(a.len()));
        let from = first.saturating_sub(2);
        let mut out = format!("  first difference at line {}:\n", first + 1);
        for line in e.iter().skip(from).take(6) {
            out.push_str(&format!("  - {line}\n"));
        }
        for line in a.iter().skip(from).take(6) {
            out.push_str(&format!("  + {line}\n"));
        }
        out
    }
}
