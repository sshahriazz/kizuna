//! The bench's made-up table: 100,000 members with twelve columns, wider than the window, so
//! it scrolls both ways and only part of it is ever drawn.

use gpui::App;
use kizuna_ui_kit::avatar::Person;
use kizuna_ui_kit::table::{Cell, Column};

/// Rows in the table.
pub const ROWS: usize = 100_000;

const FIRST: [&str; 10] = [
    "Ana", "Bruno", "Chiara", "Dmitri", "Emi", "Farah", "Goran", "Hana", "Ines", "Jonas",
];
const LAST: [&str; 10] = [
    "Abe", "Baker", "Costa", "Dahl", "Eriksen", "Fischer", "Garcia", "Haddad", "Ito", "Jensen",
];
const ROLES: [&str; 4] = ["Member", "Moderator", "Admin", "Guest"];
const ZONES: [&str; 4] = [
    "Europe/Lisbon",
    "Asia/Tokyo",
    "America/Lima",
    "Africa/Lagos",
];

/// The columns: a person, words and numbers, then the row's actions.
pub fn columns() -> Vec<Column> {
    vec![
        Column::new("Name").width(14.).sortable(),
        Column::new("Role").width(8.).sortable(),
        Column::new("Joined").width(8.).end().sortable(),
        Column::new("Messages").width(7.).end().sortable(),
        Column::new("Reactions").width(7.).end(),
        Column::new("Files").width(6.).end(),
        Column::new("Threads").width(6.).end(),
        Column::new("Mentions").width(7.).end(),
        Column::new("Last seen").width(8.).end(),
        Column::new("Time zone").width(10.),
        Column::new("Status").width(8.),
        Column::new("Actions").width(4.).fixed(),
    ]
}

/// The cell of member `row` in `column`. Made on demand, as an owner of a real table would
/// read its rows.
pub fn cell(row: usize, column: usize, _: &App) -> Cell {
    let number = |n: usize| Cell::number(n.to_string());
    match column {
        0 => {
            let name = format!("{} {} {row}", FIRST[row % 10], LAST[(row / 10) % 10]);
            Cell::person(&Person::new(&format!("member-{row}"), name))
        }
        1 => Cell::text(ROLES[row % ROLES.len()]),
        2 => Cell::number(format!("{:02}/{:02}/2025", row % 28 + 1, row % 12 + 1)),
        3 => number(row * 7_919 % 5_000),
        4 => number(row * 31 % 900),
        5 => number(row % 70),
        6 => number(row * 3 % 40),
        7 => number(row * 11 % 120),
        8 => Cell::number(format!("{} days ago", row % 30 + 1)),
        9 => Cell::text(ZONES[row % ZONES.len()]),
        10 => Cell::text(if row.is_multiple_of(3) {
            "Away"
        } else {
            "Active"
        }),
        _ => Cell::actions(format!("Actions for member {row}")),
    }
}
