//! The key cap (docs/04 §9.7 *Key cap*): one keystroke as the OS writes it ("⌘K", "Ctrl+K"),
//! at least `size-badge` wide and tall, padded `space-1` at the sides, `radius-xs`, on
//! `bg-control` with a `line-text` edge in `border-subtle`, in `micro` `text-secondary`. Used in
//! tooltips, the shortcut sheet, field triggers and the quick switcher's footer.
//!
//! A cap is drawn, not heard, where its control carries the keys as `aria-keyshortcuts`
//! (tooltips, field triggers, menus). Where nothing else names them (the shortcut sheet's
//! rows), [`KeyCap::spoken`] puts it in the accessibility tree as a label read as words
//! ("Command K").

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::ShortcutRegistry;
use crate::button::preview::row;
use crate::registry::{self, Component, Scope};
use crate::{ActiveTheme as _, TypographyExt as _};

/// One keystroke on a key cap.
#[derive(IntoElement)]
pub struct KeyCap {
    keys: SharedString,
    spoken: Option<(ElementId, SharedString)>,
}

/// A key cap reading `keys` ("⌘K"), as [`super::key_label`] writes one keystroke.
#[must_use]
pub fn key_cap(keys: impl Into<SharedString>) -> KeyCap {
    KeyCap {
        keys: keys.into(),
        spoken: None,
    }
}

/// One key cap per keystroke of shortcut `id`, as this OS writes them (a sequence such as
/// "⌘K ⌘S" is two caps); none when it is unbound. Drawn only: the control they sit on carries
/// the keys (`aria-keyshortcuts`).
#[must_use]
pub fn key_caps(cx: &App, id: &str) -> Vec<KeyCap> {
    let os = cx.platform_info().os;
    cx.try_global::<ShortcutRegistry>()
        .and_then(|registry| registry.caps(id, os))
        .unwrap_or_default()
        .into_iter()
        .map(|(shown, _)| key_cap(shown))
        .collect()
}

impl KeyCap {
    /// In the accessibility tree as a label named `words` ("Command K", [`super::spoken_label`]),
    /// for where nothing around the cap names its keys.
    #[must_use]
    pub fn spoken(mut self, id: impl Into<ElementId>, words: impl Into<SharedString>) -> Self {
        self.spoken = Some((id.into(), words.into()));
        self
    }
}

impl RenderOnce for KeyCap {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let c = &theme.colors;
        let cap = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_w(theme.size.badge)
            .min_h(theme.size.badge)
            .px(theme.space.s1)
            .rounded(theme.radius.xs)
            .bg(c.bg_control)
            .border(theme.line.text)
            .border_color(c.border_subtle)
            .type_style(&theme.text.micro)
            .text_color(c.text_secondary)
            .child(self.keys);
        match self.spoken {
            Some((id, words)) => cap
                .id(id)
                .role(Role::Label)
                .aria_label(words)
                .into_any_element(),
            None => cap.into_any_element(),
        }
    }
}

impl Component for KeyCap {
    const NAME: &'static str = "Key cap";
    const SCOPE: Scope = Scope::People;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "One keystroke as each OS writes it, on a small \
        control-coloured cap with a subtle edge. Drawn in tooltips, field triggers and menus \
        (their control carries the keys for screen readers); spoken as words where nothing \
        else names them (the shortcut sheet).";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let caps = [
            ("key-cap-command-k", "⌘K", "Command K"),
            ("key-cap-control-k", "Ctrl+K", "Control K"),
            ("key-cap-shift-f6", "⇧F6", "Shift F6"),
            ("key-cap-escape", "Esc", "Escape"),
            ("key-cap-page-up", "Page Up", "Page Up"),
        ]
        .map(|(id, keys, words)| key_cap(keys).spoken(id, words));
        row("Keystrokes, spoken as words", caps, theme).into_any_element()
    }
}
