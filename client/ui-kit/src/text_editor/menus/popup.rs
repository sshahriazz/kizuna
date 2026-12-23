//! The `/` command list, the `@` mention picker (docs/04 §9.3 *Pickers*; ported from v1) and the
//! `:` emoji list (§8.8.4). Their options are [`super::mentions`]' and [`super::emoji`]'s.
//! Menus (§9.9) anchored at the trigger's sigil, opening above it (below when there is no room
//! above), that follow what is typed while focus stays in the editor: ↑ ↓ move the highlight and
//! wrap, Enter or Tab pick it, Esc closes the list until the caret leaves that trigger, and the
//! model ends a trigger at a space. With nothing matching, Enter and Tab do what they always do
//! (the emoji list closes then: `:` is a character people type); while the people matching are
//! still being asked for, with none to pick yet, they do nothing
//! ([`super::mentions::MentionSource::searching`]).
//!
//! While an input method composes a word (Japanese, Chinese) there is no trigger, so the list
//! closes and every key is the input method's; a list Esc closed stays closed after it.
//!
//! The list's view is [`super::list`].
//!
//! Screen readers hear the options as the field's own list box (WAI-ARIA's combobox pattern):
//! synthetic options under the field, the highlighted one its active descendant, and the field
//! expanded. GPUI announces an active descendant only under the focused node, and the list is
//! drawn deferred, outside it, so the drawn rows stay out of the tree.

use gpui::{
    A11ySubtreeBuilder, AnyElement, App, AppContext as _, Context, Role, SharedString, Window,
    accesskit,
};
use kizuna_rich_text::{Mention, Trigger, TriggerKind};

use super::list::{ListRows, Suggestions};
use super::mentions::{mention_choice, mention_key};
use super::suggest::{Choice, Suggest};
use super::{emoji, stacked};
use crate::focus::Step;
use crate::overlay::{Kind, next_z};
use crate::text_editor::TextEditor;
use crate::text_editor::commands::{self, Place as Where};

/// The open `/`, `@` or `:` list.
pub(in crate::text_editor) struct Popup {
    pub trigger: Trigger,
    pub list: Suggest,
    /// The mentions behind the `@` list's options (an option's id is [`mention_key`]).
    pub people: Vec<Mention>,
    /// What it says when nothing matches.
    pub empty: SharedString,
}

/// What screen readers get of an open list.
pub(in crate::text_editor) struct Listed {
    /// Each option's id, name and second line.
    options: Vec<(SharedString, SharedString, Option<SharedString>)>,
    active: usize,
    empty: SharedString,
}

impl TextEditor {
    /// `:` and two characters open the emoji list, and `:thumbs-up:` becomes its emoji as its
    /// closing `:` is typed (the composer).
    #[must_use]
    pub const fn emoji_shortcodes(mut self) -> Self {
        self.menus.emoji = true;
        self
    }

    /// The `:` just typed closed a shortcode the kit knows: it becomes its emoji.
    pub(in crate::text_editor) fn close_shortcode(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.menus.emoji {
            return;
        }
        let Some(closed) = self.editor.closed_shortcode() else {
            return;
        };
        if let Some(found) = emoji::exact(&closed.query, cx) {
            self.apply(window, cx, false, |t| {
                t.editor.complete_text(&closed, &found);
            });
            emoji::count(&found, cx);
        }
    }

    /// Whether the `/`, `@` or `:` list is open.
    #[must_use]
    pub fn popup_open(&self) -> bool {
        self.menus.popup.is_some()
    }

    /// The open list's options by label, the highlighted one marked `>` (tests and the
    /// Gallery).
    #[must_use]
    pub fn popup_options(&self) -> Vec<String> {
        self.menus.popup.as_ref().map_or_else(Vec::new, |p| {
            let active = p.list.active_pos();
            p.list
                .shown()
                .enumerate()
                .map(|(i, c)| format!("{}{}", if i == active { ">" } else { " " }, c.label))
                .collect()
        })
    }

    /// Opens, refilters or closes the list after a change (every change: `apply`, and
    /// `update_editor`).
    pub(in crate::text_editor) fn sync_popup(&mut self, cx: &mut Context<Self>) {
        let trigger = if self.editable() {
            self.editor.trigger()
        } else {
            None
        };
        // Composing, there is no trigger, but the caret hasn't left it either.
        let composing = self.editor.preedit().is_some();
        if !composing && trigger.as_ref().map(|t| t.range.start) != self.menus.dismissed {
            self.menus.dismissed = None;
        }
        let Some(trigger) = trigger.filter(|_| self.menus.dismissed.is_none()) else {
            self.close_popup(cx);
            return;
        };
        let same = self.menus.popup.as_ref().is_some_and(|p| {
            p.trigger.kind == trigger.kind && p.trigger.range.start == trigger.range.start
        });
        match trigger.kind {
            TriggerKind::Slash => match self.menus.popup.as_mut().filter(|_| same) {
                Some(p) => {
                    p.list.set_query(&trigger.query);
                    p.trigger = trigger;
                }
                None => {
                    let list = Suggest::new(slash_choices(self, cx), &trigger.query);
                    self.menus.popup = Some(Popup {
                        trigger,
                        list,
                        people: Vec::new(),
                        empty: empty_text(TriggerKind::Slash).into(),
                    });
                }
            },
            TriggerKind::Mention => {
                let Some(source) = self.menus.people.clone() else {
                    self.close_popup(cx);
                    return;
                };
                let found = source.search(&trigger.query, cx);
                let choices: Vec<Choice> = found.iter().map(mention_choice).collect();
                let people = found.into_iter().map(|o| o.mention).collect();
                let empty = source
                    .nothing(&trigger.query, cx)
                    .unwrap_or_else(|| empty_text(TriggerKind::Mention).into());
                self.relist(same, trigger, choices, people, empty);
            }
            TriggerKind::Emoji => {
                let choices = if self.menus.emoji {
                    emoji::choices(&trigger.query, cx)
                } else {
                    Vec::new()
                };
                if choices.is_empty() {
                    self.close_popup(cx);
                    return;
                }
                self.relist(same, trigger, choices, Vec::new(), SharedString::default());
            }
        }
        self.show_list(cx);
    }

