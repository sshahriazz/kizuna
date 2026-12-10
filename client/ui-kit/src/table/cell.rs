//! A table's cells (docs/04 §9.4): what each holds, drawn in its kind's type, and the words a
//! screen reader hears for it. A cell is made with its words: text and numbers are heard as
//! shown, a person by name, row actions and custom content by the label they are given (and
//! [`Cell::spoken`] replaces any of them), so no cell is ever unnamed. A cell whose words are
//! empty fails a debug assertion when drawn, and the kit's tests check every cell is named.

use gpui::{
    AnyElement, IntoElement, ParentElement as _, SharedString, Styled as _, WeakEntity, div,
};

use super::DataTable;
use crate::avatar::{AvatarSize, Person, avatar};
use crate::button::{IconButtonSize, icon_button};
use crate::icon::Icon;
use crate::traits::Clickable as _;
use crate::typography::TypeStyle;
use crate::{Theme, TypographyExt as _};

/// What a cell shows.
enum Content {
    Text(SharedString),
    Number(SharedString),
    Person(Person),
    Actions,
    Custom(AnyElement),
}

/// One cell of a [`super::DataTable`]: what it shows and what a screen reader hears for it.
pub struct Cell {
    label: SharedString,
    content: Content,
}

impl Cell {
    /// Text, in `small`, heard as shown.
    #[must_use]
    pub fn text(text: impl Into<SharedString>) -> Self {
        let text = text.into();
        Self {
            label: text.clone(),
            content: Content::Text(text),
        }
    }

    /// A number or a date, in `caption` with tabular figures (put it in a column made with
    /// [`super::Column::end`], so its digits line up), heard as shown.
    #[must_use]
    pub fn number(text: impl Into<SharedString>) -> Self {
        let text = text.into();
        Self {
            label: text.clone(),
            content: Content::Number(text),
        }
    }

    /// A person: their avatar at `size-avatar-row` and their name in `label`, heard by name.
    #[must_use]
    pub fn person(person: &Person) -> Self {
        Self {
            label: person.name().clone(),
            content: Content::Person(person.clone()),
        }
    }

    /// The row's actions: a `dots` icon button named `label` ("Actions for Ana Lima"). Pressing
    /// it, or Enter or Shift+F10 on the row, sends [`super::TableEvent::Actions`].
    #[must_use]
    pub fn actions(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            content: Content::Actions,
        }
    }

    /// Anything else (a tag, a status word), heard as `label`.
    #[must_use]
    pub fn custom(label: impl Into<SharedString>, content: impl IntoElement) -> Self {
        Self {
            label: label.into(),
            content: Content::Custom(content.into_any_element()),
        }
    }

    /// Heard as `words` instead ("No expiry" for a "—").
    #[must_use]
    pub fn spoken(mut self, words: impl Into<SharedString>) -> Self {
        self.label = words.into();
        self
    }

    /// What a screen reader hears for it.
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }

    /// It holds the row's actions.
    #[must_use]
    pub const fn is_actions(&self) -> bool {
        matches!(self.content, Content::Actions)
    }

    /// Its words and its content drawn, in body row `row` of `table`: `figures` is `caption`
    /// with tabular figures (made once a frame).
    pub(super) fn draw(
        self,
        figures: &TypeStyle,
        row: usize,
        table: &WeakEntity<DataTable>,
        theme: &Theme,
    ) -> (SharedString, AnyElement) {
        debug_assert!(
            !self.label.trim().is_empty(),
            "a table cell needs words a screen reader can say"
        );
        let line = |style: &TypeStyle, text: SharedString| {
            div()
                .min_w_0()
                .truncate()
                .type_style(style)
                .child(text)
                .into_any_element()
        };
        let element = match self.content {
            Content::Text(text) => line(&theme.text.small, text),
            Content::Number(text) => line(figures, text),
            Content::Person(person) => div()
                .flex()
                .items_center()
                .min_w_0()
                .gap(theme.space.row_icon)
                .child(
                    avatar("avatar", &person)
                        .avatar_size(AvatarSize::Row)
                        .in_row()
                        .decorative(),
                )
                .child(line(&theme.text.label, person.name().clone()))
                .into_any_element(),
            Content::Actions => {
                let table = table.clone();
                icon_button("actions", Icon::Dots, self.label.clone())
                    .box_size(IconButtonSize::Row)
                    .on_click(move |_, _, cx| {
                        table.update(cx, |t, cx| t.ask_actions(row, cx)).ok();
                    })
                    .into_any_element()
            }
            Content::Custom(element) => element,
        };
        (self.label, element)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_cell_has_words() {
        let ana = Person::new("u-ana", "Ana Lima");
        assert_eq!(Cell::text("Design").label(), "Design");
        assert_eq!(Cell::number("12 Dec 2026").label(), "12 Dec 2026");
        assert_eq!(Cell::person(&ana).label(), "Ana Lima");
        let actions = Cell::actions("Actions for Ana Lima");
        assert!(actions.is_actions());
        assert_eq!(actions.label(), "Actions for Ana Lima");
        assert_eq!(Cell::text("—").spoken("No expiry").label(), "No expiry");
        assert!(!Cell::text("Design").is_actions());
    }
}
