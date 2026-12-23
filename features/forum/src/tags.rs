//! Manage tags (docs/04 §9.10; the server's rules, slice 9.5): a forum's tags in their order,
//! for who manages the forum. Each row is the tag's emoji (a button opening the picker), its
//! name, and its menu: Move up, Move down, Remove emoji, Remove tag. Add tag puts a new one at
//! the end, ready to be named. Save sends the whole list, or nothing if nothing was changed; the
//! first tag that breaks a rule is marked and focused, and nothing goes.
//!
//! The tags are what they were as the dialog opened, once the server has said what they are
//! (before that there is no dialog: a list sent then would delete them all). Another manager's
//! change meanwhile is said over the buttons, and Save keeps it: what goes is this person's
//! changes made to the list as it is then. Offline, or just back and what the tags are now not
//! known yet, nothing goes: the form keeps what was typed and says why.

mod row;

use std::rc::Rc;

use gpui::{Context, Entity, FocusHandle, Focusable as _};
use kizuna_client_engine::{ConversationIntent, Intent};
use kizuna_client_view::forum::{ChannelId, TagDraft, tags, words};
use kizuna_session::{Observed, Session, Topic, observe_topic, rendered};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::emoji::EmojiPicker;
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::{
    Dialog, DialogSize, Kind, Outcome, Slot, TriggerBounds, dialog_action,
};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::scroll::IntoView;
use kizuna_ui_kit::text::{muted, toned};

use self::row::{Act, Row};
use crate::ForumDialogs;
use crate::dialogs::Form;
use crate::names::TAGS_VIEW;

/// Enter in a name does Save.
type Submit = Rc<dyn Fn(&mut Window, &mut App)>;

/// The dialog's form.
pub struct TagsForm {
    session: Entity<Session>,
    forum: ChannelId,
    /// The tags as the dialog opened.
    opened: Vec<TagDraft>,
    /// Save went, and wasn't refused: the forum's tags change to what it said.
    saved: bool,
    rows: Vec<Row>,
    next_key: usize,
    add: FocusHandle,
    /// Why Save didn't go: the server's words, or that it can't go yet.
    refused: Option<SharedString>,
    /// It can't go yet: said until it can.
    waiting: bool,
    picker: Slot<EmojiPicker>,
    menu: Slot<Menu>,
    /// The row with focus scrolls into the dialog's view.
    into_view: IntoView,
    seen: Option<usize>,
    /// Enter in a name: Save.
    submit: Submit,
    /// Someone else's change is said as it comes.
    _tags: Observed,
}

impl TagsForm {
    fn new(
        session: Entity<Session>,
        (forum, tags): (ChannelId, Vec<TagDraft>),
        submit: Submit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let add = cx.focus_handle().tab_stop(true);
        let watched = observe_topic(
            &session,
            Topic::Forum(forum),
            cx,
            |form: &mut Self, _, cx| {
                form.known(cx);
                cx.notify();
            },
        );
        let mut form = Self {
            session,
            forum,
            opened: tags.clone(),
            saved: false,
            rows: Vec::new(),
            next_key: 0,
            picker: Slot::new(&add),
            menu: Slot::new(&add),
            add,
            refused: None,
            waiting: false,
            into_view: IntoView::default(),
            seen: None,
            submit,
            _tags: watched,
        };
        for tag in tags {
            form.push(tag, window, cx);
        }
        form.relabel(cx);
        form
    }

