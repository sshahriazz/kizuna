//! Screenshots of every screen, drawn without a window.
//!
//! GPUI's headless context lays out and paints the real views with the
//! platform's text system (CoreText on macOS) and renders the frame to a
//! Metal texture: nothing appears on screen, nothing takes focus, so it is
//! safe to run while someone is using the machine (unlike `just a11y`).
//!
//! `just shots` writes `target/shots/<theme>/<screen>.png` for the shell,
//! the Gallery and every screen of the inventory, in light, dark and high
//! contrast. `ONLY=messaging just shots` keeps the screens whose id starts
//! with that; `THEMES=dark` picks the themes; `WIDTH`/`HEIGHT` the size and
//! `SUFFIX=-narrow` names the folder (`target/shots/dark-narrow/`); `HOVER=x,y`
//! rests the pointer there (logical pixels) to show hover states; `TAB=n`
//! presses Tab n times first, to show keyboard focus.
//!
//! Drawn with reduced motion, so every picture is still and the same each
//! run (loops hold their pose).
//!
//! **Baselines.** `just shots-accept` keeps this run's pictures as the
//! baseline (`target/shots-baseline/`, on this machine: text drawing
//! differs between machines, so baselines are not committed). Each later
//! `just shots` compares every picture with its baseline and writes what
//! changed to `target/shots-diff/<theme>/<screen>.png` (the new picture
//! faded, changed pixels in magenta). It fails if anything changed, so run
//! it before and after a change that should not move a pixel. Not run by
//! nextest (nothing to list).

#[cfg(target_os = "macos")]
#[path = "support/pixel_diff.rs"]
mod pixel_diff;

