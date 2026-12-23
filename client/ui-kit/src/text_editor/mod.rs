//! Text fields and the rich-text editor (docs/04 §9.3; ported from v1, slice 1.4, ADR 026).
//!
//! [`TextEditor`] is one view for every place people type: single-line fields, secret fields,
//! plain multi-line fields and the rich editor behind the composer. The model
//! ([`kizuna_rich_text::Editor`]: a Loro document, input rules, undo, paste) does the editing;
//! this module draws it, maps mouse, keyboard and input-method events onto it, and exposes it
//! to screen readers.
//!
//! Code blocks wrap inside the editor; sideways scrolling (§9.6) is for code shown in sent
//! messages, not for the composer.
//!
//! - `actions`: the editor's actions and their shortcuts, in the [`CONTEXT`] key context.
//! - [`commands`]: the command registry the `/` menu, the menus and the toolbar read.
//! - `sources`, `display_map`, `layout`: the text to draw, styled from the theme; document
//!   offsets against drawn ones (mention chips, composed text); shaping and geometry.
//! - `edit`, `mouse`, `input`: changes from keys, the pointer and input methods.
//! - `a11y`, `render`, `element`: what screen readers get, the view, and the element that
//!   paints the text, the selection and the caret.
//! - `field`: what makes it a text field (K14): read-only, a hint, a leading icon, a unit, a
//!   secret shown in clear. [`crate::form`] draws the label, hint, error line and buttons.
//!
//! - `menus`: the editor's menus on the v2 overlays (K8b): the `/` and `@` lists, the context
//!   and block menus, the selection toolbar and the block handle; `link`: the link dialog.
//!   Every change goes through `TextEditor::apply`, where the `/` and `@` lists follow the
//!   caret; Enter, Tab and ↑ ↓ go through `enter`, `indent` and `vertical`, where an open list
//!   takes them first; [`TextEditor::caret_bounds`] anchors a list at the caret.

mod a11y;
mod actions;
pub mod commands;
mod display_map;
mod edit;
mod element;
mod field;
mod input;
mod layout;
mod link;
pub(crate) mod menus;
mod mouse;
mod paint;
mod preview;
mod render;
mod sources;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Context, EventEmitter, FocusHandle, Focusable, Pixels, SharedString, px};
use kizuna_rich_text::{Config, Editor};

pub use crate::clipboard::{ImageFormat, PastedFiles};
pub use actions::*;
pub use link::normalize as normalize_link;
pub use menus::{MentionOption, MentionSource};
/// A field's box's layers (sunken, a control edge), for fields drawn outside the editor (the
/// time field, K21).
pub(crate) use render::layers as field_layers;

use layout::Laid;

/// Key context of every text editor.
pub const CONTEXT: &str = "Editor";

/// What a text editor tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEditorEvent {
    /// The text, its formatting or the text being composed changed.
    Changed,
    /// Enter in a single-line field, or in a field that sends on Enter.
    Submit,
}

/// What a field does with files pasted into it.
type PasteFiles = Rc<dyn Fn(PastedFiles, &mut App)>;

/// How tall a multi-line field may grow before it scrolls inside.
#[derive(Debug, Clone, Copy, PartialEq)]
enum MaxHeight {
    /// The composer's share of its pane (`composer max fraction`, less in short windows).
    Composer,
    /// A share of the window's height.
    Share(f32),
}

