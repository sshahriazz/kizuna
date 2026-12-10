//! A still icon (docs/04 §8): one glyph in the identity's weight, at a size token, in a colour
//! token. Decoration unless named: the control it sits in carries the accessible name (§8.3).
//! The only icons that move here are the two loops, and only while waiting (§8.6): the loader
//! turns and the magnifier sways as SVG timed transformations (GPU), so the view holding them
//! never re-renders for them. One-shot moments are [`IconMoment`](super::IconMoment).

use gpui::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Svg, Window, div,
    svg,
};

use super::{Icon, IconColor, IconSize};
use crate::motion::icon::Pose;
use crate::motion::loops;
use crate::traits::{Sizable, Size};
use crate::{ActiveTheme as _, Theme};

/// `icon` at `size-icon-md` in `text-secondary`, decorative.
#[must_use]
pub fn icon(icon: Icon) -> IconElement {
    IconElement {
        icon,
        size: IconSize::default(),
        color: IconColor::default(),
        active: false,
        collapsed: false,
        waiting: false,
        label: None,
    }
}

/// A still icon; build it with [`icon`].
#[derive(IntoElement)]
pub struct IconElement {
    icon: Icon,
    size: IconSize,
    color: IconColor,
    active: bool,
    collapsed: bool,
    waiting: bool,
    label: Option<(ElementId, SharedString)>,
}

impl IconElement {
    /// Drawn at `size` (any of §8.2's tokens; [`Sizable::size`] picks md or sm).
    #[must_use]
    pub const fn icon_size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// Painted in `color` (§8.3).
    #[must_use]
    pub const fn color(mut self, color: IconColor) -> Self {
        self.color = color;
        self
    }

    /// On: the active set (`pin`, `bookmark`) turns to the fill weight; other icons ignore it.
    #[must_use]
    pub const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// A disclosure's chevron, collapsed: turned by `icon-turn` about its centre, a static
    /// transformation that costs nothing (§8.6). An [`IconMoment`](super::IconMoment) turns it.
    #[must_use]
    pub const fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// While something real is awaited (the caller shows it only after `delay-pending`): the
    /// `loader` turns, the `search` magnifier sways. No other icon loops (§8.7). Under reduce
    /// motion both hold still; their text label (the caller's) says what is happening.
    #[must_use]
    pub const fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    /// Not decoration: an image named `label` (the rare icon that stands alone and means
    /// something, never one inside a named control).
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }
}

impl Sizable for IconElement {
    fn size(mut self, size: Size) -> Self {
        self.size = size.into();
        self
    }
}

impl RenderOnce for IconElement {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let pose = if self.collapsed && self.icon == Icon::Chevron {
            Pose {
                degrees: theme.motion.icon.turn,
                ..Pose::REST
            }
        } else {
            Pose::REST
        };
        let size = self.size.of(theme);
        let mut glyph = glyph(
            self.icon,
            self.active,
            size,
            self.color.of(theme),
            pose,
            theme,
        );
        if self.waiting {
            glyph = match self.icon {
                Icon::Loader => loops::spinner(glyph, cx),
                Icon::Search => loops::search_sway(glyph, cx),
                _ => glyph,
            };
        }
        match self.label {
            Some((id, label)) => div()
                .id(id)
                .flex_none()
                .role(Role::Image)
                .aria_label(label)
                .child(glyph)
                .into_any_element(),
            None => glyph.into_any_element(),
        }
    }
}

/// The SVG of `icon` in the theme's weight (fill for an `active` member of the active set),
/// `size` square, painted `color`, posed by `pose` (a static transformation; none at rest).
pub(crate) fn glyph(
    icon: Icon,
    active: bool,
    size: Pixels,
    color: Hsla,
    pose: Pose,
    theme: &Theme,
) -> Svg {
    let glyph = svg()
        .path(icon.path(&theme.icons, active))
        .size(size)
        .flex_none()
        .text_color(color);
    if pose == Pose::REST {
        glyph
    } else {
        glyph.with_transformation(pose.transformation())
    }
}
