//! The editor's command registry (ported from v1, slice 1.5): one list that feeds the `/`
//! menu, the context and block menus, the selection toolbar and (through the shortcut ids)
//! the key caps and the ⌘/ sheet. The menus read it as menu items once the v2 menus exist
//! (K8b, on K15's `MenuItem`); [`super::TextEditor::run_command`] runs a command by id.
//!
//! Apps add their own commands with [`register`]; a command runs on the model
//! ([`Effect::Edit`]) or dispatches an action to the focused editor.

use std::rc::Rc;

use gpui::{Action, App, Global, SharedString};
use kizuna_rich_text::{Block, Editor, Mark};

use super::{
    Copy, Cut, DuplicateBlock, MentionSomeone, MoveBlockDown, MoveBlockUp, Paste, PastePlain,
    SelectAll,
};

/// What running a command does.
pub enum Effect {
    /// Turns the selected blocks into this type (never toggles back).
    Block(Block),
    /// Toggles a format on the selection or for what is typed next.
    Mark(Mark),
    /// Changes the model directly (custom commands).
    Edit(Rc<dyn Fn(&mut Editor)>),
    /// Dispatches an editor action (clipboard, dialogs, block moves).
    Action(Box<dyn Action>),
}

impl Clone for Effect {
    fn clone(&self) -> Self {
        match self {
            Self::Block(b) => Self::Block(b.clone()),
            Self::Mark(m) => Self::Mark(*m),
            Self::Edit(f) => Self::Edit(f.clone()),
            Self::Action(a) => Self::Action(a.boxed_clone()),
        }
    }
}

/// Where a command shows up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The `/` menu (and the menus below).
    Slash,
    /// Menus only (clipboard, block moves): typing `/cut` would be odd.
    Menu,
}

#[derive(Clone)]
pub struct Command {
    pub id: SharedString,
    pub label: SharedString,
    /// Heading in the `/` menu.
    pub group: SharedString,
    pub glyph: SharedString,
    pub keywords: Vec<SharedString>,
    /// Its shortcut's id in the shortcut registry, for key caps.
    pub shortcut: Option<&'static str>,
    /// Rich editors only (formatting, blocks).
    pub rich: bool,
    pub place: Place,
    pub effect: Effect,
}

impl Command {
    /// A custom `/` command that edits the model.
    pub fn custom(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        glyph: impl Into<SharedString>,
        edit: impl Fn(&mut Editor) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group: "Custom".into(),
            glyph: glyph.into(),
            keywords: Vec::new(),
            shortcut: None,
            rich: true,
            place: Place::Slash,
            effect: Effect::Edit(Rc::new(edit)),
        }
    }

    #[must_use]
    pub fn keywords(mut self, words: &[&'static str]) -> Self {
        self.keywords = words.iter().map(|&w| w.into()).collect();
        self
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = group.into();
        self
    }

    /// Whether a format or block command is on at the caret (a menu's check mark, a toolbar
    /// button's selected state); `None` for the others.
    #[must_use]
    pub fn is_on(&self, editor: &Editor) -> Option<bool> {
        match &self.effect {
            Effect::Mark(m) => Some(editor.mark_active(*m)),
            Effect::Block(b) => Some(editor.block_at_caret().same_kind(b)),
            Effect::Edit(_) | Effect::Action(_) => None,
        }
    }
}

/// Every command, built-ins first.
pub struct Commands(Vec<Command>);

impl Global for Commands {}

