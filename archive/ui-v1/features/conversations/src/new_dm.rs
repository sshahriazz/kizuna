//! New DM / group DM picker (§6.3 "Threads & DMs"): the content of the "New
//! message" dialog. Type a name; ↑ ↓ move through the people who match;
//! Enter adds or removes the highlighted one. The people added show as
//! chips (each a button that removes it). One person starts a DM, more a
//! group; an existing conversation with exactly them opens instead.

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::chip::removable_chip;
use kizuna_ui_kit::choice::check_mark;
use kizuna_ui_kit::focus::{self, Step};
use kizuna_ui_kit::list_item::{Density, list_item};
use kizuna_ui_kit::menu::{ListBox, MenuItem};
use kizuna_ui_kit::scroll::ContainScroll;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, status, text};

use crate::presence;

/// At most this many people in a group DM (besides you).
pub const GROUP_MAX: usize = 8;

/// The picker changed what it would start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewDmEvent {
    Changed,
}

pub struct NewDm {
    field: Entity<TextEditor>,
    options: ListBox,
    selected: Vec<&'static str>,
    /// A chip's remove button, per person added.
    chips: Vec<(&'static str, FocusHandle)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<NewDmEvent> for NewDm {}

impl Focusable for NewDm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

fn items(selected: &[&str]) -> Vec<MenuItem> {
    mock::PEOPLE
        .iter()
        .filter(|p| p.id != mock::ME)
        .map(|p| {
            MenuItem::new(p.id, p.name)
                .detail(format!("@{} · {}", p.username, p.title))
                .keywords(&[p.username])
                .checked(selected.contains(&p.id))
        })
        .collect()
}

impl NewDm {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("To", cx)
                .placeholder("Type a name")
                .pass_arrows()
        });
        let typed = cx.subscribe_in(
            &field,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let query = field.read(cx).editor().plain_text();
                    view.options.set_query(&query);
                    cx.notify();
                }
                TextEditorEvent::Submit => view.toggle_active(cx),
            },
        );
        Self {
            field,
            options: ListBox::new(items(&[]), ""),
            selected: Vec::new(),
            chips: Vec::new(),
            _subscriptions: vec![typed],
        }
    }

    /// The people added, in order.
    #[must_use]
    pub fn selected(&self) -> &[&'static str] {
        &self.selected
    }

    /// The highlighted person.
    #[must_use]
    pub fn active(&self) -> Option<&'static str> {
        let id = self.options.active()?.id.clone();
        mock::PEOPLE
            .iter()
            .find(|p| p.id == id.as_ref())
            .map(|p| p.id)
    }

    /// Adds `person`, or takes them off.
    pub fn toggle(&mut self, person: &'static str, cx: &mut Context<Self>) {
        if let Some(at) = self.selected.iter().position(|p| *p == person) {
            self.selected.remove(at);
            self.chips.retain(|(p, _)| *p != person);
        } else if self.selected.len() < GROUP_MAX {
            self.selected.push(person);
            self.chips.push((person, cx.focus_handle().tab_stop(true)));
        }
        let pos = self.options.active_pos();
        let query = self.options.query().to_owned();
        self.options.set_items(items(&self.selected), &query);
        self.options.select(pos);
        cx.emit(NewDmEvent::Changed);
        cx.notify();
    }

    /// Enter: the highlighted person in or out; the search clears.
    fn toggle_active(&mut self, cx: &mut Context<Self>) {
        let Some(person) = self.active() else {
            return;
        };
        self.toggle(person, cx);
        if !self.options.query().is_empty() {
            self.field
                .update(cx, |t, cx| t.update_editor(cx, |e| e.clear()));
            self.options.set_query("");
        }
    }

    fn remove_chip(&mut self, person: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(person, cx);
        let field = self.field.read(cx).focus_handle().clone();
        window.focus(&field, cx);
    }

    /// "Start a DM with Mei Chen", "Start a group with Mei and Priya".
    #[must_use]
    pub fn summary(&self) -> String {
        let first = |id: &str| {
            let name = mock::person_by_id(id).name;
            name.split(' ').next().unwrap_or(name).to_owned()
        };
        match self.selected.as_slice() {
            [] => "Add one person for a DM, or more for a group.".to_owned(),
            [one] => match mock::find_dm(&[one]) {
                Some(_) => format!("Opens your DM with {}.", mock::person_by_id(one).name),
                None => format!("Starts a DM with {}.", mock::person_by_id(one).name),
            },
            many => {
                let names: Vec<String> = many.iter().map(|id| first(id)).collect();
                let (last, rest) = names.split_last().expect("two or more");
                let who = format!("{} and {last}", rest.join(", "));
                if mock::find_dm(many).is_some() {
                    format!("Opens your group with {who}.")
                } else {
                    format!("Starts a group with {who}.")
                }
            }
        }
    }
}

