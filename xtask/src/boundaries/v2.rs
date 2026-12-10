//! The v2 UI bans (docs/CLIENT-WORK.md V1.8): what the v2 UI crates
//! ([`V2_CRATES`]) may not spell. Rules 1, 2 and 4–7 read the code each
//! crate ships (its module tree, test code cut, as [`super::source_scan`]
//! walks it; integration tests, benches and examples are not shipped);
//! rule 3 counts the lines of every `.rs` file in the crate's directory.
//!
//! 1. **No raw sizes, colours or durations** outside the kit's token layer
//!    ([`TOKEN_LAYER`]): a screen reads `cx.theme()`, whose values come from
//!    the tokens. Refused:
//!    - a colour built at all: `rgb(..)`, `rgba(..)`, `hsla(..)` (GPUI's or
//!      the kit's `theme::hsla`), whatever their arguments; `Hsla { .. }` and
//!      `Rgba { .. }` literals; GPUI's named colours (`gpui::red()`,
//!      `Hsla::white()`, `transparent_black()`…);
//!    - a size or duration from a raw number: `px(..)`, `rems(..)`,
//!      `Pixels(..)`, `Rems(..)`, `Pixels::from(..)`, `Rems::from(..)` and
//!      `Duration::{new, from_secs, from_millis, ..}(..)` whose argument is a
//!      non-zero constant (`8.`, `-1.`, `2. * 4.`), adds or subtracts one
//!      (`w + 4.`), bounds at one (`w.max(320.)`, `f32::min(w, 640.)`), or
//!      yields one from a branch (`if a { 4. } else { 8. }`);
//!    - GPUI's preset sizes ([`values::preset_size`]): `p_2()`, `gap_x_1p5()`,
//!      `w_64()`, `rounded_md()`, `border_1()`, `text_sm()`, `shadow_lg()`…
//!
//!    Allowed: **zero** (`px(0.)`, `p_0()`, `Duration::from_millis(0)`: no
//!    size, the same as `Pixels::ZERO`); a constant that **multiplies or
//!    divides** a theme value (`gap * 2.`, `w / 2.`: a ratio, layout
//!    math); **relative** lengths (`relative(0.5)`, `w_full()`, `w_1_2()`);
//!    `rounded_none`/`rounded_full`, `border_0`, `shadow_none`. One is not
//!    special: a 1 px hairline is a line token. Known limits: a number laundered
//!    through a `const` or variable (`px(ROW)`), `.into()` on a literal and
//!    `.opacity(..)` are not followed; review catches those.
//! 2. **No animation outside the kit**: `with_animation`, `with_animations`,
//!    `with_spring`, `request_animation_frame`, and GPUI's `Animation`,
//!    `AnimationExt`, `AnimationElement`, `SpringAnimation`, `SpringConfig`.
//!    Motion lives in the kit (docs/CLIENT-WORK.md, design rules).
//! 3. **Files of at most [`MAX_LINES`] lines**, every `.rs` file of a v2
//!    crate (tests included); the one exception is the generated token data
//!    ([`GENERATED`]).
//! 4. **No naming the active identity** outside Settings → Appearance, the
//!    Gallery ([`IDENTITY_SCREENS`]) and the token layer, so no screen can
//!    branch on it: the kit's `Identity` (any path into it, `use`s
//!    included), `theme::preferences(..)` (called or imported), `.identity`
//!    (any field of that name: v2 UI code has no other) and
//!    `Preferences { identity, .. }`, and `.shown_identity()`.
//! 5. **No cached theme values**: outside the token layer and the press
//!    core's per-render paint ([`CACHE_OK`]) no struct or enum field's type
//!    names `Hsla`, `Rgba`, `BoxShadow` (`Vec<BoxShadow>`), the kit's `Theme` (`Arc<Theme>`,
//!    `&Theme`), its resolved parts (`ToneColors`, `Motion`, `TypeStyle`,
//!    `Layout`, `Sizes`, `Space`, `IconStyle`, `Variants`), a token set
//!    (`ColorSet`, `RadiusSet`… [`find`]'s `THEME_VALUES`) or a motion value
//!    built from them (`Timing`, `TransitionPolicy`, `SpringPolicy`,
//!    `PresencePolicy`, `Entrance`). A view reads the theme when it draws, so
//!    an identity, theme or motion switch redraws it.
//! 6. **The press core owns the accessibility slot**: only
//!    [`PRESS_CORE`] may call, name or implement GPUI's
//!    `a11y_synthetic_children`.
//! 7. **A feature never spells a state**: outside the kit nothing names
//!    the kit's `Press`, `Layers`, `Paint`, `Look`, `Shadow` or `FocusRing`.
//!
//! A name a path does not explain through the crate's imports counts as the
//! kit's or GPUI's (fails closed). The only way past a ban is an entry in
//! [`ALLOWED`], reviewed, with its reason; an entry that matches nothing is
//! a problem too.