    /// `tag` at the end.
    fn push(&mut self, tag: TagDraft, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| TextField::single_line(words::TAGS, cx));
        let editor = name.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.type_text(&tag.name, window, cx));
        let typed = cx.subscribe_in(
            &editor,
            window,
            |form: &mut Self, editor, event: &TextEditorEvent, window, cx| match event {
                // Typing fixes the name; the row's buttons are named after it.
                TextEditorEvent::Changed => {
                    editor.update(cx, |e, cx| e.set_error(None, cx));
                    form.refused = None;
                    cx.notify();
                }
                TextEditorEvent::Submit => {
                    let submit = Rc::clone(&form.submit);
                    window.defer(cx, move |window, cx| submit(window, cx));
                }
            },
        );
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        self.rows.push(Row {
            key: self.next_key,
            id: tag.id,
            emoji: tag.emoji.into(),
            name,
            emoji_stop: stop(cx),
            emoji_at: TriggerBounds::new(),
            menu_stop: stop(cx),
            menu_at: TriggerBounds::new(),
            _typed: typed,
        });
        self.next_key += 1;
    }

    /// Each name field is called by its place, which changes.
    fn relabel(&self, cx: &mut Context<Self>) {
        for (place, row) in self.rows.iter().enumerate() {
            let editor = row.name.read(cx).editor().clone();
            editor.update(cx, |e, cx| e.set_label(words::tag_name(place), cx));
        }
    }

    fn text(row: &Row, cx: &App) -> String {
        row.name.read(cx).editor().read(cx).editor().plain_text()
    }

    /// The list as it is now.
    fn draft(&self, cx: &App) -> Vec<TagDraft> {
        self.rows
            .iter()
            .map(|row| TagDraft {
                id: row.id,
                name: Self::text(row, cx),
                emoji: row.emoji.to_string(),
            })
            .collect()
    }

    /// The first tag that breaks a rule is marked and focused; false: none does.
    fn mark(&mut self, draft: &[TagDraft], window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((place, why)) = tags::problem(draft) else {
            return false;
        };
        let Some(row) = self.rows.get(place) else {
            return false;
        };
        let editor = row.name.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(Some(why.into()), cx));
        let focus = row.name.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
        true
    }

    /// The list didn't go: why, over the dialog's buttons.
    pub(crate) fn refused(&mut self, why: SharedString, cx: &mut Context<Self>) {
        self.refused = Some(why);
        self.waiting = false;
        self.saved = false;
        cx.notify();
    }

    /// The forum changed: if Save only waited for its tags to be known, it can go now.
    fn known(&mut self, cx: &App) {
        let engine = self.session.read(cx).engine();
        if self.waiting && engine.can_set_forum_tags(self.forum).is_ok() {
            self.waiting = false;
            self.refused = None;
        }
    }

    /// What the dialog says over its buttons, in sight however long the list is: why Save
    /// didn't go, else that someone else changed the tags.
    fn notice(&self, cx: &App) -> Option<AnyElement> {
        if let Some(why) = self.refused.clone() {
            let alert = div()
                .id("tags-refused")
                .debug_selector(|| "tags-refused".into())
                .role(Role::Alert)
                .aria_label(why.clone())
                .child(toned(Tone::Danger, why));
            return Some(live(alert, Politeness::Assertive).into_any_element());
        }
        self.others_changed(cx).then(|| {
            let changed = div()
                .id("tags-changed")
                .role(Role::Status)
                .aria_label(SharedString::new_static(words::TAGS_CHANGED))
                .child(toned(Tone::Info, words::TAGS_CHANGED));
            live(changed, Politeness::Polite).into_any_element()
        })
    }

    /// Someone else changed the forum's tags since the dialog opened.
    fn others_changed(&self, cx: &App) -> bool {
        let engine = self.session.read(cx).engine();
        !self.saved && tags::others_changed(engine, self.forum, &self.opened)
    }

    /// Add tag: a new one at the end, its name taking focus.
    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !tags::room(self.rows.len()) {
            return;
        }
        let new = TagDraft {
            id: None,
            name: String::new(),
            emoji: String::new(),
        };
        self.push(new, window, cx);
        self.relabel(cx);
        self.focus_name(self.rows.len() - 1, window, cx);
        cx.notify();
    }

    fn focus_name(&self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(place) {
            let focus = row.name.focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    fn act(&mut self, key: usize, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.rows.iter().position(|r| r.key == key) else {
            return;
        };
        self.refused = None;
        let to = match act {
            Act::Up => place.checked_sub(1),
            Act::Down => Some(place + 1).filter(|to| *to < self.rows.len()),
            Act::NoEmoji => {
                self.rows[place].emoji = SharedString::default();
                None
            }
            Act::Remove => {
                self.rows.remove(place);
                // The next tag's menu, else the last one's, else Add tag.
                let next = place.min(self.rows.len().saturating_sub(1));
                let stop = self.rows.get(next).map_or(&self.add, |r| &r.menu_stop);
                window.focus(stop, cx);
                None
            }
        };
        if let Some(to) = to {
            self.rows.swap(place, to);
            let said = words::tag_moved(&Self::text(&self.rows[to], cx), to, self.rows.len());
            self.session.update(cx, |s, cx| s.announce(said, false, cx));
            // Its row moved under the dialog's scroll.
            self.seen = None;
        }
        self.relabel(cx);
        cx.notify();
    }

    /// The tag with focus, if one has it.
    fn focused(&self, window: &Window, cx: &App) -> Option<usize> {
        self.rows.iter().position(|row| {
            row.emoji_stop.is_focused(window)
                || row.menu_stop.is_focused(window)
                || row.name.focus_handle(cx).is_focused(window)
        })
    }
}

impl Render for TagsForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(TAGS_VIEW, cx);
        let focused = self.focused(window, cx);
        if focused != self.seen {
            self.seen = focused;
            if let Some(place) = focused {
                self.into_view.moved_to(place);
            }
        }
        let theme = std::sync::Arc::clone(cx.theme());
        let s = &theme.space;
        let total = self.rows.len();
        let rows: Vec<AnyElement> = self
            .rows
            .iter()
            .enumerate()
            .map(|(place, row)| {
                let drawn = self.row(place, row, cx);
                self.into_view
                    .row(focused == Some(place), drawn)
                    .id(("tag-row", row.key))
                    .role(Role::ListItem)
                    .aria_position_in_set(place + 1)
                    .aria_size_of_set(total)
                    .into_any_element()
            })
            .collect();
        let room = tags::room(total);
        let add = button("tag-add", words::ADD_TAG)
            .variant(ButtonStyle::Secondary)
            .icon(Icon::Plus)
            .disabled(!room)
            .focusable(&self.add)
            .on_click(cx.listener(|form, _: &ClickEvent, window, cx| form.add(window, cx)));
        let list = (total > 0).then(|| {
            div()
                .id("tag-list")
                .role(Role::List)
                .aria_label(SharedString::new_static(words::TAGS))
                .flex()
                .flex_col()
                .gap(s.s2)
                .children(rows)
        });
        let none = (total == 0).then(|| muted(words::NO_TAGS).readable("tags-none"));
        let note = if room {
            words::TAGS_NOTE
        } else {
            words::TAGS_FULL
        };
        div()
            .flex()
            .flex_col()
            .gap(s.s4)
            .children(list)
            .children(none)
            .child(div().flex().child(add))
            .child(muted(note).readable("tags-note"))
            .children(self.picker.render())
            .children(self.menu.render())
    }
}

