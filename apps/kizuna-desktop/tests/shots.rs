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
//! It is a review tool, not a test: it compares nothing. Not run by nextest
//! (nothing to list).

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("shots: skipped (headless Metal rendering runs on macOS)");
}

#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().any(|a| a == "--list") {
        return;
    }
    macos::run();
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    use gpui::{AnyWindowHandle, AppContext as _, HeadlessAppContext, px, size};
    use kizuna_desktop::app_view::AppView;
    use kizuna_ui_kit::gallery::{Gallery, SECTIONS};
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

    /// Lays out, paints and renders the window to an image.
    fn shoot(cx: &mut HeadlessAppContext, handle: AnyWindowHandle, path: &PathBuf) {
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
                Ok(()) => println!("wrote {}", path.display()),
                Err(err) => eprintln!("FAIL {}: {err}", path.display()),
            },
            Err(err) => eprintln!("FAIL {}: {err:#}", path.display()),
        }
        let _ = cx.update_window(handle, |_, window, _| window.remove_window());
        cx.run_until_parked();
    }

    pub fn run() {
        let only = std::env::var("ONLY").unwrap_or_default();
        let width = env_f32("WIDTH", 1200.0);
        let height = env_f32("HEIGHT", 760.0);
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/shots");
        let suffix = std::env::var("SUFFIX").unwrap_or_default();
        let text = gpui_platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.update(kizuna_desktop::init);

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
                shoot(&mut cx, handle, &dir.join(format!("{name}.png")));
            }
        }
    }
}
