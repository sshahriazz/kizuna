//! `just shots` (T2): a picture of every Gallery page (the foundation, the theme, the registry
//! and a page per registered component) in every identity and theme, compared with the last
//! accepted run. Ported from v1's `apps/kizuna-desktop/tests/shots.rs`. **Owner-run**: agents
//! and CI never run it; it lists no tests, so nextest skips it, and without `KIZUNA_SHOTS`
//! (which the recipes set) it does nothing.
//!
//! GPUI's headless context lays out and paints the real Gallery with the platform's text
//! system (CoreText on macOS) and renders each frame to a Metal texture, so no window appears
//! and nothing takes focus. Drawn with reduced motion, so every picture is still and the same
//! each run.
//!
//! `just shots` writes `target/shots/<identity>-<theme>/<nn>-<page>.png` (`matsuri-dark/
//! 03-press-specimen.png`). Variables: `ONLY=press` keeps the pages whose name starts with
//! that; `IDENTITIES=washi,sumi` and `THEMES=dark,high-contrast-dark` pick the appearances;
//! `DENSITY=compact`; `WIDTH`/`HEIGHT` the size (1200 × 1500); `SUFFIX=-narrow` names the
//! folders (`matsuri-dark-narrow/`); `HOVER=x,y` rests the pointer there (logical pixels);
//! `TAB=n` presses Tab n times first, to show keyboard focus.
//!
//! **Baselines.** `just shots-accept` keeps this run's pictures as the baseline
//! (`target/shots-baseline/`, on this machine: text drawing differs between machines, so
//! baselines are not committed). Each later `just shots` compares every picture with its
//! baseline and writes what changed to `target/shots-diff/` (the new picture faded, changed
//! pixels in magenta). It fails if anything changed, so run it before and after a change that
//! should not move a pixel.

#[cfg(target_os = "macos")]
mod compare;
#[cfg(target_os = "macos")]
mod pixel_diff;

/// Set (non-empty) by `just shots`; without it the harness only says how to run it.
#[cfg(target_os = "macos")]
const RUN: &str = "KIZUNA_SHOTS";

/// Whether this is a test runner listing tests (`--list`): there are none here.
fn listing() -> bool {
    std::env::args().any(|a| a == "--list")
}

