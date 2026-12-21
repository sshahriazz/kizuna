//! Links (docs/04 §9.1 "Link", §10.3): text you press to go somewhere, in the type role of the
//! text around it.
//!
//! - **Accent link** (the default): `accent-text`. **Plain link** ([`Link::plain`]: an
//!   author's name, a reply quote, a thread summary's time): the colour of the text around it.
//! - **Underline**, `line-text` in the link's colour: a link in running text (a paragraph, a
//!   message) is always underlined, so it never relies on colour alone (WCAG 1.4.1); a link
//!   that stands alone ([`Link::standalone`]: "View full profile") underlines under the pointer
//!   and while pressed, or at rest too while the person asked for **Underline links**
//!   (Settings → Accessibility; [`underlined_at_rest`], which every link in the kit asks).
//! - **External mark** ([`Link::external`]): `external-link` at `size-icon-sm` after the text,
//!   when it opens the browser; screen readers hear "Opens in your browser".
//! - **Focus gutter:** `space-1` of padding round the text, given back by a negative margin,
//!   so `ring-focus` never touches the glyphs.
//! - **Pressed:** a `bg-pressed` layer behind the text, `radius-xs`. No visited colour.
//!   Disabled: `text-disabled`, no underline.
//! - **On `bg-sunken`** ([`Link::sunken`]: the upload tile's "Try again"): pressed keeps the
//!   `bg-hover` layer, as `accent-text` on `bg-pressed` there falls to 4.29:1 in one identity's
//!   light theme (contrast decides, docs/04 §10.3; the calendar's today does the same).

mod preview;

use std::sync::Arc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::press::{Held, Layers, Looks, Paint, Press, follow, picture};
use crate::traits::{Clickable, Disableable};
use crate::{ActiveTheme as _, Theme};

/// What screen readers hear about a link that opens the browser.
const OPENS_BROWSER: &str = "Opens in your browser";

/// A link. Build it with [`link`].
#[derive(IntoElement)]
pub struct Link {
    id: ElementId,
    text: SharedString,
    plain: bool,
    standalone: bool,
    sunken: bool,
    external: bool,
    press: Press,
    held: Option<Held>,
}

