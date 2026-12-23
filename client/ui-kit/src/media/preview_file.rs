//! A file's Preview (docs/04 §9.6 "Attachments"): the system's previewer for a file card or an
//! image of a message (Quick Look on macOS, through GPUI's `Window::preview_file`: one file at a
//! time; owner 2026-12-23). The kit owns it, so every place that draws a message's files has it
//! the same way.
//!
//! - **Space** on a card or image previews it ([`PreviewFile`], bound in the [`FILE_CARD`]
//!   context, macOS only). Its focus is its Preview button's: a card is a group, never a Tab
//!   stop itself (docs/04 §11.3), so Tab reaches the button and a click on the card focuses
//!   it. Space on another of its buttons still presses that one. A held Space previews once:
//!   its repeats do nothing.
//! - **The Preview button** (`eye`, named "Preview {name}") sits before the download button.
//!   While the file comes it is an `x` ("Stop getting a preview of …"), pressed the same way,
//!   and a bar runs along the bottom; a failure shows on the detail line with Try again where
//!   that may help.
//! - **Opened late, only where the person still is** ([`PreviewTarget`]): the file may take a
//!   while to come, so the caller opens it through the target, which does nothing unless that
//!   card's Preview still has focus in the window in front. A file that arrives while a key is
//!   held there opens as it is let go ([`PreviewTarget::when_let_go`]).
//! - **Absent** where the system has no previewer (`Window::can_preview_files`: Windows and
//!   Linux) or the caller gives none: no button, and Space does nothing. Never a dead button.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, ElementId, FocusHandle, InteractiveElement, IntoElement as _,
    KeyDownEvent, MouseButton, SharedString, WeakFocusHandle, Window,
};

use super::attachment::{OnSave, SaveLook, part_id, tab_stop};
use super::held_key;
use crate::button::{IconButtonSize, icon_button};
use crate::icon::Icon;
use crate::shortcuts::actions::PreviewFile;
use crate::traits::Clickable as _;

/// The key context of a previewable card or image: Space previews it there.
pub const FILE_CARD: &str = "FileCard";

/// The Preview button's part of its card or image.
pub(super) const PREVIEW: &str = "preview";

/// How a file's preview stands, as drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum PreviewLook {
    /// At rest (or shown).
    Idle,
    /// Its file comes: how far (0–1).
    Fetching { fraction: f32 },
    /// Given up on: why, and whether trying again may help.
    Failed { why: SharedString, retry: bool },
}

/// The card a preview was asked from: where its file opens once it is here.
#[derive(Debug, Clone)]
pub struct PreviewTarget {
    window: AnyWindowHandle,
    focus: WeakFocusHandle,
}

/// What opening a file came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// Handed to the system's previewer.
    Shown,
    /// A key is held on the card, and the system would drop the preview unheard: nothing
    /// opened; open it again once the key is let go ([`PreviewTarget::when_let_go`]).
    KeyHeld,
    /// The person moved on (focus elsewhere, the card scrolled away, or another app in front):
    /// nothing opened, so it never takes the keyboard from what they are doing.
    Elsewhere,
    /// The card's window is closed.
    Gone,
}

impl PreviewTarget {
    /// The card in `window` whose Preview has `focus`.
    #[must_use]
    pub fn new(window: &Window, focus: &FocusHandle) -> Self {
        Self {
            window: window.window_handle(),
            focus: focus.downgrade(),
        }
    }

    /// Whether the card's window is still open. (The card itself may be scrolled out of view:
    /// it isn't drawn then, and its focus is gone.)
    #[must_use]
    pub fn window_is_open(&self, cx: &App) -> bool {
        cx.windows().contains(&self.window)
    }

    /// Runs `then` once the key held on the card is let go, or the card loses focus.
    pub fn when_let_go(&self, then: impl FnOnce(&mut App) + 'static, cx: &mut App) {
        held_key::when_let_go(Box::new(then), cx);
    }

