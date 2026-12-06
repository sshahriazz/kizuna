//! Personal sidebar sections (slice 5.5; docs/design/workspace-kinds.md
//! §4): how [`SectionChange`]s apply to `LayoutState.sections`, the same
//! in the apps and on the server ([`apply_sections`]).
//!
//! The sections are one list for every workspace; each workspace's keep
//! their relative order, its Starred first. Changes apply in order; one
//! naming a section that is gone (another device removed it) changes
//! nothing, so two devices' changes both count.

pub use super::generated::section_change::Change;
pub use super::generated::{
    MoveSection, PlaceChannel, RenameSection, SectionChange, SidebarSection,
};

/// The longest section name, in characters.
pub const SECTION_NAME_MAX: usize = 50;
/// The most sections a person makes in one workspace (besides Starred).
pub const SECTIONS_MAX: usize = 50;
/// The most sections a person has in every workspace together.
pub const SECTIONS_TOTAL_MAX: usize = 500;
/// The most channels in one section.
pub const SECTION_CHANNELS_MAX: usize = 250;
/// The most changes one patch makes.
pub const SECTION_CHANGES_MAX: usize = 50;

pub const BAD_SECTION_NAME: &str = "Section names are 1 to 50 characters.";
pub const TOO_MANY_SECTIONS: &str = "You have as many sections as you can make here.";
pub const SECTION_FULL: &str = "That section is full.";
pub const BAD_SECTION: &str = "That section change can't be saved.";

fn is_id(b: &[u8]) -> bool {
    b.len() == 16
}

/// A name as kept (trimmed), if it is one.
fn name_of(raw: &str) -> Option<String> {
    let name = raw.trim();
    let chars = name.chars().count();
    ((1..=SECTION_NAME_MAX).contains(&chars) && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

/// What is wrong with `change`, before anything applies.
fn checked(change: &SectionChange) -> Result<(), &'static str> {
    let ok = match &change.change {
        None => false,
        Some(Change::Add(s)) => {
            name_of(&s.name).ok_or(BAD_SECTION_NAME)?;
            is_id(&s.id) && is_id(&s.workspace_id) && s.id != s.workspace_id
        }
        Some(Change::Rename(r)) => {
            name_of(&r.name).ok_or(BAD_SECTION_NAME)?;
            is_id(&r.id)
        }
        Some(Change::Remove(id)) => is_id(id),
        Some(Change::Move(m)) => is_id(&m.id),
        Some(Change::Place(p)) => {
            is_id(&p.workspace_id)
                && is_id(&p.channel_id)
                && (p.section_id.is_empty() || is_id(&p.section_id))
        }
    };
    if ok { Ok(()) } else { Err(BAD_SECTION) }
}

/// The indices of `workspace`'s sections, in order.
fn slots(sections: &[SidebarSection], workspace: &[u8]) -> Vec<usize> {
    (0..sections.len())
        .filter(|&i| sections[i].workspace_id == workspace)
        .collect()
}

/// Applies `change` to `sections`.
fn apply(sections: &mut Vec<SidebarSection>, change: &Change) -> Result<(), &'static str> {
    match change {
        Change::Add(s) => {
            if sections.iter().any(|x| x.id == s.id) {
                return Ok(());
            }
            let mine = sections
                .iter()
                .filter(|x| x.workspace_id == s.workspace_id && !x.starred)
                .count();
            if mine >= SECTIONS_MAX || sections.len() >= SECTIONS_TOTAL_MAX {
                return Err(TOO_MANY_SECTIONS);
            }
            sections.push(SidebarSection {
                id: s.id.clone(),
                workspace_id: s.workspace_id.clone(),
                name: name_of(&s.name).unwrap_or_default(),
                starred: false,
                channel_ids: Vec::new(),
            });
        }
        Change::Rename(r) => {
            if let Some(s) = sections.iter_mut().find(|s| s.id == r.id && !s.starred) {
                s.name = name_of(&r.name).unwrap_or_default();
            }
        }
        Change::Remove(id) => sections.retain(|s| &s.id != id),
        Change::Move(m) => {
            let Some(at) = sections.iter().position(|s| s.id == m.id && !s.starred) else {
                return Ok(());
            };
            let workspace = sections[at].workspace_id.clone();
            let slots = slots(sections, &workspace);
            let mut mine: Vec<SidebarSection> =
                slots.iter().map(|&i| sections[i].clone()).collect();
            let from = mine.iter().position(|s| s.id == m.id).unwrap_or_default();
            let moved = mine.remove(from);
            let starred = usize::from(mine.first().is_some_and(|s| s.starred));
            let to = usize::try_from(m.position)
                .unwrap_or(usize::MAX)
                .saturating_add(starred)
                .min(mine.len());
            mine.insert(to, moved);
            for (slot, s) in slots.into_iter().zip(mine) {
                sections[slot] = s;
            }
        }
        Change::Place(p) => place(sections, p)?,
    }
    Ok(())
}

/// Puts `p.channel_id` where `p` says, taking it out of the workspace's
/// other sections; nothing when the section named is gone.
fn place(sections: &mut Vec<SidebarSection>, p: &PlaceChannel) -> Result<(), &'static str> {
    let ws = &p.workspace_id;
    let target = if p.starred {
        Some(ws.clone())
    } else if p.section_id.is_empty() {
        None
    } else if sections
        .iter()
        .any(|s| s.id == p.section_id && &s.workspace_id == ws && !s.starred)
    {
        Some(p.section_id.clone())
    } else {
        return Ok(());
    };
    for s in sections.iter_mut().filter(|s| &s.workspace_id == ws) {
        s.channel_ids.retain(|c| c != &p.channel_id);
    }
    let Some(target) = target else {
        return Ok(());
    };
    if p.starred && !sections.iter().any(|s| s.id == target) {
        if sections.len() >= SECTIONS_TOTAL_MAX {
            return Err(TOO_MANY_SECTIONS);
        }
        let first = slots(sections, ws)
            .first()
            .copied()
            .unwrap_or(sections.len());
        sections.insert(
            first,
            SidebarSection {
                id: ws.clone(),
                workspace_id: ws.clone(),
                name: String::new(),
                starred: true,
                channel_ids: Vec::new(),
            },
        );
    }
    let Some(s) = sections.iter_mut().find(|s| s.id == target) else {
        return Ok(());
    };
    if s.channel_ids.len() >= SECTION_CHANNELS_MAX {
        return Err(SECTION_FULL);
    }
    let at = usize::try_from(p.position)
        .unwrap_or(usize::MAX)
        .min(s.channel_ids.len());
    s.channel_ids.insert(at, p.channel_id.clone());
    Ok(())
}

/// Applies `changes` in order to `sections`; an empty Starred section is
/// dropped. Whether anything changed.
///
/// # Errors
/// What is wrong with a change (a bad name or id, too many sections or
/// channels, too many changes); `sections` is then unchanged.
pub fn apply_sections(
    sections: &mut Vec<SidebarSection>,
    changes: &[SectionChange],
) -> Result<bool, &'static str> {
    if changes.len() > SECTION_CHANGES_MAX {
        return Err(BAD_SECTION);
    }
    changes.iter().try_for_each(checked)?;
    let mut next = sections.clone();
    for change in changes.iter().filter_map(|c| c.change.as_ref()) {
        apply(&mut next, change)?;
    }
    next.retain(|s| !s.starred || !s.channel_ids.is_empty());
    let changed = next != *sections;
    *sections = next;
    Ok(changed)
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