/// A text field or the rich-text editor. Create one with [`TextEditor::single_line`],
/// [`TextEditor::secret`], [`TextEditor::multi_line`] or [`TextEditor::rich`].
pub struct TextEditor {
    editor: Editor,
    focus: FocusHandle,
    label: SharedString,
    placeholder: SharedString,
    submit_on_enter: bool,
    min_lines: f32,
    max_height: Option<MaxHeight>,
    /// The height of the pane around it, as the pane was last drawn; the window's until then.
    pane: Option<Rc<Cell<Pixels>>>,
    /// Takes files and pictures pasted into it (the composer attaches them).
    paste_files: Option<PasteFiles>,
    /// The text as last laid out and drawn.
    layout: Option<Rc<Laid>>,
    /// Horizontal position kept while moving up and down.
    goal_x: Option<Pixels>,
    /// While dragging: the range the press selected (a point, word or line).
    drag: Option<std::ops::Range<usize>>,
    scroll_x: Pixels,
    scroll_y: Pixels,
    /// Scroll to the caret at the next paint (after typing or moving it, not after the wheel
    /// scrolled the text).
    follow_caret: bool,
    /// Single-line: ↑ ↓ go to the view around (a combobox's list).
    pass_arrows: bool,
    /// What is wrong with the value: the edge turns `danger-solid`, and screen readers hear
    /// it as the field's description. The form field draws the error line (K14).
    error: Option<SharedString>,
    /// Out of the Tab order, not editable, drawn in the disabled colours.
    disabled: bool,
    /// No edge, fill or focus ring of its own: the view around it draws the frame (the
    /// composer's card).
    frameless: bool,
    /// Masked, unreadable by screen readers, never copied (a token or key).
    secret: bool,
    /// A secret shown in clear while its show toggle is on (K14's text field); still never
    /// copied, cut or handed to the system.
    revealed: bool,
    /// Read, selected and copied but never changed (docs/04 §10.2, *Read-only*): a
    /// `border-subtle` edge, still a Tab stop.
    read_only: bool,
    /// A line of help: screen readers hear it in the field's description, after the error.
    /// The form field draws it under the field (K14).
    hint: Option<SharedString>,
    /// An icon before the text (`size-icon-md`, `text-muted`): a search field's magnifier.
    leading: Option<crate::icon::Icon>,
    /// The leading icon moves while something real is awaited (a search on the server).
    waiting: bool,
    /// A unit after the text, in `small` `text-muted` ("MB", "days").
    unit: Option<SharedString>,
    /// Room kept at the end of the box for a button drawn over it (K14's clear and show
    /// buttons).
    end_room: bool,
    /// Its text in the `code` role (a copy field holding a code).
    code: bool,
    /// Its figures tabular (a date field, K21).
    tabular: bool,
    /// Its menus, lists, selection toolbar, block handle and link dialog (K8b).
    menus: menus::Menus,
}

impl EventEmitter<TextEditorEvent> for TextEditor {}

impl Focusable for TextEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextEditor {
    /// An editor with `config`; `label` is its accessible name.
    pub fn new(config: Config, label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        Self {
            editor: Editor::new(config),
            menus: menus::Menus::new(&focus),
            focus,
            label: label.into(),
            placeholder: SharedString::default(),
            submit_on_enter: false,
            min_lines: 1.0,
            max_height: None,
            pane: None,
            paste_files: None,
            layout: None,
            goal_x: None,
            drag: None,
            scroll_x: px(0.0),
            scroll_y: px(0.0),
            follow_caret: false,
            pass_arrows: false,
            error: None,
            disabled: false,
            frameless: false,
            secret: false,
            revealed: false,
            read_only: false,
            hint: None,
            leading: None,
            waiting: false,
            unit: None,
            end_room: false,
            code: false,
            tabular: false,
        }
    }

