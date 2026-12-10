//! The Gallery in a headless GPUI window (no real window opens): every page draws in every
//! identity, theme and density; a switch is one redraw; the switches and the sidebar do what
//! they say; every registered component has a page with its preview.

use gpui::{Entity, Modifiers, Pixels, SharedString, TestAppContext, VisualTestContext};
use kizuna_ui_gallery::{Gallery, Page, TEXT_SIZES, ThemeChoice, control_id};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::registry::COMPONENTS;
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity, Variant};

fn open(cx: &mut TestAppContext) -> (Entity<Gallery>, &mut VisualTestContext) {
    cx.update(kizuna_ui_gallery::init);
    let (gallery, vcx) = cx.add_window_view(Gallery::new);
    vcx.run_until_parked();
    (gallery, vcx)
}

/// A debug selector for `id` (GPUI's test lookups take `&'static str`).
fn selector(id: impl Into<SharedString>) -> &'static str {
    Box::leak(id.into().to_string().into_boxed_str())
}

fn click(vcx: &mut VisualTestContext, id: impl Into<SharedString>) {
    let name = selector(id);
    let bounds = vcx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    vcx.run_until_parked();
}

fn preferences(identity: Identity, variant: Variant, density: Density) -> Preferences {
    Preferences {
        identity: Some(identity),
        mode: if variant.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        },
        contrast: if variant.is_high_contrast() {
            Contrast::High
        } else {
            Contrast::Standard
        },
        density,
    }
}

fn set(vcx: &mut VisualTestContext, preferences: Preferences) {
    vcx.update(|_, cx| theme::set_preferences(preferences, cx));
    vcx.run_until_parked();
}

fn renders(gallery: &Entity<Gallery>, vcx: &mut VisualTestContext) -> usize {
    vcx.update(|_, cx| gallery.read(cx).renders())
}

#[gpui::test]
fn every_page_draws_in_every_identity_theme_and_density(cx: &mut TestAppContext) {
    let (gallery, vcx) = open(cx);
    for page in Page::all() {
        vcx.update(|_, cx| gallery.update(cx, |gallery, cx| gallery.show(page, cx)));
        vcx.run_until_parked();
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                for density in Density::ALL {
                    set(vcx, preferences(identity, variant, density));
                    let drawn = vcx.update(|_, cx| (cx.theme().variant(), cx.theme().density()));
                    assert_eq!(drawn, (variant, density), "{page:?}");
                    assert_eq!(vcx.update(|_, cx| gallery.read(cx).page()), page);
                }
            }
        }
        // And at both ends of the text-size setting.
        for (scale, _) in [TEXT_SIZES[0], TEXT_SIZES[TEXT_SIZES.len() - 1]] {
            vcx.update(|_, cx| theme::set_text_scale(scale, cx));
            vcx.run_until_parked();
        }
        vcx.update(|_, cx| theme::set_text_scale(1.0, cx));
    }
}

#[gpui::test]
fn switching_identity_redraws_once_and_the_same_identity_not_at_all(cx: &mut TestAppContext) {
    let (gallery, vcx) = open(cx);
    let light = preferences(Identity::Matsuri, Variant::Light, Density::Comfortable);
    set(vcx, light);
    for identity in [Identity::Washi, Identity::Sumi, Identity::Matsuri] {
        let before = renders(&gallery, vcx);
        set(
            vcx,
            Preferences {
                identity: Some(identity),
                ..light
            },
        );
        assert_eq!(
            renders(&gallery, vcx),
            before + 1,
            "{identity:?}: one redraw"
        );
        set(
            vcx,
            Preferences {
                identity: Some(identity),
                ..light
            },
        );
        assert_eq!(
            renders(&gallery, vcx),
            before + 1,
            "{identity:?} again: no redraw"
        );
    }
}

#[gpui::test]
fn the_switches_set_the_kits_appearance(cx: &mut TestAppContext) {
    let (_, vcx) = open(cx);
    let shown = |vcx: &mut VisualTestContext| vcx.update(|_, cx| theme::preferences(cx));
    for identity in Identity::ALL {
        click(vcx, control_id("Identity", identity.name()));
        assert_eq!(shown(vcx).shown_identity(), identity);
    }
    for choice in ThemeChoice::ALL {
        click(vcx, control_id("Theme", choice.name()));
        let preferences = shown(vcx);
        assert_eq!(
            (preferences.mode, preferences.contrast),
            choice.preference()
        );
    }
    click(
        vcx,
        control_id("Theme", ThemeChoice::HighContrastDark.name()),
    );
    let variant = vcx.update(|_, cx| cx.theme().variant());
    assert_eq!(variant, Variant::HighContrastDark);
    click(vcx, control_id("Density", "Compact"));
    assert_eq!(shown(vcx).density, Density::Compact);
    click(vcx, control_id("Density", "Comfortable"));
    assert_eq!(shown(vcx).density, Density::Comfortable);
    for (scale, name) in TEXT_SIZES {
        click(vcx, control_id("Text size", name));
        let set = vcx.update(|_, cx| theme::text_scale(cx));
        assert!((set - scale).abs() < f32::EPSILON, "{name}");
    }
}

#[gpui::test]
fn the_sidebar_shows_the_page_clicked(cx: &mut TestAppContext) {
    let (gallery, vcx) = open(cx);
    // Tall enough that every page's link is on screen (the sidebar scrolls; the test clicks).
    vcx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(4000.)));
    vcx.run_until_parked();
    assert_eq!(
        vcx.update(|_, cx| gallery.read(cx).page()),
        Page::Foundation
    );
    for page in Page::all().into_iter().rev() {
        click(vcx, page.id());
        assert_eq!(vcx.update(|_, cx| gallery.read(cx).page()), page);
    }
}

#[gpui::test]
fn every_registered_component_has_a_page_with_its_preview(cx: &mut TestAppContext) {
    let (gallery, vcx) = open(cx);
    assert!(!COMPONENTS.is_empty());
    for (index, entry) in COMPONENTS.iter().enumerate() {
        let page = Page::Component(index);
        vcx.update(|_, cx| gallery.update(cx, |gallery, cx| gallery.show(page, cx)));
        vcx.run_until_parked();
        let preview = selector(format!("preview-{}", entry.name));
        let bounds = vcx.debug_bounds(preview);
        assert!(
            bounds.is_some_and(|b| b.size.width > Pixels::ZERO && b.size.height > Pixels::ZERO),
            "{}: its page draws its preview",
            entry.name
        );
    }
    vcx.update(|_, cx| gallery.update(cx, |gallery, cx| gallery.show(Page::Registry, cx)));
    vcx.run_until_parked();
    for entry in COMPONENTS {
        let preview = selector(format!("preview-{}", entry.name));
        assert!(
            vcx.debug_bounds(preview).is_some(),
            "{}: the registry lists it",
            entry.name
        );
    }
}

#[gpui::test]
fn tab_moves_focus_through_the_controls(cx: &mut TestAppContext) {
    let (_, vcx) = open(cx);
    let focused = |vcx: &mut VisualTestContext| vcx.update(|window, cx| window.focused(cx));
    let first = focused(vcx);
    assert!(first.is_some(), "the first page has focus on opening");
    vcx.simulate_keystrokes("tab");
    let second = focused(vcx);
    assert!(second.is_some() && second != first, "Tab moves focus on");
    vcx.simulate_keystrokes("shift-tab");
    assert_eq!(focused(vcx), first, "Shift-Tab moves it back");
}
