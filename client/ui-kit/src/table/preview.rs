//! The data table's Gallery page: 1,000 made-up members, as workspace members will be listed
//! (S14): a person, their role, when they joined and how many messages they sent, and the
//! row's actions. Its headers sort the rows; the third row is selected.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    Styled as _, Subscription, Window, div,
};

use super::{Cell, Column, DataTable, SortDirection, TableEvent};
use crate::ActiveTheme as _;
use crate::avatar::Person;
use crate::calendar::{Day, date_locale};
use crate::registry::{Component, Scope, Status};

/// Members in the preview.
const MEMBERS: usize = 1_000;
const FIRST: [&str; 20] = [
    "Ana", "Bruno", "Chiara", "Dmitri", "Emi", "Farah", "Goran", "Hana", "Ines", "Jonas", "Kenji",
    "Lena", "Mateo", "Nadia", "Omar", "Priya", "Quinn", "Rosa", "Sven", "Yuki",
];
const LAST: [&str; 50] = [
    "Abe",
    "Baker",
    "Costa",
    "Dahl",
    "Eriksen",
    "Fischer",
    "Garcia",
    "Haddad",
    "Ito",
    "Jensen",
    "Kato",
    "Lima",
    "Moreau",
    "Nakamura",
    "Okafor",
    "Petrov",
    "Quist",
    "Rossi",
    "Sato",
    "Tanaka",
    "Ueda",
    "Varga",
    "Weber",
    "Xu",
    "Yilmaz",
    "Zhang",
    "Alves",
    "Berg",
    "Cruz",
    "Dubois",
    "Engel",
    "Ferreira",
    "Gruber",
    "Hoffman",
    "Iqbal",
    "Juarez",
    "Kowalski",
    "Lindqvist",
    "Mori",
    "Novak",
    "Ortiz",
    "Park",
    "Ramos",
    "Schmidt",
    "Takahashi",
    "Udo",
    "Vogel",
    "Wong",
    "Yamada",
    "Zeller",
];
const ROLES: [&str; 6] = ["Member", "Member", "Moderator", "Member", "Admin", "Guest"];

/// One made-up member.
struct Member {
    person: Person,
    role: &'static str,
    joined: Day,
    messages: usize,
}

fn member(i: usize) -> Member {
    let first = FIRST[i % FIRST.len()];
    let last = LAST[(i / FIRST.len()) % LAST.len()];
    let days = i64::try_from(i * 37 % 1_800).unwrap_or(0);
    Member {
        person: Person::new(&format!("member-{i}"), format!("{first} {last}")),
        role: ROLES[i * 7 % ROLES.len()],
        // From 1 January 2022 (day 18,993), a few years of joins.
        joined: Day::from_days(18_993 + days),
        messages: i * 7_919 % 5_000,
    }
}

fn columns() -> Vec<Column> {
    vec![
        Column::new("Name").width(14.).grow().sortable(),
        Column::new("Role").width(8.).sortable(),
        Column::new("Joined").width(8.).end().sortable(),
        Column::new("Messages").width(7.).end().sortable(),
        Column::new("Actions").width(4.).min_width(4.).fixed(),
    ]
}

/// The preview's members and the table showing them in their sorted order.
struct Members {
    table: Entity<DataTable>,
    _sorted: Subscription,
}

impl Members {
    fn new(cx: &mut Context<Self>) -> Self {
        let members: Rc<Vec<Member>> = Rc::new((0..MEMBERS).map(member).collect());
        let order = Rc::new(RefCell::new((0..MEMBERS).collect::<Vec<usize>>()));
        let table = cx.new(|cx| {
            let (members, order) = (Rc::clone(&members), Rc::clone(&order));
            let mut table = DataTable::new(
                "Members",
                columns(),
                MEMBERS,
                move |row, column, _, cx| {
                    let i = order.borrow().get(row).copied().unwrap_or(0);
                    cell(&members[i], column, cx)
                },
                cx,
            );
            table.set_selected(Some(2), cx);
            table
        });
        let sorted = cx.subscribe(&table, move |_, table, event: &TableEvent, cx| {
            if let TableEvent::Sorted { column, direction } = *event {
                sort(&mut order.borrow_mut(), &members, column, direction);
                table.update(cx, |t, cx| t.refresh(cx));
            }
        });
        Self {
            table,
            _sorted: sorted,
        }
    }
}

/// A member's cell in `column`.
fn cell(m: &Member, column: usize, cx: &App) -> Cell {
    let locale = date_locale(cx);
    match column {
        0 => Cell::person(&m.person),
        1 => Cell::text(m.role),
        2 => Cell::number(locale.numeric(m.joined)).spoken(locale.long(m.joined)),
        3 => Cell::number(m.messages.to_string()),
        _ => Cell::actions(format!("Actions for {}", m.person.name())),
    }
}

/// Puts `order` in `column`'s order, running `direction`.
fn sort(order: &mut [usize], members: &[Member], column: usize, direction: SortDirection) {
    order.sort_by(|&a, &b| {
        let (a, b) = (&members[a], &members[b]);
        let by = match column {
            0 => a.person.name().cmp(b.person.name()),
            1 => a.role.cmp(b.role),
            2 => a.joined.to_days().cmp(&b.joined.to_days()),
            _ => a.messages.cmp(&b.messages),
        };
        match direction {
            SortDirection::Ascending => by,
            SortDirection::Descending => by.reverse(),
        }
    });
}

impl Component for DataTable {
    const NAME: &'static str = "Data table";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Rows of data under column headers (docs/04 §9.4), drawn \
        only where they are on screen, rows and columns both, so 100,000 rows scroll within the \
        frame budget. One Tab stop with a grid cursor: arrows, Home, End, Page Up, Page Down, \
        Ctrl+Home and Ctrl+End. Headers sort (and say so); columns resize by dragging their \
        edge or with ⌥← and ⌥→; every cell is named for screen readers.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let members = window.use_keyed_state("data-table-preview", cx, |_, cx| Members::new(cx));
        let table = members.read(cx).table.clone();
        let theme = Arc::clone(cx.theme());
        div()
            .w_full()
            .h(theme.layout.panel)
            .rounded(theme.radius.md)
            .border(theme.line.edge)
            .border_color(theme.colors.border_subtle)
            .overflow_hidden()
            .child(table)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_made_up_once_each_and_sort_both_ways() {
        let members: Vec<Member> = (0..MEMBERS).map(member).collect();
        let mut names: Vec<_> = members.iter().map(|m| m.person.name().clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), MEMBERS, "every name is different");
        let mut order: Vec<usize> = (0..MEMBERS).collect();
        sort(&mut order, &members, 3, SortDirection::Descending);
        let counts: Vec<usize> = order.iter().map(|&i| members[i].messages).collect();
        assert!(counts.windows(2).all(|w| w[0] >= w[1]));
        sort(&mut order, &members, 0, SortDirection::Ascending);
        assert!(
            order
                .windows(2)
                .all(|w| { members[w[0]].person.name() <= members[w[1]].person.name() })
        );
    }
}