    /// A one-line field (search, names). Enter submits.
    pub fn single_line(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Config::SINGLE_LINE, label, cx)
    }

    /// A one-line secret (a token or key): each character shows as `•`, screen readers hear
    /// it as a password field without its text, and it can't be copied or cut. Enter submits.
    pub fn secret(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new(Config::SINGLE_LINE, label, cx);
        field.secret = true;
        field
    }

    /// Plain text over several lines (descriptions, notes): three lines tall, growing with
    /// its text.
    pub fn multi_line(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Config::MULTI_LINE, label, cx).min_lines(3.0)
    }

    /// The rich-text editor: formatting, lists, quotes, code, mentions. Grows to the
    /// composer's share of the window, then scrolls inside.
    pub fn rich(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let mut editor = Self::new(Config::RICH, label, cx).min_lines(3.0);
        editor.max_height = Some(MaxHeight::Composer);
        editor
    }

    /// The pane the field is in (its measured height): the composer's share is of it, not of
    /// the window (docs/04 §5). Until the pane has been drawn it is the window's.
    pub fn set_pane(&mut self, height: Rc<Cell<Pixels>>) {
        self.pane = Some(height);
    }

    /// The height a field's share is of: its pane's, else the window's.
    pub(crate) fn height_around(&self, window: Pixels) -> Pixels {
        self.pane
            .as_ref()
            .map(|pane| pane.get())
            .filter(|h| *h > px(0.0))
            .unwrap_or(window)
    }

    /// Files, or a picture, pasted here go to `take` instead of the text (the composer
    /// attaches them). Without it they paste nothing. Paste as plain text never takes them.
    #[must_use]
    pub fn on_paste_files(mut self, take: impl Fn(PastedFiles, &mut App) + 'static) -> Self {
        self.paste_files = Some(Rc::new(take));
        self
    }

    /// Tallest the field grows, as a share of the window's height; past it the text scrolls
    /// inside and the caret stays in view.
    #[must_use]
    pub fn max_height(mut self, share: f32) -> Self {
        self.max_height = Some(MaxHeight::Share(share.clamp(0.1, 1.0)));
        self
    }

    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// A single-line field whose ↑ ↓ move through a list beside it (a combobox): `MoveUp` and
    /// `MoveDown` reach the views around it.
    #[must_use]
    pub const fn pass_arrows(mut self) -> Self {
        self.pass_arrows = true;
        self
    }

    /// Changes the placeholder (the composer names the conversation).
    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        if self.placeholder != text {
            self.placeholder = text;
            cx.notify();
        }
    }

    /// Changes the accessible name (the composer names the conversation it writes to).
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let label = label.into();
        if self.label != label {
            self.label = label;
            cx.notify();
        }
    }

    /// Enter sends ([`TextEditorEvent::Submit`]) except in lists and code blocks; Shift-Enter
    /// always starts a new line (the composer).
    #[must_use]
    pub const fn submit_on_enter(mut self, on: bool) -> Self {
        self.submit_on_enter = on;
        self
    }

    /// Marks the value as wrong (`danger-solid` edge, described and flagged invalid for
    /// screen readers), or clears it.
    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        if self.error != error {
            self.error = error;
            cx.notify();
        }
    }

    #[must_use]
    pub const fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    /// Disables the field: not editable, out of the Tab order, announced as unavailable,
    /// drawn in the disabled colours with no caret or selection. Like every kit control, a
    /// field disabled while it has focus keeps it, so Tab goes on from there (the press core,
    /// `Press::wire_field`). A composition under way is dropped, never committed later.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.drag = None;
        if disabled {
            self.editor.cancel_preedit();
        }
        cx.notify();
    }

    /// Starts disabled (see [`Self::set_disabled`]).
    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub const fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// Draws no frame of its own (edge, fill, focus ring): for an editor inside a card that
    /// frames it and shows its focus (the composer).
    #[must_use]
    pub const fn frameless(mut self) -> Self {
        self.frameless = true;
        self
    }

    /// Height in lines when (nearly) empty.
    #[must_use]
    pub fn min_lines(mut self, lines: f32) -> Self {
        self.min_lines = lines.max(1.0);
        self
    }

    #[must_use]
    pub const fn editor(&self) -> &Editor {
        &self.editor
    }

    /// Whether an input method is composing a word (Japanese, Chinese, an accent): its keys
    /// are the input method's.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.editor.preedit().is_some()
    }

    #[must_use]
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Changes the model directly (a command, a mention picker, a draft restored); notifies
    /// and emits [`TextEditorEvent::Changed`] as needed.
    pub fn update_editor<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Editor) -> R,
    ) -> R {
        let before = self.editor.version();
        let out = f(&mut self.editor);
        self.follow_caret = true;
        if self.editor.version() != before {
            cx.emit(TextEditorEvent::Changed);
        }
        self.sync_popup(cx);
        cx.notify();
        out
    }

    /// Document offset `doc` as a one-line-high box in window coordinates, as last drawn:
    /// where the `/` and `@` lists and the context menu anchor.
    #[must_use]
    pub fn caret_bounds(&self, doc: usize) -> Option<gpui::Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        let p = laid.point_for(doc)?;
        Some(gpui::Bounds::new(
            laid.origin + p - gpui::point(laid.scroll_x, laid.scroll_y),
            gpui::size(laid.lengths.caret, laid.line_height),
        ))
    }

    /// The text box's top and visible height, and how far it is scrolled (window
    /// coordinates, as last drawn).
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn text_box(&self) -> Option<(Pixels, Pixels, Pixels)> {
        let laid = self.layout.as_ref()?;
        Some((laid.origin.y, laid.visible_height, self.scroll_y))
    }

    /// The text element's bounds in window coordinates, as last drawn: what GPUI hands the
    /// input handler as `element_bounds`.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn text_bounds(&self) -> Option<gpui::Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        Some(gpui::Bounds::new(
            laid.origin,
            gpui::size(laid.width, laid.visible_height),
        ))
    }

    /// How tall the whole text is, as last laid out.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn text_height(&self) -> Option<Pixels> {
        self.layout.as_ref().map(|laid| laid.height)
    }
}

/// Registers the editor's shortcuts, unless they are registered already. The kit's `init`
/// calls it.
pub(crate) fn init(cx: &mut App) {
    let registered = cx
        .try_global::<crate::shortcuts::ShortcutRegistry>()
        .is_some_and(|r| r.get(actions::FIRST).is_some());
    if !registered {
        crate::shortcuts::register(cx, shortcuts());
        crate::shortcuts::apply(cx);
    }
}
