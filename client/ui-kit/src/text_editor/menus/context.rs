//! The context menu and the block menu (docs/04 §9.9 *Menu*; v1's, rebuilt on K15's [`Menu`]).
//!
//! The context menu opens under the pointer on the right button (or Ctrl-click on macOS),
//! moving the caret there first when the press is outside the selection, and under the caret
//! on Shift-F10 or the Menu key. It holds the clipboard and selection commands, then, in the
//! rich editor, "Format", "Turn into" and "Block" submenus. The block menu opens from the
//! block handle: "Turn into" and the whole-block commands, "Delete block" destructive.
//!
//! Every item is a command from the registry ([`commands`]): its label, its shortcut's keys,
//! whether it is on (a format is a checked item, the block type a chosen one). A command that
//! can't run here is a disabled item that says why ("Select some text first."): the arrows
//! still reach it, screen readers hear the reason, and choosing it does nothing (§10.3).
//! Choosing an item closes the menu, focus goes back to the editor, and the command runs on
//! the selection.

use gpui::{App, Context, Pixels, Point, WeakEntity, Window};

use crate::menu::{self, Menu, MenuEntry, MenuItem, item, separator};
use crate::overlay::Kind;
use crate::text_editor::TextEditor;
use crate::text_editor::commands::{self, Effect, id};
use crate::traits::Disableable as _;

/// Ctrl-click opens the context menu on macOS, as the right button does.
const MAC: bool = cfg!(target_os = "macos");

impl TextEditor {
    /// The context menu under the pointer at `at`. A press outside the selection moves the
    /// caret there first, so the commands act where the menu was opened.
    pub(in crate::text_editor) fn context_menu_at(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        window.focus(&self.focus, cx);
        if let Some(pos) = self.index_at(at) {
            let range = self.editor.selection().range();
            if !(range.start <= pos && pos <= range.end) {
                self.apply(window, cx, false, |t| t.editor.move_to(pos, false));
            }
        }
        let entries = self.context_entries(cx);
        self.open_menu("Text actions", entries, menu::at_pointer(at), window, cx);
    }

    /// Shift-F10 or the Menu key: the context menu under the caret, its first item
    /// highlighted.
    pub(in crate::text_editor) fn context_menu_at_caret(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = self.editor.selection().head;
        let caret = self.caret_bounds(head).unwrap_or_default();
        let entries = self.context_entries(cx);
        self.open_menu("Text actions", entries, menu::below(caret), window, cx);
    }

    /// Whether a press with these modifiers opens the context menu rather than placing the
    /// caret (Ctrl-click on macOS).
    pub(in crate::text_editor) const fn is_context_click(modifiers: &gpui::Modifiers) -> bool {
        MAC && modifiers.control
    }

    /// The block handle's menu for line `line`, under the pointer at `at` (rich, editable
    /// fields only). The caret moves to that line first unless the selection already covers
    /// it.
    pub(super) fn block_menu(
        &mut self,
        line: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_handles() {
            return;
        }
        window.focus(&self.focus, cx);
        self.select_line_for_block(line, window, cx);
        let this = cx.weak_entity();
        let mut entries = vec![
            item("menu.turn-into", "Turn into")
                .submenu(self.command_entries(&id::TURN_INTO, &this, cx))
                .entry(),
            separator(),
        ];
        entries.extend(self.block_entries(&this, cx));
        self.open_menu("Block actions", entries, menu::at_pointer(at), window, cx);
    }

    /// Puts the caret on line `line` unless the selection already covers it.
    pub(super) fn select_line_for_block(
        &mut self,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let doc = self.editor.document();
        let Some(start) = doc.lines().get(line).map(|l| l.range.start) else {
            return;
        };
        let range = self.editor.selection().range();
        let (first, last) = (doc.line_at(range.start), doc.line_at(range.end));
        if !(first <= line && line <= last) {
            self.apply(window, cx, false, |t| t.editor.move_to(start, false));
        }
    }

