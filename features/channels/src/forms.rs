//! The channel dialogs besides Create, and the changes that need none:
//!
//! - **Edit channel** (its managers; slice 5.3): name and topic, checked by the contract's
//!   rules before sending; the server's refusal under the name.
//! - **Archive channel** (its managers): an alert; the workspace's default can't be.
//! - **Leave**: a private channel asks first (coming back needs someone in it); any other
//!   leaves at once, as do Join, Hide and Show.
//! - **Sections** (slice 5.5, the person's own, synced): star, move, collapse at once; New
//!   section and Rename section ask for a name; Remove section asks first.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div,
};
use kizuna_client_core::backend::{
    CategoryId, ChannelChange, LayoutPatch, Level, PrefScope, SectionEdit, SectionId,
};
use kizuna_client_engine::{ConversationIntent, ReadStateIntent};
use kizuna_client_view::channels::words::{
    ARCHIVE, ARCHIVE_BODY, CANCEL, CHANNEL_NAME, EDIT_TITLE, LEAVE_CHANNEL, LEAVE_PRIVATE_BODY,
    NEW_SECTION_TITLE, REMOVE_SECTION, REMOVE_SECTION_BODY, RENAME_SECTION_TITLE, SAVE,
    SECTION_NAME, TOPIC, archive_title, leave_title, remove_section_title,
};
use kizuna_client_view::inbox::levels;
use kizuna_session::channels::channel_taken;
use kizuna_session::{ChannelId, Id, Intent, WorkspaceId};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::{ActiveTheme as _, Tone};
use kizuna_ui_kit::text::{muted, toned};

use crate::clock::Clock;
use crate::create::typed;
use crate::dialogs::{Asked, ChannelDialogs};

/// What a dialog's Save (or danger action) does.
type Act = Rc<dyn Fn(&mut ChannelDialogs, &mut Context<ChannelDialogs>) -> Outcome>;

impl ChannelDialogs {
    /// Edit channel: its name and topic.
    pub fn edit(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((name, topic)) = self
            .session
            .read(cx)
            .channels()
            .get(workspace)
            .and_then(|l| l.channel(channel))
            .map(|c| (c.name.clone(), c.topic.clone()))
        else {
            return;
        };
        let save: Act = Rc::new(move |d, cx| d.save_edit(workspace, channel, cx));
        let fields = [(CHANNEL_NAME, name), (TOPIC, topic)];
        self.open_fields(EDIT_TITLE.into(), &fields, save, window, cx);
    }

    fn save_edit(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        cx: &mut Context<Self>,
    ) -> Outcome {
        if self.asked.is_some() {
            return Outcome::Busy;
        }
        let [name_field, topic_field] = [self.fields.first(), self.fields.get(1)];
        let (Some(name_field), Some(topic_field)) = (name_field, topic_field) else {
            return Outcome::Stay;
        };
        let (name, topic) = (typed(name_field, cx), typed(topic_field, cx));
        let (name, topic) = (name.trim().to_owned(), topic.trim().to_owned());
        let Some((was_name, was_topic, taken)) = self
            .session
            .read(cx)
            .channels()
            .get(workspace)
            .and_then(|l| {
                let c = l.channel(channel)?;
                let taken = l.channel_named(&name).is_some_and(|o| o.id != channel);
                Some((c.name.clone(), c.topic.clone(), taken))
            })
        else {
            return Outcome::Stay;
        };
        if taken {
            self.say(Asked::Field, channel_taken(&name).into(), cx);
            return Outcome::Stay;
        }
        let mut change = ChannelChange::of(channel);
        change.name = (name != was_name).then_some(name);
        change.topic = (topic != was_topic.trim()).then_some(topic);
        if change.name.is_none() && change.topic.is_none() {
            return Outcome::Close;
        }
        if let Err(why) = change.check() {
            self.say(Asked::Field, why.into(), cx);
            return Outcome::Stay;
        }
        let intent = Intent::Conversation(ConversationIntent::UpdateChannel { change });
        self.send(intent, Asked::Field, cx)
    }

    /// Archive channel: asks first.
    pub fn archive(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.name_of(workspace, channel, cx) else {
            return;
        };
        let act: Act = Rc::new(move |d, cx| {
            let intent = Intent::Conversation(ConversationIntent::ArchiveChannel { channel });
            d.send(intent, Asked::Alert, cx)
        });
        let title = archive_title(&name).into();
        self.alert(title, ARCHIVE_BODY, ARCHIVE, act, window, cx);
    }