    /// Shows the file at `path` if the card's Preview still has focus in the window in front.
    /// Never call it while GPUI updates that window (from a task, not a handler).
    pub fn open(&self, path: &Path, cx: &mut App) -> Opened {
        self.window
            .update(cx, |_, window, cx| match self.focus.upgrade() {
                Some(focus) if window.is_window_active() && focus.is_focused(window) => {
                    if held_key::repeats(&focus, cx) {
                        return Opened::KeyHeld;
                    }
                    window.preview_file(path, &PreviewFile);
                    Opened::Shown
                }
                _ => Opened::Elsewhere,
            })
            .unwrap_or(Opened::Gone)
    }
}

/// Previews the file, or stops it coming if it is on its way.
pub type OnPreview = Rc<dyn Fn(PreviewTarget, &mut Window, &mut App)>;

/// A file's Preview: how it stands, its words, and what it does.
#[derive(Clone)]
pub struct FilePreview {
    pub look: PreviewLook,
    /// "Preview report.pdf".
    pub label: SharedString,
    /// "Stop getting a preview of report.pdf".
    pub stop: SharedString,
    /// The bar's name while it comes ("Getting a preview of report.pdf").
    pub progress: SharedString,
    pub on_preview: OnPreview,
}

/// `preview` where the system has a previewer.
pub(super) fn offered(preview: Option<FilePreview>, window: &Window) -> Option<FilePreview> {
    preview.filter(|_| window.can_preview_files())
}

/// `el` (a card or an image, element `id`) as a place Space previews from; as it is when there
/// is no `preview`. Its focus is its Preview button's ([`preview_button`]): a click on the card
/// gives it.
pub(super) fn previewable<E: InteractiveElement>(
    el: E,
    id: &ElementId,
    preview: Option<&FilePreview>,
    window: &mut Window,
    cx: &mut App,
) -> E {
    let Some(preview) = preview else {
        return el;
    };
    let focus = tab_stop(&part_id(id, PREVIEW), window, cx);
    let clicked = focus.clone();
    let on = Rc::clone(&preview.on_preview);
    let run = Rc::new(move |window: &mut Window, cx: &mut App| {
        on(PreviewTarget::new(window, &focus), window, cx);
    });
    let focus = clicked.clone();
    let held = clicked.clone();
    // An action doesn't say whether its key is held: it notes that it was asked for and lets
    // the key go on to the card, which knows. Not from a key at all, it runs once the
    // dispatch is done.
    let asked = Rc::new(Cell::new(false));
    let (noted, later) = (Rc::clone(&asked), Rc::clone(&run));
    el.key_context(FILE_CARD)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            // Its own buttons and links keep the focus they took.
            if !window.default_prevented() {
                window.focus(&clicked, cx);
                window.prevent_default();
            }
        })
        .on_action(move |_: &PreviewFile, window, cx| {
            cx.propagate();
            // Space on another of its buttons presses that button.
            if !focus.is_focused(window) {
                return;
            }
            noted.set(true);
            let (noted, later) = (Rc::clone(&noted), Rc::clone(&later));
            window.defer(cx, move |window, cx| {
                if noted.take() {
                    later(window, cx);
                }
            });
        })
        .capture_key_up(|_, _, cx| held_key::let_go(cx))
        .on_modifiers_changed(|_, _, cx| held_key::let_go(cx))
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            if !event.is_held {
                held_key::let_go(cx);
            } else if held.is_focused(window) {
                held_key::repeated(&held, window, cx);
            }
            if asked.take() {
                cx.stop_propagation();
                if !event.is_held {
                    run(window, cx);
                }
            }
        })
}

/// The Preview button of `id`, focused when pressed, so focus is there when the previewer
/// closes; while the file comes, it stops it.
pub(super) fn preview_button(
    id: &ElementId,
    preview: &FilePreview,
    size: IconButtonSize,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let part = part_id(id, PREVIEW);
    let focus = tab_stop(&part, window, cx);
    let on = Rc::clone(&preview.on_preview);
    let (icon, label) = match preview.look {
        PreviewLook::Fetching { .. } => (Icon::X, preview.stop.clone()),
        _ => (Icon::Eye, preview.label.clone()),
    };
    icon_button(part, icon, label)
        .box_size(size)
        .focusable(&focus)
        .on_click(move |_, window, cx| {
            window.focus(&focus, cx);
            on(PreviewTarget::new(window, &focus), window, cx);
        })
        .into_any_element()
}

