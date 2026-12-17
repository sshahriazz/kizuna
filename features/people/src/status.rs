//! The custom status editor (docs/04 §9.10 "Dialogs": an emoji button, a text field, a "Clear
//! after" select, suggestions as menu rows; the sample's "Set a status"). Save checks the status
//! by the contract's rules and waits for the server; Clear status takes yours away.
//!
//! **Keys.** Focus starts in the text field; Tab reaches the emoji button, the select, the
//! suggestions (one stop: ↑ ↓; Enter or Space fills the form), then the dialog's buttons.
//!
//! **Not in docs/04 yet:** [`DEFAULT_EMOJI`] for a status with none chosen, and
//! [`SAVE_FAILED`].

use gpui::{
    AppContext as _, Context, ElementId, Entity, FocusHandle, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, WeakEntity, Window, div,
};
use kizuna_client_core::backend::CustomStatus;
use kizuna_client_engine::IdentityIntent;
use kizuna_client_view::people::times::{ClearAfter, SUGGESTIONS, when};
use kizuna_client_view::people::words as w;
use kizuna_session::{CommandId, Intent, Outcome, Session, SessionEvent, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
use kizuna_ui_kit::focus::{Axis, keyed, keyed_keys};
use kizuna_ui_kit::form::{FormField, TextField, form_field};
use kizuna_ui_kit::list_item::{RowKind, list_item};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::overlay::{
    Dialog, DialogSize, Kind, Outcome as Closes, Side, Slot, TriggerBounds, dialog_action,
};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::caption;
use kizuna_ui_kit::text_editor::TextEditorEvent;

use crate::clock::Clock;
use crate::names::STATUS_VIEW;

/// The emoji a status starts with when none is chosen.
pub const DEFAULT_EMOJI: &str = "💬";
/// Said under the text when the server didn't take the status.
pub const SAVE_FAILED: &str = "Your status didn't save. Try again.";
/// The most characters of text (the contract's `STATUS_TEXT_MAX`).
const TEXT_MAX: usize = 100;

/// Finds a view's dialog slot.
pub type SlotOf<V> = fn(&mut V) -> &mut Slot<Dialog>;

/// The editor's form: its own view, so typing redraws it and not the dialog's owner.
pub struct StatusForm {
    session: Entity<Session>,
    dialog: WeakEntity<Dialog>,
    emoji: SharedString,
    field: Entity<TextField>,
    /// The select's choices: the sample's, then the status's own time when it keeps one.
    choices: Vec<(SharedString, Option<ClearAfter>)>,
    /// Kept from the status being edited: its own clearing time.
    kept_until: Option<i64>,
    chosen: usize,
    emoji_button: FocusHandle,
    clear_after: FocusHandle,
    emoji_at: TriggerBounds,
    picker: Slot<EmojiPicker>,
    /// Save or Clear status on its way.
    saving: Option<CommandId>,
    _subscriptions: [Subscription; 2],
}

impl StatusForm {
    fn new(
        session: Entity<Session>,
        dialog: WeakEntity<Dialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let now = clock.now_ms();
        let mine = {
            let s = session.read(cx);
            s.engine()
                .me()
                .and_then(|me| s.people().get(me))
                .and_then(|p| p.status.clone())
                .filter(|st| st.shows_at(now))
        };
        let field = cx.new(|cx| TextField::single_line(w::STATUS_FIELD, cx));
        field.update(cx, |field, cx| {
            field.editor().update(cx, |editor, cx| {
                editor.set_placeholder(w::STATUS_PLACEHOLDER, cx);
                if let Some(status) = &mine {
                    editor.type_text(&status.text, window, cx);
                }
            });
        });
        let mut choices: Vec<(SharedString, Option<ClearAfter>)> = ClearAfter::ALL
            .iter()
            .map(|c| (SharedString::new_static(c.label()), Some(*c)))
            .collect();
        let kept_until = mine.as_ref().and_then(|st| st.expires_at_ms);
        if let Some(at) = kept_until {
            choices.push((w::until(&when(clock.calendar(), at, now)).into(), None));
        }
        let chosen = if kept_until.is_some() {
            choices.len() - 1
        } else {
            0
        };
        let editor = field.read(cx).editor().clone();
        let typed = cx.subscribe(
            &editor,
            |form: &mut Self, _, event: &TextEditorEvent, cx| {
                if matches!(event, TextEditorEvent::Changed) {
                    form.edited(cx);
                }
            },
        );
        let replies = cx.subscribe(&session, |form: &mut Self, _, event, cx| {
            if let SessionEvent::Reply(id, result) = event {
                form.replied(*id, result.is_ok(), cx);
            }
        });
        let emoji_button = cx.focus_handle().tab_stop(true);
        let mut form = Self {
            session,
            dialog,
            emoji: mine
                .as_ref()
                .map(|st| st.emoji.clone())
                .filter(|e| !e.is_empty())
                .unwrap_or_else(|| DEFAULT_EMOJI.to_owned())
                .into(),
            field,
            choices,
            kept_until,
            chosen,
            picker: Slot::new(&emoji_button),
            emoji_button,
            clear_after: cx.focus_handle().tab_stop(true),
            emoji_at: TriggerBounds::new(),
            saving: None,
            _subscriptions: [typed, replies],
        };
        form.edited(cx);
        form
    }

    /// The text changed: its length under it, any error gone.
    fn edited(&mut self, cx: &mut Context<Self>) {
        let used = self.text(cx).chars().count();
        let hint: SharedString = w::length(used, TEXT_MAX).into();
        self.field.update(cx, |field, cx| {
            field.editor().update(cx, |editor, cx| {
                editor.set_hint(Some(hint), cx);
                editor.set_error(None, cx);
            });
        });
    }

    fn text(&self, cx: &gpui::App) -> String {
        self.field
            .read(cx)
            .editor()
            .read(cx)
            .editor()
            .plain_text()
            .trim()
            .to_owned()
    }

    /// The status as the form says now.
    fn status(&self, now_ms: i64, cx: &gpui::App) -> CustomStatus {
        let clock = Clock::current(cx);
        let expires_at_ms = match self.choices.get(self.chosen) {
            Some((_, Some(choice))) => choice.expires_at(clock.calendar(), now_ms),
            _ => self.kept_until,
        };
        let text = self.text(cx);
        // Untouched (the emoji it starts with, no words): no status, not a lone 💬.
        if text.is_empty() && self.emoji.as_ref() == DEFAULT_EMOJI {
            return CustomStatus::default();
        }
        CustomStatus {
            emoji: self.emoji.to_string(),
            text,
            expires_at_ms,
        }
    }

    /// Save: checked, then sent; the dialog waits for the answer.
    fn save(&mut self, cx: &mut Context<Self>) -> Closes {
        let now_ms = Clock::current(cx).now_ms();
        let status = self.status(now_ms, cx);
        if let Err(why) = status.check(now_ms) {
            self.field.update(cx, |field, cx| {
                field.editor().update(cx, |editor, cx| {
                    editor.set_error(Some(why.into()), cx);
                });
            });
            return Closes::Stay;
        }
        self.send(status, now_ms, cx)
    }

    /// Clear status: none from now on.
    fn clear(&mut self, cx: &mut Context<Self>) -> Closes {
        let now_ms = Clock::current(cx).now_ms();
        self.send(CustomStatus::default(), now_ms, cx)
    }

    fn send(&mut self, status: CustomStatus, now_ms: i64, cx: &mut Context<Self>) -> Closes {
        let intent = Intent::Identity(IdentityIntent::SetStatus { status, now_ms });
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Outcome::Sent(id) => {
                self.saving = Some(id);
                Closes::Busy
            }
            Outcome::Refused(_) => {
                self.failed(cx);
                Closes::Stay
            }
            _ => Closes::Close,
        }
    }

    /// The server answered Save or Clear status: closed when it took it.
    fn replied(&mut self, id: CommandId, ok: bool, cx: &mut Context<Self>) {
        if self.saving != Some(id) {
            return;
        }
        self.saving = None;
        if !ok {
            self.failed(cx);
        }
        let _ = self.dialog.update(cx, |dialog, cx| dialog.finish(ok, cx));
    }

    fn failed(&self, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| {
            field.editor().update(cx, |editor, cx| {
                editor.set_error(Some(SAVE_FAILED.into()), cx);
            });
        });
    }

    /// Fills the form with suggestion `index`.
    fn suggest(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = SUGGESTIONS.get(index) else {
            return;
        };
        self.emoji = s.emoji.into();
        self.chosen = ClearAfter::ALL
            .iter()
            .position(|c| *c == s.clears)
            .unwrap_or(0);
        self.field.update(cx, |field, cx| {
            field.editor().update(cx, |editor, cx| {
                editor.clear(window, cx);
                editor.type_text(s.text, window, cx);
            });
        });
        cx.notify();
    }

    /// Opens the emoji picker by the emoji button; a pick sets the button's emoji.
    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.emoji_at.get();
        let picker = self.picker.open(
            Kind::Popover,
            |form: &mut Self| &mut form.picker,
            move |window, cx| EmojiPicker::new(Opener::Status, at, Side::Below, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe(&picker, |form: &mut Self, _, event: &PickerEvent, cx| {
            let PickerEvent::Picked { emoji, .. } = event;
            form.emoji = emoji.clone();
            cx.notify();
        });
        self.picker.keep(picked);
    }
}

