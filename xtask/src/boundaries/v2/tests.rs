//! Each v2 ban: a probe that is refused and a clean case that passes, in
//! one file's syntax; where each rule binds. The walk over real crates is
//! in `tree_tests`.

use super::find::{Rule, findings};
use super::values::preset_size;
use super::{ALLOWED, applies, is_v2, too_long};
use crate::boundaries::source_scan::Aliases;
use crate::boundaries::source_scan::strip::strip;

/// (line, written) of `rule`'s findings in `src`, test code cut; `in_kit`
/// reads `crate::` paths as the kit's.
fn found_in(src: &str, rule: Rule, in_kit: bool) -> Vec<(usize, String)> {
    let mut file = syn::parse_file(src).unwrap();
    assert!(strip(&mut file));
    findings(&file, &Aliases::collect([&file]), in_kit)
        .into_iter()
        .filter(|f| f.rule == rule)
        .map(|f| (f.line, f.written))
        .collect()
}

fn found(src: &str, rule: Rule) -> Vec<(usize, String)> {
    found_in(src, rule, false)
}

/// The lines with a finding of `rule` in `src`, once each.
fn lines(src: &str, rule: Rule) -> Vec<usize> {
    let mut lines: Vec<usize> = found(src, rule).into_iter().map(|(l, _)| l).collect();
    lines.dedup();
    lines
}

