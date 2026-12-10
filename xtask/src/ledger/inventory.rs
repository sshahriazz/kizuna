//! Every item of the screen inventory has a v2 phase.
//!
//! The inventory (`docs/design/screen-inventory.md`) is frozen at `ui-v1`:
//! each item and part names the v1 screen that showed it. Where each v1
//! screen lands in v2, a step of docs/CLIENT-WORK.md (`V2.1`…), is
//! `docs/design/inventory-v2.toml`; an `[[item]]` there overrides its
//! screen's phase for one item or part (a part the screen's step doesn't
//! cover). The v2 app's own screen ids join it when the app registers
//! screens (S1).
//!
//! Problems (broken data): a screen or item listed twice, one the
//! inventory doesn't have, a phase that is not a step of the plan. Listed
//! (planned work, V0.3): items with no phase yet.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

/// One item or part of the inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// `Launch screen` for an item, `› details` for a part.
    pub name: String,
    /// The v1 screen that showed it (`app.launch`).
    pub screen: String,
}

/// `docs/design/inventory-v2.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phases {
    #[serde(default)]
    pub screen: Vec<ScreenPhase>,
    #[serde(default)]
    pub item: Vec<ItemPhase>,
}

/// Where one v1 screen lands in v2.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenPhase {
    /// The v1 screen id (`app.launch`).
    pub v1: String,
    /// A step of docs/CLIENT-WORK.md; none yet: the plan has no step for it.
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default, rename = "notes")]
    _notes: String,
}

/// Where one item or part lands, unlike the rest of its screen.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPhase {
    /// The v1 screen id.
    pub v1: String,
    /// The item as the inventory writes it (`› consents`).
    pub name: String,
    /// A step of docs/CLIENT-WORK.md; none yet: the plan has no step for it.
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default, rename = "notes")]
    _notes: String,
}

/// The inventory's coverage by phase.
#[derive(Debug, Default)]
pub struct Report {
    pub items: usize,
    pub screens: usize,
    /// Items with a phase.
    pub phased: usize,
    /// Screens with items that have no phase: the screen, its first such
    /// item, and how many.
    pub unphased: Vec<(String, String, usize)>,
    pub problems: Vec<String>,
}

/// The inventory's items, from its tables (`| | Item | Shown in (`id`) | … |`).
#[must_use]
pub fn items(inventory: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for line in inventory.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let (Some(name), Some(shown)) = (cells.get(2), cells.get(3)) else {
            continue;
        };
        let Some(screen) = shown
            .split_once("(`")
            .and_then(|(_, rest)| rest.split_once("`)"))
            .map(|(id, _)| id)
        else {
            continue;
        };
        out.push(Item {
            name: name.trim_matches('*').to_owned(),
            screen: screen.to_owned(),
        });
    }
    out
}

/// The step ids of docs/CLIENT-WORK.md's tables (`V2.1`, `V4.13`…).
#[must_use]
pub fn steps(plan: &str) -> BTreeSet<String> {
    plan.lines()
        .filter_map(|line| {
            let id = line.split('|').nth(2)?.trim();
            let mut chars = id.chars();
            let ok = chars.next() == Some('V')
                && chars.next().is_some_and(|c| c.is_ascii_digit())
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '.');
            ok.then(|| id.to_owned())
        })
        .collect()
}

/// Each item's phase (its own, else its screen's); the problems and the
/// gaps.
#[must_use]
pub fn check(items: &[Item], phases: &Phases, steps: &BTreeSet<String>) -> Report {
    let screens: BTreeSet<&str> = items.iter().map(|i| i.screen.as_str()).collect();
    let known: BTreeSet<(&str, &str)> = items
        .iter()
        .map(|i| (i.screen.as_str(), i.name.as_str()))
        .collect();
    let mut report = Report {
        items: items.len(),
        screens: screens.len(),
        ..Report::default()
    };
    let mut step_ok = |who: String, phase: Option<&String>| {
        if let Some(phase) = phase
            && !steps.contains(phase)
        {
            report.problems.push(format!(
                "inventory-v2.toml: {who}: phase {phase} is not a step of docs/CLIENT-WORK.md"
            ));
        }
    };
    let mut problems = Vec::new();
    let mut by_screen: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    for s in &phases.screen {
        step_ok(format!("screen {}", s.v1), s.phase.as_ref());
        if by_screen
            .insert(s.v1.as_str(), s.phase.as_deref())
            .is_some()
        {
            problems.push(format!(
                "inventory-v2.toml: screen {} is listed twice",
                s.v1
            ));
        }
        if !screens.contains(s.v1.as_str()) {
            problems.push(format!(
                "inventory-v2.toml: screen {} is not in the screen inventory",
                s.v1
            ));
        }
    }
    let mut by_item: BTreeMap<(&str, &str), Option<&str>> = BTreeMap::new();
    for i in &phases.item {
        let who = format!("item {} {}", i.v1, i.name);
        step_ok(who.clone(), i.phase.as_ref());
        let key = (i.v1.as_str(), i.name.as_str());
        if by_item.insert(key, i.phase.as_deref()).is_some() {
            problems.push(format!("inventory-v2.toml: {who} is listed twice"));
        }
        if !known.contains(&key) {
            problems.push(format!(
                "inventory-v2.toml: {who} is not in the screen inventory"
            ));
        }
    }
    report.problems.extend(problems);
    // Screen → (its first item with no phase, how many).
    let mut gaps: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    for item in items {
        let screen = item.screen.as_str();
        let phase = match by_item.get(&(screen, item.name.as_str())) {
            Some(own) => *own,
            None => by_screen.get(screen).copied().flatten(),
        };
        if phase.is_some() {
            report.phased += 1;
        } else {
            gaps.entry(screen).or_insert((item.name.as_str(), 0)).1 += 1;
        }
    }
    report.unphased = gaps
        .into_iter()
        .map(|(screen, (first, count))| (screen.to_owned(), first.to_owned(), count))
        .collect();
    report
}