    /// `trigger`'s list, filtered already, now holds `choices`. A new query highlights its
    /// best match, as the `/` list does (v1's `set_query`), even after ↑ ↓ or hover moved the
    /// highlight; a fresh answer to the same query keeps it on the same option as the answers
    /// change order. `same`: the list open is this trigger's.
    fn relist(
        &mut self,
        same: bool,
        trigger: Trigger,
        choices: Vec<Choice>,
        people: Vec<Mention>,
        empty: SharedString,
    ) {
        match self.menus.popup.as_mut().filter(|_| same) {
            Some(p) => {
                if p.trigger.query == trigger.query {
                    p.list.set_items(choices, "");
                } else {
                    p.list = Suggest::new(choices, "");
                }
                p.people = people;
                p.trigger = trigger;
                p.empty = empty;
            }
            None => {
                self.menus.popup = Some(Popup {
                    trigger,
                    list: Suggest::new(choices, ""),
                    people,
                    empty,
                });
            }
        }
    }

    /// Hands the open list's options to its view (making one if none is open). Its place is
    /// set as it is drawn ([`Self::list_element`]).
    fn show_list(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.menus.popup.as_ref() else {
            return;
        };
        let shown = ListRows::of(p);
        let editor = cx.weak_entity();
        let reuse = self
            .menus
            .list
            .as_ref()
            .filter(|v| v.read(cx).shown.is_open() && v.read(cx).kind == shown.kind);
        match reuse {
            Some(view) => view.update(cx, |list, cx| {
                list.set(shown);
                cx.notify();
            }),
            None => {
                let view = cx.new(|cx| Suggestions::new(editor, shown, cx));
                self.menus.list = Some(view);
                self.menus.list_z = next_z(cx);
            }
        }
        cx.notify();
    }

