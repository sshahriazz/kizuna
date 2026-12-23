//! The quick switcher's rows as the kit draws them (docs/04 §9.9 "Quick switcher"): line rows
//! under their groups' labels, in one list box. A channel leads with its kind's glyph, a DM or
//! someone found with their face; the workspace (or "@mei", "3 people") is the detail; the
//! unread dot or the mention count at the end. Each is an option of the list box, heard as the
//! model's whole sentence; the keyboard's place is the current option.

use std::rc::Rc;

use gpui::{App, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, Styled as _};
use kizuna_client_view::search::{SwitcherModel, SwitcherRow, words};
use kizuna_ui_kit::heading::{SectionKind, section};
use kizuna_ui_kit::list_item::{ListItem, RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::IntoView;
use kizuna_ui_kit::status::inline_empty;

use crate::lead;

/// What opening row `index` does.
pub type OnChoose = Rc<dyn Fn(usize, &mut App)>;

/// Row `index`, `current` if it is the keyboard's place.
fn row(r: &SwitcherRow, index: usize, current: bool, choose: &OnChoose) -> ListItem {
    let choose = Rc::clone(choose);
    let item = list_item(("switcher-row", index), r.label.clone())
        .kind(RowKind::Line)
        .role(RowRole::Option)
        .detail(r.detail.clone())
        .unread(r.unread)
        .mentions(r.mentions)
        .current(current)
        .accessible_name(r.a11y_label.clone())
        .on_click(move |_, _, cx| choose(index, cx));
    lead::on(item, "switcher-face", index, &r.lead)
}

/// The results: each group under its label, in one list box; or the line saying nothing
/// matched. The row at `current` is kept in sight through `into_view`.
pub fn rows(
    model: &SwitcherModel,
    current: usize,
    into_view: &IntoView,
    theme: &Theme,
    choose: impl Fn(usize, &mut App) + 'static,
) -> AnyElement {
    let choose: OnChoose = Rc::new(choose);
    let mut index = 0;
    let groups: Vec<AnyElement> = model
        .groups
        .iter()
        .enumerate()
        .map(|(g, group)| {
            let rows: Vec<Div> = group
                .rows
                .iter()
                .map(|r| {
                    let item = row(r, index, index == current, &choose);
                    let item = into_view.row(index == current, item);
                    index += 1;
                    item
                })
                .collect();
            section(("switcher-group", g), group.heading)
                .kind(SectionKind::Label)
                .over_rows()
                .children(rows)
                .into_any_element()
        })
        .collect();
    let list = div()
        .id("switcher-results")
        .role(Role::ListBox)
        .aria_label(SharedString::new_static(words::SWITCHER_RESULTS))
        .flex()
        .flex_col()
        .children(groups);
    match &model.empty {
        Some(empty) => div()
            .flex()
            .flex_col()
            .child(list)
            .child(inline_empty("switcher-empty", empty.clone(), theme))
            .into_any_element(),
        None => list.into_any_element(),
    }
}
