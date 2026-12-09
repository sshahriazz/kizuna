//! Switching identity (or theme, density, font size) redraws once, and the same view code
//! draws the new identity: the view below reads only tokens through `cx.theme()` and never
//! learns which identity is active. Runs in a headless GPUI test window.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Context, Hsla, IntoElement, ParentElement as _, Pixels, Render, Styled as _, TestAppContext,
    Window, div,
};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity, Variant};
use kizuna_ui_kit::{ActiveTheme as _, Theme, TypographyExt as _};

/// What a frame read from the theme.
#[derive(Debug, Clone, PartialEq)]
struct Read {
    background: Hsla,
    header: Pixels,
    row: Pixels,
    family: String,
}

/// A pane drawn from tokens only, recording what each render read.
struct Pane {
    frames: Rc<RefCell<Vec<Read>>>,
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        self.frames.borrow_mut().push(Read {
            background: theme.colors.bg_app,
            header: theme.layout.header,
            row: theme.size.row_nav,
            family: theme.text.body.family.to_string(),
        });
        div()
            .bg(theme.colors.bg_app)
            .p(theme.space.s4)
            .child(
                div()
                    .h(theme.layout.header)
                    .type_style(&theme.text.title)
                    .text_color(theme.colors.text_primary)
                    .child("general"),
            )
            .child(
                div()
                    .h(theme.size.row_nav)
                    .type_style(theme.message_text())
                    .child("hello"),
            )
    }
}

fn expected(identity: Identity, density: Density) -> Read {
    let theme = Theme::new(identity, Variant::Light, density, 1.0);
    Read {
        background: theme.colors.bg_app,
        header: theme.layout.header,
        row: theme.size.row_nav,
        family: theme.text.body.family.to_string(),
    }
}

#[gpui::test]
fn each_change_is_one_redraw_of_the_same_view(cx: &mut TestAppContext) {
    let light = Preferences {
        mode: Mode::Light,
        contrast: Contrast::Standard,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let pane_frames = frames.clone();
    let _window = cx.add_window(move |_, _| Pane {
        frames: pane_frames,
    });
    cx.run_until_parked();
    let drawn = frames.borrow().len();
    assert!(drawn >= 1, "the window drew");
    assert_eq!(
        frames.borrow().last(),
        Some(&expected(Identity::Matsuri, Density::Comfortable))
    );

    let mut seen = drawn;
    let mut step = |change: &dyn Fn(&mut gpui::App), want: Option<Read>| {
        cx.update(change);
        cx.run_until_parked();
        let now = frames.borrow().len();
        match want {
            Some(want) => {
                assert_eq!(now, seen + 1, "one redraw");
                assert_eq!(frames.borrow().last(), Some(&want));
            }
            None => assert_eq!(now, seen, "nothing changed, so nothing redraws"),
        }
        seen = now;
    };

    for identity in [Identity::Sumi, Identity::Washi, Identity::Matsuri] {
        let prefs = Preferences {
            identity: Some(identity),
            ..light
        };
        step(
            &|cx| theme::set_preferences(prefs, cx),
            Some(expected(identity, Density::Comfortable)),
        );
    }
    let compact = Preferences {
        identity: Some(Identity::Matsuri),
        density: Density::Compact,
        ..light
    };
    step(
        &|cx| theme::set_preferences(compact, cx),
        Some(expected(Identity::Matsuri, Density::Compact)),
    );
    // The same preferences again, or an OS change an explicit mode overrides: no redraw.
    step(&|cx| theme::set_preferences(compact, cx), None);
    step(
        &|cx| theme::set_system_appearance(gpui::WindowAppearance::Dark, cx),
        None,
    );
    // The font size and zeroed motion are theme changes too (not to what this pane reads):
    // one redraw each.
    let same = expected(Identity::Matsuri, Density::Compact);
    step(&|cx| theme::set_text_scale(1.2, cx), Some(same.clone()));
    step(&|cx| theme::set_motion_zeroed(true, cx), Some(same));
}

#[gpui::test]
fn zeroed_motion_reaches_the_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        theme::set_motion_zeroed(true, cx);
        let motion = &cx.theme().motion;
        assert!(motion.snap_springs);
        assert_eq!(motion.emoji.fps, 0.0, "the emoji clock stops every play");
        assert!(motion.loops.typing_dots.stagger.is_zero());
        assert!(motion.reduce.tint_hold.is_zero());
        assert!(motion.rules.badge_debounce.is_zero());
        assert!(
            motion
                .duration
                .fields()
                .iter()
                .all(|d| d.enter.is_zero() && d.exit.is_zero())
        );
        theme::set_text_scale(9.0, cx);
        assert_eq!(theme::text_scale(cx), kizuna_ui_kit::tokens::TEXT_SCALE[1]);
        theme::set_text_scale(f32::NAN, cx);
        assert_eq!(theme::text_scale(cx), 1.0, "not a number: 100 %");
        assert_eq!(cx.theme().text_scale(), 1.0);
    });
}

#[gpui::test]
fn the_theme_is_shared_not_copied(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        let held = std::sync::Arc::clone(cx.theme());
        theme::set_preferences(Preferences::default(), cx);
        assert!(
            std::sync::Arc::ptr_eq(&held, cx.theme()),
            "no change keeps the same theme"
        );
        let washi = Preferences {
            identity: Some(Identity::Washi),
            ..Preferences::default()
        };
        theme::set_preferences(washi, cx);
        assert!(
            !std::sync::Arc::ptr_eq(&held, cx.theme()),
            "a change is a new theme"
        );
    });
}
