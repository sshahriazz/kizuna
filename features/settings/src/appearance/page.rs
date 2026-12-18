//! Appearance (slice 3.6; docs/04 §0 *Preferences*, §9.8 choice cards, §11.1): the identity
//! picker, then mode, contrast, density and text size as segmented controls. Every change
//! shows at once, everywhere (one redraw), is kept on this device and synced ([`super::sync`]).
//!
//! **The identity picker** is a radio group of choice cards, one per identity (Matsuri, the
//! default, Washi, Sumi), each with that identity's live sample (the kit's
//! [`identity_sample`]: drawn in its own tokens at the theme, density and text size shown
//! now), its name and a line about it. ← → move between them; Space, Enter or a click picks.
//!
//! A change the server refused stays shown here, with Retry when trying again can work.

use gpui::{Context, Entity, FocusHandle, Render, Window};
use kizuna_client_core::backend::preferences::Identity as WireIdentity;
use kizuna_client_view::settings::appearance::{
    CONTRASTS, DENSITIES, IDENTITIES, MODES, TEXT_SIZES, text_size_index, text_size_label,
};
use kizuna_client_view::settings::{Page, words};
use kizuna_session::{Session, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::card::{card, panel};
use kizuna_ui_kit::choice::{segment, segmented};
use kizuna_ui_kit::focus::{Axis, keyed, keyed_keys};
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::{secondary, strong};
use kizuna_ui_kit::theme::{self, Contrast, Mode, identity_sample};
use kizuna_ui_kit::tokens::{Density, Identity};

use super::sync::{self, Change, change};
use crate::names::APPEARANCE_VIEW;
use crate::pages::body;

/// The kit's identity for the wire's.
const fn identity(wire: WireIdentity) -> Identity {
    match wire {
        WireIdentity::Washi => Identity::Washi,
        WireIdentity::Sumi => Identity::Sumi,
        WireIdentity::Matsuri | WireIdentity::Unspecified => Identity::Matsuri,
    }
}

/// The kit's mode, contrast and density for the view's options, in the same order.
const KIT_MODES: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];
const KIT_CONTRASTS: [Contrast; 3] = [Contrast::System, Contrast::Standard, Contrast::High];
const KIT_DENSITIES: [Density; 2] = [Density::Comfortable, Density::Compact];

/// The appearance page.
pub(crate) struct AppearancePage {
    root: FocusHandle,
    retry: FocusHandle,
    /// The identity the picker's Tab stop was last put on: it moves to the chosen card when
    /// the choice changes (here or on another device), never while ← → move between cards.
    stop_on: Option<Identity>,
}

impl AppearancePage {
    pub(crate) fn new(_session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        Self {
            root: cx.focus_handle(),
            retry: cx.focus_handle().tab_stop(true),
            stop_on: None,
        }
    }

    fn set(&mut self, set: Change, cx: &mut Context<Self>) {
        change(set, cx);
        cx.notify();
    }

    /// The identity picker: a radio group of choice cards.
    fn picker(
        &mut self,
        chosen: Identity,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = ElementId::Name("appearance-identities".into());
        let names: Vec<SharedString> = IDENTITIES
            .iter()
            .map(|(_, name, _)| (*name).into())
            .collect();
        let roving = keyed(&id, names, false, window, cx);
        if self.stop_on != Some(chosen) {
            self.stop_on = Some(chosen);
            let index = IDENTITIES
                .iter()
                .position(|(wire, ..)| identity(*wire) == chosen)
                .unwrap_or_default();
            roving.update(cx, |rows, _| rows.select(index));
        }
        let cards = IDENTITIES
            .iter()
            .enumerate()
            .map(|(i, (wire, name, line))| {
                let shown = identity(*wire);
                let me = cx.weak_entity();
                card(("appearance-identity", i), format!("{name}. {line}"))
                    .choice(shown == chosen)
                    .focusable(&roving.read(cx).handle(i))
                    .on_click(move |_, _, cx| {
                        let _ = me.update(cx, |p, cx| p.set(Change::Identity(shown), cx));
                    })
                    .child(identity_sample(("appearance-sample", i), shown))
                    .child(strong(*name))
                    .child(secondary(*line))
                    .into_any_element()
            });
        let theme = cx.theme();
        keyed_keys(
            div()
                .id(id)
                .role(Role::RadioGroup)
                .aria_label(SharedString::new_static(words::IDENTITY))
                .flex()
                .gap(theme.space.s3)
                .children(cards.map(|c| div().flex_1().min_w_0().child(c))),
            Axis::Horizontal,
            &roving,
        )
        .into_any_element()
    }
}