impl Render for StatusForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(STATUS_VIEW, cx);
        let emoji = button("status-emoji", self.emoji.clone())
            .variant(ButtonStyle::Secondary)
            .accessible_name(w::emoji_button(&self.emoji))
            .focusable(&self.emoji_button)
            .on_click(cx.listener(|form, _, window, cx| form.pick(window, cx)));
        let me = cx.weak_entity();
        let clear_after = select(
            "status-clear-after",
            w::CLEAR_AFTER,
            self.choices.iter().map(|(label, _)| option(label.clone())),
        )
        .value(Some(self.chosen))
        .focusable(&self.clear_after)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |form, cx| {
                form.chosen = i;
                cx.notify();
            });
        });
        let list_id = ElementId::Name("status-suggestions".into());
        let labels: Vec<SharedString> = SUGGESTIONS.iter().map(|s| s.label().into()).collect();
        let roving = keyed(&list_id, labels.clone(), false, window, cx);
        let me = cx.weak_entity();
        let rows: Vec<_> = labels
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let me = me.clone();
                list_item(("status-suggestion", i), label)
                    .kind(RowKind::Menu)
                    .focusable(&roving.read(cx).handle(i))
                    .on_click(move |_, window, cx| {
                        let _ = me.update(cx, |form, cx| form.suggest(i, window, cx));
                    })
            })
            .collect();
        let theme = cx.theme().clone();
        let s = &theme.space;
        let suggestions = keyed_keys(
            div()
                .id(list_id)
                .role(Role::Group)
                .aria_label(SharedString::new_static(w::SUGGESTIONS))
                .flex()
                .flex_col(),
            Axis::Vertical,
            &roving,
        )
        .children(rows);
        div()
            .flex()
            .flex_col()
            .gap(s.s4)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(s.s2)
                    .child(div().relative().child(emoji).child(self.emoji_at.track()))
                    .child(
                        div()
                            .flex_1()
                            .child(FormField::text("status-text", &self.field)),
                    ),
            )
            .child(form_field("status-clear-after-field", w::CLEAR_AFTER).control(clear_after))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s.s1)
                    .child(caption(w::SUGGESTIONS))
                    .child(suggestions),
            )
            .children(self.picker.render())
    }
}

