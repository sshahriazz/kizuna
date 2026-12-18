//! The Gallery pages of headings and sections: each kind of heading with its intro, a title
//! the title face can't draw whole, and sections of both kinds.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{Heading, Section, SectionKind, headline, page_title, section, section_heading};
use crate::ActiveTheme as _;
use crate::layout::divider;
use crate::registry::{Component, Scope, Status};
use crate::text::{Emphasis, name, secondary};

impl Component for Heading {
    const NAME: &'static str = "Heading";
    const SCOPE: Scope = Scope::Text;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A page title, a section heading and an onboarding \
        headline (docs/04 §9.10), each a heading at its level. A title the title face can't \
        draw whole is drawn whole in the title fallback.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .w(theme.layout.content_max)
            .child(
                page_title("heading-page", "Notifications")
                    .intro("Choose what reaches you, and when."),
            )
            .child(divider())
            .child(section_heading("heading-section", "Do not disturb"))
            .child(divider())
            .child(
                headline("heading-headline", "Welcome to Kizuna")
                    .intro("Sign in to pick up where you left off."),
            )
            .child(divider())
            // Han characters the title faces don't draw: the whole title takes the fallback.
            .child(page_title("heading-fallback", "設計 design").level(2))
            .into_any_element()
    }
}

impl Component for Section {
    const NAME: &'static str = "Section";
    const SCOPE: Scope = Scope::Text;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A titled group (docs/04 §9.10): a heading with a line \
        about it over its content, a quiet group label over list rows, which names its \
        group without being a heading, or where the rows under it are (a glyph, a name and a \
        note: the search overlay's results).";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let heading = section("section-heading", "Appearance")
            .about("How Kizuna looks on this device.")
            .child(secondary("Identity, mode, contrast and density.").readable("body"))
            .child(
                section("section-nested", "Text size")
                    .level(3)
                    .child(secondary("90 % to 130 %, with ⌘+ and ⌘−.").readable("body")),
            );
        let rows = section("section-label", "Direct messages")
            .kind(SectionKind::Label)
            .over_rows()
            .child(
                div()
                    .px(theme.space.row_x)
                    .h(theme.size.row_nav)
                    .flex()
                    .items_center()
                    .text_color(theme.colors.text_secondary)
                    .child(name("Aiko Tanaka", Emphasis::Unread).readable("aiko")),
            )
            .child(
                div()
                    .px(theme.space.row_x)
                    .h(theme.size.row_nav)
                    .flex()
                    .items_center()
                    .text_color(theme.colors.text_secondary)
                    .child(name("Mei Chen", Emphasis::Dimmed).readable("mei")),
            );
        let place = section("section-place", "design")
            .kind(SectionKind::Place)
            .glyph(crate::icon::Icon::Hash)
            .about("Today")
            .accessible_name("#design, Today")
            .over_rows()
            .child(
                div()
                    .px(theme.space.row_x)
                    .h(theme.size.row_nav)
                    .flex()
                    .items_center()
                    .text_color(theme.colors.text_secondary)
                    .child(name("Mei Chen", Emphasis::Normal).readable("mei-result")),
            );
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .w(theme.layout.content_max)
            .child(heading)
            .child(divider())
            .child(div().w(theme.layout.sidebar).child(rows))
            .child(divider())
            .child(div().w(theme.layout.sidebar).child(place))
            .into_any_element()
    }
}
