//! The people host: the one place the profile popover and the custom status editor open from
//! (a name, an avatar, the member list, the presence picker), and what people ask of the shell
//! ([`PeopleEvent`]). The shell makes it, draws it (its overlays), and listens to it.

use gpui::{
    AppContext as _, Bounds, Context, DismissEvent, Entity, EventEmitter, FocusHandle, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, Window, div,
};
use kizuna_client_core::backend::{PersonId, WorkspaceId};
use kizuna_client_engine::IdentityIntent;
use kizuna_session::{Intent, Session};
use kizuna_ui_kit::overlay::{Dialog, Kind, Popover, Side, Slot};

use crate::card::ProfileCard;
use crate::status;

/// What the people screens ask of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeopleEvent {
    /// Show `person`'s full profile in the right panel (in `workspace`, if any).
    FullProfile {
        person: PersonId,
        workspace: Option<WorkspaceId>,
    },
    /// Open the direct message with `person` ([`Offers::message`]).
    Message(PersonId),
    /// Open the do not disturb schedule ([`Offers::dnd_schedule`]).
    DndSchedule,
    /// Open Settings ([`Offers::settings`]).
    Settings,
    /// Sign out.
    SignOut,
}

/// Which of the people screens' requests the shell can answer yet; the others show disabled,
/// saying they are coming soon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offers {
    /// Direct messages (S8).
    pub message: bool,
    /// The do not disturb schedule (S10).
    pub dnd_schedule: bool,
    /// Settings (S17).
    pub settings: bool,
}

/// The people host. Make it with `cx.new` and [`PeopleHost::new`].
pub struct PeopleHost {
    session: Entity<Session>,
    card: Slot<Popover>,
    status: Slot<Dialog>,
    offers: Offers,
}

impl EventEmitter<PeopleEvent> for PeopleHost {}

/// The watcher name of the open popover's person.
const CARD_WATCH: &str = "profile-card";

impl PeopleHost {
    /// `fallback` takes focus if what opened an overlay is gone when it closes.
    pub fn new(session: Entity<Session>, fallback: &FocusHandle) -> Self {
        Self {
            session,
            card: Slot::new(fallback),
            status: Slot::new(fallback),
            offers: Offers::default(),
        }
    }

    /// What the shell can answer.
    #[must_use]
    pub const fn offers(&self) -> Offers {
        self.offers
    }

    /// The shell can answer `offers` from now on.
    pub fn set_offers(&mut self, offers: Offers, cx: &mut Context<Self>) {
        if self.offers != offers {
            self.offers = offers;
            cx.notify();
        }
    }

    /// The open profile popover's content (tests).
    #[must_use]
    pub fn card(&self) -> Option<&Entity<Popover>> {
        self.card.view()
    }

    /// Whether the status editor is open (tests).
    #[must_use]
    pub fn editing_status(&self) -> bool {
        self.status.view().is_some()
    }

    /// Opens `person`'s profile popover beside `at` (where their name or avatar was drawn), in
    /// `workspace` (their roles there), closing any other.
    pub fn open_profile(
        &mut self,
        person: PersonId,
        workspace: Option<WorkspaceId>,
        at: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session.clone();
        let host = cx.entity().downgrade();
        let offers = self.offers;
        let card = cx.new(|cx| ProfileCard::new(session, host, person, workspace, offers, cx));
        let (label, first) = {
            let card = card.read(cx);
            (card.label(), card.first_focus())
        };
        let shown = card.clone();
        let popover = self.card.open(
            Kind::Popover,
            |host: &mut Self| &mut host.card,
            move |_, cx| {
                let content = shown.clone();
                Popover::new(
                    label,
                    at,
                    Side::Below,
                    move |_, _| content.clone().into_any_element(),
                    cx,
                )
                .focus_first(&first)
            },
            window,
            cx,
        );
        self.watch_card(vec![person], cx);
        let closed = cx.subscribe(&popover, |host: &mut Self, _, _: &DismissEvent, cx| {
            host.watch_card(Vec::new(), cx);
        });
        self.card.keep(closed);
        // Named by the person once their profile comes ("Someone's profile" until then).
        let named = popover.downgrade();
        let renamed = cx.observe(&card, move |_, card, cx| {
            let label = card.read(cx).label();
            let _ = named.update(cx, |popover, cx| popover.set_label(label, cx));
        });
        self.card.keep(renamed);
    }

    /// Closes the profile popover (its Message or View full profile was pressed).
    pub fn close_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.card.close(window, cx);
        self.watch_card(Vec::new(), cx);
    }

    /// Asks the shell for `event` (the popover closes first).
    pub fn ask(&mut self, event: PeopleEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.card.view().is_some() {
            self.close_profile(window, cx);
        }
        cx.emit(event);
    }

    /// Opens the custom status editor, filled with your status now.
    pub fn edit_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.card.view().is_some() {
            self.close_profile(window, cx);
        }
        status::open(self, |host: &mut Self| &mut host.status, window, cx);
    }

    /// The popover's person is watched while it is open.
    fn watch_card(&self, people: Vec<PersonId>, cx: &mut Context<Self>) {
        let intent = Intent::Identity(IdentityIntent::WatchPresenceFor {
            watcher: CARD_WATCH,
            people,
        });
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }
}

impl Render for PeopleHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Only overlays: the layers place themselves over the window.
        div()
            .absolute()
            .children(self.card.render())
            .children(self.status.render())
    }
}