#[test]
fn raw_sizes_are_refused() {
    let src = "use gpui::{px, rems as r};
fn f(w: Pixels) {
    div().w(px(8.));
    div().h(r(1.5)).mt(px(-1.));
    div().w(px(w.0 + 4.));
    div().w(px(w.0.max(320.)));
    div().w(px(if wide { 4. } else { 0. }));
    let v = vec![px(2. * 4.)];
    div().w(gpui::Pixels::from(8.));
}
";
    assert_eq!(lines(src, Rule::RawValue), vec![3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(found(src, Rule::RawValue)[0].1, "px(8.)");
}

#[test]
fn zero_ratios_relative_lengths_and_theme_sizes_are_fine() {
    let src = "use gpui::px;
fn f(w: f32, t: &Theme) {
    div().w(px(0.)).h(px(w)).p(px(w * 2.)).m(px(w / 2.)).gap(t.space.gap);
    div().w(relative(0.5)).h(rems(0.)).w_full().w_1_2().p_0().size_full().flex_1();
    div().rounded_full().rounded_none().border_0().shadow_none().opacity_0();
    let s = \"px(8.)\"; // px(8.) in a comment
}
#[cfg(test)]
mod tests { fn t() { div().w(px(8.)).p_2(); } }
";
    assert!(
        found(src, Rule::RawValue).is_empty(),
        "{:?}",
        found(src, Rule::RawValue)
    );
}

#[test]
fn raw_colours_are_refused_whatever_their_arguments() {
    let src = "use gpui::{Hsla, rgb};
fn f(h: f32) {
    let a = rgb(0x11_22_33);
    let b = gpui::hsla(h, 0.1, 0.2, 1.);
    let c = gpui::red();
    let d = Hsla::white();
    let e = Hsla { h: 0., s: 0., l: 0., a: 1. };
    let g = kizuna_ui_kit::theme::hsla(token);
}
";
    assert_eq!(lines(src, Rule::RawValue), vec![3, 4, 5, 6, 7, 8]);
}

#[test]
fn theme_colours_and_other_crates_rgb_are_fine() {
    let src = "use palette::rgb;
fn f(t: &Theme) { div().bg(t.colors.bg_app); let x = rgb(1); let y = red(); }
";
    assert!(found(src, Rule::RawValue).is_empty());
}

#[test]
fn raw_durations_are_refused() {
    let src = "use std::time::Duration;
fn f(t: u64) {
    Timer::after(Duration::from_millis(150));
    std::time::Duration::from_secs(2);
    Duration::from_millis(t + 50);
    Duration::new(1, 0);
}
";
    assert_eq!(lines(src, Rule::RawValue), vec![3, 4, 5, 6]);
}

#[test]
fn zero_and_theme_durations_are_fine() {
    let src = "fn f(t: &Theme, ms: u64) {
    Duration::ZERO; Duration::from_millis(0); t.motion.fast; Duration::from_millis(ms * 2);
}
";
    assert!(found(src, Rule::RawValue).is_empty());
}

#[test]
fn gpui_preset_sizes_are_raw_and_value_free_helpers_are_not() {
    for raw in [
        "p_2",
        "px_2",
        "p_px",
        "gap_x_1p5",
        "w_64",
        "h_8",
        "min_w_4",
        "m_1",
        "mt_neg_2",
        "rounded_md",
        "rounded_tl_lg",
        "border_1",
        "border_x_2",
        "text_sm",
        "text_xl",
        "shadow_md",
        "opacity_50",
    ] {
        assert!(preset_size(raw), "{raw}");
    }
    for fine in [
        "flex",
        "flex_1",
        "flex_col",
        "items_center",
        "size_full",
        "w_full",
        "w_auto",
        "w_1_2",
        "p_0",
        "overflow_hidden",
        "rounded_full",
        "rounded_none",
        "border_0",
        "shadow_none",
        "text_color",
        "text_ellipsis",
        "opacity_0",
    ] {
        assert!(!preset_size(fine), "{fine}");
    }
    let src = "fn f() {\n    div().p_2().flex_col();\n    div().text_sm();\n}\n";
    assert_eq!(lines(src, Rule::RawValue), vec![2, 3]);
}

#[test]
fn animation_entry_points_are_found() {
    let src = "use gpui::{Animation, AnimationExt as _};
fn f(w: &mut Window) {
    div().with_animation(\"a\", anim, |d, t| d);
    w.request_animation_frame();
    gpui::SpringConfig::default();
}
";
    assert_eq!(lines(src, Rule::Animation), vec![1, 3, 4, 5]);
    let clean = "struct Animation; fn f() { div().with_max_width(); Animation; }\n";
    assert!(found(clean, Rule::Animation).is_empty());
}

#[test]
fn naming_the_active_identity_is_found() {
    let src = "use kizuna_ui_kit::tokens::Identity;
use kizuna_ui_kit::theme::{self, preferences};
fn f(cx: &App) {
    let p = theme::preferences(cx);
    if p.identity == Some(Identity::Sumi) {}
    p.shown_identity();
    let Preferences { identity, .. } = p;
    let q = kizuna_ui_kit::theme::Preferences { identity: None, ..p };
}
";
    assert_eq!(lines(src, Rule::Identity), vec![1, 2, 4, 5, 6, 7, 8]);
}

#[test]
fn other_identities_and_a_preferences_variable_are_fine() {
    let src = "use kizuna_contract_identity::UserId;
fn f(preferences: Preferences, cx: &mut App) {
    kizuna_ui_kit::init(preferences, cx);
    let p = preferences.density;
    let tokens = IdentityTokens::default();
}
";
    assert!(
        found(src, Rule::Identity).is_empty(),
        "{:?}",
        found(src, Rule::Identity)
    );
}

#[test]
fn another_crates_identity_beside_the_kits_glob_is_fine() {
    let src = "use kizuna_session::Intent;
use kizuna_ui_kit::prelude::*;
fn f() { let _ = Intent::Identity(IdentityIntent::Fetch); }
";
    assert!(
        found(src, Rule::Identity).is_empty(),
        "{:?}",
        found(src, Rule::Identity)
    );
}

#[test]
fn in_the_kit_crate_paths_name_the_identity() {
    let src = "use crate::tokens::Identity as Look;\nfn f(cx: &App) { super::theme::preferences(cx); Look::Sumi; }\n";
    assert_eq!(found_in(src, Rule::Identity, true).len(), 3);
    assert!(
        found_in(
            "fn f(preferences: P) { g(preferences) }\n",
            Rule::Identity,
            true
        )
        .is_empty()
    );
}

#[test]
fn cached_theme_values_are_found() {
    let src = "use std::sync::Arc;
use kizuna_ui_kit::Theme;
struct Chip { bg: Hsla, label: SharedString }
struct Row<'a> { theme: Arc<Theme>, colors: &'a kizuna_ui_kit::tokens::ColorSet<Hsla> }
enum Fill { Solid(gpui::Hsla), None }
struct Card { shadows: Vec<gpui::BoxShadow> }
";
    assert_eq!(lines(src, Rule::CachedTheme), vec![3, 4, 5, 6]);
}

#[test]
fn cached_motion_values_are_found() {
    let src = "use kizuna_ui_kit::motion::{Timing, choreography::Entrance};
struct Toast { entrance: Entrance, presence: Presence }
struct Knob { policy: kizuna_ui_kit::motion::SpringPolicy, spring: Spring }
struct Fade { timing: Option<Timing>, run: kizuna_ui_kit::motion::Transition<f32> }
enum Open { Over(kizuna_ui_kit::motion::PresencePolicy), Count(kizuna_ui_kit::motion::TransitionPolicy) }
";
    assert_eq!(lines(src, Rule::CachedTheme), vec![2, 3, 4, 5]);
    let motion = "client/ui-kit/src/motion/choreography.rs";
    assert!(
        !applies(Rule::CachedTheme, motion),
        "the motion types hold their own"
    );
    assert!(!applies(
        Rule::CachedTheme,
        "client/ui-kit/src/vendored/motion/transition.rs"
    ));
}

#[test]
fn fields_of_plain_data_and_foreign_themes_are_fine() {
    let src = "use other::Theme;
struct Chip { tone: Tone, label: SharedString, icon: Icon, theme: Theme }
fn f(c: Hsla) -> Hsla { c }
";
    assert!(found(src, Rule::CachedTheme).is_empty());
}

#[test]
fn the_press_slot_is_found() {
    let src = "impl Element for X {\n    fn a11y_synthetic_children(&mut self) {}\n}\nfn f(e: E) { e.a11y_synthetic_children(); }\n";
    assert_eq!(lines(src, Rule::A11ySlot), vec![2, 4]);
    assert!(found("fn f(e: E) { e.a11y_children(); }\n", Rule::A11ySlot).is_empty());
}

#[test]
fn kit_state_types_are_found() {
    let src =
        "use kizuna_ui_kit::press::{Press, Look};\nfn f(p: kizuna_ui_kit::press::FocusRing) {}\n";
    assert_eq!(lines(src, Rule::KitState), vec![1, 2]);
    let clean = "use gpui::Shadow as GpuShadow;\nuse my::Paint;\nfn f(p: Paint, s: GpuShadow) {}\n";
    assert!(found(clean, Rule::KitState).is_empty());
}

#[test]
fn each_rule_binds_where_it_should() {
    let feature = "features/chat/src/row.rs";
    for rule in [
        Rule::RawValue,
        Rule::Animation,
        Rule::Identity,
        Rule::CachedTheme,
        Rule::A11ySlot,
        Rule::KitState,
    ] {
        assert!(applies(rule, feature), "{rule:?}");
    }
    // The token layer spells values and names the identity.
    for file in [
        "client/ui-kit/src/tokens/generated/sizes.rs",
        "client/ui-kit/src/theme/color.rs",
        "client/ui-kit/src/fonts/mod.rs",
    ] {
        assert!(!applies(Rule::RawValue, file));
        assert!(!applies(Rule::Identity, file));
        assert!(!applies(Rule::CachedTheme, file));
    }
    let component = "client/ui-kit/src/button/mod.rs";
    assert!(applies(Rule::RawValue, component));
    assert!(applies(Rule::Identity, component));
    assert!(applies(Rule::CachedTheme, component));
    assert!(applies(Rule::A11ySlot, component));
    assert!(!applies(Rule::Animation, component));
    assert!(!applies(Rule::KitState, component));
    let paint = "client/ui-kit/src/press/paint.rs";
    assert!(!applies(Rule::CachedTheme, paint));
    assert!(!applies(Rule::A11ySlot, paint));
    assert!(applies(Rule::RawValue, paint));
    // Settings → Appearance and the Gallery may name the identity, nothing else.
    assert!(!applies(
        Rule::Identity,
        "features/settings/src/appearance.rs"
    ));
    assert!(!applies(
        Rule::Identity,
        "features/settings/src/appearance/picker.rs"
    ));
    assert!(!applies(Rule::Identity, "client/ui-gallery/src/main.rs"));
    assert!(applies(Rule::Identity, "features/settings/src/account.rs"));
    assert!(applies(Rule::RawValue, "client/ui-gallery/src/main.rs"));
}

#[test]
fn the_v2_crates_are_listed() {
    for dir in [
        "client/ui-kit",
        "client/ui-gallery",
        "apps/kizuna-desktop",
        "features/settings",
    ] {
        assert!(is_v2(dir), "{dir}");
    }
    for dir in [
        "client/core",
        "apps/kizuna",
        "features",
        "features/a/b",
        "xtask",
    ] {
        assert!(!is_v2(dir), "{dir}");
    }
}

#[test]
fn files_stay_within_500_lines_but_generated_tokens() {
    assert!(!too_long("features/chat/src/row.rs", 500));
    assert!(too_long("features/chat/src/row.rs", 501));
    assert!(too_long("client/ui-kit/tests/codegen/motion.rs", 501));
    assert!(!too_long(
        "client/ui-kit/src/tokens/generated/matsuri.rs",
        628
    ));
}

#[test]
fn every_allow_list_entry_says_why() {
    for a in ALLOWED {
        assert!(
            !a.why.trim().is_empty() && !a.written.is_empty(),
            "{}",
            a.file
        );
        assert!(
            applies(a.rule, a.file),
            "{}: the rule does not bind there",
            a.file
        );
    }
}
