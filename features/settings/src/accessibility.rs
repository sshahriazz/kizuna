//! Settings → Accessibility: switches that apply at once.
//!
//! - **Reduce motion** and **Increase contrast** add to the OS settings:
//!   on here, or on in the system, means on. They go to GPUI
//!   (`set_reduce_motion`) and the UI kit (`theme::set_increase_contrast`:
//!   with the theme matching the system, that is the high-contrast theme).
//! - **Always show focus rings**, **Underline links** and **Announce new
//!   messages** have no switch in the kit yet: they are kept here
//!   ([`crate::choices`]) for the app to follow.
//!
//! Keys: Tab from switch to switch; Space flips one.

use gpui::{App, Context, FocusHandle, IntoElement, ParentElement, Render, Styled, Window};
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::{ActiveTheme, a11y, form, heading, screen};

use crate::common::{self, stop};
use crate::{Choices, choices, set_choices};

/// The switches, in order: id, label, help.
const SWITCHES: [(&str, &str, &str); 5] = [
    (
        "reduce-motion",
        "Reduce motion",
        "Things appear and move without animating.",
    ),
    (
        "focus-rings",
        "Always show focus rings",
        "Show where focus is after a click too, not only from the keyboard.",
    ),
    (
        "underline-links",
        "Underline links",
        "Links in messages are underlined, not only coloured.",
    ),
    (
        "increase-contrast",
        "Increase contrast",
        "Stronger text and borders. With the theme matching your system, uses the high-contrast theme.",
    ),
    (
        "announce-messages",
        "Announce new messages",
        "Screen readers read new messages in the open conversation aloud.",
    ),
];

fn get(c: &Choices, ix: usize) -> bool {
    match ix {
        0 => c.reduce_motion,
        1 => c.focus_rings,
        2 => c.underline_links,
        3 => c.increase_contrast,
        _ => c.announce_messages,
    }
}

pub struct AccessibilitySettings {
    switches: Vec<FocusHandle>,
}

impl AccessibilitySettings {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            switches: SWITCHES.iter().map(|_| stop(cx)).collect(),
        }
    }

    /// Flips switch `ix` (in the order shown) and applies it.
    pub fn toggle(ix: usize, cx: &mut App) {
        let on = !get(&choices(cx), ix);
        set_choices(
            |c| match ix {
                0 => c.reduce_motion = on,
                1 => c.focus_rings = on,
                2 => c.underline_links = on,
                3 => c.increase_contrast = on,
                _ => c.announce_messages = on,
            },
            cx,
        );
        match ix {
            0 => a11y::set_reduce_motion(on, cx),
            3 => a11y::set_increase_contrast(on, cx),
            _ => {}
        }
    }
}

impl Render for AccessibilitySettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let now = choices(cx);
        let os = a11y::prefs(cx).os;
        let rows: Vec<_> = SWITCHES
            .iter()
            .enumerate()
            .map(|(ix, (id, label, help))| {
                let from_os = match ix {
                    0 => os.reduce_motion,
                    3 => os.increase_contrast,
                    _ => false,
                };
                let help = if from_os {
                    format!("{help} On in your system settings too.")
                } else {
                    (*help).to_owned()
                };
                form::with_hint(
                    switch(*id, *label, get(&now, ix), &self.switches[ix])
                        .on_click(move |_, _, cx| Self::toggle(ix, cx)),
                    gpui::ElementId::Name(format!("{id}-hint").into()),
                    help,
                    &theme,
                )
            })
            .collect();
        screen::frame("settings.accessibility", "accessibility settings", cx)
            .h_auto()
            .child(
                common::body().child(
                    heading::section(
                        "a11y-group",
                        "Seeing and hearing",
                        Some("These add to your system's accessibility settings.".into()),
                        &theme,
                    )
                    .children(rows),
                ),
            )
    }
}
