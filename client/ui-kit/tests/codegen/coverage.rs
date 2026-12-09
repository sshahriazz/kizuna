//! Nothing in the JSON is dropped silently: every section (a root key, `shared.<group>.<key>`,
//! `identities.*.<group>.<key>`, `preferences.<key>`) is either read by the generator or
//! skipped here with a reason. A section the JSON gains fails the generator until it is one or
//! the other; a listed section the JSON loses fails too. `note` keys are prose.

use std::collections::BTreeSet;

use serde_json::Value;

/// Sections the generator reads (into `src/tokens/generated`).
const READ: &[&str] = &[
    "version",
    "default_identity",
    "effective_default",
    "themes",
    "preferences.identity",
    "shared.color.tokens",
    "shared.type.roles",
    "shared.type.variants",
    "shared.type.scaling",
    "shared.space.tokens",
    "shared.size.tokens",
    "shared.size.presence",
    "shared.size.min_target",
    "shared.radius.tokens",
    "shared.corner.tokens",
    "shared.line.tokens",
    "shared.layout.tokens",
    "shared.layout.size_classes",
    "shared.layout.rules",
    "shared.density.tokens",
    "shared.elevation.levels",
    "shared.elevation.tokens",
    "shared.motion.durations",
    "shared.motion.delays",
    "shared.motion.easings",
    "shared.motion.springs",
    "shared.motion.icon",
    "shared.motion.moves",
    "shared.motion.emoji",
    "shared.motion.spring_epsilon",
    "shared.motion.movement",
    "shared.motion.loops",
    "shared.motion.reduce_motion",
    "shared.motion.rules",
    "shared.variants.variants",
    "shared.variants.step",
    "shared.icons.active",
    "shared.icons.marks",
    "shared.icons.mapping",
    "identities.*.status",
    "identities.*.meta.id",
    "identities.*.meta.name",
    "identities.*.meta.kanji",
    "identities.*.meta.meaning",
    "identities.*.color.tokens",
    "identities.*.type.faces",
    "identities.*.type.tokens",
    "identities.*.type.avatar_initials",
    "identities.*.type.title_fallback",
    "identities.*.radius.tokens",
    "identities.*.corner.tokens",
    "identities.*.line.tokens",
    "identities.*.density.tokens",
    "identities.*.elevation.tokens",
    "identities.*.motion.durations",
    "identities.*.motion.delays",
    "identities.*.motion.moves",
    "identities.*.motion.easings",
    "identities.*.motion.springs",
    "identities.*.motion.icon",
    "identities.*.motion.burst",
    "identities.*.variants.tokens",
    "identities.*.icons.weight",
    "identities.*.icons.mark_weight",
    "identities.*.icons.active_weight",
];