impl ForumDialogs {
    /// "Manage tags": the tags of `forum`, as they are now; nothing until they are known.
    pub fn manage_tags(&mut self, forum: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        let Some(draft) = tags::draft(session.read(cx).engine(), forum) else {
            return;
        };
        let me = cx.weak_entity();
        let submit: Submit = Rc::new(move |window, cx| {
            let _ = me.update(cx, |d, cx| {
                let outcome = d.save_tags(forum, window, cx);
                d.entered(outcome, cx);
            });
        });
        let form = cx.new(|cx| TagsForm::new(session, (forum, draft), submit, window, cx));
        let first = {
            let f = form.read(cx);
            let name = f.rows.first().map(|row| row.name.focus_handle(cx));
            name.unwrap_or_else(|| f.add.clone())
        };
        self.opening(Form::Tags(form.clone()));
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                let (body, notice) = (form.clone(), form.clone());
                let dialog = Dialog::new(words::MANAGE_TAGS, cx)
                    .size(DialogSize::Medium)
                    .body(move |_, _| body.clone().into_any_element())
                    .notice(move |_, cx| notice.read(cx).notice(cx))
                    .actions(
                        [
                            dialog_action("tags-cancel", words::CANCEL),
                            dialog_action("tags-save", words::SAVE)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |window, cx| {
                                    this.update(cx, |d, cx| d.save_tags(forum, window, cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
                    .focus_first(&first);
                let into_view = IntoView::of(dialog.scroll_handle());
                form.update(cx, |f, _| f.into_view = into_view);
                dialog
            },
            window,
            cx,
        );
    }

    /// Manage tags' Save.
    fn save_tags(
        &mut self,
        forum: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let Some(Form::Tags(form)) = &self.form else {
            return Outcome::Stay;
        };
        let form = form.clone();
        let draft = form.read(cx).draft(cx);
        if form.update(cx, |f, cx| f.mark(&draft, window, cx)) {
            return Outcome::Stay;
        }
        let engine = self.session.read(cx).engine();
        match tags::change(engine, forum, &form.read(cx).opened, &draft) {
            Ok(Some(tags)) => {
                form.update(cx, |f, _| f.saved = true);
                self.send(ConversationIntent::SetForumTags { forum, tags }, cx)
            }
            Ok(None) => Outcome::Close,
            Err(why) => {
                let ask = tags::to_ask(engine, forum);
                form.update(cx, |f, cx| {
                    f.refused(why.message().to_owned().into(), cx);
                    f.waiting = true;
                });
                if let Some(query) = ask {
                    let ask = Intent::Conversation(ConversationIntent::FetchForumPosts { query });
                    self.session.update(cx, |s, cx| {
                        s.handle(ask, cx);
                    });
                }
                Outcome::Stay
            }
        }
    }

    /// Manage tags' form, while it is open (tests).
    #[must_use]
    pub fn tags_form(&self) -> Option<&Entity<TagsForm>> {
        match &self.form {
            Some(Form::Tags(form)) if self.slot.is_open() => Some(form),
            _ => None,
        }
    }
}
