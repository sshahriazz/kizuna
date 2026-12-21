//! A menu row (docs/04 §9.4 "List item", Menu kind; §9.9 "Menu"), shared by menu items, list
//! box options and the rich editor's `/` and `@` lists: `size-row-menu` tall (a row with a
//! second line grows, `space-2` above and below), `space-row-x` at the sides, `radius-row`; an
//! icon column `size-icon-md` wide, kept empty when the row has no icon so labels line up,
//! holding `check` when it is chosen, or a [`Lead`] in place of the icon (a person's
//! `size-avatar-20` avatar, a channel's `#`); the label in `label`, truncating; the second
//! line in `small`; the shortcut at the end in `caption`; a submenu's `chevron-right` at
//! `size-icon-sm`. Shortcut, second line and chevron are `text-muted`.
//!
//! States (§10.3, *Rows*): the highlighted or current row is `bg-hover` (the value layer), and
//! so is the pointer's (a hover that stands in that fill's place, so the two never stack);
//! pressed is `bg-pressed`; a destructive row is `danger-text` and keeps `bg-hover` while
//! pressed (`danger-text` on `bg-pressed` misses 7:1 in high-contrast dark); disabled is
//! `text-disabled`.

use gpui::{
    AnyElement, App, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::avatar::{AvatarSize, Ground, Person, Presence, avatar, presence_mark};
use crate::emoji::{EmojiSize, emoji_still};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::press::{Held, Layers, Looks, Paint, Press, follow, picture};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What stands in a row's icon column in place of an icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lead {
    /// A person's avatar at `size-avatar-20` (account `id`, shown as `name`).
    Avatar {
        id: SharedString,
        name: SharedString,
    },
    /// A character in the label's colour (a channel's `#`, a custom command's glyph).
    Text(SharedString),
    /// A presence mark at 12 px, centred (the presence picker's rows, docs/04 §9.9). A chosen
    /// row's `check` moves to the row's end. Not in docs/04 yet: where the check goes.
    Presence(Presence),
    /// An emoji's still at `size-emoji-menu` (a message's quick reactions, §8.8.5).
    Emoji(SharedString),
}

/// What a row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub id: ElementId,
    pub label: SharedString,
    pub icon: Option<Icon>,
    /// In the icon column when the row has no icon.
    pub lead: Option<Lead>,
    pub detail: Option<SharedString>,
    /// The shortcut as the OS writes it ("⌘K").
    pub shortcut: Option<SharedString>,
    /// `check` in the icon column (a chosen option, an item that is on).
    pub check: bool,
    /// Opens a submenu: `chevron-right` at the end.
    pub submenu: bool,
    pub destructive: bool,
    pub disabled: bool,
    /// The highlighted menu item, or the list box's current option: `bg-hover`.
    pub current: bool,
}