fn builtin(
    id: &'static str,
    label: &'static str,
    group: &'static str,
    glyph: &'static str,
    keywords: &[&'static str],
    shortcut: Option<&'static str>,
    effect: Effect,
) -> Command {
    Command {
        id: id.into(),
        label: label.into(),
        group: group.into(),
        glyph: glyph.into(),
        keywords: keywords.iter().map(|&w| w.into()).collect(),
        shortcut,
        rich: true,
        place: Place::Slash,
        effect,
    }
}

const BLOCKS: &str = "Basic blocks";
const FORMAT: &str = "Format";
const INSERT: &str = "Insert";
const EDIT: &str = "Edit";
const BLOCK: &str = "Block";

/// Ids of the built-in commands the menus refer to.
pub mod id {
    pub const TEXT: &str = "turn.text";
    pub const BULLET: &str = "turn.bullet";
    pub const NUMBERED: &str = "turn.numbered";
    pub const QUOTE: &str = "turn.quote";
    pub const CODE_BLOCK: &str = "turn.code";
    pub const BOLD: &str = "format.bold";
    pub const ITALIC: &str = "format.italic";
    pub const STRIKE: &str = "format.strike";
    pub const CODE: &str = "format.code";
    pub const SPOILER: &str = "format.spoiler";
    pub const MENTION: &str = "insert.mention";
    pub const CUT: &str = "edit.cut";
    pub const COPY: &str = "edit.copy";
    pub const PASTE: &str = "edit.paste";
    pub const PASTE_PLAIN: &str = "edit.paste-plain";
    pub const SELECT_ALL: &str = "edit.select-all";
    pub const MOVE_UP: &str = "block.up";
    pub const MOVE_DOWN: &str = "block.down";
    pub const DUPLICATE: &str = "block.duplicate";
    pub const DELETE: &str = "block.delete";

    /// "Turn into" choices, in menu order.
    pub const TURN_INTO: [&str; 5] = [TEXT, BULLET, NUMBERED, QUOTE, CODE_BLOCK];
    /// "Format" choices, in menu order (K8b adds the link).
    pub const FORMATS: [&str; 5] = [BOLD, ITALIC, STRIKE, CODE, SPOILER];
    /// Clipboard and selection.
    pub const EDITING: [&str; 5] = [CUT, COPY, PASTE, PASTE_PLAIN, SELECT_ALL];
    /// Whole-block commands.
    pub const BLOCKS: [&str; 4] = [MOVE_UP, MOVE_DOWN, DUPLICATE, DELETE];
}

/// The built-in commands.
#[must_use]
pub fn builtins() -> Vec<Command> {
    use Effect::{Action as Act, Block as Turn, Mark as Fmt};
    let menu_only = |mut c: Command, rich: bool| {
        c.place = Place::Menu;
        c.rich = rich;
        c
    };
    vec![
        builtin(
            id::TEXT,
            "Text",
            BLOCKS,
            "¶",
            &["paragraph", "plain"],
            None,
            Turn(Block::Paragraph),
        ),
        builtin(
            id::BULLET,
            "Bulleted list",
            BLOCKS,
            "•",
            &["ul", "unordered", "bullet"],
            Some("editor.bullet-list"),
            Turn(Block::bullet()),
        ),
        builtin(
            id::NUMBERED,
            "Numbered list",
            BLOCKS,
            "1.",
            &["ol", "ordered"],
            Some("editor.numbered-list"),
            Turn(Block::ordered()),
        ),
        builtin(
            id::QUOTE,
            "Quote",
            BLOCKS,
            "❝",
            &["blockquote", "citation"],
            Some("editor.quote"),
            Turn(Block::Quote),
        ),
        builtin(
            id::CODE_BLOCK,
            "Code block",
            BLOCKS,
            "{}",
            &["pre", "snippet", "fence"],
            Some("editor.code-block"),
            Turn(Block::code()),
        ),
        builtin(
            id::BOLD,
            "Bold",
            FORMAT,
            "B",
            &["strong"],
            Some("editor.bold"),
            Fmt(Mark::Bold),
        ),
        builtin(
            id::ITALIC,
            "Italic",
            FORMAT,
            "I",
            &["emphasis"],
            Some("editor.italic"),
            Fmt(Mark::Italic),
        ),
        builtin(
            id::STRIKE,
            "Strikethrough",
            FORMAT,
            "S",
            &["strike", "delete"],
            Some("editor.strike"),
            Fmt(Mark::Strike),
        ),
        builtin(
            id::CODE,
            "Inline code",
            FORMAT,
            "`",
            &["monospace"],
            Some("editor.code"),
            Fmt(Mark::Code),
        ),
        builtin(
            id::SPOILER,
            "Spoiler",
            FORMAT,
            "▒",
            &["hide", "secret"],
            Some("editor.spoiler"),
            Fmt(Mark::Spoiler),
        ),
        builtin(
            id::MENTION,
            "Mention someone",
            INSERT,
            "@",
            &["person", "user", "at"],
            None,
            Act(Box::new(MentionSomeone)),
        ),
        menu_only(
            builtin(
                id::CUT,
                "Cut",
                EDIT,
                "",
                &[],
                Some("editor.cut"),
                Act(Box::new(Cut)),
            ),
            false,
        ),
        menu_only(
            builtin(
                id::COPY,
                "Copy",
                EDIT,
                "",
                &[],
                Some("editor.copy"),
                Act(Box::new(Copy)),
            ),
            false,
        ),
        menu_only(
            builtin(
                id::PASTE,
                "Paste",
                EDIT,
                "",
                &[],
                Some("editor.paste"),
                Act(Box::new(Paste)),
            ),
            false,
        ),
        menu_only(
            builtin(
                id::PASTE_PLAIN,
                "Paste as plain text",
                EDIT,
                "",
                &[],
                Some("editor.paste-plain"),
                Act(Box::new(PastePlain)),
            ),
            false,
        ),
        menu_only(
            builtin(
                id::SELECT_ALL,
                "Select all",
                EDIT,
                "",
                &[],
                Some("editor.select-all"),
                Act(Box::new(SelectAll)),
            ),
            false,
        ),
        menu_only(
            builtin(
                id::MOVE_UP,
                "Move up",
                BLOCK,
                "↑",
                &[],
                Some("editor.block-up"),
                Act(Box::new(MoveBlockUp)),
            ),
            true,
        ),
        menu_only(
            builtin(
                id::MOVE_DOWN,
                "Move down",
                BLOCK,
                "↓",
                &[],
                Some("editor.block-down"),
                Act(Box::new(MoveBlockDown)),
            ),
            true,
        ),
        menu_only(
            builtin(
                id::DUPLICATE,
                "Duplicate",
                BLOCK,
                "⧉",
                &[],
                Some("editor.block-duplicate"),
                Act(Box::new(DuplicateBlock)),
            ),
            true,
        ),
        menu_only(
            builtin(
                id::DELETE,
                "Delete block",
                BLOCK,
                "⌫",
                &[],
                None,
                Effect::Edit(Rc::new(Editor::delete_blocks)),
            ),
            true,
        ),
    ]
}

fn ensure(cx: &mut App) {
    if !cx.has_global::<Commands>() {
        cx.set_global(Commands(builtins()));
    }
}

/// Adds `command` (replacing one with the same id).
pub fn register(command: Command, cx: &mut App) {
    ensure(cx);
    let list = &mut cx.global_mut::<Commands>().0;
    list.retain(|c| c.id != command.id);
    list.push(command);
}

/// The command with this id.
#[must_use]
pub fn get(id: &str, cx: &App) -> Option<Command> {
    match cx.try_global::<Commands>() {
        Some(c) => c.0.iter().find(|c| c.id == id).cloned(),
        None => builtins().into_iter().find(|c| c.id == id),
    }
}

/// Commands for an editor with this model, in registry order.
#[must_use]
pub fn available(editor: &Editor, cx: &App) -> Vec<Command> {
    let all = match cx.try_global::<Commands>() {
        Some(c) => c.0.clone(),
        None => builtins(),
    };
    let rich = editor.config().rich;
    all.into_iter().filter(|c| rich || !c.rich).collect()
}

#[cfg(test)]
mod tests {
    use kizuna_rich_text::Config;

    use super::*;

    #[test]
    fn builtins_have_unique_ids_and_the_menus_name_only_builtins() {
        let all = builtins();
        for (i, c) in all.iter().enumerate() {
            assert!(
                all[..i].iter().all(|o| o.id != c.id),
                "{} is listed once",
                c.id
            );
        }
        for group in [&id::TURN_INTO[..], &id::FORMATS, &id::EDITING, &id::BLOCKS] {
            for name in group {
                assert!(all.iter().any(|c| c.id == *name), "{name} is a builtin");
            }
        }
    }

    #[test]
    fn plain_fields_get_only_the_commands_that_suit_them() {
        let all = builtins();
        let for_plain: Vec<&str> = all.iter().filter(|c| !c.rich).map(|c| &*c.id).collect();
        assert_eq!(for_plain, id::EDITING);
        let rich = Editor::new(Config::RICH);
        let bold = all.iter().find(|c| c.id == id::BOLD).expect("bold");
        assert_eq!(bold.is_on(&rich), Some(false));
        let mut bolded = Editor::new(Config::RICH);
        bolded.insert_text("on");
        bolded.select(0, 2);
        bolded.toggle_mark(Mark::Bold);
        bolded.move_to(1, false);
        assert_eq!(bold.is_on(&bolded), Some(true), "on at the caret");
        let cut = all.iter().find(|c| c.id == id::CUT).expect("cut");
        assert_eq!(cut.is_on(&rich), None, "an action has no on state");
    }
}
