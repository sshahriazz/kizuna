//! Contrast of what each registered component draws (T2, docs/04 §2.3), in every identity and
//! theme, in a headless window: text 4.5:1 and UI parts 3:1, or 7:1 and 4.5:1 in high contrast.
//!
//! Text colours never reach a headless frame (no text system), so each component declares the
//! pairs it draws (`support/pairs.rs`, which says why and how). The test checks that each
//! declared pair is one the tokens promise and measures at least its minimum from the live
//! theme, and that every fill and edge the preview really paints (read from the frame's quads)
//! is a surface or shape it declared.

mod support;

use gpui::TestAppContext;
use kizuna_ui_gallery::Page;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::contrast::{Kind, composite, ratio};
use kizuna_ui_kit::registry::COMPONENTS;
use kizuna_ui_kit::tokens::{ColorSet, Hex, Identity, Variant};
use support::pairs::{self, DECLARED, EXEMPT, Pair};
use support::report::Report;
use support::scene::{self, Rect};

#[test]
fn every_registered_component_declares_its_colour_pairs() {
    let mut failures: Vec<String> = COMPONENTS
        .iter()
        .filter(|entry| pairs::of(entry.name).is_none())
        .map(|entry| {
            format!(
                "{}: declare the colour pairs it draws in tests/support/pairs.rs",
                entry.name
            )
        })
        .collect();
    failures.extend(
        DECLARED
            .iter()
            .filter(|(name, _)| COMPONENTS.iter().all(|entry| entry.name != *name))
            .map(|(name, _)| format!("{name}: declared, but not a registered component")),
    );
    support::assert_none("declared pairs", &failures);
}

#[gpui::test]
fn previews_draw_only_declared_pairs_and_each_meets_its_minimum(cx: &mut TestAppContext) {
    let (gallery, vcx) = support::open(cx);
    let report = Report::read();
    let mut failures = Vec::new();
    for (index, entry) in COMPONENTS.iter().enumerate() {
        // A component without pairs fails the test above.
        let Some(declared) = pairs::of(entry.name) else {
            continue;
        };
        support::show(&gallery, vcx, Page::Component(index));
        let frame = support::preview_selector(entry);
        for (identity, variant) in support::appearances() {
            support::set(vcx, identity, variant);
            let at = format!("{} in {} {}", entry.name, identity.name(), variant.id());
            let colors = vcx.update(|_, cx| cx.theme().colors.map(|c| scene::hex(*c)));
            let mut allowed = Vec::new();
            for pair in declared {
                match measure(pair, &colors, variant) {
                    Ok((bg, shown)) => {
                        allowed.push(bg);
                        if pair.kind != Some(Kind::Text) {
                            allowed.push(shown);
                        }
                    }
                    Err(failure) => failures.push(format!("{at}: {failure}")),
                }
                if let Some(failure) = promised(&report, identity, variant, pair) {
                    failures.push(format!("{at}: {failure}"));
                }
            }
            let Some(bounds) = vcx.debug_bounds(frame) else {
                failures.push(format!("{at}: the preview isn't drawn"));
                continue;
            };
            let (quads, scale) =
                vcx.update(|window, _| (window.painted_quads(), window.scale_factor()));
            let painted_all = scene::painted(&quads, Rect::of_logical(bounds, scale));
            if painted_all.is_empty() {
                failures.push(format!(
                    "{at}: paints no fill or edge, so nothing was checked"
                ));
            }
            for painted in painted_all {
                if !allowed.iter().any(|a| scene::close(*a, painted.colour)) {
                    failures.push(format!(
                        "{at}: paints {} {} ({}) at {}, which none of its declared pairs covers",
                        if painted.edge { "an edge" } else { "a fill" },
                        scene::show(painted.colour),
                        scene::names(&colors, &painted).join(" or "),
                        painted.at
                    ));
                }
            }
        }
    }
    support::assert_none("drawn contrast", &failures);
}

/// The pair's background and its foreground as shown on it, if the pair reaches its minimum.
fn measure(pair: &Pair, colors: &ColorSet<Hex>, variant: Variant) -> Result<(Hex, Hex), String> {
    let bg = scene::stack(colors, pair.bg)
        .ok_or_else(|| format!("{} is not a stack of colour tokens", pair.bg))?;
    let fg = *colors
        .get(pair.fg)
        .ok_or_else(|| format!("{} is not a colour token", pair.fg))?;
    let shown = composite(fg, bg);
    if let Some(kind) = pair.kind
        && !EXEMPT.contains(&pair.fg)
    {
        let (measured, minimum) = (ratio(shown, bg), kind.minimum(variant));
        if measured < minimum {
            return Err(format!(
                "{} on {} measures {measured:.2}:1, under the {minimum}:1 {kind:?} needs",
                pair.fg, pair.bg
            ));
        }
    }
    Ok((bg, shown))
}

/// Why the tokens don't promise `pair`, if they don't.
fn promised(report: &Report, identity: Identity, variant: Variant, pair: &Pair) -> Option<String> {
    let checked = pair.kind.is_none()
        || EXEMPT.contains(&pair.fg)
        || report.has(identity, variant, pair.fg, pair.bg);
    (!checked).then(|| {
        format!(
            "{} on {} is not a pair the tokens check (docs/design/contrast-report.txt): draw a \
             checked pair, or add it to palette.py's checks",
            pair.fg, pair.bg
        )
    })
}