    /// Leave `channel`: a private one asks first.
    pub fn leave(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let private = self
            .session
            .read(cx)
            .channels()
            .get(workspace)
            .and_then(|l| l.channel(channel))
            .is_some_and(|c| c.is_private);
        let intent = Intent::Conversation(ConversationIntent::LeaveChannel { channel });
        if !private {
            self.send(intent, Asked::Quiet, cx);
            return;
        }
        let Some(name) = self.name_of(workspace, channel, cx) else {
            return;
        };
        let act: Act = Rc::new(move |d, cx| {
            let intent = Intent::Conversation(ConversationIntent::LeaveChannel { channel });
            d.send(intent, Asked::Alert, cx)
        });
        let title = leave_title(&name).into();
        self.alert(title, LEAVE_PRIVATE_BODY, LEAVE_CHANNEL, act, window, cx);
    }

    /// Joins `channel` (a team's, from the browser).
    pub fn join(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let intent = Intent::Conversation(ConversationIntent::JoinChannel { channel });
        self.send(intent, Asked::Quiet, cx);
    }

    /// Hides `channel` from the sidebar, or shows it again (a community's public ones).
    pub fn hide(&mut self, channel: ChannelId, hidden: bool, cx: &mut Context<Self>) {
        let intent = Intent::Conversation(ConversationIntent::HideChannel { channel, hidden });
        self.send(intent, Asked::Quiet, cx);
    }

    /// Sets a channel's notification level (the row menu's Notifications): at once, as the
    /// header's level menu does (which ends its own mute too, unless the choice is Nothing).
    pub fn set_level(&mut self, scope: PrefScope, level: Level, cx: &mut Context<Self>) {
        let now_ms = Clock::current(cx).now_ms();
        let prefs = {
            let engine = self.session.read(cx).engine();
            levels::change(engine.notifications().prefs(), scope, level, now_ms)
        };
        let intent = Intent::ReadState(ReadStateIntent::SetNotificationPrefs { prefs });
        self.session.update(cx, |s, cx| s.handle(intent, cx));
    }

    /// Stars `channel` (into Starred) or unstars it.
    pub fn star(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        let edit = SectionEdit::Star {
            workspace,
            channel,
            on,
        };
        self.layout(LayoutPatch::sections(&[edit]), cx);
    }

    /// Moves `channel` to the end of `section`, or out of every section.
    pub fn place(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        section: Option<SectionId>,
        cx: &mut Context<Self>,
    ) {
        let edit = SectionEdit::Place {
            workspace,
            channel,
            section,
        };
        self.layout(LayoutPatch::sections(&[edit]), cx);
    }

    /// Collapses `category` (synced) or expands it.
    pub fn collapse(&mut self, category: CategoryId, collapsed: bool, cx: &mut Context<Self>) {
        let patch = if collapsed {
            LayoutPatch::categories(&[category], &[])
        } else {
            LayoutPatch::categories(&[], &[category])
        };
        self.layout(patch, cx);
    }

    /// New section (with `channel` moved into it, if one).
    pub fn new_section(
        &mut self,
        workspace: WorkspaceId,
        channel: Option<ChannelId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let save: Act = Rc::new(move |d, cx| {
            let name = d.fields.first().map(|f| typed(f, cx)).unwrap_or_default();
            let id: SectionId = Id::from_bytes(*uuid::Uuid::now_v7().as_bytes());
            let mut edits = vec![SectionEdit::Add {
                id,
                workspace,
                name: name.trim().to_owned(),
            }];
            edits.extend(channel.map(|channel| SectionEdit::Place {
                workspace,
                channel,
                section: Some(id),
            }));
            d.layout_from_field(LayoutPatch::sections(&edits), cx)
        });
        let fields = [(SECTION_NAME, String::new())];
        self.open_fields(NEW_SECTION_TITLE.into(), &fields, save, window, cx);
    }

    /// Rename section `id` (now `name`).
    pub fn rename_section(
        &mut self,
        id: SectionId,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let save: Act = Rc::new(move |d, cx| {
            let name = d.fields.first().map(|f| typed(f, cx)).unwrap_or_default();
            let edit = SectionEdit::Rename {
                id,
                name: name.trim().to_owned(),
            };
            d.layout_from_field(LayoutPatch::sections(&[edit]), cx)
        });
        let fields = [(SECTION_NAME, name)];
        self.open_fields(RENAME_SECTION_TITLE.into(), &fields, save, window, cx);
    }

