//! The keybinding recorder (docs/04 §11.2 *Rebinding rules*): in place of a shortcut's keys
//! while Change waits, "Press the new keys, or Esc to stop." as a live line, focused.
//!
//! While it records, every key pressed in the window comes to it before the window's own
//! bindings (`App::intercept_keystrokes`), so keys already bound to something else are heard
//! here, not run. The next key with its modifiers (a modifier alone waits for more) goes to
//! the registry, written so every OS reads it the same (⌘ on macOS, Ctrl elsewhere, as
//! `secondary-`): taken, it is bound at once and synced, and focus goes back to Change;
//! refused (already used, or a plain character), the reason shows and it waits again. Esc
//! stops without changing anything; Tab and Shift-Tab leave it (stopping it), so the keyboard
//! is never trapped, and so does focus leaving it any other way.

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
        div()
            .id("keys-recorder")
            .track_focus(&self.recorder)
            .flex()
            .flex_col()
            .gap(cx.theme().space.s1)
            .child(live_line("keys-recording", Tone::Info, words::PRESS_KEYS).without_icon())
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
    if stroke.key == "tab" && !(m.control || m.alt || m.platform || m.function) {
        // Tab and Shift-Tab move on, as anywhere else.
        page.end(cx);
        return;
    }
    cx.stop_propagation();
    if !m.modified() && stroke.key == "escape" {
        page.stop(window, cx);
        return;
    }
    let os = cx.platform_info().os;
    let keys = shortcuts::portable(stroke, os);
    match shortcuts::rebind(cx, id, &keys) {
        Ok(()) => {
            change(
                Change::Keys {
                    id: id.to_owned(),
                    keys,
                },
                cx,
            );
            page.stop(window, cx);
        }
        Err(why) => {
            page.refused = Some(refusal(&why, stroke, os).into());
            cx.notify();
        }
    }
}

/// Why `stroke` was refused, its keys as key caps show them.
fn refusal(why: &RebindError, stroke: &Keystroke, os: OperatingSystem) -> String {
    let keys = key_label(stroke, os);
    match why {
        RebindError::Conflict { with, .. } => words::keys_taken(&keys, with),
        RebindError::NeedsModifier(_) => {
            let add = if os == OperatingSystem::Mac {
                words::ADD_MODIFIER_MAC
            } else {
                words::ADD_MODIFIER
            };
            words::keys_need_modifier(&keys, add)
        }
        RebindError::InvalidKeys(_) | RebindError::UnknownShortcut(_) => {
            words::keys_not_allowed(&keys)
        }
    }
}
