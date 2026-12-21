//! The pages' dialogs (docs/04 §9.3 *Dialog*): a question or a short form, then the change
//! sent. Time out, Kick and Ban; Mute someone; Add a person; Delete role; Revoke an invite.
//!
//! The form is its own view in the dialog's body: what it says, someone to pick (found by
//! name), a choice or two (for how long, which messages), and a reason. The confirming button
//! waits for the server: the dialog closes when the change is done, or stays saying why not.

use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Window};
use kizuna_client_core::backend::{Member, PersonId, WorkspaceId};
use kizuna_client_view::admin::members::member_name;
use kizuna_client_view::admin::words as w;
use kizuna_session::{CommandId, Session};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::{FormField, TextField, form_field};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::{muted, secondary, strong};

use super::finder::Finder;
use super::typed;

/// A choice in a form: its label and its options.
pub(crate) type Choices = Vec<(&'static str, Vec<SharedString>)>;

/// Which members a form's picker offers.
pub(crate) type Only = Rc<dyn Fn(&Member) -> bool>;
/// What the form says once someone is picked, given their name: a question and what it means.
pub(crate) type Named = Rc<dyn Fn(&str) -> (String, String)>;

/// Pages of members asked for, at most, while none found may be picked (the server can't
/// filter by what they may do).
const PAGES_SEARCHED: u8 = 10;

/// What a dialog asks for.
#[derive(Default)]
pub(crate) struct FormSpec {
    /// A question: no ×, Cancel first and focused.
    pub alert: bool,
    /// What happens, under the title.
    pub about: Option<SharedString>,
    /// Someone to pick, from this workspace's members.
    pub find: Option<(WorkspaceId, &'static str)>,
    /// Choices, each a select: its label and options; the first chosen.
    pub choices: Choices,
    /// A reason, optional.
    pub reason: bool,
    /// Only the members this keeps may be picked (transfer ownership: those who can manage
    /// the workspace); `None`: anyone found.
    pub only: Option<Only>,
    /// What an empty pick says (`None`: "Nobody found").
    pub nobody: Option<&'static str>,
    /// No one is picked at first: the confirming button waits, saying this, until someone is
    /// (a transfer: never a person picked for you). `None`: the first found is picked.
    pub choose: Option<&'static str>,
    /// Once someone is picked, what the form says, named for them.
    pub named: Option<Named>,
}

/// What the form holds when the button is pressed.
pub(crate) struct Filled {
    pub person: Option<PersonId>,
    /// The picked person's name, as the picker shows it.
    pub name: String,
    /// The option chosen in each choice.
    pub choices: Vec<usize>,
    /// Trimmed; empty: none given.
    pub reason: String,
}

struct Choice {
    label: &'static str,
    options: Vec<SharedString>,
    chosen: usize,
    focus: FocusHandle,
}

/// The form in a dialog's body.
pub(crate) struct ActionForm {
    session: Entity<Session>,
    about: Option<SharedString>,
    finder: Option<Finder>,
    picked: Option<usize>,
    pick: FocusHandle,
    choices: Vec<Choice>,
    reason: Option<Entity<TextField>>,
    failure: Option<SharedString>,
    only: Option<Only>,
    nobody: &'static str,
    choose: Option<&'static str>,
    named: Option<Named>,
    /// Pages asked for since the search began while none found could be picked.
    searched: u8,
    _subs: Vec<Subscription>,
}

impl ActionForm {
    fn new(session: Entity<Session>, spec: FormSpec, cx: &mut Context<Self>) -> Self {
        let finder = spec.find.map(|(ws, label)| Finder::new(ws, label, cx));
        let mut subs = Vec::new();
        if let Some(f) = &finder {
            subs.push(f.watch(
                cx,
                |form: &mut Self| form.finder.as_mut(),
                |form: &mut Self, cx| form.find(false, cx),
            ));
            subs.push(cx.subscribe(&session, |form: &mut Self, _, event, cx| {
                if form.finder.as_mut().is_some_and(|f| f.heard(event, cx)) {
                    form.found_more(cx);
                }
            }));
        }
        let choices = spec
            .choices
            .into_iter()
            .map(|(label, options)| Choice {
                label,
                options,
                chosen: 0,
                focus: cx.focus_handle().tab_stop(true),
            })
            .collect();
        let mut form = Self {
            session,
            about: spec.about,
            finder,
            picked: None,
            pick: cx.focus_handle().tab_stop(true),
            choices,
            reason: spec
                .reason
                .then(|| cx.new(|cx| TextField::single_line(w::REASON_LABEL, cx))),
            failure: None,
            only: spec.only,
            nobody: spec.nobody.unwrap_or(w::NOBODY_FOUND),
            choose: spec.choose,
            named: spec.named,
            searched: 0,
            _subs: subs,
        };
        form.find(true, cx);
        form
    }

    /// A page of members came: the first picked (unless the person must choose), or, while
    /// none of them may be picked, the next page asked for.
    fn found_more(&mut self, cx: &mut Context<Self>) {
        let found = self.found().len();
        if self.choose.is_some() {
            self.picked = self.picked.filter(|i| *i < found);
        } else if self.picked.is_none_or(|i| i >= found) {
            self.picked = (found > 0).then_some(0);
        }
        if found == 0 && self.only.is_some() && self.searched < PAGES_SEARCHED {
            self.searched += 1;
            let session = self.session.clone();
            if let Some(f) = self.finder.as_mut() {
                f.more(&session, cx);
            }
        }
        cx.notify();
    }

    /// Whether the confirming button waits for someone to be picked: why, if it does.
    fn waiting(&self) -> Option<&'static str> {
        self.choose.filter(|_| self.picked.is_none())
    }

    fn find(&mut self, again: bool, cx: &mut Context<Self>) {
        let session = self.session.clone();
        if let Some(f) = self.finder.as_mut()
            && f.find(&session, again, cx)
        {
            self.searched = 0;
            self.picked = None;
            cx.notify();
        }
    }

    /// Where focus starts: the first field or choice.
    fn first(&self, cx: &App) -> Option<FocusHandle> {
        let field = |f: &Entity<TextField>| f.read(cx).editor().read(cx).focus_handle().clone();
        self.finder
            .as_ref()
            .map(|f| field(&f.field))
            .or_else(|| self.choices.first().map(|c| c.focus.clone()))
            .or_else(|| self.reason.as_ref().map(field))
    }

    /// The members found that may be picked.
    fn found(&self) -> Vec<&Member> {
        let Some(f) = self.finder.as_ref() else {
            return Vec::new();
        };
        f.members()
            .iter()
            .filter(|m| self.only.as_ref().is_none_or(|keep| keep(m)))
            .collect()
    }

    fn filled(&self, cx: &App) -> Filled {
        let picked = self.picked.and_then(|i| self.found().get(i).copied());
        Filled {
            person: picked.map(|m| m.person),
            name: picked.map(member_name).unwrap_or_default(),
            choices: self.choices.iter().map(|c| c.chosen).collect(),
            reason: self
                .reason
                .as_ref()
                .map(|r| typed(r, cx).trim().to_owned())
                .unwrap_or_default(),
        }
    }

    /// What the form says of the person picked ("Make Ada the owner?" and what it means).
    fn named_lines(&self) -> Option<AnyElement> {
        let named = self.named.as_ref()?;
        let person = self.picked.and_then(|i| self.found().get(i).copied())?;
        let (question, means) = named(&member_name(person));
        Some(
            div()
                .flex()
                .flex_col()
                .child(strong(question).readable("form-named"))
                .child(secondary(means).readable("form-named-means"))
                .into_any_element(),
        )
    }

    fn picker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let f = self.finder.as_ref()?;
        let names: Vec<_> = self
            .found()
            .into_iter()
            .map(|m| option(member_name(m)).detail(format!("@{}", m.username)))
            .collect();
        let me = cx.weak_entity();
        let found = if f.shown().loaded() && names.is_empty() {
            muted(self.nobody)
                .readable("form-nobody")
                .into_any_element()
        } else {
            select("form-pick", w::WHO, names)
                .value(self.picked)
                .focusable(&self.pick)
                .on_change(move |i, _, cx| {
                    let _ = me.update(cx, |form, cx| {
                        form.picked = Some(i);
                        cx.notify();
                    });
                })
                .into_any_element()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s2)
                .child(FormField::text("form-find", &f.field))
                .child(form_field("form-who", w::WHO).control(found))
                .into_any_element(),
        )
    }
}