    /// Opens `entries` as a menu at `place`; focus goes into it and back to the editor when it
    /// closes. The list, the handle's hover and the toolbar make way.
    fn open_menu(
        &mut self,
        label: &'static str,
        entries: Vec<MenuEntry>,
        place: crate::overlay::Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_popup(cx);
        self.menus.hover_line = None;
        self.menus.menu.open(
            Kind::Menu,
            |t: &mut Self| &mut t.menus.menu,
            move |window, cx| Menu::new(label, entries, place, window, cx).context(),
            window,
            cx,
        );
    }

    /// The context menu: the clipboard and selection commands, then (rich, editable) the
    /// Format, Turn into and Block submenus.
    fn context_entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let this = cx.weak_entity();
        let mut entries = self.command_entries(&id::EDITING, &this, cx);
        if self.editor.config().rich && self.editable() {
            entries.push(separator());
            let sub = |key: &'static str, label: &'static str, entries: Vec<MenuEntry>| {
                item(key, label).submenu(entries).entry()
            };
            entries.push(sub(
                "menu.format",
                "Format",
                self.command_entries(&id::FORMATS, &this, cx),
            ));
            entries.push(sub(
                "menu.turn-into",
                "Turn into",
                self.command_entries(&id::TURN_INTO, &this, cx),
            ));
            entries.push(sub("menu.block", "Block", self.block_entries(&this, cx)));
        }
        entries
    }

    /// Move up, Move down and Duplicate, then Delete block (destructive).
    fn block_entries(&self, this: &WeakEntity<Self>, cx: &App) -> Vec<MenuEntry> {
        let (moves, delete) = id::BLOCKS.split_at(id::BLOCKS.len() - 1);
        let mut entries = self.command_entries(moves, this, cx);
        entries.push(separator());
        entries.extend(
            delete
                .iter()
                .filter_map(|id| self.command_item(id, this, cx))
                .map(|item| item.destructive().entry()),
        );
        entries
    }

    /// The commands `ids` that suit this editor, as menu items.
    fn command_entries(&self, ids: &[&str], this: &WeakEntity<Self>, cx: &App) -> Vec<MenuEntry> {
        ids.iter()
            .filter_map(|id| self.command_item(id, this, cx))
            .map(MenuItem::entry)
            .collect()
    }

    /// Command `id` as a menu item: its label and keys, its on state, why it can't run (if it
    /// can't), and running it on this editor when chosen.
    fn command_item(&self, id: &str, this: &WeakEntity<Self>, cx: &App) -> Option<MenuItem> {
        let command = commands::get(id, cx)?;
        if command.rich && !self.editor.config().rich {
            return None;
        }
        let mut entry = item(command.id.clone(), command.label.clone());
        if let Some(shortcut) = command.shortcut {
            entry = entry.shortcut(shortcut);
        }
        if let Some(on) = command.is_on(&self.editor) {
            entry = match command.effect {
                Effect::Block(_) => entry.chosen(on),
                _ => entry.checked(on),
            };
        }
        if let Some(why) = self.why_not(&command.id) {
            entry = entry.disabled(true).reason(why);
        }
        let (this, id) = (this.clone(), command.id.clone());
        Some(entry.on_choose(move |window, cx| {
            this.update(cx, |t, cx| t.run_command(&id, window, cx)).ok();
        }))
    }

    /// Why command `id` can't run in this editor now, if it can't.
    fn why_not(&self, command: &str) -> Option<&'static str> {
        let empty = self.editor.selection().is_empty();
        match command {
            id::CUT | id::COPY if self.secret => Some("A secret can't be copied."),
            id::CUT | id::COPY if empty => Some("Select some text first."),
            id::CUT | id::PASTE | id::PASTE_PLAIN if self.read_only => {
                Some("This text can't be changed.")
            }
            _ => None,
        }
    }
}
