//! People (§9): avatars with presence, the unread pill and the unread dot.
//!
//! An avatar without a picture shows the person's initials on one of eight
//! colours (`avatar-1` … `avatar-8`, each ≥ 5:1 with its
//! `text-on-avatar` initials), picked from the user ID so a person keeps
//! their colour everywhere. Presence never relies on colour alone: online is
//! a filled circle, idle a crescent, do not disturb a circle with a bar,
//! offline a hollow ring, and screen readers hear it with the name.

use gpui::{
    App, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::theme::{ActiveTheme, Theme};

/// Avatar sizes (§9).
pub const SIZES: [f32; 7] = [20.0, 24.0, 32.0, 36.0, 40.0, 64.0, 96.0];

/// Whether someone is around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Online,
    Idle,
    DoNotDisturb,
    Offline,
}

impl Presence {
    pub const ALL: [Self; 4] = [Self::Online, Self::Idle, Self::DoNotDisturb, Self::Offline];

    /// What screen readers hear after the name.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "idle",
            Self::DoNotDisturb => "do not disturb",
            Self::Offline => "offline",
        }
    }
}

/// Up to two initials (one on the smallest avatars): first and last word.
#[must_use]
pub fn initials(name: &str, max: usize) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| w.chars().next().is_some_and(char::is_alphanumeric))
        .collect();
    let first = |w: &str| {
        w.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
    };
    let mut out: Vec<String> = Vec::new();
    if let Some(w) = words.first() {
        out.extend(first(w));
    }
    if max > 1 && words.len() > 1 {
        out.extend(words.last().and_then(|w| first(w)));
    }
    if out.is_empty() {
        "?".to_owned()
    } else {
        out.concat()
    }
}

/// How many avatar colours there are.
pub const HUES: usize = 8;

/// Which of the [`HUES`] avatar colours `user_id` gets, stable everywhere.
#[must_use]
pub fn hue_index(user_id: &str) -> usize {
    // FNV-1a: tiny, fixed across runs and platforms.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in user_id.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash % HUES as u32) as usize
}

fn hue(theme: &Theme, user_id: &str) -> Hsla {
    let c = theme.colors;
    [
        c.avatar_1, c.avatar_2, c.avatar_3, c.avatar_4, c.avatar_5, c.avatar_6, c.avatar_7,
        c.avatar_8,
    ][hue_index(user_id)]
}

/// A round avatar `size` px across (one of [`SIZES`]).
#[derive(IntoElement)]
pub struct Avatar {
    id: ElementId,
    user_id: SharedString,
    name: SharedString,
    size: f32,
    presence: Option<Presence>,
    surface: Option<Hsla>,
    decorative: bool,
}

/// `name`'s avatar. Screen readers hear the name (and presence) unless it is
/// [`Avatar::decorative`].
#[must_use]
pub fn avatar(
    id: impl Into<ElementId>,
    user_id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    size: f32,
) -> Avatar {
    Avatar {
        id: id.into(),
        user_id: user_id.into(),
        name: name.into(),
        size,
        presence: None,
        surface: None,
        decorative: false,
    }
}

impl Avatar {
    /// Shows a presence badge on the bottom-right.
    #[must_use]
    pub fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// The colour behind the avatar (the badge's ring); `bg.app` by default.
    #[must_use]
    pub fn on_surface(mut self, surface: Hsla) -> Self {
        self.surface = Some(surface);
        self
    }

    /// The name is already next to it (a message's author): screen readers
    /// skip the avatar. Its presence then belongs in that name's label.
    #[must_use]
    pub fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }

    /// What a screen reader hears: "Mei Chen, online".
    #[must_use]
    pub fn label(name: &str, presence: Option<Presence>) -> String {
        match presence {
            Some(p) => format!("{name}, {}", p.label()),
            None => name.to_owned(),
        }
    }
}

