//! The editor's actions and their default keys (docs/04 §11.2), all in the editor's key
//! context, with the link dialog's ⌘⇧U and the selection toolbar's Alt-F10 (K8b).

use gpui::actions;

use super::CONTEXT;
use crate::Shortcut;

/// The id of the editor's first shortcut: registered means all of them are.
pub(super) const FIRST: &str = "editor.left";

actions!(
    text_editor,
    [
        /// Caret one character left.
        MoveLeft,
        /// Caret one character right.
        MoveRight,
        /// Caret one line up.
        MoveUp,
        /// Caret one line down.
        MoveDown,
        /// Extend the selection one character left.
        SelectLeft,
        /// Extend the selection one character right.
        SelectRight,
        /// Extend the selection one line up.
        SelectUp,
        /// Extend the selection one line down.
        SelectDown,
        /// Caret to the previous word.
        WordLeft,
        /// Caret to the next word.
        WordRight,
        /// Extend the selection to the previous word.
        SelectWordLeft,
        /// Extend the selection to the next word.
        SelectWordRight,
        /// Caret to the start of the line.
        LineStart,
        /// Caret to the end of the line.
        LineEnd,
        /// Extend the selection to the start of the line.
        SelectLineStart,
        /// Extend the selection to the end of the line.
        SelectLineEnd,
        /// Caret to the start of the text.
        DocStart,
        /// Caret to the end of the text.
        DocEnd,
        /// Extend the selection to the start of the text.
        SelectDocStart,
        /// Extend the selection to the end of the text.
        SelectDocEnd,
        /// Delete the character before the caret (or the selection).
        Backspace,
        /// Delete the character after the caret (or the selection).
        Delete,
        /// Delete the word before the caret.
        DeleteWordLeft,
        /// Delete the word after the caret.
        DeleteWordRight,
        /// Delete to the start of the line.
        DeleteToLineStart,
        /// New line, or send in a field that sends on Enter.
        Newline,
        /// Always a new line (never sends).
        SoftNewline,
        /// Nest the list item deeper.
        Indent,
        /// Un-nest the list item.
        Outdent,
        /// Select all text.
        SelectAll,
        /// Copy the selection.
        Copy,
        /// Cut the selection.
        Cut,
        /// Paste, keeping formatting.
        Paste,
        /// Paste as plain text.
        PastePlain,
        /// Undo.
        Undo,
        /// Redo.
        Redo,
        /// Bold.
        Bold,
        /// Italic.
        Italic,
        /// Strikethrough.
        Strikethrough,
        /// Inline code.
        InlineCode,
        /// Spoiler.
        Spoiler,
        /// Bulleted list.
        BulletList,
        /// Numbered list.
        NumberedList,
        /// Quote.
        Quote,
        /// Code block.
        CodeBlock,
        /// Start a mention (types `@` and opens the picker).
        MentionSomeone,
        /// Move the selected blocks up.
        MoveBlockUp,
        /// Move the selected blocks down.
        MoveBlockDown,
        /// Duplicate the selected blocks.
        DuplicateBlock,
        /// Add a link to the selection, or edit or remove the link at the caret (the link
        /// dialog).
        EditLink,
        /// Move to the selection toolbar (WAI-ARIA's Alt-F10).
        FocusToolbar
    ]
);

const MAC: bool = cfg!(target_os = "macos");

/// `mac` on macOS, `other` elsewhere.
const fn keys(mac: &'static str, other: &'static str) -> &'static str {
    if MAC { mac } else { other }
}