    /// Remove section `id` (named `name`): asks first.
    pub fn remove_section(
        &mut self,
        id: SectionId,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let act: Act = Rc::new(move |d, cx| {
            d.layout(LayoutPatch::sections(&[SectionEdit::Remove { id }]), cx);
            Outcome::Close
        });
        let title = remove_section_title(name).into();
        self.alert(title, REMOVE_SECTION_BODY, REMOVE_SECTION, act, window, cx);
    }

    /// `channel`'s name in `workspace`'s list.
    fn name_of(&self, workspace: WorkspaceId, channel: ChannelId, cx: &App) -> Option<String> {
        let s = self.session.read(cx);
        let list = s.channels().get(workspace)?;
        list.channel(channel).map(|c| c.name.clone())
    }

    /// Changes the layout (applied at once, then sent); a refusal, the engine's now or the
    /// server's later (the engine puts the layout back then), is announced.
    fn layout(&mut self, patch: LayoutPatch, cx: &mut Context<Self>) {
        let refused = self.session.update(cx, |s, cx| s.update_layout(patch, cx));
        match refused {
            Ok(Some(id)) => self.quiet.push(id),
            Ok(None) => {}
            Err(why) => self.say(Asked::Quiet, why.message().to_owned().into(), cx),
        }
    }

    /// As [`Self::layout`], from a dialog: the engine's refusal under the field; the dialog
    /// closes as the change shows, and the server's refusal is announced.
    fn layout_from_field(&mut self, patch: LayoutPatch, cx: &mut Context<Self>) -> Outcome {
        let refused = self.session.update(cx, |s, cx| s.update_layout(patch, cx));
        match refused {
            Ok(sent) => {
                self.quiet.extend(sent);
                Outcome::Close
            }
            Err(why) => {
                self.say(Asked::Field, why.message().to_owned().into(), cx);
                Outcome::Stay
            }
        }
    }

    /// A dialog titled `title` with `fields` (label, starting text) and Save; Enter in a
    /// field saves too.
    fn open_fields(
        &mut self,
        title: SharedString,
        fields: &[(&'static str, String)],
        save: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked = None;
        self.fields = fields
            .iter()
            .map(|(label, text)| {
                let field = cx.new(|cx| TextField::single_line(*label, cx));
                let editor = field.read(cx).editor().clone();
                editor.update(cx, |e, cx| e.type_text(text, window, cx));
                field
            })
            .collect();
        let Some(first) = self.fields.first() else {
            return;
        };
        let first = first.read(cx).editor().read(cx).focus_handle().clone();
        let mut entered = Vec::new();
        for field in &self.fields {
            let editor = field.read(cx).editor().clone();
            let save = Rc::clone(&save);
            entered.push(cx.subscribe(
                &editor,
                move |d: &mut Self, _, event: &TextEditorEvent, cx| {
                    if *event == TextEditorEvent::Submit
                        && save(d, cx) == Outcome::Close
                        && let Some(dialog) = d.slot.view().cloned()
                    {
                        dialog.update(cx, |dialog, cx| dialog.finish(true, cx));
                    }
                },
            ));
        }
        let body = self.fields.clone();
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                Dialog::new(title, cx)
                    .body(move |_, cx| {
                        body.iter()
                            .enumerate()
                            .fold(
                                div().flex().flex_col().gap(cx.theme().space.s4),
                                |col, (i, field)| {
                                    col.child(FormField::text(("channel-field", i), field))
                                },
                            )
                            .into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("channel-dialog-cancel", CANCEL),
                            dialog_action("channel-dialog-save", SAVE)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| save(d, cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
                    .focus_first(&first)
            },
            window,
            cx,
        );
        for sub in entered {
            self.slot.keep(sub);
        }
    }

    /// An alert titled `title` saying `body`, its danger action `label` doing `act`.
    fn alert(
        &mut self,
        title: SharedString,
        body: &'static str,
        label: &'static str,
        act: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked = None;
        self.problem.replace(None);
        let (this, problem) = (cx.weak_entity(), Rc::clone(&self.problem));
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                Dialog::new(title, cx)
                    .alert()
                    .body(move |_, cx| {
                        let failed = problem.borrow().clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s2)
                            .child(muted(body))
                            .children(failed.map(|why| toned(Tone::Danger, why)))
                            .into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("channel-alert-cancel", CANCEL).safe(),
                            dialog_action("channel-alert-confirm", label)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| act(d, cx)).unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
            },
            window,
            cx,
        );
    }
}