/// A failed preview's Try again: focus goes to the card's Preview, so the file opens there.
fn again(id: &ElementId, on: &OnPreview, window: &mut Window, cx: &mut App) -> OnSave {
    let focus = tab_stop(&part_id(id, PREVIEW), window, cx);
    let on = Rc::clone(on);
    Rc::new(move |_, window, cx| {
        window.focus(&focus, cx);
        on(PreviewTarget::new(window, &focus), window, cx);
    })
}

/// What the detail line of `id` shows for `save` with `preview`: a preview's failure, its Try
/// again previewing again, unless the file is being saved. The store keeps a failure only if it
/// came after the Download ended (`FileSaves::set_preview`), so it never hides how one ended.
pub(super) fn shown_look(
    id: &ElementId,
    save: &SaveLook,
    on_save: Option<&OnSave>,
    preview: Option<&FilePreview>,
    window: &mut Window,
    cx: &mut App,
) -> (SaveLook, Option<OnSave>) {
    match preview.and_then(|p| failure(save, &p.look).map(|look| (look, &p.on_preview))) {
        Some((look, on)) => (look, Some(again(id, on, window, cx))),
        None => (save.clone(), on_save.cloned()),
    }
}

/// `preview`'s failure as the detail line shows it, unless the file is being saved.
fn failure(save: &SaveLook, preview: &PreviewLook) -> Option<SaveLook> {
    match (save, preview) {
        (SaveLook::Saving { .. }, _) => None,
        (_, PreviewLook::Failed { why, retry }) => Some(SaveLook::Failed {
            why: why.clone(),
            retry: *retry,
        }),
        _ => None,
    }
}

/// The bar's name and how far, while the file comes for a preview and isn't being saved.
pub(super) fn preview_bar(
    save: &SaveLook,
    preview: Option<&FilePreview>,
) -> Option<(SharedString, f32)> {
    match (save, preview.map(|p| (&p.look, &p.progress))) {
        (SaveLook::Saving { .. }, _) => None,
        (_, Some((PreviewLook::Fetching { fraction }, name))) => Some((name.clone(), *fraction)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(look: PreviewLook) -> FilePreview {
        FilePreview {
            look,
            label: "Preview a.pdf".into(),
            stop: "Stop getting a preview of a.pdf".into(),
            progress: "Getting a preview of a.pdf".into(),
            on_preview: Rc::new(|_, _, _| {}),
        }
    }

    fn saving() -> SaveLook {
        SaveLook::Saving {
            fraction: 0.5,
            detail: "1 of 2 MB".into(),
        }
    }

    #[test]
    fn a_preview_failure_shows_unless_the_file_is_being_saved() {
        let failed = PreviewLook::Failed {
            why: "Couldn't get a preview.".into(),
            retry: true,
        };
        let shown = Some(SaveLook::Failed {
            why: "Couldn't get a preview.".into(),
            retry: true,
        });
        let saved = SaveLook::Saved {
            detail: "Saved to Downloads".into(),
        };
        assert_eq!(failure(&SaveLook::Idle, &failed), shown);
        assert_eq!(failure(&saved, &failed), shown, "the saved copy was moved");
        assert_eq!(failure(&saving(), &failed), None, "the download's first");
        assert_eq!(failure(&saved, &PreviewLook::Idle), None);
    }

    #[test]
    fn the_bar_runs_while_the_file_comes_unless_it_is_being_saved() {
        let coming = preview(PreviewLook::Fetching { fraction: 0.25 });
        assert_eq!(
            preview_bar(&SaveLook::Idle, Some(&coming)),
            Some(("Getting a preview of a.pdf".into(), 0.25))
        );
        assert_eq!(preview_bar(&saving(), Some(&coming)), None);
        assert_eq!(
            preview_bar(&SaveLook::Idle, Some(&preview(PreviewLook::Idle))),
            None
        );
    }
}