/// Sections the generator skips, and why.
const SKIPPED: &[(&str, &str)] = &[
    ("name", "the file's title"),
    (
        "owned",
        "which groups each identity gives: read from each identity's block instead",
    ),
    (
        "preferences.mode",
        "hand-written in theme/preference.rs; theme_matches_tokens checks theme_of",
    ),
    (
        "preferences.contrast",
        "hand-written in theme/preference.rs; theme_matches_tokens checks theme_of",
    ),
    (
        "preferences.density",
        "the Density enum (tokens/mod.rs); theme_matches_tokens checks its ids",
    ),
    (
        "preferences.signals",
        "prose: the OS signals System follows",
    ),
    (
        "preferences.theme_of",
        "hand-written in Preferences::variant; theme_matches_tokens checks it",
    ),
    ("shared.color.groups", "prose grouping of the colour tokens"),
    (
        "shared.color.step_roles",
        "palette.py's scale roles, design-time only",
    ),
    (
        "shared.color.people",
        "the person-hue assignment is view logic (K18 avatars)",
    ),
    (
        "shared.color.contrast",
        "tests/contrast.rs checks the minimums and pair count",
    ),
    (
        "shared.type.faces",
        "prose: the faces' jobs; each identity's faces are read",
    ),
    (
        "shared.type.figures_rule",
        "tokens.py --check holds it; each role's features are read",
    ),
    ("shared.type.minimums", "a usage rule for components (K11)"),
    (
        "shared.type.badge_max",
        "badge text formatting is view logic (K18)",
    ),
    (
        "shared.type.gutter_time",
        "carried by each identity's micro/gutter-time variant",
    ),
    (
        "shared.type.density",
        "Theme::message_text; theme_matches_tokens checks it",
    ),
    (
        "shared.layout.overlays",
        "overlay sizes and string paddings are K16's",
    ),
    (
        "shared.density.modes",
        "the Density enum (tokens/mod.rs); theme_matches_tokens checks its ids",
    ),
    (
        "shared.density.type",
        "Theme::message_text; theme_matches_tokens checks it",
    ),
    (
        "shared.density.grouping_window_minutes",
        "message grouping is view logic (client/view)",
    ),
    (
        "shared.elevation.limits",
        "design-time limits, held by tokens.py --check",
    ),
    (
        "shared.motion.budget",
        "K4's cost classes: rules for the motion module's tests, not values a screen reads",
    ),
    ("shared.icons.ships", "which SVG folders ship: K10"),
    (
        "shared.icons.library",
        "the Phosphor licence notice: xtask licences when the desktop returns",
    ),
    (
        "shared.icons.weights",
        "line units per weight: K10 draws icons",
    ),
    (
        "shared.icons.tone",
        "the duotone second tone: K10 draws icons",
    ),
    (
        "shared.icons.pivots",
        "icon pivots for micro-animations: K10",
    ),
    (
        "identities.*.meta.task",
        "the plan task that built the identity",
    ),
    ("identities.*.meta.doc", "the identity's part of docs/04"),
    ("identities.*.meta.d0_page", "the identity's design page"),
    (
        "identities.*.color.scales",
        "palette.py's inputs, design-time only",
    ),
    (
        "identities.*.color.people",
        "palette.py's inputs, design-time only",
    ),
    (
        "identities.*.color.contrast",
        "the report's totals; tests/contrast.rs re-measures every pair",
    ),
    (
        "identities.*.type.italic",
        "Face::nearest_italic resolves italics; theme_matches_tokens checks it",
    ),
    (
        "identities.*.type.numerals",
        "carried by each role's features",
    ),
    (
        "identities.*.elevation.rules",
        "already applied in each shadow's layers by tokens.py",
    ),
    (
        "identities.*.icons.status",
        "design status of the icon choice",
    ),
    (
        "identities.*.icons.second_tone",
        "the duotone second tone: K10 draws icons",
    ),
    ("identities.*.icons.line_units", "K10 draws icons"),
    ("identities.*.icons.grid", "K10 draws icons"),
    ("identities.*.icons.path", "K10 bundles the SVGs"),
    ("identities.*.icons.mark_path", "K10 bundles the SVGs"),
    ("identities.*.icons.active_path", "K10 bundles the SVGs"),
    ("identities.*.icons.line_px", "K10 draws icons"),
];

/// Panics on a section neither read nor skipped, or a listed one the JSON lacks.
pub fn check(json: &Value) {
    let found = sections(json);
    let listed: BTreeSet<&str> = READ
        .iter()
        .copied()
        .chain(SKIPPED.iter().map(|(p, _)| *p))
        .collect();
    let unknown: Vec<&String> = found
        .iter()
        .filter(|p| !listed.contains(p.as_str()))
        .collect();
    assert!(
        unknown.is_empty(),
        "JSON sections neither generated nor skipped with a reason: {unknown:?}"
    );
    let stale: Vec<&&str> = listed.iter().filter(|p| !found.contains(**p)).collect();
    assert!(
        stale.is_empty(),
        "listed sections the JSON no longer has: {stale:?}"
    );
    assert_eq!(
        listed.len(),
        READ.len() + SKIPPED.len(),
        "a section is listed twice"
    );
}

fn sections(json: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (key, value) in object(json) {
        match key.as_str() {
            "shared" => groups(value, "shared", &mut out),
            "preferences" => leaves(value, "preferences", &mut out),
            "identities" => {
                for identity in object(value).map(|(_, v)| v) {
                    groups(identity, "identities.*", &mut out);
                }
            }
            _ => leaf(key, &mut out),
        }
    }
    out
}

fn groups(value: &Value, path: &str, out: &mut BTreeSet<String>) {
    for (group, inner) in object(value) {
        let path = format!("{path}.{group}");
        if inner.is_object() {
            leaves(inner, &path, out);
        } else {
            leaf(&path, out);
        }
    }
}

fn leaves(value: &Value, path: &str, out: &mut BTreeSet<String>) {
    for (key, _) in object(value) {
        leaf(&format!("{path}.{key}"), out);
    }
}

fn leaf(path: &str, out: &mut BTreeSet<String>) {
    if !(path == "note" || path.ends_with(".note")) {
        out.insert(path.to_owned());
    }
}

fn object(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value
        .as_object()
        .unwrap_or_else(|| panic!("expected an object, found {value}"))
        .iter()
}
