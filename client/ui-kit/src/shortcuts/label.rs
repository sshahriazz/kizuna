//! How keys are written: on key caps for each OS, and for screen readers.

use gpui::{Keystroke, OperatingSystem};

/// How one keystroke is written on a key cap: `⌘/`, `⇧F6`, `Esc` on macOS (symbols, in Apple's
/// modifier order ⌃⌥⇧⌘); `Ctrl+/`, `Shift+F6` elsewhere.
#[must_use]
pub fn key_label(stroke: &Keystroke, os: OperatingSystem) -> String {
    let mac = os == OperatingSystem::Mac;
    let key = match stroke.key.as_str() {
        "tab" if mac => "⇥".to_owned(),
        "enter" if mac => "↩".to_owned(),
        "backspace" if mac => "⌫".to_owned(),
        "delete" if mac => "⌦".to_owned(),
        "escape" => "Esc".to_owned(),
        "up" => "↑".to_owned(),
        "down" => "↓".to_owned(),
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        "pageup" => "Page Up".to_owned(),
        "pagedown" => "Page Down".to_owned(),
        other => capitalise(other),
    };
    let m = &stroke.modifiers;
    if mac {
        let mut out = String::new();
        for (on, symbol) in [
            (m.function, "fn "),
            (m.control, "⌃"),
            (m.alt, "⌥"),
            (m.shift, "⇧"),
            (m.platform, "⌘"),
        ] {
            if on {
                out.push_str(symbol);
            }
        }
        out + &key
    } else {
        let mut parts: Vec<&str> = [
            (m.control, "Ctrl"),
            (m.alt, "Alt"),
            (m.shift, "Shift"),
            (m.platform, "Super"),
            (m.function, "Fn"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        parts.push(&key);
        parts.join("+")
    }
}

/// `f6` → `F6`, `home` → `Home`, `/` → `/`, `q` → `Q`.
fn capitalise(key: &str) -> String {
    let mut chars = key.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// One keystroke in `aria-keyshortcuts` syntax (modifiers, then a UI Events key).
pub(super) fn aria_label(stroke: &Keystroke) -> String {
    let m = &stroke.modifiers;
    let key = match stroke.key.as_str() {
        "up" => "ArrowUp".to_owned(),
        "down" => "ArrowDown".to_owned(),
        "left" => "ArrowLeft".to_owned(),
        "right" => "ArrowRight".to_owned(),
        "pageup" => "PageUp".to_owned(),
        "pagedown" => "PageDown".to_owned(),
        "space" => "Space".to_owned(),
        other => capitalise(other),
    };
    let mut parts: Vec<&str> = [
        (m.control, "Control"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
        (m.platform, "Meta"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    parts.push(&key);
    parts.join("+")
}
