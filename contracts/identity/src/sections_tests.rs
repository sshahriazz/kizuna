//! [`apply_sections`]: adds, renames, moves, places, stars and two
//! devices' changes.

use super::*;

fn id(n: u8) -> Vec<u8> {
    vec![n; 16]
}

fn add(section: u8, ws: u8, name: &str) -> SectionChange {
    SectionChange {
        change: Some(Change::Add(SidebarSection {
            id: id(section),
            workspace_id: id(ws),
            name: name.into(),
            ..Default::default()
        })),
    }
}

fn place(ws: u8, channel: u8, section: Option<u8>, starred: bool, position: u32) -> SectionChange {
    SectionChange {
        change: Some(Change::Place(PlaceChannel {
            workspace_id: id(ws),
            channel_id: id(channel),
            section_id: section.map(id).unwrap_or_default(),
            starred,
            position,
        })),
    }
}

fn moved(section: u8, position: u32) -> SectionChange {
    SectionChange {
        change: Some(Change::Move(MoveSection {
            id: id(section),
            position,
        })),
    }
}

/// (name or "*" for Starred, channel ids' first bytes), in order.
fn shape(sections: &[SidebarSection], ws: u8) -> Vec<(String, Vec<u8>)> {
    sections
        .iter()
        .filter(|s| s.workspace_id == id(ws))
        .map(|s| {
            let name = if s.starred {
                "*".into()
            } else {
                s.name.clone()
            };
            (name, s.channel_ids.iter().map(|c| c[0]).collect())
        })
        .collect()
}

#[test]
fn sections_are_made_filled_and_ordered() {
    let mut s = Vec::new();
    assert_eq!(
        apply_sections(
            &mut s,
            &[
                add(10, 1, " Clients "),
                add(11, 1, "This sprint"),
                add(12, 2, "Elsewhere"),
                place(1, 50, Some(10), false, 0),
                place(1, 51, Some(10), false, 0),
                place(1, 52, Some(11), false, 9),
            ]
        ),
        Ok(true)
    );
    assert_eq!(
        shape(&s, 1),
        [
            ("Clients".to_owned(), vec![51, 50]),
            ("This sprint".to_owned(), vec![52])
        ]
    );
    // A channel moves between sections; a star puts Starred first.
    apply_sections(
        &mut s,
        &[
            place(1, 50, Some(11), false, 0),
            place(1, 53, None, true, 0),
        ],
    )
    .unwrap();
    assert_eq!(
        shape(&s, 1),
        [
            ("*".to_owned(), vec![53]),
            ("Clients".to_owned(), vec![51]),
            ("This sprint".to_owned(), vec![50, 52])
        ]
    );
    // Moving sections keeps Starred first and leaves the other workspace.
    apply_sections(&mut s, &[moved(11, 0)]).unwrap();
    assert_eq!(
        shape(&s, 1).into_iter().map(|x| x.0).collect::<Vec<_>>(),
        ["*", "This sprint", "Clients"]
    );
    assert_eq!(shape(&s, 2), [("Elsewhere".to_owned(), vec![])]);
    // Unstarring the last channel drops Starred; out of any section.
    apply_sections(
        &mut s,
        &[place(1, 53, None, false, 0), place(1, 51, None, false, 0)],
    )
    .unwrap();
    assert_eq!(
        shape(&s, 1),
        [
            ("This sprint".to_owned(), vec![50, 52]),
            ("Clients".to_owned(), vec![])
        ]
    );
    // The same again changes nothing.
    assert_eq!(apply_sections(&mut s, &[add(10, 1, "Other")]), Ok(false));
    assert_eq!(apply_sections(&mut s, &[moved(11, 0)]), Ok(false));
}

#[test]
fn two_devices_changes_both_count() {
    let mut s = Vec::new();
    apply_sections(&mut s, &[add(10, 1, "Clients"), add(11, 1, "Sprint")]).unwrap();
    // The Mac removes Clients; the PC, not knowing, puts a channel in it
    // and renames Sprint: the first is nothing, the second counts.
    apply_sections(
        &mut s,
        &[SectionChange {
            change: Some(Change::Remove(id(10))),
        }],
    )
    .unwrap();
    apply_sections(
        &mut s,
        &[
            place(1, 50, Some(10), false, 0),
            SectionChange {
                change: Some(Change::Rename(RenameSection {
                    id: id(11),
                    name: "Sprint 12".into(),
                })),
            },
        ],
    )
    .unwrap();
    assert_eq!(shape(&s, 1), [("Sprint 12".to_owned(), vec![])]);
}

#[test]
fn bad_changes_change_nothing() {
    let mut s = Vec::new();
    apply_sections(&mut s, &[add(10, 1, "Clients")]).unwrap();
    let before = s.clone();
    let long = "x".repeat(SECTION_NAME_MAX + 1);
    for (changes, why) in [
        (vec![add(11, 1, "  ")], BAD_SECTION_NAME),
        (vec![add(11, 1, &long)], BAD_SECTION_NAME),
        (vec![add(1, 1, "Taken id")], BAD_SECTION),
        (vec![SectionChange { change: None }], BAD_SECTION),
        (
            vec![
                add(11, 1, "Fine"),
                place(1, 50, Some(11), false, 0),
                add(12, 1, ""),
            ],
            BAD_SECTION_NAME,
        ),
    ] {
        assert_eq!(apply_sections(&mut s, &changes), Err(why));
        assert_eq!(s, before);
    }
    let many: Vec<SectionChange> = (0..=SECTION_CHANGES_MAX)
        .map(|i| add(u8::try_from(i % 200).unwrap_or(0) + 20, 1, "x"))
        .collect();
    assert_eq!(apply_sections(&mut s, &many), Err(BAD_SECTION));

    // At most SECTIONS_MAX in a workspace.
    let mut full = Vec::new();
    let adds: Vec<SectionChange> = (0..u8::try_from(SECTIONS_MAX).unwrap())
        .map(|i| add(i + 100, 1, "s"))
        .collect();
    apply_sections(&mut full, &adds).unwrap();
    assert_eq!(
        apply_sections(&mut full, &[add(99, 1, "one more")]),
        Err(TOO_MANY_SECTIONS)
    );
    assert_eq!(
        apply_sections(&mut full, &[add(99, 2, "elsewhere")]),
        Ok(true)
    );
}
