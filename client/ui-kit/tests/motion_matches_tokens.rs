//! The theme snapshot, part 3 (motion, docs/04 §7.2, §8.6, §8.8): durations, delays, moves,
//! easings, springs, icon motion, the burst, emoji, movement, loops, reduce motion, the rules,
//! the stepping loop and spring settling, on every theme, checked against
//! `docs/design/design-tokens.json` read directly.

mod support;

use std::time::Duration;

use gpui::px;
use kizuna_ui_kit::theme::Motion;
use serde_json::Value;

use support::{arr, design, each_theme, label, ms, named, num, pixels, str_of};

/// The shared entry if it carries `key`, else the identity's.
fn source<'a>(shared: &'a Value, own: &'a Value, key: &str) -> &'a Value {
    if shared.get(key).is_some() {
        shared
    } else {
        named(own, str_of(&shared["name"]))
    }
}

#[test]
fn durations_delays_moves_easings_and_springs_match() {
    let json = design();
    let shared = &json["shared"]["motion"];
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let own = &block["motion"];
        let motion = &built.motion;
        for token in arr(&shared["durations"]) {
            let name = str_of(&token["name"]);
            let from = source(token, &own["durations"], "in");
            let pair = motion
                .duration
                .get(name)
                .unwrap_or_else(|| panic!("{name}"));
            assert_eq!(pair.enter, ms(&from["in"]), "{name} in {at}");
            assert_eq!(pair.exit, ms(&from["exit"]), "{name} in {at}");
        }
        for token in arr(&shared["delays"]) {
            let name = str_of(&token["name"]);
            let from = source(token, &own["delays"], "value");
            assert_eq!(
                motion.delay.get(name),
                Some(&ms(&from["value"])),
                "{name} in {at}"
            );
        }
        for token in arr(&shared["moves"]) {
            let name = str_of(&token["name"]);
            let from = source(token, &own["moves"], "value");
            assert_eq!(
                motion.moves.get(name),
                Some(&pixels(&from["value"])),
                "{name} in {at}"
            );
        }
        for token in arr(&own["easings"]) {
            let name = str_of(&token["name"]);
            let easing = motion.easing.get(name).unwrap_or_else(|| panic!("{name}"));
            let want = token["cubic_bezier"].as_array().map(|c| {
                let v: Vec<f32> = c.iter().map(num).collect();
                [v[0], v[1], v[2], v[3]]
            });
            assert_eq!(easing.cubic_bezier, want, "{name} in {at}");
            assert_eq!(
                format!("{:?}", easing.svg),
                str_of(&token["svg_easing"]),
                "{name} in {at}"
            );
        }
        for token in arr(&own["springs"]) {
            let name = str_of(&token["name"]);
            let spring = motion.spring.get(name).unwrap_or_else(|| panic!("{name}"));
            let got = (spring.stiffness, spring.damping, spring.mass);
            let want = (
                num(&token["stiffness"]),
                num(&token["damping"]),
                num(&token["mass"]),
            );
            assert_eq!(got, want, "{name} in {at}");
        }
    });
}

/// The icon motion values by token name, read off the theme.
fn icon_values(motion: &Motion) -> Vec<(&'static str, f32)> {
    let icon = &motion.icon;
    let ms = |d: Duration| d.as_millis() as f32;
    vec![
        ("icon-turn", icon.turn),
        ("icon-send-alpha", icon.send_alpha),
        ("icon-nudge", f32::from(icon.nudge)),
        ("icon-dip", f32::from(icon.dip)),
        ("icon-swing", icon.swing),
        ("duration-swing", ms(icon.duration_swing)),
        ("icon-grow-from", icon.grow_from),
        ("icon-press-from", icon.press_from),
        ("icon-press-turn", icon.press_turn),
        ("icon-sway", icon.sway),
        ("duration-tint", ms(icon.duration_tint)),
        ("duration-tint-hold", ms(icon.duration_tint_hold)),
    ]
}

#[test]
fn icon_motion_the_burst_and_emoji_match() {
    let json = design();
    let shared = &json["shared"]["motion"];
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let own = &block["motion"];
        let values = icon_values(&built.motion);
        assert_eq!(
            values.len(),
            arr(&shared["icon"]).len(),
            "every icon value is checked"
        );
        for (name, value) in values {
            let token = named(&shared["icon"], name);
            let from = source(token, &own["icon"], "value");
            assert_eq!(value, num(&from["value"]), "{name} in {at}");
        }
        let burst = &built.motion.burst;
        let want = &own["burst"];
        let pair = |v: &Value| [num(&v[0]), num(&v[1])];
        assert_eq!(burst.dots as f32, num(&want["dots"]), "{at}");
        assert_eq!(burst.radius, pair(&want["radius_px"]).map(px), "{at}");
        assert_eq!(burst.scale, pair(&want["scale"]), "{at}");
        assert_eq!(burst.alpha, pair(&want["alpha"]), "{at}");
        assert_eq!(
            burst.emoji_from_scale,
            num(&want["emoji_from_scale"]),
            "{at}"
        );
        assert_eq!(burst.emoji_max, pixels(&want["emoji_max_px"]), "{at}");
        let emoji = &built.motion.emoji;
        let value = |name| &named(&shared["emoji"], name)["value"];
        assert_eq!(emoji.fps, num(value("emoji-fps")));
        assert_eq!(emoji.max_playing as f32, num(value("emoji-max-playing")));
        assert_eq!(emoji.hover_max, ms(value("emoji-hover-max")));
        assert_eq!(emoji.ask_max, ms(value("emoji-ask-max")));
    });
}

