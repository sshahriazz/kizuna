//! The editor's command registry (ported from v1, slice 1.5): one list that feeds the `/`
//! menu, the context and block menus (K15's `MenuItem`s, K8b), the selection toolbar and
//! (through the shortcut ids) the key caps and the ⌘/ sheet;
//! [`super::TextEditor::run_command`] runs a command by id.
//!
//! Apps add their own commands with [`register`]; a command runs on the model
//! ([`Effect::Edit`]) or dispatches an action to the focused editor. The built-ins are
//! [`builtins`].

mod builtins;

use std::rc::Rc;

use gpui::{Action, App, Global, SharedString};
use kizuna_rich_text::{Block, Editor, Mark};

pub use builtins::builtins;

use crate::icon::Icon;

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
    /// The selection toolbar's face for it (B, I, S, `), and a custom command's lead in the
    /// `/` list when it has no icon.
    pub glyph: SharedString,
    /// Its icon in the `/` list (docs/04 §9.3 *Pickers in the editor*).
    pub icon: Option<Icon>,
    /// What it does, under its name in the `/` list (`small`, `text-muted`).
    pub description: Option<SharedString>,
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
            icon: None,
            description: None,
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

    /// Its icon in the `/` list, in place of its glyph.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// What it does, under its name in the `/` list.
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Whether running it changes the text: every command but Copy and Select all. A
    /// read-only field runs only those that don't.
    #[must_use]
    pub fn changes_text(&self) -> bool {
        self.id != id::COPY && self.id != id::SELECT_ALL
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
pub struct Commands(Rc<[Command]>);

impl Global for Commands {}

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
    pub const LINK: &str = "insert.link";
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
    /// "Format" choices, in menu order.
    pub const FORMATS: [&str; 6] = [BOLD, ITALIC, STRIKE, CODE, SPOILER, LINK];
    /// The selection toolbar's tools, in order (docs/04 §9.3: B, I, S, mono and the link).
    pub const TOOLBAR: [&str; 5] = [BOLD, ITALIC, STRIKE, CODE, LINK];
    /// Clipboard and selection.
    pub const EDITING: [&str; 5] = [CUT, COPY, PASTE, PASTE_PLAIN, SELECT_ALL];
    /// Whole-block commands.
    pub const BLOCKS: [&str; 4] = [MOVE_UP, MOVE_DOWN, DUPLICATE, DELETE];
}

thread_local! {
    /// The built-ins, built once (a command holds `Rc`s and boxed actions, so per thread).
    static BUILTINS: Rc<[Command]> = builtins().into();
}

/// Every command: the app's registry, or the built-ins while nothing has been registered.
fn all(cx: &App) -> Rc<[Command]> {
    match cx.try_global::<Commands>() {
        Some(c) => Rc::clone(&c.0),
        None => BUILTINS.with(Rc::clone),
    }
}

/// Adds `command` (replacing one with the same id).
pub fn register(command: Command, cx: &mut App) {
    let mut list = all(cx).to_vec();
    list.retain(|c| c.id != command.id);
    list.push(command);
    cx.set_global(Commands(list.into()));
}

/// The command with this id.
#[must_use]
pub fn get(id: &str, cx: &App) -> Option<Command> {
    all(cx).iter().find(|c| c.id == id).cloned()
}

/// Commands for an editor with this model, in registry order.
#[must_use]
pub fn available(editor: &Editor, cx: &App) -> Vec<Command> {
    let rich = editor.config().rich;
    all(cx)
        .iter()
        .filter(|c| rich || !c.rich)
        .cloned()
        .collect()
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
        for group in [
            &id::TURN_INTO[..],
            &id::FORMATS,
            &id::TOOLBAR,
            &id::EDITING,
            &id::BLOCKS,
        ] {
            for name in group {
                assert!(all.iter().any(|c| c.id == *name), "{name} is a builtin");
            }
        }
    }

    #[test]
    fn every_builtin_has_an_icon_and_says_what_it_does() {
        for c in builtins() {
            assert!(c.icon.is_some(), "{} has an icon", c.id);
            let about = c.description.unwrap_or_default();
            assert!(
                !about.is_empty() && !about.ends_with('.'),
                "{}: {about:?}",
                c.id
            );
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
