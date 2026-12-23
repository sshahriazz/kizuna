//! Changes from the keyboard and the commands: every one goes through [`TextEditor::apply`],
//! which tells the platform's input method, the owner and GPUI what changed.

use gpui::{Context, Window, point, px};
use kizuna_rich_text::{Block, Editor, Unit};

use super::commands::{self, Effect};
use super::{TextEditor, TextEditorEvent};
use crate::clipboard;
use crate::focus::Step;

impl TextEditor {
    /// Runs `f`, then tells the platform, the owner and GPUI what changed. `keep_goal` keeps
    /// the column ↑ ↓ aim for. The `/` and `@` lists follow the caret from here.
    pub(super) fn apply<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        keep_goal: bool,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let (version, sel) = (self.editor.version(), self.editor.selection());
        let out = f(self);
        self.follow_caret = true;
        if !keep_goal {
            self.goal_x = None;
        }
        if self.editor.version() != version {
            cx.emit(TextEditorEvent::Changed);
            window.notify_text_input_changed(&self.focus);
        } else if self.editor.selection() != sel {
            window.notify_text_selection_changed(&self.focus);
        }
        self.sync_popup(cx);
        cx.notify();
        out
    }

    pub(super) fn step(
        &mut self,
        unit: Unit,
        forward: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply(window, cx, false, |this| {
            this.editor.move_by(unit, forward, extend);
        });
    }

    /// To the start or end of the visual row (a wrapped line has several).
    pub(super) fn row_edge(
        &mut self,
        end: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = self.editor.selection().head;
        let to = self
            .layout
            .as_ref()
            .filter(|_| self.editor.config().multiline)
            .and_then(|l| l.row_edge(head, end));
        self.apply(window, cx, false, |this| match to {
            Some(to) => this.editor.move_to(to, extend),
            None => this.editor.move_by(Unit::Line, end, extend),
        });
    }

    /// One visual row up or down, keeping the column. An open `/` or `@` list takes ↑ ↓ first.
    pub(super) fn vertical(
        &mut self,
        down: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The input method's own list (its candidates) takes ↑ ↓ while a word is composed.
        if self.is_composing() {
            return;
        }
        let step = if down { Step::Next } else { Step::Prev };
        if !extend && self.popup_step(step, cx) {
            return;
        }
        if !self.editor.config().multiline {
            if self.pass_arrows && !extend {
                // A combobox's field: its list takes ↑ ↓.
                cx.propagate();
                return;
            }
            self.step(Unit::Document, down, extend, window, cx);
            return;
        }
        let sel = self.editor.selection();
        let from = if !extend && !sel.is_empty() {
            if down {
                sel.range().end
            } else {
                sel.range().start
            }
        } else {
            sel.head
        };
        let end = self.editor.document().len().saturating_sub(1);
        let target = self.layout.clone().and_then(|laid| {
            let p = laid.point_for(from)?;
            let x = self.goal_x.unwrap_or(p.x);
            let lh = laid.line_height;
            let y = if down { p.y + lh * 1.5 } else { p.y - lh * 0.5 };
            let to = if y < px(0.0) {
                0
            } else if y >= laid.height {
                end
            } else {
                laid.index_for(point(x, y))
            };
            Some((to, x))
        });
        self.apply(window, cx, true, |this| match target {
            Some((to, x)) => {
                this.editor.move_to(to, extend);
                this.goal_x = Some(x);
            }
            None => this.editor.move_by(Unit::Line, down, extend),
        });
    }

    pub(super) fn delete(
        &mut self,
        unit: Unit,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply(window, cx, false, |this| this.editor.delete(unit, forward));
    }

    /// Enter (or Shift-Enter, `soft`): a new line, or Submit in a single-line field and in a
    /// field that sends on Enter (except in lists and code blocks). Enter in an open `/` or `@`
    /// list picks its highlighted option first.
    ///
    /// While an input method composes a word, Enter takes the word as it is and nothing else:
    /// it never sends half a word, whatever the platform passes on.
    pub(super) fn enter(&mut self, soft: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.commit_composition(window, cx) {
            return;
        }
        if !soft && self.popup_pick(None, window, cx) {
            return;
        }
        let config = self.editor.config();
        let keeps_lines = matches!(
            self.editor.block_at_caret(),
            Block::List { .. } | Block::Code { .. }
        );
        if !config.multiline || (self.submit_on_enter && !soft && !keeps_lines) {
            cx.emit(TextEditorEvent::Submit);
            return;
        }
        self.apply(window, cx, false, |this| this.editor.newline());
    }

    /// Tab nests a list item (Shift-Tab un-nests it). Anywhere else the key goes on to the
    /// next binding, the kit's `FocusNext` and `FocusPrev`, so Tab moves focus as it does
    /// everywhere and a modal around the field keeps it inside (`focus::modal_keys`): never
    /// a keyboard trap, never a way out of one, never a typed tab. Tab in an open `/` or `@`
    /// list picks its highlighted option first.
    pub(super) fn indent(&mut self, deeper: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.commit_composition(window, cx) {
            return;
        }
        if deeper && self.popup_pick(None, window, cx) {
            return;
        }
        if !self.apply(window, cx, false, |this| this.editor.indent(deeper)) {
            cx.propagate();
        }
    }

    /// Takes the word being composed as it is; `false` when none is.
    fn commit_composition(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(word) = self.editor.preedit().map(|p| p.text.clone()) else {
            return false;
        };
        self.apply(window, cx, false, |t| t.editor.commit_preedit(&word));
        true
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        if self.secret {
            return;
        }
        if let Some(clip) = self.editor.copy_clip() {
            clipboard::write(&clip, cx);
        }
    }

    pub(super) fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.secret {
            return;
        }
        if let Some(clip) = self.apply(window, cx, false, |this| this.editor.cut_clip()) {
            clipboard::write(&clip, cx);
        }
    }

    pub(super) fn paste(&mut self, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !plain && let Some(take) = self.paste_files.clone().filter(|_| self.editable()) {
            // Read once: files copied, or a picture with no words beside it, are the owner's.
            if let Some(files) = clipboard::files(cx) {
                take(files, cx);
                return;
            }
        }
        let clip = clipboard::read(cx);
        self.paste_clip(&clip, plain, window, cx);
    }

    pub(super) fn paste_clip(
        &mut self,
        clip: &clipboard::Clip,
        plain: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if clip.is_empty() {
            return;
        }
        self.apply(window, cx, false, |this| {
            this.editor.paste_clip(clip, plain)
        });
    }

    pub(super) fn format(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Editor),
    ) {
        self.apply(window, cx, false, |this| f(&mut this.editor));
    }

    /// Types `@` (after a space if the caret follows a word); the mention picker opens on it
    /// when the editor has people to offer ([`TextEditor::mentions`]).
    pub(super) fn mention_someone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.editor.selection().range().start;
        let before = self
            .editor
            .text()
            .get(..at)
            .and_then(|s| s.chars().next_back());
        self.apply(window, cx, false, |t| {
            if before.is_some_and(|c| !c.is_whitespace()) {
                t.editor.insert_text(" ");
            }
            t.editor.insert_text("@");
        });
    }

    /// Runs a command from the registry ([`commands`]) on this editor. A rich-only command
    /// does nothing in a plain field, and a read-only field runs only what leaves the text as
    /// it is (Copy, Select all).
    pub fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = commands::get(id, cx) else {
            return;
        };
        let refused = self.disabled || (self.read_only && command.changes_text());
        if refused || (command.rich && !self.editor.config().rich) {
            return;
        }
        match command.effect {
            Effect::Block(block) => self.format(window, cx, |e| e.turn_into(&block)),
            Effect::Mark(mark) => self.format(window, cx, |e| e.toggle_mark(mark)),
            Effect::Edit(edit) => self.format(window, cx, |e| edit(e)),
            Effect::Action(action) => {
                let focus = self.focus.clone();
                window.focus(&focus, cx);
                window.defer(cx, move |window, cx| {
                    focus.dispatch_action(action.as_ref(), window, cx);
                });
            }
        }
    }
}
