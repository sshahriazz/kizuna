//! A pane with a composer at its foot: the main pane, a thread's and a new post's panel. Files
//! dropped anywhere on the pane are attached in its composer (G41; the kit's card says where
//! they go, or why they can't), and the composer's field grows to a share of the pane's height
//! (G94), which is measured here.

use gpui::{App, Entity};
use kizuna_client_view::composer::words;
use kizuna_feature_composer::ComposerView;
use kizuna_ui_kit::composer::{Dropping, file_drop};
use kizuna_ui_kit::prelude::*;

/// Makes `pane` (with its children already in it) `composer`'s. `rules`: the newcomer's rules
/// step stands in the composer's place, so files can't be added yet.
pub(super) fn composer_pane(
    pane: Stateful<Div>,
    composer: &Entity<ComposerView>,
    rules: bool,
    cx: &App,
) -> Stateful<Div> {
    let view = composer.read(cx);
    let Some(dropping) = view.dropping() else {
        return pane;
    };
    let dropping = if rules {
        Dropping::Refuses(SharedString::new_static(words::RULES_FIRST))
    } else {
        dropping
    };
    let pane = pane.relative().child(view.measure_pane());
    let to = composer.downgrade();
    file_drop(
        pane,
        view.region_id(),
        &dropping,
        move |paths, window, cx| {
            let _ = to.update(cx, |composer, cx| {
                composer.drop_files(paths, cx);
                composer.focus(window, cx);
            });
        },
        cx,
    )
}
