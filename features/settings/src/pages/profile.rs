//! Profile (the sample's `settings.profile`; catalog `identity.update_profile`): how others
//! see you. Its picture ([`super::profile_picture`]), then "About you": display name,
//! username (read-only, with Copy, and why it can't change), pronouns, title and time zone
//! (a select: not set, this device's, the common ones; each with its offset now). Save sends
//! the fields changed, each checked beside it first as the contract checks it; Enter in a
//! field saves too. "Saved" shows (and is heard, a polite live line) until the next edit; a
//! change the server refused says why beside Save.

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Render, SharedString, Subscription, Task, Window,
};
use kizuna_client_engine::IdentityIntent;
use kizuna_client_view::settings::profile::{self, Draft, FieldErrors, ProfileModel};
use kizuna_client_view::settings::{Page, words, zones};
use kizuna_session::{CommandId, Feed, Intent, Outcome, Session, SessionEvent, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::form::{CopyField, FormField, TextField, form_field};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, live_line, skeleton};
use kizuna_ui_kit::text_editor::TextEditorEvent;

use super::body;
use super::profile_picture::Picture;
use crate::clock::Clock;
use crate::names::PROFILE_VIEW;

/// Reads a time zone's offset from UTC at a time (seconds east), if the host knows it.
pub type OffsetIn = Arc<dyn Fn(&str, i64) -> Option<i32> + Send + Sync>;

/// What the host knows of time zones: this device's, and anyone's offset.
#[derive(Clone)]
pub struct Zones {
    /// This device's zone by its IANA name; empty: not known.
    pub device: String,
    pub offset_in: OffsetIn,
}

impl Zones {
    /// No time zone database (the Gallery, tests): names alone.
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            device: String::new(),
            offset_in: Arc::new(|_, _| None),
        }
    }
}

/// The profile page.
pub(crate) struct ProfilePage {
    pub(super) session: Entity<Session>,
    feed: Feed<ProfileModel>,
    pub(super) picture: Picture,
    name: Entity<TextField>,
    pronouns: Entity<TextField>,
    title: Entity<TextField>,
    username: Option<Entity<CopyField>>,
    zones: Zones,
    /// The time zone chosen and not saved yet (`None`: the profile's).
    zone: Option<String>,
    /// The initials' colour chosen and not saved yet (`None`: the profile's).
    colour: Option<Option<u32>>,
    /// Edits so far (fields, time zone, colour): a Save's answer knows if any came after it.
    edits: u64,
    /// What the profile said when the name, pronouns and title fields were last filled (once
    /// it is known; again when a newer profile comes, into each field not edited meanwhile).
    filled: Option<[String; 4]>,
    saved: bool,
    /// The Save on its way: its command, the edits made before it, and what it sent.
    saving: Option<(CommandId, u64, Draft)>,
    refused: Option<SharedString>,
    root: FocusHandle,
    zone_select: FocusHandle,
    save: FocusHandle,
    _fields: Vec<Subscription>,
    _replies: Subscription,
    _ask: Option<Task<()>>,
}

fn feed(page: &mut ProfilePage) -> &mut Feed<ProfileModel> {
    &mut page.feed
}

/// What is in `field`.
fn typed(field: &Entity<TextField>, cx: &App) -> String {
    field.read(cx).editor().read(cx).editor().plain_text()
}

/// Puts `text` in `field` (after this update: the editor may be drawing).
fn fill(field: &Entity<TextField>, text: &str, cx: &mut App) {
    let editor = field.read(cx).editor().clone();
    let text = text.to_owned();
    cx.defer(move |cx| {
        editor.update(cx, |e, cx| {
            e.update_editor(cx, |e| {
                e.clear();
                e.insert_text(&text);
            });
        });
    });
}

/// Shows `error` under `field` (or none).
fn show_error(field: &Entity<TextField>, error: Option<&'static str>, cx: &mut App) {
    let editor = field.read(cx).editor().clone();
    editor.update(cx, |e, cx| {
        e.set_error(error.map(SharedString::new_static), cx)
    });
}

