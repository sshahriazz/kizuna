//! List items (§9 Lists): one row of a list, listbox, tree or side
//! navigation. Every row in the app is one of these, so rows share one
//! height scale, one padding, one radius and one set of states.
//!
//! - **selected** (`bg-selected`): the row that is open or chosen;
//! - **current** (`bg-hover`): the keyboard's row in a list whose focus
//!   stays on the field above it (quick switcher, pickers);
//! - hover, pressed, focus and disabled come from [`crate::press`].
//!
//! The item is a flex row; add the leading picture, the text and any
//! trailing badge as children. Its accessible name is the `label` given.

use gpui::{
    Div, ElementId, IntoElement, RenderOnce, Role, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use crate::press::{Feel, Press, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

/// How tall a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    /// 30 px: the sidebar and side navigation.
    Nav,
    /// 36 px: one line (an option in a picker, a person, a result).
    #[default]
    Line,
    /// As tall as its content, with `space-2` above and below: two lines
    /// (a DM with its last message, an inbox item).
    Tall,
}

impl Density {
    /// The fixed height, if the row has one.
    #[must_use]
    pub fn height(self) -> Option<f32> {
        match self {
            Self::Nav => Some(30.0),
            Self::Line => Some(36.0),
            Self::Tall => None,
        }
    }
}

/// A row. Build it with [`list_item`].
#[derive(IntoElement)]
pub struct ListItem {
    base: Stateful<Div>,
    press: Press,
    density: Density,
    /// `None`: the row is not selectable (no `aria-selected`).
    selected: Option<bool>,
    current: bool,
}

pressable_element!(ListItem);

/// A row with role `role` (`ListItem`, `ListBoxOption`, `TreeItem`, `Tab`)
/// named `label` for screen readers.
pub fn list_item(id: impl Into<ElementId>, role: Role, label: impl Into<SharedString>) -> ListItem {
    ListItem {
        base: div().id(id).role(role).aria_label(label.into()),
        press: Press::default(),
        density: Density::default(),
        selected: None,
        current: false,
    }
}

impl ListItem {
    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The open or chosen row (`aria-selected`, `bg-selected`).
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// The keyboard's row while focus stays elsewhere (the active
    /// descendant): drawn as if hovered.
    #[must_use]
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

impl RenderOnce for ListItem {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let Self {
            base,
            press,
            density,
            selected,
            current,
        } = self;
        let (gap, pad) = (density.inset(), density.inset());
        let shown = selected == Some(true);
        let fill = if shown {
            Some(c.bg_selected)
        } else if current {
            Some(c.bg_hover)
        } else {
            None
        };
        let base = base
            .when_some(selected, |d, s| d.aria_selected(s))
            .when(current, |d| d.aria_active_descendant())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(gap))
            .px(px(pad))
            .rounded(px(radius::MD))
            .type_style(&typography::BODY)
            .text_color(if shown || density != Density::Nav {
                c.text_primary
            } else {
                c.text_secondary
            })
            .map(|d| match density.height() {
                Some(h) => d.h(px(h)),
                None => d.py(px(space::S2)),
            })
            .when_some(fill, |d, fill| d.bg(fill));
        let feel = match fill {
            Some(fill) => Feel::on(fill, &theme),
            None => Feel::layer(&theme),
        };
        press.wire(base, feel, &theme, window, cx)
    }
}

/// A quiet label over a group of rows of `density` (a `Heading` at
/// `level`): [`crate::heading::group_label`] inset like the rows' text.
pub fn row_heading(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    level: usize,
    density: Density,
    theme: &Theme,
) -> Stateful<Div> {
    crate::heading::group_label(id, text, level, theme).px(px(density.inset()))
}

impl Density {
    /// How far in from the row's edge its content starts.
    #[must_use]
    pub fn inset(self) -> f32 {
        match self {
            Self::Nav => space::S2,
            Self::Line | Self::Tall => space::S3,
        }
    }
}

// ── side navigation ─────────────────────────────────────────────────────────

/// Width of a side navigation column (settings, workspace settings, agents).
pub const NAV_WIDTH: f32 = 224.0;

/// The column of a page's side navigation: a tab list named `label` on
/// `bg-sidebar`, ruled off from the content. Fill it with [`nav_item`]s
/// (and [`nav_heading`]s) and wrap it in [`crate::focus::roving`].
pub fn side_nav(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    div()
        .id(id)
        .role(Role::TabList)
        .aria_label(label)
        .aria_orientation(gpui::Orientation::Vertical)
        .flex_none()
        .w(px(NAV_WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .p(px(space::S2))
        .bg(c.bg_sidebar)
        .border_r_1()
        .border_color(c.border_subtle)
}

/// One section of a side navigation, `selected` while it shows.
pub fn nav_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> ListItem {
    list_item(id, Role::Tab, label)
        .density(Density::Nav)
        .selected(selected)
}

/// A group heading between [`nav_item`]s (`first`: no space above): a
/// level-2 [`crate::heading::group_label`].
pub fn nav_heading(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    first: bool,
    theme: &Theme,
) -> Stateful<Div> {
    row_heading(id, text, 2, Density::Nav, theme).pt(px(if first { space::S1 } else { space::S4 }))
}