impl RenderOnce for Avatar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let size = self.size;
        let surface = self.surface.unwrap_or(c.bg_app);
        // Two letters need room: below 32 px one reads better than two
        // squeezed; either way the letters keep clear of the edge (and of
        // the presence badge in the corner).
        let two = size >= 32.0;
        let letters = initials(&self.name, if two { 2 } else { 1 });
        let ratio = if two { 0.36 } else { 0.46 };
        let face = div()
            .size_full()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(hue(&theme, &self.user_id))
            .text_color(c.text_on_avatar)
            .text_size(px((size * ratio).round()))
            .line_height(px(size))
            .font_weight(FontWeight::SEMIBOLD)
            .child(letters);
        let badge = self
            .presence
            .map(|p| presence_badge(p, size, surface, &theme));
        let base = div()
            .flex_none()
            .relative()
            .size(px(size))
            .child(face)
            .children(badge);
        if self.decorative {
            base.into_any_element()
        } else {
            base.id(self.id)
                .role(Role::Image)
                .aria_label(Avatar::label(&self.name, self.presence))
                .into_any_element()
        }
    }
}

/// The presence badge for an avatar `size` px across, ringed in `surface`.
fn presence_badge(presence: Presence, size: f32, surface: Hsla, theme: &Theme) -> Div {
    let c = theme.colors;
    let badge = match size {
        s if s <= 24.0 => 8.0,
        s if s <= 40.0 => 10.0,
        s if s <= 64.0 => 14.0,
        _ => 18.0,
    };
    let ring = if size <= 40.0 { 2.0 } else { 3.0 };
    let dot = div().size(px(badge)).rounded_full();
    let shape = match presence {
        Presence::Online => dot.bg(c.presence_online),
        // A crescent: the surface colour bites into the top-left.
        Presence::Idle => dot.relative().overflow_hidden().bg(c.presence_idle).child(
            div()
                .absolute()
                .top(px(-badge * 0.15))
                .left(px(-badge * 0.15))
                .size(px(badge * 0.65))
                .rounded_full()
                .bg(surface),
        ),
        Presence::DoNotDisturb => dot
            .flex()
            .items_center()
            .justify_center()
            .bg(c.presence_dnd)
            .child(
                div()
                    .w(px(badge * 0.6))
                    .h(px((badge * 0.2).max(2.0)))
                    .rounded_full()
                    .bg(surface),
            ),
        Presence::Offline => dot.border_2().border_color(c.presence_offline).bg(surface),
    };
    div()
        .absolute()
        .right(px(-ring))
        .bottom(px(-ring))
        .p(px(ring))
        .rounded_full()
        .bg(surface)
        .child(shape)
}

/// A count of things meant for you (mentions, direct messages): Micro on
/// `danger.solid`, at least 18 × 18; "99+" above 99. The one count badge of
/// the app (sidebar, rail, lists, the quick switcher); unnamed, for a count
/// already in its row's name. Plain "something new" is the
/// [`unread_dot`].
#[must_use]
pub fn count_badge(count: usize, theme: &Theme) -> Div {
    crate::badge::count(count, crate::badge::Tone::Danger, theme)
}

/// The [`count_badge`] on its own, named for screen readers ("12 unread").
#[must_use]
pub fn unread_pill(id: impl Into<ElementId>, count: usize, theme: &Theme) -> Stateful<Div> {
    count_badge(count, theme)
        .id(id)
        .role(Role::Status)
        .aria_label(format!("{count} unread"))
}

/// An 8-px `accent.solid` dot: something new, without a count (a muted
/// channel's unread, the rail).
#[must_use]
pub fn unread_dot(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Status)
        .aria_label("Unread")
        .flex_none()
        .size(px(8.0))
        .rounded_full()
        .bg(theme.colors.accent_solid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_the_first_and_last_word() {
        assert_eq!(initials("Mei Chen", 2), "MC");
        assert_eq!(initials("Nikos Papadakis", 1), "N");
        assert_eq!(initials("Ana María de la Cruz", 2), "AC");
        assert_eq!(initials("  ola  ", 2), "O");
        assert_eq!(initials("田中 愛子", 2), "田愛");
        assert_eq!(initials("", 2), "?");
        assert_eq!(initials("— ·", 2), "?");
    }

    #[test]
    fn a_person_keeps_their_colour() {
        assert_eq!(hue_index("p1"), hue_index("p1"));
        // Every colour gets used.
        let mut seen = [false; HUES];
        for i in 0..60 {
            seen[hue_index(&format!("user-{i}"))] = true;
        }
        assert!(seen.iter().all(|s| *s), "{seen:?}");
    }
}