impl ProfilePage {
    pub(crate) fn new(
        session: Entity<Session>,
        zones: Zones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |label: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::single_line(label, cx))
        };
        let (name, pronouns, title) = (
            field(words::DISPLAY_NAME, cx),
            field(words::PRONOUNS, cx),
            field(words::TITLE, cx),
        );
        let fields = [&name, &pronouns, &title]
            .into_iter()
            .map(|f| {
                let editor = f.read(cx).editor().clone();
                let which = f.clone();
                cx.subscribe_in(
                    &editor,
                    window,
                    move |page, _, e: &TextEditorEvent, _, cx| match e {
                        TextEditorEvent::Changed => page.edited(&which, cx),
                        TextEditorEvent::Submit => page.save(cx),
                    },
                )
            })
            .collect();
        let replies = cx.subscribe(&session, |page: &mut Self, _, event: &SessionEvent, cx| {
            if let SessionEvent::Reply(id, answer) = event {
                page.answered(
                    *id,
                    answer.as_ref().err().map(|e| e.message().to_owned()),
                    cx,
                );
            }
        });
        let mut page = Self {
            feed: Feed::new(&session, (), feed, cx),
            picture: Picture::new(cx),
            session,
            name,
            pronouns,
            title,
            username: None,
            zones,
            zone: None,
            colour: None,
            edits: 0,
            filled: None,
            saved: false,
            saving: None,
            refused: None,
            root: cx.focus_handle(),
            zone_select: cx.focus_handle().tab_stop(true),
            save: cx.focus_handle().tab_stop(true),
            _fields: fields,
            _replies: replies,
            _ask: None,
        };
        page.fetch(cx);
        page
    }

    /// The model as last built.
    pub(super) fn model(&self) -> &ProfileModel {
        self.feed.model()
    }

    /// Asks for your profile again (it may have changed on another device).
    fn fetch(&mut self, cx: &mut Context<Self>) {
        if let Some(me) = self.model().me {
            let intent = IdentityIntent::FetchProfiles {
                people: vec![me],
                again: true,
            };
            self.session
                .update(cx, |s, cx| s.handle(Intent::Identity(intent), cx));
        }
    }

    /// A field changed: "Saved" goes, and the field's error once it is fixed.
    fn edited(&mut self, field: &Entity<TextField>, cx: &mut Context<Self>) {
        self.edits += 1;
        self.saved = false;
        self.refused = None;
        let errors = profile::check(&self.draft(cx));
        let error = if field == &self.name {
            errors.display_name
        } else if field == &self.pronouns {
            errors.pronouns
        } else {
            errors.title
        };
        if field.read(cx).editor().read(cx).error().is_some() {
            show_error(field, error, cx);
        }
        cx.notify();
    }

    fn draft(&self, cx: &App) -> Draft {
        Draft {
            display_name: typed(&self.name, cx),
            pronouns: typed(&self.pronouns, cx),
            title: typed(&self.title, cx),
            timezone: self
                .zone
                .clone()
                .unwrap_or_else(|| self.model().timezone.clone()),
            colour: self.colour_now(),
        }
    }

    /// The display name as typed now (the avatar's initials follow it).
    pub(super) fn typed_name(&self, cx: &App) -> String {
        typed(&self.name, cx)
    }

    /// The initials' colour: the one chosen, else the profile's.
    pub(super) fn colour_now(&self) -> Option<u32> {
        self.colour.unwrap_or(self.model().picture_colour)
    }

    /// The initials' colour chosen (saved with Save).
    pub(super) fn choose_colour(&mut self, colour: Option<u32>, cx: &mut Context<Self>) {
        self.colour = Some(colour);
        self.edits += 1;
        self.saved = false;
        cx.notify();
    }

    fn show_errors(&self, errors: FieldErrors, cx: &mut Context<Self>) {
        show_error(&self.name, errors.display_name, cx);
        show_error(&self.pronouns, errors.pronouns, cx);
        show_error(&self.title, errors.title, cx);
    }

    /// Save (or Enter in a field): the fields changed go, once each is right.
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving.is_some() || !self.model().known {
            return;
        }
        self.refused = None;
        let draft = self.draft(cx);
        let patch = match profile::changes(self.model(), &draft) {
            Err(errors) => {
                self.show_errors(errors, cx);
                cx.notify();
                return;
            }
            Ok(None) => {
                self.show_errors(FieldErrors::default(), cx);
                self.saved = true;
                cx.notify();
                return;
            }
            Ok(Some(patch)) => patch,
        };
        self.show_errors(FieldErrors::default(), cx);
        let intent = Intent::Identity(IdentityIntent::UpdateProfile { patch });
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Outcome::Sent(id) => self.saving = Some((id, self.edits, draft)),
            Outcome::Refused(why) => self.refused = Some(why.message().to_owned().into()),
            _ => {}
        }
        cx.notify();
    }

    /// The server answered command `id`: `error` if it refused.
    fn answered(&mut self, id: CommandId, error: Option<String>, cx: &mut Context<Self>) {
        if let Some((_, edits, sent)) = self.saving.take_if(|(sent, ..)| *sent == id) {
            match &error {
                // What was edited while it went stays, and isn't "Saved".
                None => {
                    self.saved = self.edits == edits;
                    if self.zone.as_deref() == Some(sent.timezone.as_str()) {
                        self.zone = None;
                    }
                    if self.colour == Some(sent.colour) {
                        self.colour = None;
                    }
                }
                Some(why) => self.refused = Some(why.clone().into()),
            }
            cx.notify();
        }
        self.picture_answered(id, error.as_deref(), cx);
    }

    /// The time zone chosen (not saved yet).
    fn choose_zone(&mut self, name: String, cx: &mut Context<Self>) {
        self.zone = Some(name);
        self.edits += 1;
        self.saved = false;
        cx.notify();
    }

    /// Fills the fields once the profile is known, and again with a newer profile (the one
    /// asked for on open, a change from another device): each field still holding what was
    /// put in it last takes the new value; one the person edited keeps their words.
    fn fill_fields(&mut self, model: &ProfileModel, cx: &mut Context<Self>) {
        if !model.known {
            return;
        }
        let now = [
            model.display_name.clone(),
            model.pronouns.clone(),
            model.title.clone(),
            format!("@{}", model.username),
        ];
        if self.filled.as_ref() == Some(&now) {
            return;
        }
        let fields = [self.name.clone(), self.pronouns.clone(), self.title.clone()];
        for (i, field) in fields.iter().enumerate() {
            let holds = typed(field, cx);
            let untouched = self.filled.as_ref().is_none_or(|before| holds == before[i]);
            // Only a field whose words change is filled: filling is an edit ("Saved" goes).
            if untouched && holds != now[i] {
                fill(field, &now[i], cx);
            }
        }
        let at = now[3].clone();
        match &self.username {
            None => self.username = Some(cx.new(|cx| CopyField::new(words::USERNAME, at, cx))),
            Some(copy) if self.filled.as_ref().is_some_and(|before| before[3] != at) => {
                let copy = copy.clone();
                cx.defer(move |cx| copy.update(cx, |c, cx| c.set_value(&at, cx)));
            }
            Some(_) => {}
        }
        self.filled = Some(now);
    }

    fn about_you(&self, model: &ProfileModel, cx: &mut Context<Self>) -> AnyElement {
        let now_ms = Clock::current(cx).now_ms();
        let offset = Arc::clone(&self.zones.offset_in);
        let chosen = self.zone.as_deref().unwrap_or(&model.timezone).to_owned();
        let options = zones::options(&chosen, &self.zones.device, |n| offset(n, now_ms));
        let at = options.iter().position(|z| z.name == chosen);
        let names: Vec<String> = options.iter().map(|z| z.name.clone()).collect();
        let me = cx.weak_entity();
        let zone = select(
            "profile-zone",
            words::TIME_ZONE,
            options.into_iter().map(|z| option(z.label)),
        )
        .value(at)
        .focusable(&self.zone_select)
        .on_change(move |i, _, cx| {
            if let Some(name) = names.get(i).cloned() {
                let _ = me.update(cx, |page, cx| page.choose_zone(name, cx));
            }
        });
        let username = self.username.clone().map(|copy| {
            form_field("profile-username", words::USERNAME)
                .control(copy)
                .hint(words::USERNAME_HINT)
        });
        section("profile-about", words::ABOUT_YOU)
            .child(FormField::text("profile-name", &self.name))
            .children(username)
            .child(FormField::text("profile-pronouns", &self.pronouns))
            .child(FormField::text("profile-title", &self.title))
            .child(
                form_field("profile-zone-field", words::TIME_ZONE)
                    .control(zone)
                    .hint(words::TIME_ZONE_HINT),
            )
            .into_any_element()
    }

    fn save_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let save = button("profile-save", words::SAVE)
            .variant(ButtonStyle::Primary)
            .focusable(&self.save)
            .loading(self.saving.is_some())
            .on_click(cx.listener(|page, _, _, cx| page.save(cx)));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(cx.theme().space.s3)
            .child(save)
            .when(self.saved, |d| {
                d.child(live_line("profile-saved", Tone::Success, words::SAVED))
            })
            .children(
                self.refused
                    .clone()
                    .map(|why| inline_error("profile-refused", why)),
            )
            .into_any_element()
    }
}

impl Render for ProfilePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PROFILE_VIEW, cx);
        let model = self.model().clone();
        self.fill_fields(&model, cx);
        self.follow_picture(&model, cx);
        let content = if model.known {
            let picture = self.picture_section(&model, cx);
            let about = self.about_you(&model, cx);
            let save = self.save_row(cx);
            div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s8)
                .child(picture)
                .child(about)
                .child(save)
                .into_any_element()
        } else {
            skeleton(
                "profile-loading",
                words::PROFILE_LOADING,
                SkeletonShape::Rows(5),
            )
            .into_any_element()
        };
        div()
            .id("settings-profile")
            .track_focus(&self.root)
            .size_full()
            .child(body(Page::Profile).child(content))
    }
}