#[cfg(not(target_os = "macos"))]
fn main() {
    if !listing() {
        println!("shots: skipped (headless Metal rendering runs on macOS)");
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    if listing() {
        return std::process::ExitCode::SUCCESS;
    }
    if std::env::var_os(RUN).is_none_or(|v| v.is_empty()) {
        println!("shots: skipped (owner-run: `just shots`)");
        return std::process::ExitCode::SUCCESS;
    }
    if macos::run() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use gpui::{AnyWindowHandle, AppContext as _, HeadlessAppContext, Keystroke, point, px, size};
    use kizuna_ui_gallery::{Gallery, Page};
    use kizuna_ui_kit::a11y;
    use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
    use kizuna_ui_kit::tokens::{Density, Identity, Variant};

    use crate::compare::Report;

    /// Long enough for anything scheduled to run (motion is reduced).
    const SETTLE: Duration = Duration::from_millis(400);

    fn env(name: &str) -> String {
        std::env::var(name).unwrap_or_default()
    }

    fn env_f32(name: &str, default: f32) -> f32 {
        env(name).parse().unwrap_or(default)
    }

    /// The items of `all` whose id `var` lists (comma-separated), or all of them.
    fn picked<T: Copy, const N: usize>(
        var: &str,
        all: [T; N],
        id: fn(T) -> &'static str,
    ) -> Vec<T> {
        let pick = env(var);
        all.into_iter()
            .filter(|item| pick.is_empty() || pick.split(',').any(|p| p.trim() == id(*item)))
            .collect()
    }

    fn preferences(identity: Identity, variant: Variant, density: Density) -> Preferences {
        Preferences {
            identity: Some(identity),
            mode: if variant.is_dark() {
                Mode::Dark
            } else {
                Mode::Light
            },
            contrast: if variant.is_high_contrast() {
                Contrast::High
            } else {
                Contrast::Standard
            },
            density,
        }
    }

    /// A page's file name (`press-specimen`).
    fn slug(page: Page) -> String {
        page.name()
            .to_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    }

    /// Lets scheduled work run, then draws.
    fn settle(cx: &mut HeadlessAppContext, handle: AnyWindowHandle) {
        cx.advance_clock(SETTLE);
        cx.run_until_parked();
        let _ = cx.update_window(handle, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    /// `TAB=n`: Tab pressed n times (keyboard focus and its ring).
    fn tab(cx: &mut HeadlessAppContext, handle: AnyWindowHandle, times: usize) {
        for _ in 0..times {
            let _ = cx.update_window(handle, |_, window, cx| {
                // The key (so input counts as keyboard); with nothing focused yet it has no
                // path to travel, so step directly.
                let before = window.focused(cx);
                if let Ok(tab) = Keystroke::parse("tab") {
                    window.dispatch_keystroke(tab, cx);
                }
                if window.focused(cx) == before {
                    window.focus_next(cx);
                }
            });
            cx.run_until_parked();
        }
    }

    /// `HOVER=x,y` (logical pixels): the pointer rests there (hover states).
    fn hover(cx: &mut HeadlessAppContext, handle: AnyWindowHandle) -> bool {
        let at = env("HOVER");
        let Some((x, y)) = at.split_once(',').and_then(|(x, y)| {
            Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
        }) else {
            return false;
        };
        let _ = cx.update_window(handle, |_, window, cx| {
            window.simulate_mouse_move(point(px(x), px(y)), cx);
        });
        true
    }

    /// Lays out, paints and renders the window to a picture, then closes it.
    fn shoot(
        cx: &mut HeadlessAppContext,
        handle: AnyWindowHandle,
        path: &Path,
        report: &mut Report,
    ) {
        for _ in 0..3 {
            settle(cx, handle);
        }
        let tabs: usize = env("TAB").parse().unwrap_or(0);
        tab(cx, handle, tabs);
        let hovered = hover(cx, handle);
        if tabs > 0 || hovered {
            settle(cx, handle);
        }
        match cx.capture_screenshot(handle) {
            Ok(picture) => match picture.save(path) {
                Ok(()) => report.compare(&picture, path),
                Err(err) => {
                    eprintln!("FAIL {}: {err}", path.display());
                    report.failed += 1;
                }
            },
            Err(err) => {
                eprintln!("FAIL {}: {err:#}", path.display());
                report.failed += 1;
            }
        }
        let _ = cx.update_window(handle, |_, window, _| window.remove_window());
        cx.run_until_parked();
    }

    /// Draws every picture; whether none changed from its baseline.
    pub fn run() -> bool {
        let only = env("ONLY");
        let bounds = size(px(env_f32("WIDTH", 1200.)), px(env_f32("HEIGHT", 1500.)));
        let density = if env("DENSITY") == "compact" {
            Density::Compact
        } else {
            Density::Comfortable
        };
        let suffix = env("SUFFIX");
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let out = target.join("shots");
        let mut report = Report {
            accept: !matches!(env("ACCEPT").as_str(), "" | "0"),
            shots: out.clone(),
            baseline: target.join("shots-baseline"),
            diffs: target.join("shots-diff"),
            ..Report::default()
        };
        let text = gpui_platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(kizuna_ui_kit::icon::Assets),
            gpui_platform::current_headless_renderer,
        );
        cx.update(kizuna_ui_gallery::init);
        // Still pictures: loops hold their pose, so a picture doesn't depend on what was drawn
        // before it.
        cx.update(|cx| a11y::set_reduce_motion(true, cx));
        let pages: Vec<(usize, Page)> = Page::all()
            .into_iter()
            .enumerate()
            .filter(|(_, page)| slug(*page).starts_with(only.as_str()))
            .collect();
        for identity in picked("IDENTITIES", Identity::ALL, Identity::id) {
            for variant in picked("THEMES", Variant::ALL, Variant::id) {
                cx.update(|cx| {
                    theme::set_preferences(preferences(identity, variant, density), cx);
                });
                let dir = out.join(format!("{}-{}{suffix}", identity.id(), variant.id()));
                let _ = std::fs::create_dir_all(&dir);
                for &(index, page) in &pages {
                    let opened =
                        cx.open_window(bounds, |window, cx| cx.new(|cx| Gallery::new(window, cx)));
                    let Ok(handle) = opened else {
                        eprintln!("FAIL {}: the window didn't open", page.name());
                        report.failed += 1;
                        continue;
                    };
                    cx.run_until_parked();
                    let _ = handle.update(&mut cx, |gallery, _, cx| gallery.show(page, cx));
                    let path = dir.join(format!("{index:02}-{}.png", slug(page)));
                    shoot(&mut cx, handle.into(), &path, &mut report);
                }
            }
        }
        report.finish()
    }
}
