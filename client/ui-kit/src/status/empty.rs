//! Empty states (docs/04 §9.8 *Empty state*): centred, at most `size-field-max` wide, with
//! `space-10` round it (`space-12` for a whole window). An icon at `size-icon-empty` in
//! `text-muted`; a headline `space-3` under it, in `display` when the state fills a main pane
//! or window and in `heading` inside a panel, card or the right panel; one sentence in `body`
//! `text-secondary` `space-3` under that; one primary button `space-6` under the sentence, an
//! optional ghost button beside it. The headline is a heading (level 1 filling a pane, 2 in a
//! panel) and the sentence a label read after it.
//!
//! Inside a list or card that is otherwise empty, an [`inline_empty`] line is enough.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};

use crate::button::{Button, ButtonStyle};
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What an empty state fills, which sets its headline's role and the space round it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Placement {
    /// A whole window (onboarding): `display`, `space-12` round it.
    Window,
    /// A main pane: `display`, `space-10` round it.
    #[default]
    Pane,
    /// A panel, a card or the right panel: `heading`, `space-10` round it.
    Panel,
}

/// An empty state. Build it with [`empty_state`].
#[derive(IntoElement)]
pub struct EmptyState {
    id: ElementId,
    icon: Icon,
    headline: SharedString,
    sentence: Option<SharedString>,
    placement: Placement,
    level: Option<usize>,
    action: Option<Button>,
    secondary: Option<Button>,
    below: Option<AnyElement>,
}

/// An empty state with `icon` (`inbox`, `threads`, `bookmark`, `search`, …) and `headline`
/// (what is, or isn't, here), with element `id`.
#[must_use]
pub fn empty_state(
    id: impl Into<ElementId>,
    icon: Icon,
    headline: impl Into<SharedString>,
) -> EmptyState {
    EmptyState {
        id: id.into(),
        icon,
        headline: headline.into(),
        sentence: None,
        placement: Placement::default(),
        level: None,
        action: None,
        secondary: None,
        below: None,
    }
}

impl EmptyState {
    /// Its one sentence: what to do next.
    #[must_use]
    pub fn sentence(mut self, sentence: impl Into<SharedString>) -> Self {
        self.sentence = Some(sentence.into());
        self
    }

    /// What it fills (a main pane by default).
    #[must_use]
    pub const fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Its headline's level, where the page's outline decides it. Levels start at 1.
    #[must_use]
    pub fn level(mut self, level: usize) -> Self {
        self.level = Some(level.max(1));
        self
    }

    /// Its one action, drawn as the primary button (the empty state sets its style).
    #[must_use]
    pub fn action(mut self, action: Button) -> Self {
        self.action = Some(action);
        self
    }

    /// A second action beside the first, drawn as a ghost button.
    #[must_use]
    pub fn secondary(mut self, action: Button) -> Self {
        self.secondary = Some(action);
        self
    }

    /// Something under the actions, `space-4` below them (a screen error's details row).
    #[must_use]
    pub(super) fn below(mut self, below: impl IntoElement) -> Self {
        self.below = Some(below.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (t, c, s) = (&theme.text, &theme.colors, &theme.space);
        let (round, role, level) = match self.placement {
            Placement::Window => (s.s12, &t.display, 1),
            Placement::Pane => (s.s10, &t.display, 1),
            Placement::Panel => (s.s10, &t.heading, 2),
        };
        let style = role.for_title(&self.headline, &theme.title_fallback);
        let headline = div()
            .id("headline")
            .role(Role::Heading)
            .aria_level(self.level.unwrap_or(level))
            .aria_label(self.headline.clone())
            .mt(s.s3)
            .type_style(&style)
            .text_color(c.text_primary)
            .child(self.headline);
        let sentence = self.sentence.map(|sentence| {
            div()
                .id("sentence")
                .role(Role::Label)
                .aria_label(sentence.clone())
                .mt(s.s3)
                .type_style(&t.body)
                .text_color(c.text_secondary)
                .child(sentence)
        });
        let actions = (self.action.is_some() || self.secondary.is_some()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(s.s2)
                .mt(s.s6)
                .children(self.action.map(|a| a.variant(ButtonStyle::Primary)))
                .children(self.secondary.map(|a| a.variant(ButtonStyle::Ghost)))
        });
        let below = self.below.map(|below| div().mt(s.s4).child(below));
        let column = div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .w_full()
            .max_w(theme.size.field_max)
            .child(
                icon(self.icon)
                    .icon_size(IconSize::Empty)
                    .color(IconColor::Muted),
            )
            .child(headline)
            .children(sentence)
            .children(actions)
            .children(below);
        div()
            .id(self.id)
            .w_full()
            .flex()
            .justify_center()
            .p(round)
            .child(column)
    }
}

/// An inline empty line (`small`, `text-muted`, `space-4` round it) saying `text`, inside a
/// list or card that is otherwise empty: a `Label` with element `id`.
#[must_use]
pub fn inline_empty(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id.into())
        .role(Role::Label)
        .aria_label(text.clone())
        .p(theme.space.s4)
        .type_style(&theme.text.small)
        .text_color(theme.colors.text_muted)
        .child(text)
}
