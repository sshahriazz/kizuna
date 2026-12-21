//! The tag (docs/04 §9.7 "Tag and status", §9.8 "Coming soon").

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::role_dot;
use crate::avatar::Ground;
use crate::press::GROUP;
use crate::theme::Tone;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A tag. Build it with [`tag`] or [`coming_soon`].
#[derive(IntoElement)]
pub struct Tag {
    id: ElementId,
    label: SharedString,
    emoji: Option<SharedString>,
    /// A role's tag: its colour dot first (`None` inside: the role has no colour).
    role: Option<Option<u32>>,
    tone: Tone,
    row: Option<Ground>,
    bare: bool,
    corner: bool,
    decorative: bool,
}

/// A neutral tag saying `label` ("Bot", "Admin", "Private"), with element `id`, heard as a
/// label with its words.
#[must_use]
pub fn tag(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Tag {
    Tag {
        id: id.into(),
        label: label.into(),
        emoji: None,
        role: None,
        tone: Tone::Neutral,
        row: None,
        bare: false,
        corner: false,
        decorative: false,
    }
}

/// The neutral "Coming soon" tag (§9.8): it follows the label of a disabled control that isn't
/// there yet, `space-1-5` after it, or sits at a choice card's top right ([`Tag::corner`]). The
/// control's tooltip says what it will do.
#[must_use]
pub fn coming_soon(id: impl Into<ElementId>) -> Tag {
    tag(id, SharedString::new_static("Coming soon"))
}

impl Tag {
    /// In `tone`'s colours: a status's `-text` on its `-bg` (success, warning, danger, info),
    /// or the accent's.
    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A forum tag's emoji, first, `space-1` before the name: free text (up to 32 characters),
    /// drawn as text at the tag's size.
    #[must_use]
    pub fn emoji(mut self, emoji: impl Into<SharedString>) -> Self {
        self.emoji = Some(emoji.into());
        self
    }

    /// A role's tag (a member's roles): its colour dot ([`crate::badge::role_dot`]) first,
    /// `space-1` before the name; `None`: the role has no colour of its own.
    #[must_use]
    pub const fn role(mut self, colour: Option<u32>) -> Self {
        self.role = Some(colour);
        self
    }

    /// Inside a row on `ground` that takes the pointer: a neutral tag drops its fill while the
    /// row is hovered or pressed, taking the row's hovered or pressed colour (the row's state
    /// layer is its surface then).
    #[must_use]
    pub const fn in_row(mut self, ground: Ground) -> Self {
        self.row = Some(ground);
        self
    }

    /// Drops a neutral tag's fill: on a selected row, or on a hovered tinted message (jumped
    /// to, mentioning you, fresh, failed). Toned tags keep theirs.
    #[must_use]
    pub const fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// At a choice card's top right, `space-3` in from its corner. The card is the positioned
    /// box (`relative`) the tag is laid out in.
    #[must_use]
    pub const fn corner(mut self) -> Self {
        self.corner = true;
        self
    }

    /// Only decorates: the row around it says its words already, so screen readers skip it.
    #[must_use]
    pub const fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }

    /// What screen readers hear: the emoji, then the words.
    fn spoken(&self) -> SharedString {
        match &self.emoji {
            Some(emoji) => format!("{emoji} {}", self.label).into(),
            None => self.label.clone(),
        }
    }
}

impl RenderOnce for Tag {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let tone = theme.tone(self.tone);
        let neutral = self.tone == Tone::Neutral;
        let filled = !(neutral && self.bare);
        let name = (!self.decorative).then(|| self.spoken());
        let space = &theme.space;
        let el = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .gap(space.s1)
            .h(theme.size.badge)
            .px(space.s1_5)
            .rounded(theme.radius.xs)
            .type_style(&theme.text.micro)
            .text_color(tone.text)
            .whitespace_nowrap()
            .when(filled, |el| el.bg(tone.bg))
            .when_some(self.row.filter(|_| filled && neutral), |el, ground| {
                let (hovered, pressed) = (ground.hovered(theme), ground.pressed(theme));
                el.group_hover(GROUP, move |s| s.bg(hovered))
                    .group_active(GROUP, move |s| s.bg(pressed))
            })
            .when(self.corner, |el| {
                el.absolute().top(space.s3).right(space.s3)
            })
            .when_some(self.role, |el, colour| {
                // On its own fill, or on the panel under it when it has none.
                let surface = if filled {
                    tone.bg
                } else {
                    theme.colors.bg_raised
                };
                el.child(role_dot(colour, surface, theme))
            })
            .when_some(self.emoji, |el, emoji| el.child(emoji))
            .child(self.label);
        match name {
            Some(name) => el.role(Role::Label).aria_label(name),
            None => el,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_heard_with_its_emoji_first() {
        assert_eq!(tag("t", "Bot").spoken().as_ref(), "Bot");
        assert_eq!(tag("t", "Bug").emoji("🐛").spoken().as_ref(), "🐛 Bug");
        assert_eq!(coming_soon("c").spoken().as_ref(), "Coming soon");
        assert_eq!(
            coming_soon("c").tone,
            Tone::Neutral,
            "coming soon is neutral"
        );
    }
}
