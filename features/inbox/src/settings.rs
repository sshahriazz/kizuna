//! The notification settings (the sample's Settings → Notifications): in a dialog from the
//! inbox and the level menu, and on Settings → Notifications ([`form`], S17). "How you're
//! notified" (desktop notifications on this device, sounds, the do not disturb schedule's
//! button), "Notify me about" (the level everywhere) and "Email" (the email digest: never,
//! daily or weekly, synced; said politely once changed). Each change applies at once; the ×
//! closes the dialog.
//!
//! **Not in docs/04 yet:** the dialog itself (docs/04 puts these on Settings → Notifications)
//! and its title, "Notification settings" (the sample's menu item); "Sounds are coming soon."

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use kizuna_client_core::backend::{EmailDigest, Level, PrefScope};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::inbox::digest::{self, DigestModel};
use kizuna_client_view::inbox::levels::{self, LevelArgs, LevelsModel};
use kizuna_client_view::inbox::words;
use kizuna_session::{Feed, Intent, Session};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::{radio, radio_group, switch};
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::overlay::{Dialog, Kind, Slot};
use kizuna_ui_kit::prelude::*;

use crate::clock::Clock;
use crate::{device, schedule};

/// Finds a view's dialog slot.
pub type SlotOf<V> = fn(&mut V) -> &mut Slot<Dialog>;

/// What opening the schedule does (its dialog replaces this one in the same slot).
pub type OpenSchedule = Rc<dyn Fn(&mut Window, &mut App)>;

/// The settings' body: its own view, so a change redraws it and not the dialog's owner.
pub struct SettingsForm {
    session: Entity<Session>,
    levels: Feed<LevelsModel>,
    digest: Feed<DigestModel>,
    desktop: FocusHandle,
    digest_select: FocusHandle,
    schedule_button: FocusHandle,
    open_schedule: OpenSchedule,
}

fn levels_feed(form: &mut SettingsForm) -> &mut Feed<LevelsModel> {
    &mut form.levels
}

fn digest_feed(form: &mut SettingsForm) -> &mut Feed<DigestModel> {
    &mut form.digest
}

impl SettingsForm {
    fn new(session: Entity<Session>, open_schedule: OpenSchedule, cx: &mut Context<Self>) -> Self {
        let args = LevelArgs {
            scope: PrefScope::Global,
            workspace: None,
            now: Clock::current(cx).minute(),
        };
        Self {
            levels: Feed::new(&session, args, levels_feed, cx),
            digest: Feed::new(&session, (), digest_feed, cx),
            session,
            desktop: cx.focus_handle().tab_stop(true),
            digest_select: cx.focus_handle().tab_stop(true),
            schedule_button: cx.focus_handle().tab_stop(true),
            open_schedule,
        }
    }

    /// The email digest becomes `choice`, said politely once asked for.
    fn choose_digest(&self, choice: EmailDigest, cx: &mut Context<Self>) {
        if choice == self.digest.model().chosen {
            return;
        }
        let prefs = digest::change(choice);
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::ReadState(ReadStateIntent::SetNotificationPrefs { prefs }),
                cx,
            );
            s.announce(words::digest_set(digest::label(choice)), false, cx);
        });
    }

    /// The level everywhere becomes `level`.
    fn choose(&self, level: Level, cx: &mut Context<Self>) {
        let now_ms = Clock::current(cx).now_ms();
        let engine = self.session.read(cx).engine();
        let set = engine.notifications().prefs();
        let prefs = levels::change(set, PrefScope::Global, level, now_ms);
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::ReadState(ReadStateIntent::SetNotificationPrefs { prefs }),
                cx,
            );
        });
    }
}