#[cfg(not(target_os = "macos"))]
fn main() {
    // Test runners list tests first (`--list`): there are none here.
    if !std::env::args().any(|a| a == "--list") {
        println!("shots: skipped (headless Metal rendering runs on macOS)");
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    if std::env::args().any(|a| a == "--list") {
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

    use gpui::{AnyWindowHandle, AppContext as _, HeadlessAppContext, px, size};
    use kizuna_desktop::app_view::AppView;
    use kizuna_ui_gallery::{Gallery, SECTIONS};
    use kizuna_ui_kit::{ThemePreference, theme};

    fn env_f32(name: &str, default: f32) -> f32 {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    fn themes() -> Vec<(&'static str, ThemePreference)> {
        let all = [
            ("light", ThemePreference::Light),
            ("dark", ThemePreference::Dark),
            ("high-contrast", ThemePreference::HighContrast),
        ];
        let pick = std::env::var("THEMES").unwrap_or_default();
        all.into_iter()
            .filter(|(id, _)| pick.is_empty() || pick.split(',').any(|p| p == *id))
            .collect()
    }

    /// What this run found against the baselines.
    #[derive(Default)]
    struct Report {
        /// `ACCEPT=1`: this run becomes the baseline.
        accept: bool,
        shots: PathBuf,
        baseline: PathBuf,
        diffs: PathBuf,
        same: usize,
        new: usize,
        changed: Vec<String>,
        failed: usize,
    }

    impl Report {
        /// `picture`, saved at `path` (under `shots`): against its baseline.
        fn compare(&mut self, picture: &image::RgbaImage, path: &Path) {
            let Ok(rel) = path.strip_prefix(&self.shots) else {
                return;
            };
            let (base, diff_path) = (self.baseline.join(rel), self.diffs.join(rel));
            let _ = std::fs::remove_file(&diff_path);
            if self.accept {
                if let Some(dir) = base.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(err) = picture.save(&base) {
                    eprintln!("FAIL keeping {}: {err}", base.display());
                    self.failed += 1;
                }
                return;
            }
            let Ok(old) = image::open(&base).map(|i| i.to_rgba8()) else {
                self.new += 1;
                return;
            };
            let d = crate::pixel_diff::diff(&old, picture);
            if d.changed == 0 {
                self.same += 1;
                return;
            }
            if let Some(dir) = diff_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = d.picture.save(&diff_path);
            #[allow(clippy::cast_precision_loss)]
            let share = d.changed as f64 * 100.0 / d.total as f64;
            let at = d
                .bounds
                .map(|(x, y, w, h)| format!(" in {w}×{h} at {x},{y}"))
                .unwrap_or_default();
            println!(
                "CHANGED {}: {} px ({share:.2} %){at}; see {}",
                rel.display(),
                d.changed,
                diff_path.display()
            );
            self.changed.push(rel.display().to_string());
        }

        /// Prints the summary; whether nothing changed.
        fn finish(&self) -> bool {
            if self.accept {
                println!("baseline kept in {}", self.baseline.display());
                return self.failed == 0;
            }
            println!(
                "{} unchanged, {} changed, {} without a baseline{}",
                self.same,
                self.changed.len(),
                self.new,
                if self.new > 0 {
                    " (`just shots-accept` keeps this run)"
                } else {
                    ""
                }
            );
            self.changed.is_empty() && self.failed == 0
        }
    }

    /// Lays out, paints and renders the window to an image.
    fn shoot(
        cx: &mut HeadlessAppContext,
        handle: AnyWindowHandle,
        path: &PathBuf,
        report: &mut Report,
    ) {
        for _ in 0..3 {
            cx.advance_clock(Duration::from_millis(400));
            cx.run_until_parked();
            let _ = cx.update_window(handle, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        // TAB=n: Tab pressed n times (keyboard focus and its ring).
        let tabs: usize = std::env::var("TAB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        for _ in 0..tabs {
            let _ = cx.update_window(handle, |_, window, cx| {
                // The key (so input counts as keyboard); with nothing
                // focused yet it has no path to travel, so step directly.
                let before = window.focused(cx);
                if let Ok(tab) = gpui::Keystroke::parse("tab") {
                    window.dispatch_keystroke(tab, cx);
                }
                if window.focused(cx) == before {
                    window.focus_next(cx);
                }
            });
            cx.run_until_parked();
        }
        if tabs > 0 {
            cx.advance_clock(Duration::from_millis(400));
            cx.run_until_parked();
            let _ = cx.update_window(handle, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        // HOVER=x,y (logical px): the pointer rests there (hover states).
        if let Some((x, y)) = std::env::var("HOVER").ok().and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
        }) {
            let _ = cx.update_window(handle, |_, window, cx| {
                window.simulate_mouse_move(gpui::point(px(x), px(y)), cx);
            });
            cx.advance_clock(Duration::from_millis(400));
            cx.run_until_parked();
            let _ = cx.update_window(handle, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        match cx.capture_screenshot(handle) {
            Ok(image) => match image.save(path) {
                Ok(()) => report.compare(&image, path),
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
        let only = std::env::var("ONLY").unwrap_or_default();
        let width = env_f32("WIDTH", 1200.0);
        let height = env_f32("HEIGHT", 760.0);
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let out = target.join("shots");
        let mut report = Report {
            accept: std::env::var("ACCEPT").is_ok_and(|v| !v.is_empty() && v != "0"),
            shots: out.clone(),
            baseline: target.join("shots-baseline"),
            diffs: target.join("shots-diff"),
            ..Report::default()
        };
        let suffix = std::env::var("SUFFIX").unwrap_or_default();
        let text = gpui_platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.update(kizuna_desktop::init);
        // Still pictures: loops (typing dots, shimmer) hold their pose
        // instead of showing whatever phase the shared clock reached, so a
        // picture does not depend on what was drawn before it.
        cx.update(|cx| cx.set_reduce_motion(true));

        let mut names: Vec<String> = vec!["shell".into(), "gallery".into()];
        names.extend(
            kizuna_desktop::screens::all()
                .into_iter()
                .map(|s| s.id.to_owned()),
        );
        names.retain(|n| n.starts_with(only.as_str()));

        for (theme_id, preference) in themes() {
            cx.update(|cx| theme::set_preference(preference, cx));
            let dir = out.join(format!("{theme_id}{suffix}"));
            let _ = std::fs::create_dir_all(&dir);
            for name in &names {
                let bounds = size(px(width), px(height));
                let handle: AnyWindowHandle = if name == "gallery" {
                    // One picture per section, each scrolled to the top of a
                    // tall window.
                    for (i, section) in SECTIONS.iter().enumerate() {
                        let tall = size(px(width), px(height.max(1500.0)));
                        let Ok(h) = cx
                            .open_window(tall, |window, cx| cx.new(|cx| Gallery::new(window, cx)))
                        else {
                            eprintln!("FAIL {name}: could not open");
                            break;
                        };
                        cx.run_until_parked();
                        let _ = h.update(&mut cx, |g, _, cx| g.show_section(i, cx));
                        let slug = section.to_lowercase().replace([' ', '/'], "-");
                        shoot(
                            &mut cx,
                            h.into(),
                            &dir.join(format!("gallery.{i:02}-{slug}.png")),
                            &mut report,
                        );
                    }
                    continue;
                } else {
                    let Ok(h) = cx.open_window(bounds, |window, cx| {
                        cx.new(|cx| AppView::new(None, true, window, cx))
                    }) else {
                        eprintln!("FAIL {name}: could not open");
                        continue;
                    };
                    cx.advance_clock(Duration::from_millis(400));
                    cx.run_until_parked();
                    if name != "shell" {
                        let id = name.clone();
                        let shown = h
                            .update(&mut cx, |v, window, cx| v.show_screen(&id, window, cx))
                            .unwrap_or(false);
                        if !shown {
                            eprintln!("FAIL {name}: unknown screen");
                        }
                    }
                    h.into()
                };
                shoot(
                    &mut cx,
                    handle,
                    &dir.join(format!("{name}.png")),
                    &mut report,
                );
            }
        }
        report.finish()
    }
}