impl Render for ActionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picker = self.picker(cx);
        let me = cx.weak_entity();
        let choices: Vec<AnyElement> = self
            .choices
            .iter()
            .enumerate()
            .map(|(n, c)| {
                let me = me.clone();
                let options = c.options.iter().cloned().map(option);
                form_field(("form-choice-field", n), c.label)
                    .control(
                        select(("form-choice", n), c.label, options)
                            .value(Some(c.chosen))
                            .focusable(&c.focus)
                            .on_change(move |i, _, cx| {
                                let _ = me.update(cx, |form, cx| {
                                    if let Some(c) = form.choices.get_mut(n) {
                                        c.chosen = i;
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .children(
                self.about
                    .clone()
                    .map(|a| secondary(a).readable("form-about")),
            )
            .children(picker)
            .children(self.named_lines())
            .children(choices)
            .children(
                self.reason
                    .as_ref()
                    .map(|r| FormField::text("form-reason", r)),
            )
            .children(
                self.failure
                    .clone()
                    .map(|why| inline_error("form-failed", why)),
            )
    }
}

/// The open form and the change it is waiting for.
#[derive(Default)]
pub(crate) struct Asking {
    form: Option<Entity<ActionForm>>,
    waiting: Option<CommandId>,
}

impl Asking {
    /// Command `id` was answered (`ok`), with the page's `failure`: the dialog closes when it
    /// worked, or says why not.
    pub(crate) fn answered(
        &mut self,
        id: CommandId,
        ok: bool,
        failure: Option<SharedString>,
        slot: &Slot<Dialog>,
        cx: &mut App,
    ) {
        if self.waiting != Some(id) {
            return;
        }
        self.waiting = None;
        if !ok && let Some(form) = &self.form {
            form.update(cx, |f, cx| {
                f.failure = failure;
                cx.notify();
            });
        }
        if let Some(dialog) = slot.view() {
            dialog.update(cx, |d, cx| d.finish(ok, cx));
        }
    }
}

/// The page's part in a dialog: where its slot and asking are, and what the button sends.
pub(crate) struct Opening<V: 'static> {
    pub slot: fn(&mut V) -> &mut Slot<Dialog>,
    pub asking: fn(&mut V) -> &mut Asking,
    pub title: SharedString,
    /// The confirming button: its id, its words, its style.
    pub confirm: (&'static str, &'static str, ButtonStyle),
    pub spec: FormSpec,
}

/// What the button sends: the command's id, or why it didn't go.
pub(crate) type Send<V> =
    Rc<dyn Fn(&mut V, Filled, &mut Context<V>) -> Result<CommandId, SharedString>>;

/// Opens a dialog in `owner`'s slot.
pub(crate) fn open<V: 'static>(
    owner: &mut V,
    opening: Opening<V>,
    send: Send<V>,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let Opening {
        slot,
        asking,
        title,
        confirm,
        spec,
    } = opening;
    let Some(session) = kizuna_session::session(cx) else {
        return;
    };
    let alert = spec.alert;
    let form = cx.new(|cx| ActionForm::new(session, spec, cx));
    *asking(owner) = Asking {
        form: Some(form.clone()),
        waiting: None,
    };
    let first = form.read(cx).first(cx);
    let this = cx.weak_entity();
    let (confirm_id, confirm_label, style) = confirm;
    slot(owner).open(
        Kind::Dialog,
        slot,
        move |_, cx| {
            // The confirming button reads the form: it draws again as the form changes.
            cx.observe(&form, |_, _, cx| cx.notify()).detach();
            let body = form.clone();
            let pressed = form.clone();
            let waits = form.clone();
            let cancel = dialog_action("form-cancel", w::CANCEL);
            let dialog = Dialog::new(title, cx);
            let dialog = if alert { dialog.alert() } else { dialog };
            let dialog = dialog
                .body(move |_, _| body.clone().into_any_element())
                .actions(
                    [
                        if alert { cancel.safe() } else { cancel },
                        dialog_action(confirm_id, confirm_label)
                            .variant(style)
                            .blocked_while(move |cx| waits.read(cx).waiting().map(Into::into))
                            .on_press(move |_, cx| {
                                let filled = pressed.read(cx).filled(cx);
                                let pressed = pressed.clone();
                                let send = Rc::clone(&send);
                                this.update(cx, move |owner, cx| match send(owner, filled, cx) {
                                    Ok(id) => {
                                        asking(owner).waiting = Some(id);
                                        Outcome::Busy
                                    }
                                    Err(why) => {
                                        pressed.update(cx, |f, cx| {
                                            f.failure = Some(why);
                                            cx.notify();
                                        });
                                        Outcome::Stay
                                    }
                                })
                                .unwrap_or(Outcome::Stay)
                            }),
                    ],
                    cx,
                );
            match first {
                Some(first) if !alert => dialog.focus_first(&first),
                _ => dialog,
            }
        },
        window,
        cx,
    );
}