    /// Closes the list (it fades out where it is).
    pub(in crate::text_editor) fn close_popup(&mut self, cx: &mut Context<Self>) {
        if self.menus.popup.take().is_none() {
            return;
        }
        if let Some(view) = &self.menus.list {
            view.read(cx).shown.close();
            view.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    /// Closes the list at once, with no exit: an option was chosen, and the result is the
    /// feedback (§7.3 row 10, as a K15 menu does).
    fn close_popup_now(&mut self, cx: &mut Context<Self>) {
        self.menus.popup = None;
        if let Some(view) = self.menus.list.take() {
            view.read(cx).shown.close_now();
        }
        cx.notify();
    }

    /// Moves the highlight; `false` when no list is open.
    pub(in crate::text_editor) fn popup_step(
        &mut self,
        step: Step,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.menus.popup.as_mut() else {
            return false;
        };
        p.list.step(step);
        self.show_list(cx);
        true
    }

    /// Esc: closes the list until the caret leaves this trigger; `false` when none is open.
    pub(in crate::text_editor) fn popup_dismiss(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(start) = self.menus.popup.as_ref().map(|p| p.trigger.range.start) else {
            return false;
        };
        self.close_popup(cx);
        self.menus.dismissed = Some(start);
        true
    }

    /// Picks option `pos` (or the highlighted one): a command runs where its trigger was, a
    /// person becomes a chip. `false` when no list is open or nothing matches; while who matches
    /// is still being asked for the key is taken and nothing happens.
    pub(in crate::text_editor) fn popup_pick(
        &mut self,
        pos: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.menus.popup.as_mut() else {
            return false;
        };
        if let Some(pos) = pos {
            p.list.select(pos);
        }
        let Some(choice) = p.list.active().cloned() else {
            let people = p.trigger.kind == TriggerKind::Mention;
            let source = self.menus.people.as_ref().filter(|_| people);
            return source.is_some_and(|s| s.searching(&p.trigger.query, cx));
        };
        let trigger = p.trigger.clone();
        let person = p
            .people
            .iter()
            .find(|m| mention_key(m) == choice.id)
            .cloned();
        self.close_popup_now(cx);
        match trigger.kind {
            TriggerKind::Slash => {
                self.apply(window, cx, false, |t| t.editor.remove_trigger(&trigger));
                self.run_command(&choice.id, window, cx);
            }
            TriggerKind::Mention => {
                if let Some(mention) = person {
                    self.apply(window, cx, false, |t| {
                        t.editor.complete_mention(&trigger, &mention);
                    });
                }
            }
            TriggerKind::Emoji => {
                self.apply(window, cx, false, |t| {
                    t.editor.complete_text(&trigger, &choice.id);
                });
                emoji::count(&choice.id, cx);
            }
        }
        true
    }

    /// The pointer moved over option `pos`: it is the highlighted one.
    pub(super) fn popup_hover(&mut self, pos: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.menus.popup.as_mut()
            && p.list.active_pos() != pos
        {
            p.list.select(pos);
            self.show_list(cx);
        }
    }

    /// The list for screen readers, while one is open.
    pub(in crate::text_editor) fn listed(&self) -> Option<Listed> {
        let p = self.menus.popup.as_ref()?;
        Some(Listed {
            options: p
                .list
                .shown()
                .map(|c| (c.id.clone(), c.label.clone(), c.detail.clone()))
                .collect(),
            active: p.list.active_pos(),
            empty: p.empty.clone(),
        })
    }

    /// Whether the open list was placed at a sigil that has moved since (the text re-wrapped,
    /// the window was resized): the editor draws again so the list follows it.
    pub(in crate::text_editor) fn list_moved(&self, cx: &App) -> bool {
        let (Some(p), Some(view)) = (&self.menus.popup, &self.menus.list) else {
            return false;
        };
        let now = self.caret_bounds(p.trigger.range.start);
        now.is_some() && view.read(cx).anchor != now
    }

    /// The list's view, while it is open or fading out, placed at its trigger's sigil as last
    /// drawn (each frame, so a resize or a re-wrap moves it). Focus gone from the field closes
    /// it (the next change brings it back). Until the sigil has been drawn there is no list.
    pub(super) fn list_element(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.menus.popup.is_some() && !self.focus.is_focused(window) {
            self.close_popup(cx);
        }
        let view = self.menus.list.clone()?;
        if view.read(cx).shown.is_gone() {
            self.menus.list = None;
            return None;
        }
        let sigil = self.menus.popup.as_ref().map(|p| p.trigger.range.start);
        if let Some(anchor) = sigil.and_then(|at| self.caret_bounds(at)) {
            view.update(cx, |list, _| list.anchor = Some(anchor));
        }
        view.read(cx).anchor?;
        Some(stacked(view, Kind::Menu, self.menus.list_z))
    }
}

/// The `/` list's options: the commands that suit the editor and belong in it, under their
/// groups' headings.
fn slash_choices(editor: &TextEditor, cx: &App) -> Vec<Choice> {
    command_choices(commands::available(&editor.editor, cx))
}

/// `commands` that belong in the `/` list, as its options.
pub(super) fn command_choices(commands: Vec<commands::Command>) -> Vec<Choice> {
    commands
        .into_iter()
        .filter(|c| c.place == Where::Slash)
        .map(|c| Choice {
            description: c.description.clone(),
            icon: c.icon,
            glyph: Some(c.glyph.clone()),
            shortcut: c.shortcut,
            group: Some(c.group.clone()),
            keywords: c.keywords.clone(),
            ..Choice::new(c.id.clone(), c.label.clone())
        })
        .collect()
}

/// What the list says when nothing matches.
pub(super) const fn empty_text(kind: TriggerKind) -> &'static str {
    match kind {
        TriggerKind::Slash => "No matching commands",
        TriggerKind::Mention => "No one matches",
        TriggerKind::Emoji => "No emoji match",
    }
}

/// Adds the open list to the field's node: its options as synthetic children (keyed on the
/// option, so a new top match is a new active descendant), each with its place in the set,
/// the highlighted one selected and the field's active descendant; the field announced as
/// expanded with a list box popup. An option whose node is already in the tree is skipped.
pub(in crate::text_editor) fn listed_children(builder: &mut A11ySubtreeBuilder, listed: Listed) {
    let count = listed.options.len();
    let mut active = None;
    for (i, (key, label, detail)) in listed.options.into_iter().enumerate() {
        let id = builder.synthetic_node_id(("option", key.as_ref()));
        let mut node = accesskit::Node::new(Role::ListBoxOption);
        node.set_label(label.to_string());
        if let Some(detail) = detail {
            node.set_description(detail.to_string());
        }
        node.set_selected(i == listed.active);
        node.set_position_in_set(i + 1);
        node.set_size_of_set(count);
        if builder.push_child(id, node) && i == listed.active {
            active = Some(id);
        }
    }
    let field = builder.parent_node();
    field.set_has_popup(accesskit::HasPopup::Listbox);
    field.set_expanded(true);
    match active {
        Some(active) => field.set_active_descendant(active),
        // Heard before the field's own description (slow mode, offline): it is what the keys
        // just did.
        None if count == 0 => {
            let said = match field.description() {
                Some(described) => format!("{} {described}", listed.empty),
                None => listed.empty.to_string(),
            };
            field.set_description(said);
        }
        None => {}
    }
}
