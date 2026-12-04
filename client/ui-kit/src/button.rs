//! Buttons (§9): primary, secondary, ghost and danger, 32 px tall (28 when
//! compact), and square icon buttons. Enter or Space clicks the focused one.
//!
//! States (§10):
//! - **hover:** one step deeper; **pressed:** sinks 1 px (`shadow-pressed`
//!   on filled buttons);
//! - **keyboard focus:** the focus glow;
//! - **disabled:** 40 % opacity, `not-allowed` cursor, no hover, out of the
//!   Tab order, clicks ignored; screen readers still find it and hear that it
//!   is unavailable (pair it with a tooltip saying why);
//! - **loading:** a spinner over the label (the width stays), busy for screen
//!   readers, clicks ignored, focus kept.
//!
//! [`Button`] is a div underneath: style it, add children and ARIA states as
//! on any element; its own `on_click` respects the states above.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, CursorStyle, Div, ElementId, FocusHandle, Hsla,
    InteractiveElement, Interactivity, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    Stateful, StatefulInteractiveElement, StyleRefinement, Styled, Window, div, prelude::*, px,
};

/// Hover group of a button's own parts (its icon follows the hover colour).
const GROUP: &str = "kit-button";

use crate::icon::{self, Icon};
use crate::status::spinner;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Elevation, FocusGlow};

/// Height of a button (§9).
pub const HEIGHT: f32 = 32.0;
/// Height of a compact button (compact density, banners, toolbars).
pub const COMPACT_HEIGHT: f32 = 28.0;

/// What a button does, which sets how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonStyle {
    /// The one main action (`accent.solid`).
    Primary,
    /// Other actions (`bg.hover` fill).
    #[default]
    Secondary,
    /// Low-emphasis actions (transparent until hovered).
    Ghost,
    /// Irreversible actions only (`danger.solid` fill, `text.on-danger`).
    Danger,
}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a button shows.
enum Content {
    Label(SharedString),
    Icon(Icon),
}

/// A button. Build it with [`button`] or [`icon_button`].
#[derive(IntoElement)]
pub struct Button {
    base: Stateful<Div>,
    focus: FocusHandle,
    /// `"button:<label>"`, for tests ([`crate::focus::name`]).
    name: SharedString,
    content: Content,
    fg: Hsla,
    hover_bg: Hsla,
    hover_fg: Option<Hsla>,
    glow_on: Hsla,
    filled: bool,
    disabled: bool,
    loading: bool,
    leading: Option<Icon>,
    trailing: Option<Icon>,
    /// `Some`: a toggle (`aria-pressed`); `Some(true)` shows it on.
    toggled: Option<bool>,
    on_click: Option<OnClick>,
}

/// A labelled button that takes focus through `focus`. Add `on_click`.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    style: ButtonStyle,
    focus: &FocusHandle,
    theme: &Theme,
) -> Button {
    let label = label.into();
    let c = theme.colors;
    let (bg, fg, hover_bg) = match style {
        ButtonStyle::Primary => (c.accent_solid, c.text_on_accent, c.accent_solid_hover),
        ButtonStyle::Secondary => (c.bg_control, c.text_primary, c.bg_pressed),
        ButtonStyle::Ghost => (gpui::transparent_black(), c.text_primary, c.bg_hover),
        ButtonStyle::Danger => (c.danger_solid, c.text_on_danger, c.danger_solid_hover),
    };
    let filled = matches!(style, ButtonStyle::Primary | ButtonStyle::Danger);
    let base = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(HEIGHT))
        .px(px(space::S3))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY_STRONG)
        .bg(bg)
        .text_color(fg)
        .when(style == ButtonStyle::Primary, |d| {
            d.shadow(theme.shadow(Elevation::Button))
        });
    Button {
        base,
        focus: focus.clone(),
        name: format!("button:{label}").into(),
        content: Content::Label(label),
        fg,
        hover_bg,
        hover_fg: None,
        glow_on: if style == ButtonStyle::Ghost {
            c.bg_hover
        } else {
            bg
        },
        filled,
        disabled: false,
        loading: false,
        leading: None,
        trailing: None,
        toggled: None,
        on_click: None,
    }
}

/// A square, icon-only button named `label` (pair it with a
/// [`crate::overlay::tooltip`] that shows the name).
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    theme: &Theme,
) -> Button {
    let c = theme.colors;
    let label = label.into();
    let base = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(HEIGHT))
        .rounded(px(radius::MD))
        .text_color(c.text_secondary);
    Button {
        base,
        focus: focus.clone(),
        name: format!("button:{label}").into(),
        content: Content::Icon(icon),
        fg: c.text_secondary,
        hover_bg: c.bg_hover,
        hover_fg: Some(c.text_primary),
        glow_on: c.bg_hover,
        filled: false,
        disabled: false,
        loading: false,
        leading: None,
        trailing: None,
        toggled: None,
        on_click: None,
    }
}

