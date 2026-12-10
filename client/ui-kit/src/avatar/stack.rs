//! The avatar stack (docs/04 §9.7 "Avatar stack"): up to three faces at `size-avatar-20` (or
//! `size-avatar-row`), each overlapping the one before by a quarter of its size, each with a
//! `line-stack` ring in the surface's colour; anyone more is counted beside the stack ("+9") in
//! `caption` at its count weight, `text-secondary`. Decorative: the control holding it is named
//! instead ("Members, 12").

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div,
};

use super::ground::{Ground, cut};
use super::{AvatarSize, Person, avatar};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The most faces a stack shows.
pub const FACES: usize = 3;

/// A stack of faces. Build it with [`avatar_stack`].
#[derive(IntoElement)]
pub struct AvatarStack {
    id: ElementId,
    faces: Vec<Person>,
    total: usize,
    size: AvatarSize,
    ground: Ground,
    more: Option<SharedString>,
}

/// The first three of `people` (clones of their shared parts), of `total` people in all, with
/// element `id`. More than shown are counted beside it.
#[must_use]
pub fn avatar_stack<'a>(
    id: impl Into<ElementId>,
    people: impl IntoIterator<Item = &'a Person>,
    total: usize,
) -> AvatarStack {
    let faces: Vec<Person> = people.into_iter().take(FACES).cloned().collect();
    let more = total.saturating_sub(faces.len());
    AvatarStack {
        id: id.into(),
        total: total.max(faces.len()),
        more: (more > 0).then(|| format!("+{more}").into()),
        faces,
        size: AvatarSize::S20,
        ground: Ground::default(),
    }
}

impl AvatarStack {
    /// At `size-avatar-row` instead of `size-avatar-20` (any other size is drawn at 20).
    #[must_use]
    pub const fn avatar_size(mut self, size: AvatarSize) -> Self {
        self.size = match size {
            AvatarSize::Row => AvatarSize::Row,
            _ => AvatarSize::S20,
        };
        self
    }

    /// The surface it sits on: each face's ring is cut in its colour.
    #[must_use]
    pub const fn on(mut self, ground: Ground) -> Self {
        self.ground = ground;
        self
    }

    /// Everyone it stands for, shown or counted.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.total
    }
}

impl RenderOnce for AvatarStack {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let side = self.size.of(theme);
        let ring = theme.line.stack;
        let outer = side + ring * 2.;
        let radius = theme.corner.avatar.radius(outer);
        // Each ring overlaps the one before by a quarter of its face (the ring sits round it).
        let overlap = side / 4. + ring * 2.;
        let faces = self.faces.iter().enumerate().map(|(i, person)| {
            let face = avatar(("face", i), person)
                .avatar_size(self.size)
                .stacked()
                .decorative();
            let ringed = cut(div().id(("ring", i)), self.ground, false, theme)
                .flex_none()
                .p(ring)
                .rounded(radius)
                .child(face);
            if i == 0 { ringed } else { ringed.ml(-overlap) }
        });
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .child(div().flex().flex_none().items_center().children(faces));
        let row = match self.more {
            Some(more) => row.gap(theme.space.s1).child(
                div()
                    .type_style(&theme.text.caption_count)
                    .text_color(theme.colors.text_secondary)
                    .whitespace_nowrap()
                    .child(more),
            ),
            None => row,
        };
        // An id, so each face's state (a picture's) has a place; no role: decorative.
        row.id(self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_faces_show_and_the_rest_are_counted() {
        let people: Vec<Person> = (0..12)
            .map(|n| Person::new(&format!("acc-{n}"), format!("Person {n}")))
            .collect();
        let stack = avatar_stack("members", &people, 12);
        assert_eq!(stack.faces.len(), FACES);
        assert_eq!(stack.more.as_ref().map(AsRef::as_ref), Some("+9"));
        assert_eq!(stack.total(), 12);
        let two = avatar_stack("two", &people[..2], 2);
        assert_eq!(two.faces.len(), 2);
        assert!(two.more.is_none(), "nobody to count");
        let short = avatar_stack("short", &people[..2], 0);
        assert_eq!(short.total(), 2, "never fewer than are shown");
    }
}