impl Render for NewDm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let active = self.options.active_pos();
        let chips: Vec<_> = self
            .chips
            .clone()
            .into_iter()
            .map(|(person, handle)| {
                let p = mock::person_by_id(person);
                focus::name_with(&handle, || format!("button:Remove {}", p.name), cx);
                removable_chip(SharedString::from(format!("chip-{person}")), p.name)
                    .focusable(&handle)
                    .debug_selector(move || format!("chip-{person}"))
                    .on_click(cx.listener(move |v, _, w, cx| v.remove_chip(person, w, cx)))
                    .child(
                        avatar(
                            SharedString::from(format!("chip-avatar-{person}")),
                            p.id,
                            p.name,
                            24.0,
                        )
                        .decorative(),
                    )
            })
            .collect();
        let options: Vec<_> = self
            .options
            .shown()
            .enumerate()
            .map(|(pos, item)| {
                let p = mock::PEOPLE
                    .iter()
                    .find(|p| p.id == item.id.as_ref())
                    .expect("a person");
                let on = item.checked == Some(true);
                let id = p.id;
                list_item(("person", pos), Role::ListBoxOption, item.label.clone())
                    .density(Density::Tall)
                    .selected(on)
                    .current(pos == active)
                    .debug_selector(move || format!("person-{id}"))
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle(id, cx)))
                    .child(
                        avatar(("person-avatar", pos), p.id, p.name, 28.0)
                            .presence(presence(p.presence))
                            .on_surface(c.bg_raised)
                            .decorative(),
                    )
                    .child(text::two_lines(
                        item.label.clone(),
                        item.detail.clone().unwrap_or_default(),
                        &theme,
                    ))
                    .child(check_mark(on, &theme))
            })
            .collect();
        let none = options.is_empty();
        div()
            .id("new-dm")
            .debug_selector(|| "new-dm".into())
            .relative()
            .child(kizuna_ui_kit::screen::marker("conversations.new-dm", cx))
            .w(px(440.0))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .on_action(cx.listener(|v, _: &MoveDown, _, cx| {
                v.options.step(Step::Next);
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &MoveUp, _, cx| {
                v.options.step(Step::Prev);
                cx.notify();
            }))
            .when(!chips.is_empty(), |d| {
                d.child(
                    div()
                        .id("chips")
                        .role(Role::Group)
                        .aria_label("Added")
                        .flex()
                        .flex_wrap()
                        .gap(px(space::S1_5))
                        .children(chips),
                )
            })
            .child(self.field.clone())
            .child(
                div()
                    .id("people")
                    .role(Role::ListBox)
                    .aria_label("People")
                    .h(px(280.0))
                    .overflow_y_scroll()
                    // ↑ ↓ bring the highlighted person into view.
                    .track_scroll(self.options.scroll_handle())
                    .contain_scroll(self.options.scroll_handle())
                    .flex()
                    .flex_col()
                    .gap(px(space::S0_5))
                    .children(options)
                    .when(none, |d| {
                        d.child(status::inline_empty("Nobody by that name.", &theme))
                    }),
            )
            .child(status::live_line(
                "new-dm-summary",
                self.summary(),
                Tone::Neutral,
                &theme,
            ))
    }
}