#[test]
fn movement_loops_reduce_motion_and_rules_match() {
    let json = design();
    let shared = &json["shared"]["motion"];
    each_theme(|_, _, _, built| {
        let motion = &built.motion;
        let row = |what: &str| support::named_by(&shared["movement"], "what", what);
        let movement = &motion.movement;
        assert_eq!(
            movement.menu_popover_picker,
            pixels(&row("menu-popover-picker")["px"])
        );
        assert_eq!(
            movement.quick_switcher,
            pixels(&row("quick-switcher")["px"])
        );
        assert_eq!(movement.dialog, pixels(&row("dialog")["px"]));
        assert_eq!(
            movement.connection_banner_max,
            pixels(&row("connection-banner")["max_px"])
        );

        let loops = &motion.loops;
        for (built, name) in [
            (loops.typing_dots, "typing-dots"),
            (loops.skeleton, "skeleton"),
            (loops.spinner, "spinner"),
        ] {
            let want = named(&shared["loops"], name);
            let range = want.get("opacity").or_else(|| want.get("alpha"));
            assert_eq!(
                built.opacity,
                range.map(|r| [num(&r[0]), num(&r[1])]),
                "{name}"
            );
            let stagger = want.get("stagger_ms").map_or(Duration::ZERO, ms);
            assert_eq!(built.stagger, stagger, "{name}");
            assert_eq!(built.max_fps as f32, num(&want["max_fps"]), "{name}");
            let svg = built.svg_easing.map(|e| format!("{e:?}"));
            assert_eq!(svg.as_deref(), want.get("svg_easing").map(str_of), "{name}");
            assert_eq!(
                built.reduced_opacity,
                want["reduced"].get("opacity").map(num),
                "{name}"
            );
        }

        let held = arr(&shared["reduce_motion"]["rules"])
            .iter()
            .find_map(|r| r.get("hold_ms"));
        assert_eq!(motion.reduce.tint_hold, ms(held.expect("a held tint")));

        let rules = &shared["rules"];
        assert_eq!(motion.rules.max_move, pixels(&rules["max_move_px"]));
        assert_eq!(
            motion.rules.icon_max_move,
            pixels(&rules["icon_max_move_px"])
        );
        assert_eq!(motion.rules.badge_debounce, ms(&rules["badge_debounce_ms"]));
        assert_eq!(
            motion.rules.arrival_tint_quiet,
            ms(&rules["arrival_tint_quiet_ms"])
        );

        let step = &json["shared"]["variants"]["step"];
        assert_eq!(motion.step.lit, num(&step["lit"]));
        assert_eq!(motion.step.rest, num(&step["rest"]));
        assert_eq!(motion.step.steps as f32, num(&step["steps"]));

        let epsilon = &shared["spring_epsilon"];
        assert_eq!(motion.spring_epsilon.size, pixels(&epsilon["size_px"]));
        assert_eq!(motion.spring_epsilon.offset, pixels(&epsilon["offset_px"]));
        assert_eq!(motion.spring_epsilon.opacity, num(&epsilon["opacity"]));
        assert!(!motion.snap_springs);
    });
}

#[test]
fn the_budget_matches_and_zeroing_leaves_it() {
    let json = design();
    let budget = &json["shared"]["motion"]["budget"];
    each_theme(|_, _, _, built| {
        let b = &built.motion.budget;
        let classes = [
            ("gpu", b.gpu),
            ("leaf", b.leaf),
            ("row", b.row),
            ("region", b.region),
            ("pane", b.pane),
            ("frame", b.frame),
        ];
        assert_eq!(classes.len(), arr(budget).len(), "every class is checked");
        for (class, built) in classes {
            let want = support::named_by(budget, "class", class);
            assert_eq!(built.cpu, ms(&want["cpu_ms"]), "{class}");
            let at_once = want.get("at_once").and_then(Value::as_u64);
            assert_eq!(built.at_once.map(u64::from), at_once, "{class}");
        }
        let caps = &support::named_by(budget, "class", "gpu")["max_fps"];
        assert_eq!(b.gpu_pulse_max_fps as f32, num(&caps["pulse"]));
        assert_eq!(b.gpu_spin_max_fps as f32, num(&caps["spin"]));
        assert_eq!(b.gpu_pulse_max_fps, built.motion.loops.skeleton.max_fps);
        assert_eq!(b.gpu_spin_max_fps, built.motion.loops.spinner.max_fps);
        assert_eq!(built.motion.zeroed().budget, *b, "a budget is not a wait");
    });
}
