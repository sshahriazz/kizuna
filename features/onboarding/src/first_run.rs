//! Get started, the first run (docs/04 §9.11 "First run: create or join": an onboarding page,
//! choice cards with `plus`, `user-plus` and `compass`; §9.8 *Choice card*). The cards are one
//! radio group (one Tab stop, the arrows move and choose, K13); under them, the chosen way:
//! S12's create form (handed in by the app, which owns S12's screen) or the join screen with
//! its preview. Discover communities is coming soon (4.8): reached and read, never chosen,
//! its tag at the card's top right.

use gpui::{AnyView, Context, Entity, EventEmitter, Subscription};
use kizuna_client_view::onboarding::first_run::{CHOICES, Choice, INTRO, TITLE};
use kizuna_session::{Session, WorkspaceId, rendered};
use kizuna_ui_kit::badge::{coming_soon, icon_tile};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::focus::{Axis, RovingList, roving};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{secondary, strong};

use crate::join::{JoinEvent, JoinScreen};
use crate::names::FIRST_RUN_VIEW;

/// What the first run tells the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstRunEvent {
    /// A workspace was joined through the join card: open it. (A workspace made through
    /// the create card is S12's screen's to tell.)
    Opened(WorkspaceId),
}

/// The first run. Make it with `cx.new` and [`FirstRunScreen::new`].
pub struct FirstRunScreen {
    choice: Choice,
    cards: RovingList,
    /// S12's create form (its create part, on this page).
    create: AnyView,
    join: Entity<JoinScreen>,
    _join: Subscription,
}

impl EventEmitter<FirstRunEvent> for FirstRunScreen {}

fn card_list(screen: &mut FirstRunScreen) -> &mut RovingList {
    &mut screen.cards
}

/// The icon on each card.
const fn icon_of(choice: Choice) -> Icon {
    match choice {
        Choice::Create => Icon::Plus,
        Choice::Join => Icon::UserPlus,
        Choice::Discover => Icon::Compass,
    }
}

impl FirstRunScreen {
    /// The first run on `session`, `create` being S12's create form.
    pub fn new(session: Entity<Session>, create: AnyView, cx: &mut Context<Self>) -> Self {
        let join = cx.new(|cx| JoinScreen::new(session, true, cx));
        let joined = cx.subscribe(&join, |_, _, event: &JoinEvent, cx| {
            if let JoinEvent::Opened(workspace) = event {
                cx.emit(FirstRunEvent::Opened(*workspace));
            }
        });
        let labels = Choice::ALL.iter().map(|c| c.title().into()).collect();
        Self {
            choice: Choice::default(),
            cards: RovingList::new(labels, true, cx),
            create,
            join,
            _join: joined,
        }
    }

    /// The way chosen.
    #[must_use]
    pub const fn choice(&self) -> Choice {
        self.choice
    }

    /// The join screen under the Join card.
    #[must_use]
    pub const fn join(&self) -> &Entity<JoinScreen> {
        &self.join
    }

    /// Where keys start: the chosen card.
    #[must_use]
    pub fn first_focus(&self) -> FocusHandle {
        self.cards.handle(self.choice.index())
    }

    /// Chooses `choice` (one coming soon is reached, not chosen).
    pub fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if choice.ready() && choice != self.choice {
            self.choice = choice;
            cx.notify();
        }
    }

    fn moved(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.choose(Choice::at(index), cx);
    }

    fn card(&self, choice: Choice, cx: &mut Context<Self>) -> AnyElement {
        let index = choice.index();
        let gap = cx.theme().space.s2;
        let base = card(("first-run-card", index), choice.title())
            .focusable(&self.cards.handle(index))
            .choice(self.choice == choice)
            .on_click(cx.listener(move |v, _, window, cx| {
                v.cards.focus(index, window, cx);
                v.choose(choice, cx);
            }))
            .child(icon_tile(icon_of(choice)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(gap)
                    .child(strong(choice.title()))
                    .child(secondary(choice.detail())),
            );
        if choice.ready() {
            base.into_any_element()
        } else {
            base.disabled(true)
                .child(coming_soon(("first-run-soon", index)).corner())
                .into_any_element()
        }
    }
}

impl Render for FirstRunScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(FIRST_RUN_VIEW, cx);
        self.cards.sync(window);
        let gap = cx.theme().space.s3;
        let cards = Choice::ALL.map(|choice| div().flex_1().min_w_0().child(self.card(choice, cx)));
        let group = roving(
            div()
                .id("first-run-cards")
                .role(Role::RadioGroup)
                .aria_label(CHOICES)
                .flex()
                .flex_wrap()
                .gap(gap)
                .children(cards),
            Axis::Both,
            card_list,
            Self::moved,
            cx,
        );
        let chosen: AnyElement = match self.choice {
            Choice::Join => self.join.clone().into_any_element(),
            Choice::Create | Choice::Discover => self.create.clone().into_any_element(),
        };
        div().id("first-run").size_full().child(
            page_body("first-run-page")
                .kind(PageKind::Onboarding)
                .child(headline("first-run-title", TITLE).intro(INTRO))
                .child(group)
                .child(chosen),
        )
    }
}
