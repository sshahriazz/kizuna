//! The rules checklist (docs/04 §9.3 *Text field*, *Rules checklist*): under a field, the
//! rules its value must meet, as `small` lines `space-1` apart, each with `check` in
//! `success-text` (met) or `minus` in `text-muted` (not met yet) at `size-icon-sm`,
//! `space-1-5` before its text. It ticks as people type. Screen readers hear a list named
//! after what it checks, each item as "6 to 8 digits: met" or "…: not met" (v1, as built):
//! the words carry the state, never the colour alone. Used by the username step.

use std::sync::Arc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{ActiveTheme as _, TypographyExt as _};

/// A checklist of rules. Build it with [`rules`] and add each with [`Rules::rule`].
#[derive(IntoElement)]
pub struct Rules {
    id: ElementId,
    label: SharedString,
    items: Vec<(SharedString, bool)>,
}

/// A checklist named `label` ("Username rules"), with element `id`.
#[must_use]
pub fn rules(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Rules {
    Rules {
        id: id.into(),
        label: label.into(),
        items: Vec::new(),
    }
}

impl Rules {
    /// A rule ("6 to 8 digits"), met or not yet.
    #[must_use]
    pub fn rule(mut self, text: impl Into<SharedString>, met: bool) -> Self {
        self.items.push((text.into(), met));
        self
    }
}

/// What a screen reader hears for a rule.
fn spoken(text: &str, met: bool) -> String {
    format!("{text}: {}", if met { "met" } else { "not met" })
}

impl RenderOnce for Rules {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let small = &theme.text.small;
        let count = self.items.len();
        let items = self.items.into_iter().enumerate().map(|(i, (text, met))| {
            let (glyph, colour) = if met {
                (Icon::Check, IconColor::Success)
            } else {
                (Icon::Minus, IconColor::Muted)
            };
            div()
                .id(("rule", i))
                .role(Role::ListItem)
                .aria_label(spoken(&text, met))
                .aria_position_in_set(i + 1)
                .aria_size_of_set(count)
                .flex()
                .items_start()
                .gap(theme.space.s1_5)
                .child(
                    // On the first line's centre, however many lines the rule takes.
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .h(small.line_height)
                        .child(icon(glyph).icon_size(IconSize::Sm).color(colour)),
                )
                .child(div().min_w_0().child(text))
        });
        div()
            .id(self.id)
            .role(Role::List)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(theme.space.s1)
            .type_style(small)
            .text_color(theme.colors.text_secondary)
            .children(items)
    }
}

#[cfg(test)]
mod tests {
    use super::spoken;

    #[test]
    fn a_rule_says_whether_it_is_met_in_words() {
        assert_eq!(spoken("6 to 8 digits", true), "6 to 8 digits: met");
        assert_eq!(spoken("No spaces", false), "No spaces: not met");
    }
}
