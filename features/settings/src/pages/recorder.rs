//! The keybinding recorder (docs/04 §11.2 *Rebinding rules*): in place of a shortcut's keys
//! while Change waits, "Press the new keys, or Esc to stop." as a live line, focused.
//!
//! While it records, every key pressed in the window comes to it before the window's own
//! bindings (`App::intercept_keystrokes`), so keys already bound to something else are heard
//! here, not run. Keys are one keystroke or a sequence of two (`⌘K ⌘S`):
//!
//! - The first key with its modifiers (a modifier alone waits for more) shows as "⌘K, then…":
//!   a second key makes a sequence of the two; Enter, or a pause of `delay-type-ahead` (the
//!   pause that ends typed keys, 1 s: GPUI's own wait for the rest of a sequence), takes the
//!   one key alone. A first key no
//!   shortcut may start with (a plain character, one that isn't a key, another shortcut's
//!   whole keys) is refused at once.
//! - The keys go to the registry, written so every OS reads them the same (⌘ on macOS, Ctrl
//!   elsewhere, as `secondary-`): taken, they are bound at once and synced, said politely
//!   ("Settings is now ⌘⇧Y."), and focus goes back to Change; refused (already used, the
//!   start of another's sequence, a plain character), the reason shows and it waits again.
//!
//! Esc stops without changing anything; Tab and Shift-Tab leave it (stopping it), so the
//! keyboard is never trapped, and so does focus leaving it any other way.

use gpui::{
    Context, FocusHandle, InteractiveElement as _, Keystroke, OperatingSystem, Subscription, Window,
};
use kizuna_client_view::settings::words;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shortcuts::{self, RebindError, key_label};
use kizuna_ui_kit::status::{inline_error, live_line};

use super::keybindings::KeybindingsPage;
use crate::appearance::{Change, change};

impl KeybindingsPage {
    /// The recorder, where the keys being changed were.
    pub(super) fn recorder_element(&self, cx: &mut Context<Self>) -> AnyElement {
        let refused = self
            .refused
            .clone()
            .map(|why| inline_error("keys-refused", why));
        let says: SharedString = match &self.first {
            Some(first) => words::keys_so_far(&key_label(first, cx.platform_info().os)).into(),
            None => words::PRESS_KEYS.into(),
        };
        div()
            .id("keys-recorder")
            .track_focus(&self.recorder)
            .flex()
            .flex_col()
            .gap(cx.theme().space.s1)
            .child(live_line("keys-recording", Tone::Info, says).without_icon())
            .children(refused)
            .into_any_element()
    }
}

/// While recording: keys pressed in `window` come to the page first, and `recorder` losing
/// focus ends it. Dropping the pair stops both.
pub(super) fn listen(
    recorder: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<KeybindingsPage>,
) -> [Subscription; 2] {
    let page = cx.weak_entity();
    let keys = cx.intercept_keystrokes(move |event, window, cx| {
        let _ = page.update(cx, |page, cx| key(page, &event.keystroke, window, cx));
    });
    let blur = cx.on_blur(recorder, window, |page, _, cx| page.end(cx));
    [keys, blur]
}

/// A key went down while recording.
fn key(
    page: &mut KeybindingsPage,
    stroke: &Keystroke,
    window: &mut Window,
    cx: &mut Context<KeybindingsPage>,
) {
    let Some(id) = page.recording else {
        return;
    };
    if !page.recorder.is_focused(window) || stroke.is_modifier_key() {
        return;
    }
    let m = &stroke.modifiers;
    let plain = !(m.control || m.alt || m.platform || m.function);
    if stroke.key == "tab" && plain {
        // Tab and Shift-Tab move on, as anywhere else.
        page.end(cx);
        return;
    }
    cx.stop_propagation();
    if plain && !m.shift && stroke.key == "escape" {
        page.stop(window, cx);
        return;
    }
    let os = cx.platform_info().os;
    match page.first.take() {
        None => first_key(page, id, stroke, os, window, cx),
        // Enter takes the first key alone.
        Some(first) if plain && !m.shift && stroke.key == "enter" => {
            bind(page, id, &[first], window, cx);
        }
        Some(first) => bind(page, id, &[first, stroke.clone()], window, cx),
    }
}

/// The first key: refused at once if no binding may start with it, else kept while the
/// second is waited for.
fn first_key(
    page: &mut KeybindingsPage,
    id: &'static str,
    stroke: &Keystroke,
    os: OperatingSystem,
    window: &mut Window,
    cx: &mut Context<KeybindingsPage>,
) {
    let keys = shortcuts::portable(stroke, os);
    let label = key_label(stroke, os);
    let at_once = match shortcuts::check(cx, id, &keys) {
        Err(e @ (RebindError::NeedsModifier(_) | RebindError::InvalidKeys(_))) => Some(e),
        _ => shortcuts::taken_by(cx, id, &keys).map(|with| RebindError::Conflict {
            keys: keys.clone(),
            with,
        }),
    };
    if let Some(why) = at_once {
        page.refused = Some(refusal(&why, &label, os).into());
        page.waiting = None;
        cx.notify();
        return;
    }
    page.first = Some(stroke.clone());
    page.refused = None;
    // How long a pause after one key takes it alone: the pause that ends typed keys (input
    // timing, kept with motion zeroed).
    let pause = cx.theme().motion.delay.type_ahead;
    let wait = cx.spawn_in(window, async move |page, cx| {
        cx.background_executor().timer(pause).await;
        let _ = page.update_in(cx, |page, window, cx| {
            if let Some(first) = page.first.take() {
                bind(page, id, &[first], window, cx);
            }
        });
    });
    page.waiting = Some(wait);
    cx.notify();
}

/// `strokes` (one or two) become `id`'s keys, or the reason they can't shows.
fn bind(
    page: &mut KeybindingsPage,
    id: &'static str,
    strokes: &[Keystroke],
    window: &mut Window,
    cx: &mut Context<KeybindingsPage>,
) {
    page.waiting = None;
    let os = cx.platform_info().os;
    let keys = join(strokes, |s| shortcuts::portable(s, os));
    let label = join(strokes, |s| key_label(s, os));
    match shortcuts::rebind(cx, id, &keys) {
        Ok(()) => {
            change(
                Change::Keys {
                    id: id.to_owned(),
                    keys,
                },
                cx,
            );
            page.say(words::keys_set(page.label_of(id, cx), &label), cx);
            page.stop(window, cx);
        }
        Err(why) => {
            page.refused = Some(refusal(&why, &label, os).into());
            cx.notify();
        }
    }
}

/// Each stroke as `show` writes it, a space apart.
fn join(strokes: &[Keystroke], show: impl Fn(&Keystroke) -> String) -> String {
    strokes.iter().map(show).collect::<Vec<_>>().join(" ")
}

/// Why `keys` (as key caps show them) were refused.
fn refusal(why: &RebindError, keys: &str, os: OperatingSystem) -> String {
    match why {
        RebindError::Conflict { with, .. } => words::keys_taken(keys, with),
        RebindError::NeedsModifier(_) => {
            let add = if os == OperatingSystem::Mac {
                words::ADD_MODIFIER_MAC
            } else {
                words::ADD_MODIFIER
            };
            words::keys_need_modifier(keys, add)
        }
        RebindError::InvalidKeys(_) | RebindError::UnknownShortcut(_) => {
            words::keys_not_allowed(keys)
        }
    }
}
