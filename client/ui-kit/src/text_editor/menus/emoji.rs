//! The `:` emoji list's options (docs/04 §8.8.4 "Shortcodes"): the best [`EMOJI_LISTED`] matches
//! of the picker's own search, in your skin tone, the ones you use often first; and the emoji a
//! closed shortcode (`:thumbs-up:`) stands for. Choosing one counts it in Frequently used, as a
//! pick in the picker does.

use gpui::App;

use super::suggest::Choice;
use crate::emoji::{self, Ref, catalog, prefs, search};

/// How many emoji the list shows.
pub const EMOJI_LISTED: usize = 8;

/// What `query` (typed after `:`) finds, best first: each option's id is the emoji itself, its
/// label the shortcode, its second line the name.
pub(super) fn choices(query: &str, cx: &App) -> Vec<Choice> {
    let prefs = prefs::get(cx);
    let catalog = catalog();
    let uses = |i: u32| catalog.base(i).map_or(0, |e| prefs.count(&e.text));
    search::index()
        .search(query, uses)
        .into_iter()
        .take(EMOJI_LISTED)
        .filter_map(|i| {
            let base = catalog.base(i)?;
            let shown = in_tone(i, prefs.tone())?;
            Some(Choice {
                detail: Some(base.name.to_string().into()),
                ..Choice::new(
                    shown.text.to_string(),
                    base.shortcode().unwrap_or(&base.name).to_owned(),
                )
            })
        })
        .collect()
}

/// The emoji whose shortcode is exactly `code`, in your skin tone.
pub(super) fn exact(code: &str, cx: &App) -> Option<String> {
    let base = search::index().exact(code)?;
    in_tone(base, prefs::get(cx).tone()).map(|e| e.text.to_string())
}

fn in_tone(base: u32, tone: emoji::SkinTone) -> Option<&'static emoji::Emoji> {
    let catalog = catalog();
    catalog.get(catalog.toned(Ref::Base(base), tone))
}

/// Counts `shown` (an emoji in your tone) in Frequently used, by its base as the picker does:
/// the tone is a preference of its own.
pub(super) fn count(shown: &str, cx: &mut App) {
    let tone = prefs::get(cx).tone();
    let base = catalog()
        .all()
        .iter()
        .zip(0..)
        .find(|(_, i)| in_tone(*i, tone).is_some_and(|e| *e.text == *shown))
        .map_or_else(|| shown.to_owned(), |(e, _)| e.text.to_string());
    prefs::update(cx, |p| p.used(&base));
}