impl Render for SettingsForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.levels.model().clone();
        let me = cx.weak_entity();
        let desktop = switch("settings-desktop", words::DESKTOP)
            .label_shown(false)
            .toggle_state(device::desktop(cx))
            .focusable(&self.desktop)
            .on_toggle(move |on, _, cx| {
                device::set_desktop(on, cx);
                let _ = me.update(cx, |_, cx| cx.notify());
            });
        // GPUI posts notifications without a sound yet: off, and coming soon.
        let sounds = switch("settings-sounds", words::SOUNDS)
            .label_shown(false)
            .toggle_state(false)
            .disabled(true);
        let open = Rc::clone(&self.open_schedule);
        let schedule = button("settings-schedule", words::DND_SCHEDULE)
            .variant(ButtonStyle::Secondary)
            .icon(Icon::Calendar)
            .focusable(&self.schedule_button)
            .on_click(move |_, window, cx| open(window, cx));
        let me = cx.weak_entity();
        let options = model.options.clone();
        let mut levels = radio_group("settings-level", words::NOTIFY_ME_ABOUT)
            .chosen(model.chosen)
            .on_change(move |i, _, cx| {
                if let Some(level) = options.get(i).map(|o| o.level) {
                    let _ = me.update(cx, |form, cx| form.choose(level, cx));
                }
            });
        for option in &model.options {
            levels = levels.child(radio(option.label));
        }
        let me = cx.weak_entity();
        let email = select(
            "settings-digest",
            words::DIGEST,
            digest::CHOICES.map(|c| option(digest::label(c))),
        )
        .value(Some(self.digest.model().index))
        .focusable(&self.digest_select)
        .on_change(move |i, _, cx| {
            if let Some(choice) = digest::CHOICES.get(i).copied() {
                let _ = me.update(cx, |form, cx| form.choose_digest(choice, cx));
            }
        });
        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(
                section("settings-how", words::HOW_NOTIFIED)
                    .child(
                        setting_row("settings-desktop-row", words::DESKTOP)
                            .about(words::DESKTOP_ABOUT)
                            .control(desktop),
                    )
                    .child(
                        setting_row("settings-sounds-row", words::SOUNDS)
                            .about(SOUNDS_SOON)
                            .control(sounds),
                    )
                    .child(div().child(schedule)),
            )
            .child(section("settings-notify", words::NOTIFY_ME_ABOUT).child(levels))
            .child(
                section("settings-email", words::EMAIL)
                    .about(words::EMAIL_ABOUT)
                    .child(
                        setting_row("settings-digest-row", words::DIGEST)
                            .about(words::DIGEST_ABOUT)
                            .control(email),
                    ),
            )
    }
}

/// The settings' body alone, for Settings → Notifications (S17): `open_schedule` opens the
/// do not disturb schedule's dialog where the host keeps it.
pub fn form(
    session: Entity<Session>,
    open_schedule: OpenSchedule,
    cx: &mut App,
) -> Entity<SettingsForm> {
    cx.new(|cx| SettingsForm::new(session, open_schedule, cx))
}

/// Why Sounds can't be changed yet.
const SOUNDS_SOON: &str = "Sounds are coming soon.";

/// Opens the settings in `owner`'s dialog slot (`slot` finds it).
pub fn open<V: 'static>(owner: &mut V, slot: SlotOf<V>, window: &mut Window, cx: &mut Context<V>) {
    let Some(session) = kizuna_session::session(cx) else {
        return;
    };
    let weak = cx.weak_entity();
    let open_schedule: OpenSchedule = Rc::new(move |window, cx| {
        let _ = weak.update(cx, |owner, cx| schedule::open(owner, slot, window, cx));
    });
    slot(owner).open(
        Kind::Dialog,
        slot,
        move |_, cx| {
            let form = cx.new(|cx| SettingsForm::new(session, open_schedule, cx));
            let first = form.read(cx).desktop.clone();
            Dialog::new(words::NOTIFICATION_SETTINGS, cx)
                .body(move |_, _| form.clone().into_any_element())
                .focus_first(&first)
        },
        window,
        cx,
    );
}
