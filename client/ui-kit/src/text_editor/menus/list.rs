//! The `/` and `@` lists' view (docs/04 §9.3 *Pickers*, §9.9; ported from v1). What it lists
//! and how keys move it are [`super::popup`]'s.
//!
//! The rows are K15's menu rows ([`Row`]: the same look, hover and pressed state): command rows
//! show the command's icon (in `text-primary`, in the `size-icon-md` column), its name in
//! `label`, what it does in `small` `text-muted` and its keys at the end; mention rows a
//! `size-avatar-20` avatar, the name in `label` and the username in `small` `text-muted` (a role,
//! @here and @channel an `@` in the avatar's place); emoji rows the emoji at `size-emoji-menu`,
//! still, its shortcode in `label` and its name in `small` `text-muted`; group
//! headings are `caption` `text-muted`. The surface is a list's (§9.9: `menu-list-width`). The
//! list fades in moving away from the caret and fades out where it is; choosing an option
//! closes it at once (§7.3 row 10). While it is open nothing behind it scrolls and the pointer
//! doesn't reach the text under it; its rows scroll themselves.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, DismissEvent, ElementId, Empty, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window, anchored, div, point,
};
use kizuna_rich_text::{Mention, MentionKind, TriggerKind};

use super::mentions::{MentionOption, mention_choice, mention_key};
use super::popup::{Popup, command_choices};
use super::suggest::Choice;
use crate::menu::panel::{self, Width};
use crate::menu::row::{Lead, Row};
use crate::motion::choreography;
use crate::overlay::{Kind, Layer, Place, Shown, Side, lock_scroll};
use crate::press::Press;
use crate::shortcuts;
use crate::text_editor::TextEditor;
use crate::text_editor::commands;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, Theme};

/// The lists' width: a list's (§9.9), with no trigger to match.
const LIST: Width = Width::List { min: Pixels::ZERO };

/// What a list's view draws: its rows, the highlighted one, the trigger's kind.
#[derive(Clone)]
pub(super) struct ListRows {
    pub kind: TriggerKind,
    rows: Vec<Choice>,
    /// The mentions behind the rows (an `@` list), for their avatars.
    people: Vec<Mention>,
    active: usize,
    /// The highlighted option's row, headings counted.
    active_row: usize,
    /// What it says when nothing matches.
    empty: SharedString,
}

impl ListRows {
    pub(super) fn of(p: &Popup) -> Self {
        let active = p.list.active_pos();
        Self {
            kind: p.trigger.kind,
            rows: p.list.shown().cloned().collect(),
            people: p.people.clone(),
            active,
            active_row: p.list.row_of(active),
            empty: p.empty.clone(),
        }
    }
}

/// The `/` or `@` list's view: a small view of its own, so its entrance and exit redraw only
/// it (§7.3, cost: Leaf). It never takes focus.
pub(crate) struct Suggestions {
    editor: WeakEntity<TextEditor>,
    pub(super) kind: TriggerKind,
    rows: ListRows,
    /// The trigger's sigil, as last drawn (window coordinates); none until it has been drawn.
    pub(super) anchor: Option<Bounds<Pixels>>,
    pub(super) shown: Shown,
    container: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for Suggestions {}

impl Focusable for Suggestions {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Suggestions {
    pub(super) fn new(
        editor: WeakEntity<TextEditor>,
        rows: ListRows,
        cx: &mut Context<Self>,
    ) -> Self {
        let list = Self {
            editor,
            kind: rows.kind,
            rows,
            anchor: None,
            shown: Shown::new(),
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        };
        list.scroll.scroll_to_item(list.rows.active_row);
        list
    }

    pub(super) fn set(&mut self, rows: ListRows) {
        if rows.active_row != self.rows.active_row || rows.rows != self.rows.rows {
            self.scroll.scroll_to_item(rows.active_row);
        }
        self.rows = rows;
    }
}

impl Render for Suggestions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::menu(&theme.motion, Side::Above.toward(), false);
        let stage = self.shown.stage(Kind::Menu, &entrance, window, cx);
        if stage.is_gone() {
            return Empty.into_any_element();
        }
        let Some(anchor) = self.anchor else {
            return Empty.into_any_element();
        };
        let rows = rows(&self.rows, Some(&self.editor), &theme, window, cx);
        let content = panel::rows(
            "listbox-rows",
            rows,
            panel::rows_height(&theme),
            &self.scroll,
        );
        let surface = panel::surface(content, LIST, &theme);
        // Esc and a press outside are the editor's: the list never holds focus.
        let editor = self.editor.clone();
        let dismiss = Rc::new(move |_: &mut Window, cx: &mut App| {
            editor
                .update(cx, |t, cx| {
                    t.popup_dismiss(cx);
                })
                .ok();
        });
        let layer = Layer::new(
            "listbox-popup",
            Kind::Menu,
            &self.shown,
            &self.container,
            dismiss,
        )
        .within_overlay()
        .place(Place::Attached {
            trigger: anchor,
            side: Side::Above,
        })
        .child(surface)
        .render(&stage, window, cx);
        // While it is open the page and the field stay put; the rows scroll themselves.
        let lock = stage.open.then(|| {
            anchored()
                .position(point(Pixels::ZERO, Pixels::ZERO))
                .child(
                    div()
                        .w(window.viewport_size().width)
                        .h(window.viewport_size().height)
                        .child(lock_scroll()),
                )
        });
        div().children(lock).child(layer).into_any_element()
    }
}