impl Button {
    /// Runs on a click, or Enter / Space while focused, unless disabled or
    /// loading.
    #[must_use]
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The name a screen reader says (and tests find), when the visible label
    /// is a short verb in a row: "Revoke" on screen, "Revoke invite K7Q2" spoken.
    #[must_use]
    pub fn spoken(mut self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        self.name = format!("button:{name}").into();
        self.base = self.base.aria_label(name);
        self
    }

    /// A toggle (`aria-pressed`), on or off: a button that opens a pane
    /// and shows while the pane is open (a header's "Channel details").
    #[must_use]
    pub fn toggled(mut self, on: bool) -> Self {
        self.toggled = Some(on);
        self
    }

    /// 28 px tall (compact density, inside banners and toolbars).
    #[must_use]
    pub fn compact(mut self) -> Self {
        self.base = if matches!(self.content, Content::Icon(_)) {
            self.base.size(px(COMPACT_HEIGHT))
        } else {
            self.base.h(px(COMPACT_HEIGHT)).px(px(space::S2))
        };
        self
    }

    /// An icon before the label, in the label's colour (a count: "👥 14").
    #[must_use]
    pub fn leading_icon(mut self, icon: Icon) -> Self {
        self.leading = Some(icon);
        self
    }

    /// An icon after the label (a select's chevron), in the secondary text
    /// colour.
    #[must_use]
    pub fn trailing_icon(mut self, icon: Icon) -> Self {
        self.trailing = Some(icon);
        self
    }

    /// The colour of its label or icon (its text colour by default).
    #[must_use]
    pub fn fg(mut self, color: Hsla) -> Self {
        self.fg = color;
        self.base = self.base.text_color(color);
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for Button {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for Button {}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Self {
            mut base,
            focus,
            name,
            content,
            fg,
            hover_bg,
            hover_fg,
            glow_on,
            filled,
            disabled,
            loading,
            leading,
            trailing,
            toggled,
            on_click,
        } = self;
        // A toggle that is on (a pane's button while the pane is open) sits
        // on `bg-selected`; hover keeps it and pressing deepens it.
        let on = toggled == Some(true) && !filled;
        let (hover_bg, glow_on) = if on {
            (theme.colors.bg_selected, theme.colors.bg_selected)
        } else {
            (hover_bg, glow_on)
        };
        if let Some(t) = toggled {
            base = base.aria_toggled(if t {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            });
        }
        if on {
            base = base.bg(theme.colors.bg_selected);
        }
        base = base.group(GROUP).a11y_synthetic_children(move |b| {
            let node = b.parent_node();
            if disabled {
                node.set_disabled();
            }
            if loading {
                node.set_busy();
            }
        });
        // Hover and letting go ease (§7.3); the icon's colour with them.
        let live = !disabled && !loading;
        let ease = live.then(|| {
            let id = base.interactivity().element_id.clone();
            crate::press::eased(id.expect("a button has an id"), window, cx)
        });
        let hover_t = ease.as_ref().map_or(0.0, |e| e.hover);
        let fg_now = match hover_fg {
            Some(hover) if live => crate::press::mix(fg, hover, hover_t),
            _ => fg,
        };
        if disabled {
            // Not focusable, so Tab skips it; screen readers still list it.
            base = base.opacity(0.4).cursor(CursorStyle::OperationNotAllowed);
        } else {
            crate::focus::name(&focus, name, cx);
            base = base.track_focus(&focus).focus_glow_on(&theme, glow_on);
            if let Some(ease) = ease {
                let pressed = filled.then(|| theme.shadow(Elevation::Pressed));
                // Pressing goes one state deeper than hovering (filled
                // buttons deepen their own colour; the rest add a layer).
                let active_bg = if filled {
                    hover_bg
                } else {
                    hover_bg.blend(theme.colors.bg_pressed.opacity(0.6))
                };
                base = ease
                    .apply(base, hover_bg, active_bg, None, None)
                    .text_color(fg_now)
                    .cursor_pointer()
                    .active(move |s| {
                        let s = s.bg(active_bg).top(px(1.0));
                        match pressed.clone() {
                            Some(shadow) => s.shadow(shadow),
                            None => s,
                        }
                    });
                if let Some(handler) = on_click {
                    base = base.on_click(move |e, w, cx| handler(e, w, cx));
                }
            }
        }
        let shown = match content {
            Content::Label(label) => div()
                .flex()
                .items_center()
                .gap(px(space::S1_5))
                .min_w_0()
                // With a trailing icon (a select) the label sits left and
                // the icon right, however wide the button is.
                .when(trailing.is_some(), |d| d.flex_1().justify_between())
                .when_some(leading, |d, i| d.child(icon::icon(i, fg)))
                .child(div().min_w_0().truncate().child(label))
                .when_some(trailing, |d, i| {
                    d.child(icon::icon(i, theme.colors.text_secondary))
                })
                .into_any_element(),
            Content::Icon(i) => icon::icon(i, fg_now).into_any_element(),
        };
        if loading {
            // The label keeps the width; the spinner sits over it.
            base.child(div().invisible().child(shown)).child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(spinner(16.0).color(fg)),
            )
        } else {
            base.child(shown)
        }
    }
}
