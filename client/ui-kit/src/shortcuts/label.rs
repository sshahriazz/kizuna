//! How keys are written: on key caps for each OS, spoken as words, and for screen readers.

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

/// How one keystroke is spoken (docs/04 §9.7 *Key cap*): "Command K" and "Option Shift
/// Escape" on macOS, "Control Shift F6" elsewhere. For a key cap where nothing around it
/// carries `aria-keyshortcuts`.
#[must_use]
pub fn spoken_label(stroke: &Keystroke, os: OperatingSystem) -> String {
    let mac = os == OperatingSystem::Mac;
    let named = match stroke.key.as_str() {
        "escape" => Some("Escape"),
        "enter" if mac => Some("Return"),
        "enter" => Some("Enter"),
        "backspace" if mac => Some("Delete"),
        "delete" if mac => Some("Forward Delete"),
        "up" => Some("Up Arrow"),
        "down" => Some("Down Arrow"),
        "left" => Some("Left Arrow"),
        "right" => Some("Right Arrow"),
        "pageup" => Some("Page Up"),
        "pagedown" => Some("Page Down"),
        "/" => Some("Slash"),
        "\\" => Some("Backslash"),
        "," => Some("Comma"),
        "." => Some("Period"),
        ";" => Some("Semicolon"),
        "'" => Some("Quote"),
        "`" => Some("Backtick"),
        "[" => Some("Left Bracket"),
        "]" => Some("Right Bracket"),
        "-" => Some("Minus"),
        "=" => Some("Equals"),
        _ => None,
    };
    let key = named.map_or_else(|| capitalise(&stroke.key), str::to_owned);
    let m = &stroke.modifiers;
    let (alt, platform) = if mac {
        ("Option", "Command")
    } else {
        ("Alt", "Super")
    };
    let mut words: Vec<&str> = [
        (m.function, "Fn"),
        (m.control, "Control"),
        (m.alt, alt),
        (m.shift, "Shift"),
        (m.platform, platform),
    ]
    .into_iter()
    .filter_map(|(on, word)| on.then_some(word))
    .collect();
    words.push(&key);
    words.join(" ")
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
