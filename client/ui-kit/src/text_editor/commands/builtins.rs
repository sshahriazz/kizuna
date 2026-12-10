//! The built-in commands, in menu order (ported from v1, slice 1.5). Each has its icon (docs/04
//! §8.4: "Icons: per command") and a description for the `/` list's rows (§9.3 *Pickers in the
//! editor*). Duplicate shares `copy` with Copy: Phosphor has no glyph of its own for it.

use std::rc::Rc;

use kizuna_rich_text::{Block, Editor, Mark};

use super::{Command, Effect, Place, id};
use crate::icon::Icon;
use crate::text_editor::{
    Copy, Cut, DuplicateBlock, EditLink, MentionSomeone, MoveBlockDown, MoveBlockUp, Paste,
    PastePlain, SelectAll,
};

const BLOCKS: &str = "Basic blocks";
const FORMAT: &str = "Format";
const INSERT: &str = "Insert";
const EDIT: &str = "Edit";
const BLOCK: &str = "Block";

/// What a built-in shows: its id, name, heading, glyph (the selection toolbar's face), icon
/// and description.
struct Shows {
    id: &'static str,
    label: &'static str,
    group: &'static str,
    glyph: &'static str,
    icon: Icon,
    description: &'static str,
}

/// A built-in `/` command.
fn builtin(
    shows: Shows,
    keywords: &[&'static str],
    shortcut: Option<&'static str>,
    effect: Effect,
) -> Command {
    Command {
        id: shows.id.into(),
        label: shows.label.into(),
        group: shows.group.into(),
        glyph: shows.glyph.into(),
        icon: Some(shows.icon),
        description: Some(shows.description.into()),
        keywords: keywords.iter().map(|&w| w.into()).collect(),
        shortcut,
        rich: true,
        place: Place::Slash,
        effect,
    }
}

/// A built-in that shows in the menus only (clipboard, block moves): typing `/cut` would be
/// odd. `rich`: rich editors only.
fn menu_only(shows: Shows, shortcut: Option<&'static str>, rich: bool, effect: Effect) -> Command {
    Command {
        place: Place::Menu,
        rich,
        ..builtin(shows, &[], shortcut, effect)
    }
}

const fn shows(
    id: &'static str,
    label: &'static str,
    group: &'static str,
    glyph: &'static str,
    icon: Icon,
    description: &'static str,
) -> Shows {
    Shows {
        id,
        label,
        group,
        glyph,
        icon,
        description,
    }
}

/// The built-in commands.
#[must_use]
pub fn builtins() -> Vec<Command> {
    use Effect::{Action as Act, Block as Turn, Mark as Fmt};
    vec![
        builtin(
            shows(id::TEXT, "Text", BLOCKS, "¶", Icon::Text, "Plain text"),
            &["paragraph", "plain"],
            None,
            Turn(Block::Paragraph),
        ),
        builtin(
            shows(
                id::BULLET,
                "Bulleted list",
                BLOCKS,
                "•",
                Icon::ListBullets,
                "A list with bullets",
            ),
            &["ul", "unordered", "bullet"],
            Some("editor.bullet-list"),
            Turn(Block::bullet()),
        ),
        builtin(
            shows(
                id::NUMBERED,
                "Numbered list",
                BLOCKS,
                "1.",
                Icon::ListNumbers,
                "A list in order",
            ),
            &["ol", "ordered"],
            Some("editor.numbered-list"),
            Turn(Block::ordered()),
        ),
        builtin(
            shows(
                id::QUOTE,
                "Quote",
                BLOCKS,
                "❝",
                Icon::Quote,
                "Words someone said",
            ),
            &["blockquote", "citation"],
            Some("editor.quote"),
            Turn(Block::Quote),
        ),
        builtin(
            shows(
                id::CODE_BLOCK,
                "Code block",
                BLOCKS,
                "{}",
                Icon::CodeBlock,
                "Lines of code",
            ),
            &["pre", "snippet", "fence"],
            Some("editor.code-block"),
            Turn(Block::code()),
        ),
        builtin(
            shows(
                id::BOLD,
                "Bold",
                FORMAT,
                "B",
                Icon::Bold,
                "Make text stand out",
            ),
            &["strong"],
            Some("editor.bold"),
            Fmt(Mark::Bold),
        ),
        builtin(
            shows(
                id::ITALIC,
                "Italic",
                FORMAT,
                "I",
                Icon::Italic,
                "Stress a word",
            ),
            &["emphasis"],
            Some("editor.italic"),
            Fmt(Mark::Italic),
        ),
        builtin(
            shows(
                id::STRIKE,
                "Strikethrough",
                FORMAT,
                "S",
                Icon::Strikethrough,
                "Cross text out",
            ),
            &["strike", "delete"],
            Some("editor.strike"),
            Fmt(Mark::Strike),
        ),
        builtin(
            shows(
                id::CODE,
                "Inline code",
                FORMAT,
                "`",
                Icon::Code,
                "Code in a sentence",
            ),
            &["monospace"],
            Some("editor.code"),
            Fmt(Mark::Code),
        ),
        builtin(
            shows(
                id::SPOILER,
                "Spoiler",
                FORMAT,
                "▒",
                Icon::EyeOff,
                "Hide text until clicked",
            ),
            &["hide", "secret"],
            Some("editor.spoiler"),
            Fmt(Mark::Spoiler),
        ),
        builtin(
            shows(
                id::LINK,
                "Link…",
                INSERT,
                "↗",
                Icon::Link,
                "Link text to an address",
            ),
            &["url", "href", "address"],
            Some("editor.link"),
            Act(Box::new(EditLink)),
        ),
        builtin(
            shows(
                id::MENTION,
                "Mention someone",
                INSERT,
                "@",
                Icon::At,
                "Let someone know",
            ),
            &["person", "user", "at"],
            None,
            Act(Box::new(MentionSomeone)),
        ),
        menu_only(
            shows(
                id::CUT,
                "Cut",
                EDIT,
                "",
                Icon::Cut,
                "Copy the selection and remove it",
            ),
            Some("editor.cut"),
            false,
            Act(Box::new(Cut)),
        ),
        menu_only(
            shows(id::COPY, "Copy", EDIT, "", Icon::Copy, "Copy the selection"),
            Some("editor.copy"),
            false,
            Act(Box::new(Copy)),
        ),
        menu_only(
            shows(
                id::PASTE,
                "Paste",
                EDIT,
                "",
                Icon::Paste,
                "Paste what you copied",
            ),
            Some("editor.paste"),
            false,
            Act(Box::new(Paste)),
        ),
        menu_only(
            shows(
                id::PASTE_PLAIN,
                "Paste as plain text",
                EDIT,
                "",
                Icon::PasteText,
                "Paste without formatting",
            ),
            Some("editor.paste-plain"),
            false,
            Act(Box::new(PastePlain)),
        ),
        menu_only(
            shows(
                id::SELECT_ALL,
                "Select all",
                EDIT,
                "",
                Icon::SelectAll,
                "Select all the text",
            ),
            Some("editor.select-all"),
            false,
            Act(Box::new(SelectAll)),
        ),
        menu_only(
            shows(
                id::MOVE_UP,
                "Move up",
                BLOCK,
                "↑",
                Icon::ArrowUp,
                "Move the block up",
            ),
            Some("editor.block-up"),
            true,
            Act(Box::new(MoveBlockUp)),
        ),
        menu_only(
            shows(
                id::MOVE_DOWN,
                "Move down",
                BLOCK,
                "↓",
                Icon::ArrowDown,
                "Move the block down",
            ),
            Some("editor.block-down"),
            true,
            Act(Box::new(MoveBlockDown)),
        ),
        menu_only(
            shows(
                id::DUPLICATE,
                "Duplicate",
                BLOCK,
                "⧉",
                Icon::Copy,
                "Copy the block below it",
            ),
            Some("editor.block-duplicate"),
            true,
            Act(Box::new(DuplicateBlock)),
        ),
        menu_only(
            shows(
                id::DELETE,
                "Delete block",
                BLOCK,
                "⌫",
                Icon::Trash,
                "Remove the block",
            ),
            None,
            true,
            Effect::Edit(Rc::new(Editor::delete_blocks)),
        ),
    ]
}