impl Row {
    pub(crate) fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            lead: None,
            detail: None,
            shortcut: None,
            check: false,
            submenu: false,
            destructive: false,
            disabled: false,
            current: false,
        }
    }

    /// The row wired through the press core with `role` (a menu item, a list box option).
    /// `press` brings its focus, handlers and value (selected, toggled); the row sets
    /// disabled.
    pub(crate) fn live(
        self,
        role: Role,
        press: Press,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.wired(Some(role), press, window, cx)
    }

    /// The row wired through the press core with no node of its own: an option screen readers
    /// hear elsewhere (the rich editor's lists, heard as the field's own options while focus
    /// stays in it).
    pub(crate) fn unheard(self, press: Press, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.wired(None, press, window, cx)
    }

    fn wired(
        self,
        role: Option<Role>,
        press: Press,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let theme = std::sync::Arc::clone(cx.theme());
        let layers = layers(self.destructive, self.current, &theme);
        let press = crate::traits::Disableable::disabled(press, self.disabled);
        let looks = layers.resolve(press.status(window, cx), &theme);
        let mut el = self.frame(&theme);
        if let Some(role) = role {
            el = el.role(role).aria_label(self.label.clone());
        }
        let emoji = match &self.lead {
            Some(Lead::Emoji(text)) => Some(emoji_still(text.clone(), EmojiSize::Menu, window, cx)),
            _ => None,
        };
        let el = el.children(self.content(&looks, &theme, emoji));
        press.wire(el, &layers, window, cx)
    }

    /// The row as a still picture (the Gallery's): `held` shown still, or its resting look
    /// (current, chosen, disabled), heard as an image named after it.
    pub(crate) fn still(self, held: Option<Held>, state: &str, theme: &Theme) -> Stateful<Div> {
        let layers = layers(self.destructive, self.current, theme);
        let el = self.frame(theme);
        let (el, look) = match held {
            Some(held) => picture(el, &self.label, &layers, held, self.disabled, theme),
            None => {
                let status = if self.disabled {
                    crate::press::Status::Disabled
                } else {
                    crate::press::Status::Ready
                };
                let look = layers.resolve(status, theme).rest;
                let name: SharedString = format!("{}, {state}", self.label).into();
                let el = el
                    .role(Role::Image)
                    .aria_label(name)
                    .when_some(look.fill, |el, fill| el.bg(fill))
                    .when_some(look.content, |el, content| el.text_color(content));
                (el, look)
            }
        };
        let looks = Looks {
            rest: look,
            hover: None,
            pressed: None,
            focus: None,
        };
        el.children(self.content(&looks, theme, None))
    }

    /// The row's box, before its states.
    fn frame(&self, theme: &Theme) -> Stateful<Div> {
        let selector = self.id.clone();
        div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .min_h(theme.size.row_menu)
            .px(theme.space.row_x)
            .when(self.detail.is_some(), |el| el.py(theme.space.s2))
            .gap(theme.space.row_icon)
            .rounded(theme.radius.row)
            .type_style(&theme.text.label)
    }

    /// The icon column, the label (and second line), the shortcut and the chevron.
    /// `emoji`: an emoji lead's still, drawn by the caller (a still picture draws its text).
    fn content(&self, looks: &Looks, theme: &Theme, emoji: Option<AnyElement>) -> Vec<AnyElement> {
        let c = &theme.colors;
        let inherited = looks.rest.content.unwrap_or(c.text_primary);
        let muted = if self.disabled {
            c.text_disabled
        } else {
            c.text_muted
        };
        // A presence mark keeps the icon column: the check goes to the end.
        let marked = matches!(self.lead, Some(Lead::Presence(_)));
        let mark = if self.check && !marked {
            Some(Icon::Check)
        } else {
            self.icon
        };
        let column = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_w(IconSize::Md.of(theme))
            .min_h(IconSize::Md.of(theme));
        let column = match (mark, &self.lead) {
            (Some(icon), _) => {
                let svg = glyph(
                    icon,
                    false,
                    IconSize::Md.of(theme),
                    inherited,
                    Pose::REST,
                    theme,
                );
                column.child(follow(svg, looks, inherited))
            }
            (None, Some(Lead::Avatar { id, name })) => {
                let element = ElementId::Name(format!("{}-avatar", self.id).into());
                column.child(
                    avatar(element, &Person::new(id, name.clone()))
                        .avatar_size(AvatarSize::S20)
                        .decorative(),
                )
            }
            (None, Some(Lead::Text(text))) => column.child(text.clone()),
            (None, Some(Lead::Emoji(text))) => {
                column.child(emoji.unwrap_or_else(|| text.clone().into_any_element()))
            }
            (None, Some(Lead::Presence(presence))) => {
                column.child(presence_mark(*presence).on(Ground::Overlay).in_row())
            }
            (None, None) => column,
        };
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(self.label.clone()))
            .children(self.detail.clone().map(|detail| {
                div()
                    .type_style(&theme.text.small)
                    .text_color(muted)
                    .child(detail)
            }));
        let shortcut = self.shortcut.clone().map(|keys| {
            div()
                .flex_none()
                .type_style(&theme.text.caption)
                .text_color(muted)
                .child(keys)
        });
        let chevron = self.submenu.then(|| {
            glyph(
                Icon::ChevronRight,
                false,
                IconSize::Sm.of(theme),
                muted,
                Pose::REST,
                theme,
            )
        });
        let end_check = (self.check && marked).then(|| {
            let svg = glyph(
                Icon::Check,
                false,
                IconSize::Md.of(theme),
                inherited,
                Pose::REST,
                theme,
            );
            div().flex_none().child(follow(svg, looks, inherited))
        });
        let mut out = vec![column.into_any_element(), text.into_any_element()];
        out.extend(end_check.map(IntoElement::into_any_element));
        out.extend(shortcut.map(IntoElement::into_any_element));
        out.extend(chevron.map(IntoElement::into_any_element));
        out
    }
}

/// A row's layers: `text-primary` (or `danger-text`) on nothing, `bg-hover` while current or
/// under the pointer, `bg-pressed` pressed (a destructive row keeps `bg-hover`),
/// `text-disabled` disabled.
pub(crate) fn layers(destructive: bool, current: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let content: Hsla = if destructive {
        c.danger_text
    } else {
        c.text_primary
    };
    let hover = Paint::CLEAR.fill(c.bg_hover).replacing();
    Layers {
        style: Paint::CLEAR.content(content),
        value: if current {
            Paint::CLEAR.fill(c.bg_hover)
        } else {
            Paint::CLEAR
        },
        hover,
        pressed: if destructive {
            hover
        } else {
            Paint::CLEAR.fill(c.bg_pressed).replacing()
        },
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn current_and_hover_are_one_fill_and_destructive_rows_never_press_deeper() {
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                let c = &theme.colors;
                for destructive in [false, true] {
                    let content = if destructive {
                        c.danger_text
                    } else {
                        c.text_primary
                    };
                    let rest = layers(destructive, false, &theme).resolve(Status::Ready, &theme);
                    assert_eq!(rest.rest.fill, None, "no fill of its own");
                    assert_eq!(rest.rest.content, Some(content));
                    let current = layers(destructive, true, &theme).resolve(Status::Ready, &theme);
                    assert_eq!(current.rest.fill, Some(c.bg_hover), "current is bg-hover");
                    assert_eq!(
                        current.hover.and_then(|l| l.fill),
                        Some(c.bg_hover),
                        "hovered while current: still one bg-hover, not two"
                    );
                    let pressed = current.pressed.and_then(|l| l.fill);
                    let deeper = if destructive {
                        c.bg_hover
                    } else {
                        c.bg_pressed
                    };
                    assert_eq!(pressed, Some(deeper));
                    let off = layers(destructive, true, &theme).resolve(Status::Disabled, &theme);
                    assert_eq!(off.rest.content, Some(c.text_disabled));
                    assert_eq!(
                        off.rest.fill,
                        Some(c.bg_hover),
                        "a disabled row can be current"
                    );
                    assert!(off.focus.is_none() && off.hover.is_none());
                }
            }
        }
    }
}