/// Opens the status editor in `owner`'s dialog slot (`slot` finds it), filled with your status.
pub fn open<V: 'static>(owner: &mut V, slot: SlotOf<V>, window: &mut Window, cx: &mut Context<V>) {
    let Some(session) = kizuna_session::session(cx) else {
        return;
    };
    let has_status = {
        let s = session.read(cx);
        let now = Clock::current(cx).now_ms();
        s.engine()
            .me()
            .and_then(|me| s.people().get(me))
            .and_then(|p| p.status.as_ref())
            .is_some_and(|st| st.shows_at(now))
    };
    slot(owner).open(
        Kind::Dialog,
        slot,
        move |window, cx| {
            let dialog = cx.weak_entity();
            let form = cx.new(|cx| StatusForm::new(session, dialog, window, cx));
            let first = form
                .read(cx)
                .field
                .read(cx)
                .editor()
                .read(cx)
                .focus_handle()
                .clone();
            let (save, clear) = (form.clone(), form.clone());
            let mut actions = Vec::new();
            if has_status {
                actions.push(
                    dialog_action("status-clear", w::CLEAR_STATUS)
                        .variant(ButtonStyle::Ghost)
                        .on_press(move |_, cx| clear.update(cx, |f, cx| f.clear(cx))),
                );
            }
            actions.push(dialog_action("status-cancel", w::CANCEL).safe());
            actions.push(
                dialog_action("status-save", w::SAVE)
                    .variant(ButtonStyle::Primary)
                    .on_press(move |_, cx| save.update(cx, |f, cx| f.save(cx))),
            );
            Dialog::new(w::STATUS_TITLE, cx)
                .size(DialogSize::Medium)
                .body(move |_, _| form.clone().into_any_element())
                .actions(actions, cx)
                .focus_first(&first)
        },
        window,
        cx,
    );
}