/// An accent link reading `text`, underlined as in running text, with element `id`. Give it a
/// Tab stop with [`Link::focusable`] and its action with [`Clickable::on_click`].
#[must_use]
pub fn link(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Link {
    Link {
        id: id.into(),
        text: text.into(),
        plain: false,
        standalone: false,
        sunken: false,
        external: false,
        press: Press::default(),
        held: None,
    }
}

impl Link {
    /// In the colour of the text around it, not the accent.
    #[must_use]
    pub const fn plain(mut self, plain: bool) -> Self {
        self.plain = plain;
        self
    }

    /// Stands on its own line, not in running text: underlined only under the pointer and
    /// while pressed.
    #[must_use]
    pub const fn standalone(mut self, standalone: bool) -> Self {
        self.standalone = standalone;
        self
    }

    /// Set on `bg-sunken`: pressed, it keeps the `bg-hover` layer (see the module's notes).
    #[must_use]
    pub const fn sunken(mut self, sunken: bool) -> Self {
        self.sunken = sunken;
        self
    }

    /// Opens the browser: the external mark after the text.
    #[must_use]
    pub const fn external(mut self, external: bool) -> Self {
        self.external = external;
        self
    }

    /// A Tab stop through `focus`, showing the ring in its gutter for keyboard focus.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for Link {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Link {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

/// Whether a link is underlined at rest: always in running text; standing alone, only while
/// the person asked for **Underline links** (else it underlines under the pointer).
#[must_use]
pub fn underlined_at_rest(standalone: bool, cx: &App) -> bool {
    !standalone || crate::a11y::prefs(cx).underline_links
}

/// A link's layers: its colour (`None` for a plain link: the text's), underlined at rest when
/// `at_rest` ([`underlined_at_rest`]), under the pointer always; `bg-pressed` behind it pressed
/// (`bg-hover` on a `sunken` ground); disabled `text-disabled` with no underline.
#[must_use]
pub(crate) fn layers(colour: Option<Hsla>, at_rest: bool, sunken: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let style = Paint::CLEAR.underline(at_rest);
    let pressed = if sunken { c.bg_hover } else { c.bg_pressed };
    Layers {
        style: match colour {
            Some(colour) => style.content(colour),
            None => style,
        },
        value: Paint::CLEAR,
        hover: Paint::CLEAR.underline(true),
        pressed: Paint::CLEAR.fill(pressed),
        disabled: Paint::CLEAR.content(c.text_disabled).underline(false),
    }
}

impl RenderOnce for Link {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let inherited = window.text_style().color;
        let colour = (!self.plain).then_some(theme.colors.accent_text);
        let at_rest = underlined_at_rest(self.standalone, cx);
        let layers = layers(colour, at_rest, self.sunken, &theme);
        let gutter = theme.space.s1;
        let selector = self.id.clone();
        let el = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s1)
            .p(gutter)
            .m(-gutter)
            .rounded(theme.radius.xs);
        let (el, looks) = match self.held {
            Some(held) => {
                let off = self.press.is_disabled();
                let (el, look) = picture(el, &self.text, &layers, held, off, &theme);
                let looks = Looks {
                    rest: look,
                    hover: None,
                    pressed: None,
                    focus: None,
                };
                (el, looks)
            }
            None => {
                let looks = layers.resolve(self.press.status(window, cx), &theme);
                (el.role(Role::Link).aria_label(self.text.clone()), looks)
            }
        };
        let mark = self.external.then(|| {
            let size = IconSize::Sm.of(&theme);
            let svg = glyph(
                Icon::ExternalLink,
                false,
                size,
                inherited,
                Pose::REST,
                &theme,
            );
            follow(svg, &looks, inherited)
        });
        let el = el.child(self.text).children(mark);
        if self.held.is_some() {
            return el.into_any_element();
        }
        let el = if self.external {
            el.aria_description(OPENS_BROWSER)
        } else {
            el
        };
        self.press.wire(el, &layers, window, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn running_text_links_stay_underlined_and_standalone_ones_underline_under_the_pointer() {
        let theme = Theme::new(Identity::Washi, Variant::Light, Density::Comfortable, 1.0);
        let c = &theme.colors;
        let inline =
            layers(Some(c.accent_text), true, false, &theme).resolve(Status::Ready, &theme);
        assert!(inline.rest.underline);
        assert!(inline.hover.is_some_and(|l| l.underline));
        assert_eq!(inline.rest.content, Some(c.accent_text));
        let alone = layers(None, false, false, &theme).resolve(Status::Ready, &theme);
        assert!(!alone.rest.underline, "no underline at rest");
        assert_eq!(
            alone.rest.content, None,
            "a plain link keeps the text's colour"
        );
        assert!(alone.hover.is_some_and(|l| l.underline));
        let pressed = alone.pressed.unwrap_or_default();
        assert!(pressed.underline, "underlined while pressed");
        assert_eq!(pressed.fill, Some(c.bg_pressed));
        let off =
            layers(Some(c.accent_text), true, false, &theme).resolve(Status::Disabled, &theme);
        assert!(!off.rest.underline, "disabled: no underline");
        assert_eq!(off.rest.content, Some(c.text_disabled));
    }

    #[test]
    fn a_link_on_a_sunken_ground_keeps_the_hover_layer_pressed() {
        let theme = Theme::new(Identity::Sumi, Variant::Light, Density::Comfortable, 1.0);
        let c = &theme.colors;
        let sunken =
            layers(Some(c.accent_text), false, true, &theme).resolve(Status::Ready, &theme);
        let pressed = sunken.pressed.unwrap_or_default();
        assert_eq!(pressed.fill, Some(c.bg_hover));
        assert!(pressed.underline, "underlined while pressed");
    }

    #[gpui::test]
    fn underline_links_underlines_standalone_links_at_rest(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            crate::init(crate::theme::Preferences::default(), cx);
            assert!(underlined_at_rest(false, cx), "running text: always");
            assert!(
                !underlined_at_rest(true, cx),
                "alone: under the pointer only"
            );
            crate::a11y::set_underline_links(true, cx);
            assert!(underlined_at_rest(true, cx), "alone: at rest too");
            assert!(underlined_at_rest(false, cx));
            crate::a11y::set_underline_links(false, cx);
            assert!(!underlined_at_rest(true, cx));
        });
    }
}
