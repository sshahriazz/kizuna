//! The invite dialog's people search: a search field (a change searches after a pause, the
//! kit's [`Debounce`](kizuna_ui_kit::form::Debounce), once the query has 2 characters, and
//! Enter at once; Esc clears it; "Searching…" shows under it while a search is on its way,
//! and once it is slow the icon sways and "Still looking…" shows and is said, G131 and D14),
//! the results as a
//! list box (↓ from the field or Tab into it, ↑ ↓, Enter chooses; people in the workspace or
//! invited already are read out and can't be chosen), the
//! people chosen as removable chips ("Remove Mei Chen"), and "Invite by email" coming soon.
//! "Send invites" (the dialog's primary) sends the chosen people personal invites.

use gpui::{Context, Entity, Subscription};
use kizuna_client_view::workspaces::invite_people::{
    self as people_words, Answered, CHOSEN, NOBODY, RESULTS, STILL_LOOKING,
};
use kizuna_session::{BackendError, CommandId, Reply};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::avatar::Person;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::chip::removable_chip;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{list_box, option};
use kizuna_ui_kit::overlay::Outcome;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text;
use kizuna_ui_kit::text_editor::MoveDown;

use crate::invite::{InviteEvent, InviteView};
use crate::words;

/// Searches as `search` changes: after a pause (`delay-search`), or at once on Enter.
pub(crate) fn typing(
    search: &Entity<TextField>,
    window: &mut Window,
    cx: &mut Context<InviteView>,
) -> Subscription {
    let editor = search.read(cx).editor().clone();
    cx.subscribe_in(
        &editor,
        window,
        |v, _, event: &TextEditorEvent, _, cx| match event {
            TextEditorEvent::Changed => v.pause.restart(cx, InviteView::search_now),
            TextEditorEvent::Submit => {
                v.pause.cancel();
                v.search(cx);
            }
        },
    )
}

impl InviteView {
    fn search_now(&mut self, cx: &mut Context<Self>) {
        self.search(cx);
    }

    /// The query: search (or clear the results). "Searching…" shows while it is on its way;
    /// slow, the field sways and "Still looking…" shows and is said.
    pub(crate) fn search(&mut self, cx: &mut Context<Self>) {
        self.pause.cancel();
        let query = self.search.read(cx).editor().read(cx).editor().plain_text();
        let intent = self.people.search(&query);
        if let Some(intent) = intent {
            let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
            self.people.sent_search(&outcome);
        }
        if self.people.is_searching() {
            let session = self.session.clone();
            let this = cx.weak_entity();
            self.search.update(cx, |f, cx| {
                f.search_sent(
                    move |cx| {
                        this.update(cx, |v, cx| {
                            v.people.went_slow();
                            cx.notify();
                        })
                        .ok();
                        session.update(cx, |s, cx| s.announce(STILL_LOOKING, false, cx));
                    },
                    cx,
                );
            });
        } else {
            self.search.update(cx, |f, cx| f.search_answered(cx));
        }
        self.show_results(cx);
    }

    /// ↓ in the search field: into the results, at the current row.
    pub(crate) fn enter_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.people.results().is_empty() {
            return;
        }
        let focus = self.results.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    }

    /// The results into the list box, and the field's error.
    fn show_results(&mut self, cx: &mut Context<Self>) {
        let options = self
            .people
            .results()
            .iter()
            .map(|f| {
                option(f.name.clone())
                    .detail(f.detail.clone())
                    .disabled(f.disabled)
            })
            .collect();
        self.results.update(cx, |state, cx| {
            state.set_options(options);
            cx.notify();
        });
        let invalid = self.people.error.as_ref().filter(|e| e.invalid);
        let error = invalid.map(|e| SharedString::from(e.text.clone()));
        let editor = self.search.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(error, cx));
        cx.notify();
    }

    /// A search's or the invites' answer.
    pub(crate) fn people_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        match self.people.answered(id, result) {
            None => {}
            Some(Answered::Results) => {
                self.search.update(cx, |f, cx| f.search_answered(cx));
                self.show_results(cx);
            }
            Some(Answered::Sent(summary)) => {
                self.chips.clear();
                cx.emit(InviteEvent::Sent(summary));
            }
            Some(Answered::NotSent) => {
                cx.emit(InviteEvent::NotSent);
                cx.notify();
            }
        }
    }

    /// "Send invites": busy while they go, or why not (nobody chosen).
    pub(crate) fn send(&mut self, cx: &mut Context<Self>) -> Outcome {
        let Some(intent) = self.people.send() else {
            self.show_results(cx);
            return Outcome::Stay;
        };
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        self.people.sent_invites(&outcome);
        cx.notify();
        if self.people.is_sending() {
            Outcome::Busy
        } else {
            Outcome::Stay
        }
    }

    /// The people's part.
    pub(crate) fn people_part(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let this = cx.weak_entity();
        let results = (!self.people.results().is_empty()).then(|| {
            list_box("invite-results", RESULTS, &self.results).on_pick(move |index, _, cx| {
                this.update(cx, |v, cx| {
                    if v.people.choose(index) {
                        v.show_results(cx);
                    }
                })
                .ok();
            })
        });
        let nobody = self
            .people
            .found_nobody()
            .then(|| text::muted(NOBODY).into_any_element());
        let status = self.people.search_status().map(|line| {
            text::muted(line)
                .readable("invite-search-status")
                .into_any_element()
        });
        while self.chips.len() < self.people.chosen().len() {
            self.chips.push(cx.focus_handle().tab_stop(true));
        }
        let chips = self
            .people
            .chosen()
            .iter()
            .zip(&self.chips)
            .enumerate()
            .map(|(i, ((id, name), focus))| {
                let person = *id;
                removable_chip(("invite-chosen", i), name.clone())
                    .face(&Person::new(&id.to_string(), name.clone()))
                    .focusable(focus)
                    .on_click(cx.listener(move |v, _, window, cx| {
                        v.people.remove(person);
                        // Focus stays in the dialog: on the search.
                        let field = v.search.read(cx).editor().read(cx).focus_handle().clone();
                        window.focus(&field, cx);
                        cx.notify();
                    }))
            });
        let chosen = (!self.people.chosen().is_empty()).then(|| {
            div()
                .id("invite-chosen")
                .role(Role::Group)
                .aria_label(CHOSEN)
                .flex()
                .flex_wrap()
                .gap(theme.space.s2)
                .children(chips)
        });
        let failure = self.people.error.as_ref().filter(|e| !e.invalid).map(|f| {
            inline_error("invite-people-failed", f.text.clone()).focusable(&self.focus.people_retry)
        });
        let email = button("invite-email", words::BY_EMAIL)
            .variant(ButtonStyle::Secondary)
            .icon(Icon::Mail)
            .focusable(&self.focus.email)
            .disabled(true)
            .reason(words::BY_EMAIL_SOON);
        section("invite-people", words::PEOPLE_SECTION)
            .about(people_words::QUERY_RULE)
            .child(
                // ↓ in the search goes into the results.
                div()
                    .on_action(cx.listener(|v, _: &MoveDown, window, cx| {
                        v.enter_results(window, cx);
                    }))
                    .child(FormField::text("invite-search", &self.search)),
            )
            .children(status)
            .children(results)
            .children(nobody)
            .children(chosen)
            .children(failure)
            .child(div().child(email))
            .into_any_element()
    }
}