/// The rows of a list (K15's menu rows, [`Row`]): each group's heading before its first
/// option, the highlighted option `bg-hover`, or the empty line when nothing matches. With
/// `editor`, a press picks an option (focus stays in the editor) and the pointer moves the
/// highlight; without, they are still pictures (the Gallery's).
fn rows(
    shown: &ListRows,
    editor: Option<&WeakEntity<TextEditor>>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    if shown.rows.is_empty() {
        return vec![panel::empty(shown.empty.clone(), theme)];
    }
    let mut out = Vec::with_capacity(shown.rows.len() + 4);
    let mut group: Option<&SharedString> = None;
    for (pos, choice) in shown.rows.iter().enumerate() {
        if choice.group.is_some() && choice.group.as_ref() != group {
            group = choice.group.as_ref();
            out.push(panel::heading(
                choice.group.clone().unwrap_or_default(),
                theme,
            ));
        }
        let current = pos == shown.active;
        let row = Row {
            icon: choice.icon,
            lead: lead(shown, choice),
            detail: second_line(choice),
            shortcut: choice
                .shortcut
                .and_then(|id| shortcuts::display(cx, id))
                .map(Into::into),
            current,
            ..Row::new(
                ElementId::Name(format!("listbox-option-{}", choice.id).into()),
                choice.label.clone(),
            )
        };
        let mut el = match editor {
            None => row
                .still(None, "", theme)
                .aria_label(still_name(choice, current)),
            Some(editor) => {
                let (pick, hover) = (editor.clone(), editor.clone());
                let press = Press::default()
                    .on_hover(move |on, _, cx| {
                        if *on {
                            hover.update(cx, |t, cx| t.popup_hover(pos, cx)).ok();
                        }
                    })
                    .on_click(move |_, window, cx| {
                        pick.update(cx, |t, cx| {
                            t.popup_pick(Some(pos), window, cx);
                        })
                        .ok();
                    });
                // Focus stays in the editor.
                row.unheard(press, window, cx)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            }
        };
        if current {
            el = el.debug_selector(|| "listbox-active".to_owned());
        }
        out.push(el.into_any_element());
    }
    out
}

/// The line under an option's name: a person's username, or what a command does.
fn second_line(choice: &Choice) -> Option<SharedString> {
    choice.detail.clone().or_else(|| choice.description.clone())
}

/// A still row's name: the option, its second line, and whether it is highlighted.
fn still_name(choice: &Choice, current: bool) -> SharedString {
    let mut name = choice.label.to_string();
    if let Some(line) = second_line(choice) {
        name = format!("{name}, {line}");
    }
    if current {
        name.push_str(", highlighted");
    }
    name.into()
}

/// What stands in a row's icon column when it has no icon: a person's avatar
/// (`size-avatar-20`), a channel's `#`, or a custom command's glyph.
fn lead(shown: &ListRows, choice: &Choice) -> Option<Lead> {
    if shown.kind == TriggerKind::Mention {
        let person = shown.people.iter().find(|m| mention_key(m) == choice.id)?;
        return Some(match person.kind {
            MentionKind::User => Lead::Avatar {
                id: person.id.clone().into(),
                name: person.label.clone().into(),
            },
            MentionKind::Channel => Lead::Text("#".into()),
            MentionKind::Role | MentionKind::Here | MentionKind::Everyone => Lead::Text("@".into()),
        });
    }
    if shown.kind == TriggerKind::Emoji {
        return Some(Lead::Emoji(choice.id.clone()));
    }
    choice
        .icon
        .is_none()
        .then(|| choice.glyph.clone().map(Lead::Text))
        .flatten()
}

/// A list held still for the Gallery: the `/` list with its first option highlighted, or the
/// `@` list of `people` with the second highlighted.
pub(super) fn still(
    people: Option<&[MentionOption]>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let shown = match people {
        None => ListRows {
            kind: TriggerKind::Slash,
            rows: command_choices(commands::builtins()),
            people: Vec::new(),
            active: 0,
            active_row: 1,
            empty: SharedString::default(),
        },
        Some(people) => ListRows {
            kind: TriggerKind::Mention,
            rows: people.iter().map(mention_choice).collect(),
            people: people.iter().map(|o| o.mention.clone()).collect(),
            active: 1,
            active_row: 1,
            empty: SharedString::default(),
        },
    };
    held(&shown, theme, window, cx)
}

/// The `:` list of `query` held still for the Gallery, its first option highlighted.
pub(super) fn still_emoji(
    query: &str,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let shown = ListRows {
        kind: TriggerKind::Emoji,
        rows: super::emoji::choices(query, cx),
        people: Vec::new(),
        active: 0,
        active_row: 0,
        empty: SharedString::default(),
    };
    held(&shown, theme, window, cx)
}

fn held(shown: &ListRows, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let id = match shown.kind {
        TriggerKind::Slash => "still-commands",
        TriggerKind::Mention => "still-people",
        TriggerKind::Emoji => "still-emoji",
    };
    let rows = rows(shown, None, theme, window, cx);
    panel::surface(div().flex().flex_col().children(rows), LIST, theme)
        .id(id)
        .into_any_element()
}