mod find;
mod values;

use std::path::Path;

use anyhow::Result;

use super::rust_files;
use super::source_scan::{Aliases, module_tree};
use super::workspace::Workspace;
pub use find::Rule;

/// The v2 UI crates, by directory under the workspace root; `dir/*` is
/// every crate directly in `dir`. Add a v2 crate here when it is created.
pub const V2_CRATES: [&str; 4] = [
    "client/ui-kit",
    "client/ui-gallery",
    "apps/kizuna-desktop",
    "features/*",
];
/// The kit: the one crate that may animate.
const KIT: &str = "client/ui-kit";
/// The kit's token layer: the token data and the code that turns it into
/// GPUI values (theme, typography, fonts).
const TOKEN_LAYER: [&str; 4] = [
    "client/ui-kit/src/tokens/",
    "client/ui-kit/src/theme/",
    "client/ui-kit/src/typography/",
    "client/ui-kit/src/fonts/",
];
/// Besides the token layer, where fields may hold theme values: the press
/// core's `Paint`, `Layers` and `Look` are built afresh each render, and
/// the motion types themselves (a policy holds its timing; a sampler's run
/// holds the timing it started with).
const CACHE_OK: [&str; 3] = [
    "client/ui-kit/src/press/paint.rs",
    "client/ui-kit/src/motion/",
    "client/ui-kit/src/vendored/motion/",
];
/// The press core: the one owner of `a11y_synthetic_children`.
const PRESS_CORE: &str = "client/ui-kit/src/press/";
/// Where screens may name the active identity: Settings → Appearance, the
/// Gallery, and the app menu's Appearance switch until Settings → Appearance
/// exists (task S17 moves it there and drops the entry).
const IDENTITY_SCREENS: [&str; 4] = [
    "features/settings/src/appearance.rs",
    "features/settings/src/appearance/",
    "client/ui-gallery/",
    "apps/kizuna-desktop/src/appearance.rs",
];
/// Generated token data: the one exception to the line limit.
const GENERATED: &str = "client/ui-kit/src/tokens/generated/";
/// The most lines a v2 source file may have.
pub const MAX_LINES: usize = 500;

/// A reviewed exception: every finding of `rule` spelled `written` in `file`.
pub struct Allowed {
    pub file: &'static str,
    pub rule: Rule,
    pub written: &'static str,
    pub why: &'static str,
}

/// The reviewed exceptions, each with its reason.
pub const ALLOWED: &[Allowed] = &[
    Allowed {
        file: "apps/kizuna-desktop/src/timing.rs",
        rule: Rule::RawValue,
        written: "Duration::from_secs(5)",
        why: "how the app behaves, not motion: when the launch screen offers a way out, \
              how long a server's health check waits",
    },
    Allowed {
        file: "apps/kizuna-desktop/src/timing.rs",
        rule: Rule::RawValue,
        written: "Duration::from_millis(200)",
        why: "how the app behaves, not motion: how often a wait on a worker thread looks \
              for its answer",
    },
];

/// Whether the crate at `dir` (relative, `/`-separated) is a v2 UI crate.
#[must_use]
pub fn is_v2(dir: &str) -> bool {
    V2_CRATES.iter().any(|c| match c.strip_suffix("/*") {
        Some(parent) => dir
            .strip_prefix(parent)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|name| !name.is_empty() && !name.contains('/')),
        None => dir == *c,
    })
}

fn under(file: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| file.starts_with(p))
}

