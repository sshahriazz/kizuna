//! The text roles' Gallery page: every role, the name emphases, every tone, and how long text
//! wraps, truncates and clamps. Each sample is readable, so the accessibility snapshot lists
//! what a screen reader hears.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{
    Emphasis, Text, TextRole, caption, meta, mono, muted, name, secondary, strong, text, toned,
    two_lines,
};
use crate::ActiveTheme as _;
use crate::registry::{Component, Scope, Status};
use crate::theme::Tone;

const LONG: &str = "Everything about the design language, the identities and the kit, long \
    enough to wrap onto a second line and a third in a narrow column.";

impl Component for Text {
    const NAME: &'static str = "Text";
    const SCOPE: Scope = Scope::Text;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Text roles (docs/04 §9.10): what a run of text is \
        (strong, secondary, muted, caption, mono, meta, two lines, toned, a row's name), never \
        its size and colour. Labels truncate, file names in the middle, previews clamp.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let roles = div()
            .flex()
            .flex_col()
            .gap(s.s2)
            .child(strong("Strong: a title in a row or a card").readable("strong"))
            .child(secondary("Secondary: detail that still carries meaning").readable("secondary"))
            .child(muted("Muted: help and quiet detail").readable("muted"))
            .child(caption("Caption: 3 h ago · 12 replies").readable("caption"))
            .child(mono("Mono: kz-Q4mR").readable("mono"))
            .child(meta(["Meta", "Mac", "Lisbon", "now"]).readable("meta"))
            .child(caption("✓").spoken("spoken", "ok"));
        let names = div()
            .flex()
            .flex_col()
            .gap(s.s1)
            .text_color(theme.colors.text_secondary)
            .child(name("design (normal)", Emphasis::Normal).readable("name-normal"))
            .child(name("launch-plan (unread)", Emphasis::Unread).readable("name-unread"))
            .child(name("random (dimmed)", Emphasis::Dimmed).readable("name-dimmed"));
        let tones = div().flex().flex_wrap().gap(s.s4).children(
            [
                (Tone::Neutral, "Neutral", "tone-neutral"),
                (Tone::Accent, "Queued", "tone-accent"),
                (Tone::Success, "Sent", "tone-success"),
                (Tone::Warning, "Over the limit", "tone-warning"),
                (Tone::Danger, "Couldn't send", "tone-danger"),
                (Tone::Info, "Edited", "tone-info"),
            ]
            .map(|(tone, words, id)| toned(tone, words).readable(id)),
        );
        // A column as narrow as a settings label, framed so its edge shows where text stops.
        let narrow = div()
            .flex()
            .flex_col()
            .gap(s.s2)
            .w(theme.size.label_column)
            .p(s.s2)
            .border(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .child(text(TextRole::Secondary, LONG).readable("wraps"))
            .child(secondary(LONG).truncate().readable("truncates"))
            .child(
                secondary("spacing-audit-for-every-identity.pdf")
                    .truncate_middle()
                    .readable("file-name"),
            )
            .child(secondary(LONG).clamp(2).readable("clamps"))
            .child(two_lines("Two lines: a title", LONG));
        div()
            .flex()
            .flex_col()
            .gap(s.s6)
            .child(roles)
            .child(names)
            .child(tones)
            .child(narrow)
            .into_any_element()
    }
}
