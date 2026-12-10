//! The expandable row (docs/04 §9.4 "Expandable row"): a tall row with `chevron` at its end,
//! turned by `icon-turn` while collapsed (§8.6); expanded, its details show under it in a well
//! (§9.8) inset `space-row-x`. It is a button with an expanded state, heard as collapsed or
//! expanded. Used by the audit log, agent activity and the launch screen's details.
//!
//! The row is a tall [`list_item`] (its looks, label, detail line and tooltips), so it reads
//! like every other row. The caller keeps whether it is expanded and flips it on press, as a
//! section header's collapse: the details appear and go at once (§7.3 row 45). With a chevron
//! [`IconMoment`] the caller also calls its `set_collapsed`, so the turn plays (§8.6), in that
//! leaf view only; without one the chevron is drawn still at its angle.
//!
//! A row with words of its own for the expanded state ([`ExpandableRow::fewer`], the launch
//! screen's "Fewer details") ends in `chevron-up` while expanded.

mod preview;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, FocusHandle, IntoElement, ParentElement,
    RenderOnce, SharedString, Styled as _, Window, div,
};

use crate::ActiveTheme as _;
use crate::card::well;
use crate::icon::{Icon, IconColor, IconMoment, IconSize, icon};
use crate::list_item::{RowKind, RowRole, list_item};
use crate::press::Held;
use crate::traits::{Clickable, Disableable};

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// An expandable row. Build it with [`expandable_row`]; its details are its children.
#[derive(IntoElement)]
pub struct ExpandableRow {
    id: ElementId,
    label: SharedString,
    fewer: Option<SharedString>,
    detail: Option<SharedString>,
    expanded: bool,
    chevron: Option<Entity<IconMoment>>,
    details: Vec<AnyElement>,
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
    disabled: bool,
    held: Option<Held>,
}

/// An expandable row labelled `label`, with element `id`, collapsed.
#[must_use]
pub fn expandable_row(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ExpandableRow {
    ExpandableRow {
        id: id.into(),
        label: label.into(),
        fewer: None,
        detail: None,
        expanded: false,
        chevron: None,
        details: Vec::new(),
        focus: None,
        on_click: None,
        disabled: false,
        held: None,
    }
}

impl ExpandableRow {
    /// A line under the label (`small`, `text-muted`), as a tall row's.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Expanded: its details show, the chevron is at rest, it is heard as expanded.
    #[must_use]
    pub const fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// What it says while expanded (the launch screen's "Fewer details"), ending in
    /// `chevron-up` then.
    #[must_use]
    pub fn fewer(mut self, label: impl Into<SharedString>) -> Self {
        self.fewer = Some(label.into());
        self
    }

    /// Its chevron in `moment`'s view (made with `Icon::Chevron` at `size-icon-md`), so the
    /// turn plays when the caller calls `set_collapsed`.
    #[must_use]
    pub fn chevron(mut self, moment: Entity<IconMoment>) -> Self {
        self.chevron = Some(moment);
        self
    }

    /// Takes keyboard focus through `focus` (its Tab stop).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// Its label (what it says while collapsed).
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }
}

/// What the row shows in a state: its words, and the glyph at its end, turned or not.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    words: SharedString,
    icon: Icon,
    turned: bool,
}

/// What a row labelled `label` (`fewer` while expanded, if given) shows.
fn shown(label: &SharedString, fewer: Option<&SharedString>, expanded: bool) -> Shown {
    match fewer {
        Some(fewer) if expanded => Shown {
            words: fewer.clone(),
            icon: Icon::ChevronUp,
            turned: false,
        },
        _ => Shown {
            words: label.clone(),
            icon: Icon::Chevron,
            turned: !expanded,
        },
    }
}

/// The element id `name` under `id`.
fn part(id: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static(name))
}

impl ParentElement for ExpandableRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.details.extend(elements);
    }
}

impl Clickable for ExpandableRow {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Disableable for ExpandableRow {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for ExpandableRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let shown = shown(&self.label, self.fewer.as_ref(), self.expanded);
        // The chevron sits with the end slot's quiet marks, not the label.
        let colour = if self.disabled {
            IconColor::Disabled
        } else {
            IconColor::Muted
        };
        let end = match self.chevron {
            Some(moment) if shown.icon == Icon::Chevron => {
                moment.update(cx, |m, cx| m.set_color(colour, cx));
                moment.into_any_element()
            }
            _ => icon(shown.icon)
                .icon_size(IconSize::Md)
                .color(colour)
                .collapsed(shown.turned)
                .into_any_element(),
        };
        let mut row = list_item(part(&self.id, "row"), shown.words)
            .kind(RowKind::Tall)
            .role(RowRole::Button)
            .expanded(self.expanded)
            .end(end)
            .disabled(self.disabled);
        if let Some(detail) = self.detail {
            row = row.detail(detail);
        }
        if let Some(focus) = &self.focus {
            row = row.focusable(focus);
        }
        if let Some(held) = self.held {
            row = row.held(held);
        }
        if let Some(on_click) = self.on_click {
            row = row.on_click(move |event, window, cx| on_click(event, window, cx));
        }
        let details = (self.expanded && !self.details.is_empty()).then(|| {
            div().px(theme.space.row_x).child(
                well()
                    .named(part(&self.id, "details"), self.label.clone())
                    .children(self.details),
            )
        });
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(theme.space.s1)
            .child(row)
            .children(details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapsed_it_says_its_label_and_turns_its_chevron() {
        let label = SharedString::from("Details");
        let shut = shown(&label, None, false);
        assert_eq!(shut.words, label);
        assert_eq!(shut.icon, Icon::Chevron);
        assert!(shut.turned);
        let open = shown(&label, None, true);
        assert_eq!(open.words, label);
        assert_eq!(open.icon, Icon::Chevron);
        assert!(!open.turned);
    }

    #[test]
    fn with_words_for_expanded_it_says_them_with_chevron_up() {
        let (label, fewer) = (SharedString::from("Details"), "Fewer details".into());
        let shut = shown(&label, Some(&fewer), false);
        assert_eq!(
            (shut.words, shut.icon, shut.turned),
            (label, Icon::Chevron, true)
        );
        let open = shown(&"Details".into(), Some(&fewer), true);
        assert_eq!(
            (open.words, open.icon, open.turned),
            (fewer, Icon::ChevronUp, false)
        );
    }
}