/// Whether `rule` binds in `file` (relative to the root).
#[must_use]
pub fn applies(rule: Rule, file: &str) -> bool {
    match rule {
        Rule::RawValue => !under(file, &TOKEN_LAYER),
        Rule::CachedTheme => !under(file, &TOKEN_LAYER) && !under(file, &CACHE_OK),
        Rule::Animation | Rule::KitState => !file.starts_with(&format!("{KIT}/")),
        Rule::A11ySlot => !file.starts_with(PRESS_CORE),
        Rule::Identity => !under(file, &TOKEN_LAYER) && !under(file, &IDENTITY_SCREENS),
    }
}

/// Whether a file of `lines` lines breaks rule 3.
#[must_use]
pub fn too_long(file: &str, lines: usize) -> bool {
    lines > MAX_LINES && !file.starts_with(GENERATED)
}

fn message(rule: Rule) -> &'static str {
    match rule {
        Rule::RawValue => {
            "a raw size, colour or duration; read it from the theme (cx.theme()), \
             whose values come from the tokens"
        }
        Rule::Animation => "animation outside the kit; motion lives in kizuna-ui-kit",
        Rule::Identity => {
            "names the active identity; only Settings → Appearance, the Gallery and the \
             kit's token layer may (screens read tokens, never branch on the identity)"
        }
        Rule::CachedTheme => {
            "a field caches a theme value; read cx.theme() when drawing, so a theme or \
             identity switch redraws it"
        }
        Rule::A11ySlot => {
            "a11y_synthetic_children belongs to the kit's press core (client/ui-kit/src/press/)"
        }
        Rule::KitState => {
            "names a kit state type outside the kit; a feature composes kit components and \
             never spells a state"
        }
    }
}

/// What the v2 bans looked at.
pub struct V2Counts {
    /// The v2 crates' names.
    pub crates: Vec<String>,
    /// `.rs` files whose lines were counted.
    pub counted: usize,
    /// Shipped files scanned for rules 1, 2 and 4–7.
    pub scanned: usize,
}

/// The v2 bans over the workspace's v2 crates, with `allowed` as the
/// reviewed exceptions.
pub fn check(ws: &Workspace, allowed: &[Allowed]) -> Result<(Vec<String>, V2Counts)> {
    let rel = |p: &Path| {
        p.strip_prefix(&ws.root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let mut problems = Vec::new();
    let mut used = vec![false; allowed.len()];
    let mut counts = V2Counts {
        crates: Vec::new(),
        counted: 0,
        scanned: 0,
    };
    for m in ws.members.values() {
        let dir = rel(&m.dir);
        if !is_v2(&dir) {
            continue;
        }
        counts.crates.push(m.name.clone());
        for file in rust_files(&m.dir)? {
            counts.counted += 1;
            let shown = rel(&file);
            let lines = std::fs::read_to_string(&file)?.lines().count();
            if too_long(&shown, lines) {
                problems.push(format!(
                    "{shown}: {lines} lines; v2 files stay ≤ {MAX_LINES} \
                     (split it into focused modules)"
                ));
            }
        }
        let files = module_tree(m, &|p: &Path| rel(p), &mut problems);
        counts.scanned += files.len();
        let aliases = Aliases::collect(files.iter().map(|p| &p.file));
        let in_kit = dir == KIT;
        for parsed in &files {
            let shown = rel(&parsed.path);
            for f in find::findings(&parsed.file, &aliases, in_kit) {
                if !applies(f.rule, &shown) {
                    continue;
                }
                let excused = allowed
                    .iter()
                    .position(|a| a.file == shown && a.rule == f.rule && a.written == f.written);
                if let Some(i) = excused {
                    used[i] = true;
                    continue;
                }
                problems.push(format!(
                    "{shown}:{}: `{}`: {}",
                    f.line,
                    f.written,
                    message(f.rule)
                ));
            }
        }
    }
    for (a, used) in allowed.iter().zip(used) {
        if !used {
            problems.push(format!(
                "{}: the v2 allow-list entry for `{}` ({:?}, \"{}\") matches nothing; \
                 remove it from xtask/src/boundaries/v2.rs",
                a.file, a.written, a.rule, a.why
            ));
        }
    }
    Ok((problems, counts))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tree_tests;