/// The editor's shortcuts, all in the [`CONTEXT`] key context.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const EDIT: &str = "Text editing";
    const FORMAT: &str = "Formatting";
    const BLOCKS: &str = "Blocks";
    let c = Some(CONTEXT);
    vec![
        Shortcut::new::<MoveLeft>("editor.left", "Previous character", EDIT, "left", c),
        Shortcut::new::<MoveRight>("editor.right", "Next character", EDIT, "right", c),
        Shortcut::new::<MoveUp>("editor.up", "Line above", EDIT, "up", c),
        Shortcut::new::<MoveDown>("editor.down", "Line below", EDIT, "down", c),
        Shortcut::new::<SelectLeft>(
            "editor.select-left",
            "Select previous character",
            EDIT,
            "shift-left",
            c,
        ),
        Shortcut::new::<SelectRight>(
            "editor.select-right",
            "Select next character",
            EDIT,
            "shift-right",
            c,
        ),
        Shortcut::new::<SelectUp>("editor.select-up", "Select line above", EDIT, "shift-up", c),
        Shortcut::new::<SelectDown>(
            "editor.select-down",
            "Select line below",
            EDIT,
            "shift-down",
            c,
        ),
        Shortcut::new::<WordLeft>(
            "editor.word-left",
            "Previous word",
            EDIT,
            keys("alt-left", "ctrl-left"),
            c,
        ),
        Shortcut::new::<WordRight>(
            "editor.word-right",
            "Next word",
            EDIT,
            keys("alt-right", "ctrl-right"),
            c,
        ),
        Shortcut::new::<SelectWordLeft>(
            "editor.select-word-left",
            "Select previous word",
            EDIT,
            keys("alt-shift-left", "ctrl-shift-left"),
            c,
        ),
        Shortcut::new::<SelectWordRight>(
            "editor.select-word-right",
            "Select next word",
            EDIT,
            keys("alt-shift-right", "ctrl-shift-right"),
            c,
        ),
        Shortcut::new::<LineStart>(
            "editor.line-start",
            "Start of line",
            EDIT,
            keys("cmd-left", "home"),
            c,
        ),
        Shortcut::new::<LineEnd>(
            "editor.line-end",
            "End of line",
            EDIT,
            keys("cmd-right", "end"),
            c,
        ),
        Shortcut::new::<SelectLineStart>(
            "editor.select-line-start",
            "Select to start of line",
            EDIT,
            keys("cmd-shift-left", "shift-home"),
            c,
        ),
        Shortcut::new::<SelectLineEnd>(
            "editor.select-line-end",
            "Select to end of line",
            EDIT,
            keys("cmd-shift-right", "shift-end"),
            c,
        ),
        Shortcut::new::<DocStart>(
            "editor.doc-start",
            "Start of text",
            EDIT,
            keys("cmd-up", "ctrl-home"),
            c,
        ),
        Shortcut::new::<DocEnd>(
            "editor.doc-end",
            "End of text",
            EDIT,
            keys("cmd-down", "ctrl-end"),
            c,
        ),
        Shortcut::new::<SelectDocStart>(
            "editor.select-doc-start",
            "Select to start of text",
            EDIT,
            keys("cmd-shift-up", "ctrl-shift-home"),
            c,
        ),
        Shortcut::new::<SelectDocEnd>(
            "editor.select-doc-end",
            "Select to end of text",
            EDIT,
            keys("cmd-shift-down", "ctrl-shift-end"),
            c,
        ),
        Shortcut::new::<Backspace>(
            "editor.backspace",
            "Delete previous character",
            EDIT,
            "backspace",
            c,
        ),
        Shortcut::new::<Delete>("editor.delete", "Delete next character", EDIT, "delete", c),
        Shortcut::new::<DeleteWordLeft>(
            "editor.delete-word-left",
            "Delete previous word",
            EDIT,
            keys("alt-backspace", "ctrl-backspace"),
            c,
        ),
        Shortcut::new::<DeleteWordRight>(
            "editor.delete-word-right",
            "Delete next word",
            EDIT,
            keys("alt-delete", "ctrl-delete"),
            c,
        ),
        Shortcut::new::<DeleteToLineStart>(
            "editor.delete-line-start",
            "Delete to start of line",
            EDIT,
            keys("cmd-backspace", "ctrl-shift-backspace"),
            c,
        ),
        Shortcut::new::<Newline>("editor.newline", "New line or send", EDIT, "enter", c),
        Shortcut::new::<SoftNewline>("editor.soft-newline", "New line", EDIT, "shift-enter", c),
        Shortcut::new::<Indent>("editor.indent", "Nest list item", EDIT, "tab", c),
        Shortcut::new::<Outdent>("editor.outdent", "Un-nest list item", EDIT, "shift-tab", c),
        Shortcut::new::<SelectAll>("editor.select-all", "Select all", EDIT, "secondary-a", c),
        Shortcut::new::<Copy>("editor.copy", "Copy", EDIT, "secondary-c", c),
        Shortcut::new::<Cut>("editor.cut", "Cut", EDIT, "secondary-x", c),
        Shortcut::new::<Paste>("editor.paste", "Paste", EDIT, "secondary-v", c),
        Shortcut::new::<PastePlain>(
            "editor.paste-plain",
            "Paste as plain text",
            EDIT,
            "secondary-shift-v",
            c,
        ),
        Shortcut::new::<Undo>("editor.undo", "Undo", EDIT, "secondary-z", c),
        Shortcut::new::<Redo>(
            "editor.redo",
            "Redo",
            EDIT,
            keys("cmd-shift-z", "ctrl-y"),
            c,
        ),
        Shortcut::new::<Bold>("editor.bold", "Bold", FORMAT, "secondary-b", c),
        Shortcut::new::<Italic>("editor.italic", "Italic", FORMAT, "secondary-i", c),
        Shortcut::new::<Strikethrough>(
            "editor.strike",
            "Strikethrough",
            FORMAT,
            "secondary-shift-x",
            c,
        ),
        Shortcut::new::<InlineCode>("editor.code", "Inline code", FORMAT, "secondary-e", c),
        Shortcut::new::<Spoiler>("editor.spoiler", "Spoiler", FORMAT, "", c),
        Shortcut::new::<BulletList>(
            "editor.bullet-list",
            "Bulleted list",
            FORMAT,
            "secondary-shift-8",
            c,
        ),
        Shortcut::new::<NumberedList>(
            "editor.numbered-list",
            "Numbered list",
            FORMAT,
            "secondary-shift-7",
            c,
        ),
        Shortcut::new::<Quote>("editor.quote", "Quote", FORMAT, "secondary-shift-9", c),
        Shortcut::new::<CodeBlock>(
            "editor.code-block",
            "Code block",
            FORMAT,
            "secondary-alt-shift-c",
            c,
        ),
        Shortcut::new::<MoveBlockUp>(
            "editor.block-up",
            "Move block up",
            BLOCKS,
            "alt-shift-up",
            c,
        ),
        Shortcut::new::<MoveBlockDown>(
            "editor.block-down",
            "Move block down",
            BLOCKS,
            "alt-shift-down",
            c,
        ),
        Shortcut::new::<DuplicateBlock>(
            "editor.block-duplicate",
            "Duplicate block",
            BLOCKS,
            "secondary-d",
            c,
        ),
        Shortcut::new::<EditLink>(
            "editor.link",
            "Add or edit a link",
            FORMAT,
            "secondary-shift-u",
            c,
        ),
        Shortcut::new::<FocusToolbar>(
            "editor.toolbar",
            "Move to the formatting toolbar",
            FORMAT,
            "alt-f10",
            c,
        ),
    ]
}