impl Render for AppearancePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(APPEARANCE_VIEW, cx);
        let shown = theme::preferences(cx);
        let percent = (a11y::prefs(cx).text_scale() * 100.0).round();
        // 90 to 130.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = percent as u32;
        let picker = self.picker(shown.shown_identity(), window, cx);
        let me = cx.weak_entity();
        let mut mode = segmented("appearance-mode", words::MODE)
            .chosen(KIT_MODES.iter().position(|m| *m == shown.mode))
            .on_change(move |i, _, cx| {
                if let Some(m) = KIT_MODES.get(i).copied() {
                    let _ = me.update(cx, |p, cx| p.set(Change::Mode(m), cx));
                }
            });
        for (_, label) in MODES {
            mode = mode.child(segment(label));
        }
        let me = cx.weak_entity();
        let mut contrast = segmented("appearance-contrast", words::CONTRAST)
            .chosen(KIT_CONTRASTS.iter().position(|c| *c == shown.contrast))
            .on_change(move |i, _, cx| {
                if let Some(c) = KIT_CONTRASTS.get(i).copied() {
                    let _ = me.update(cx, |p, cx| p.set(Change::Contrast(c), cx));
                }
            });
        for (_, label) in CONTRASTS {
            contrast = contrast.child(segment(label));
        }
        let me = cx.weak_entity();
        let mut density = segmented("appearance-density", words::DENSITY)
            .chosen(KIT_DENSITIES.iter().position(|d| *d == shown.density))
            .on_change(move |i, _, cx| {
                if let Some(d) = KIT_DENSITIES.get(i).copied() {
                    let _ = me.update(cx, |p, cx| p.set(Change::Density(d), cx));
                }
            });
        for (_, label) in DENSITIES {
            density = density.child(segment(label));
        }
        let me = cx.weak_entity();
        let mut size = segmented("appearance-text-size", words::TEXT_SIZE)
            .chosen(Some(text_size_index(percent)))
            .on_change(move |i, _, cx| {
                if let Some(p) = TEXT_SIZES.get(i).copied() {
                    let _ = me.update(cx, |page, cx| page.set(Change::TextSize(p), cx));
                }
            });
        for p in TEXT_SIZES {
            size = size.child(segment(text_size_label(p)));
        }
        let refused = sync::refused(cx).map(|(error, _)| {
            inline_error(
                "appearance-refused",
                format!("{} {}", words::NOT_SYNCED, error.message()),
            )
            .focusable(&self.retry)
            .on_retry(|_, _, cx| sync::retry(cx))
        });
        let look = section("appearance-look", words::IDENTITY)
            .about(words::IDENTITY_ABOUT)
            .child(picker);
        let rows = section("appearance-theme", words::THEME_AND_SIZE).child(
            panel()
                .rows()
                .child(
                    setting_row("appearance-mode-row", words::MODE)
                        .about(words::MODE_ABOUT)
                        .control(mode),
                )
                .child(
                    setting_row("appearance-contrast-row", words::CONTRAST)
                        .about(words::CONTRAST_ABOUT)
                        .control(contrast),
                )
                .child(
                    setting_row("appearance-density-row", words::DENSITY)
                        .about(words::DENSITY_ABOUT)
                        .control(density),
                )
                .child(
                    setting_row("appearance-text-size-row", words::TEXT_SIZE)
                        .about(words::TEXT_SIZE_ABOUT)
                        .control(size),
                ),
        );
        div()
            .id("settings-appearance")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Appearance)
                    .children(refused)
                    .child(look)
                    .child(rows),
            )
    }
}
