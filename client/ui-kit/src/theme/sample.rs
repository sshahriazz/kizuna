//! An identity's sample (docs/04 §0 *Preferences*; S17's identity picker): a small crop of the
//! app drawn in one identity's own tokens, at the theme, density and text size shown now, so
//! Settings → Appearance can show each identity live before it is picked.
//!
//! It is the one place a screen may draw another identity than the one shown: it builds that
//! identity's [`Theme`] itself (here, in the token layer) and registers its fonts, so a screen
//! only names which identity to draw. Decoration: the choice card around it carries the name.
//!
//! The crop: the rail's strip, the sidebar with its open row, and the main pane with a
//! message (an avatar, a name, a line) and a primary button.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Styled as _, Window, div,
};

use super::{ActiveTheme as _, Theme, preferences};
use crate::TypographyExt as _;
use crate::registry::{self, Component, Scope};
use crate::tokens::Identity;

/// The sample's words: a name and a line, the same in every identity.
const NAME: &str = "Aiko";
const LINE: &str = "Lunch at noon?";
const BUTTON: &str = "Reply";

/// One identity's sample. Build it with [`identity_sample`].
#[derive(IntoElement)]
pub struct IdentitySample {
    id: ElementId,
    identity: Identity,
}

/// `identity` drawn as a small crop of the app, in the theme, density and text size shown now.
#[must_use]
pub fn identity_sample(id: impl Into<ElementId>, identity: Identity) -> IdentitySample {
    IdentitySample {
        id: id.into(),
        identity,
    }
}

impl RenderOnce for IdentitySample {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        // Its type in its own faces (registered once per identity; the OS fallback draws it if
        // the text system refuses them).
        if let Err(error) = crate::fonts::register(self.identity, cx) {
            log::warn!("the {} sample's fonts: {error}", self.identity.name());
        }
        let live = cx.theme();
        let t = Theme::new(
            self.identity,
            live.variant(),
            live.density(),
            live.text_scale(),
        );
        let c = &t.colors;
        let s = &t.space;
        let rail = div().flex_none().w(s.s4).h_full().bg(c.bg_rail);
        let row = |selected: bool| {
            let bar = div().h(s.s2).w_full().rounded(t.radius.row);
            if selected { bar.bg(c.bg_selected) } else { bar }
        };
        let sidebar = div()
            .flex_none()
            .w(t.size.avatar_64)
            .h_full()
            .bg(c.bg_sidebar)
            .p(s.s2)
            .flex()
            .flex_col()
            .gap(s.s1_5)
            .child(row(false))
            .child(row(true))
            .child(row(false));
        let message = div()
            .flex()
            .gap(s.s2)
            .child(
                div()
                    .flex_none()
                    .size(t.size.avatar_24)
                    .rounded(t.radius.full)
                    .bg(c.accent_solid),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .type_style(&t.text.label)
                            .text_color(c.text_primary)
                            .truncate()
                            .child(NAME),
                    )
                    .child(
                        div()
                            .type_style(&t.text.small)
                            .text_color(c.text_secondary)
                            .truncate()
                            .child(LINE),
                    ),
            );
        let button = div()
            .flex_none()
            .px(s.s3)
            .h(t.size.control_sm)
            .flex()
            .items_center()
            .rounded(t.radius.button)
            .bg(c.accent_solid)
            .type_style(&t.text.label)
            .text_color(c.text_on_accent)
            .child(BUTTON);
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.bg_app)
            .p(s.s3)
            .flex()
            .flex_col()
            .justify_between()
            .items_start()
            .child(message)
            .child(button);
        div()
            .id(self.id)
            .w_full()
            .h(t.size.avatar_96)
            .flex()
            .overflow_hidden()
            .rounded(t.radius.md)
            .border(t.line.divider)
            .border_color(c.border_subtle)
            .child(rail)
            .child(sidebar)
            .child(main)
    }
}

impl Component for IdentitySample {
    const NAME: &'static str = "Identity sample";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "A small crop of the app in one identity's own tokens \
        (docs/04 §0): the rail's strip, the sidebar with its open row, a message and a primary \
        button, at the theme, density and text size shown now. Settings → Appearance shows one \
        in each identity's choice card; this page shows the identity shown now.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let identity = preferences(cx).shown_identity();
        div()
            .w(theme.size.dialog_sm)
            .child(identity_sample("identity-sample", identity))
            .into_any_element()
    }
}
