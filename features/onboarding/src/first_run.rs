//! Get started, the first run (docs/04 §9.11 "First run: create or join": an onboarding page,
//! choice cards with `plus`, `user-plus` and `compass`; §9.8 *Choice card*). The cards are one
//! radio group (one Tab stop, the arrows move and choose, K13); under them, the chosen way:
//! S12's create form (handed in by the app, which owns S12's screen), the join screen with
//! its preview, or Discover's line and Browse communities (G73: the app opens S18's Discover).
//! On the onboarding page, Not now (G133) leads to the main view, which shows this same page
//! in its pane as Get started (G80).

use gpui::{AnyView, Context, Entity, EventEmitter, Subscription};
use kizuna_client_view::onboarding::first_run::{
    BROWSE, CHOICES, Choice, DISCOVER_ABOUT, INTRO, NOT_NOW, TITLE,
};
use kizuna_session::{Session, WorkspaceId, rendered};
use kizuna_ui_kit::badge::icon_tile;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::focus::{Axis, RovingList, roving};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{secondary, strong};

use crate::join::{JoinEvent, JoinScreen};
use crate::names::FIRST_RUN_VIEW;
use kizuna_client_view::onboarding::JoinPhase;

/// What the first run tells the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstRunEvent {
    /// A workspace was joined through the join card: open it. (A workspace made through
    /// the create card is S12's screen's to tell.)
    Opened(WorkspaceId),
    /// Browse communities: open Discover (G73).
    Discover,
    /// Not now: on to the main view, no workspace yet (G133).
    NotNow,
}

/// The first run. Make it with `cx.new` and [`FirstRunScreen::new`].
pub struct FirstRunScreen {
    choice: Choice,
    cards: RovingList,
    /// S12's create form (its create part, on this page).
    create: AnyView,
    join: Entity<JoinScreen>,
    /// On the onboarding page (not the main pane's Get started): Not now shows.
    page: bool,
    browse: FocusHandle,
    not_now: FocusHandle,
    /// The join is past its first step (an invite previewed): its own Not now goes back, so
    /// the page's is hidden meanwhile (one Not now at a time).
    join_away: bool,
    _join: [Subscription; 2],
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
    /// The first run on `session`, `create` being S12's create form; `page`: on the onboarding
    /// page (Not now shows), else in the main pane.
    pub fn new(
        session: Entity<Session>,
        create: AnyView,
        page: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let join = cx.new(|cx| JoinScreen::new(session, true, cx));
        let joined = cx.subscribe(&join, |_, _, event: &JoinEvent, cx| {
            if let JoinEvent::Opened(workspace) = event {
                cx.emit(FirstRunEvent::Opened(*workspace));
            }
        });
        let moved = cx.observe(&join, |this: &mut Self, join, cx| {
            let away = join.read(cx).model().phase() != JoinPhase::Enter;
            if away != this.join_away {
                this.join_away = away;
                cx.notify();
            }
        });
        let labels = Choice::ALL.iter().map(|c| c.title().into()).collect();
        Self {
            choice: Choice::default(),
            cards: RovingList::new(labels, true, cx),
            create,
            join,
            page,
            browse: cx.focus_handle().tab_stop(true),
            not_now: cx.focus_handle().tab_stop(true),
            join_away: false,
            _join: [joined, moved],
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

    /// The join screen under the Join card, chosen (an invite link opened from outside).
    pub fn choose_join(&mut self, cx: &mut Context<Self>) -> Entity<JoinScreen> {
        self.choose(Choice::Join, cx);
        self.join.clone()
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
        base.disabled(!choice.ready()).into_any_element()
    }

    /// Under the Discover card: what it holds, and the way there.
    fn discover(&self, cx: &mut Context<Self>) -> AnyElement {
        let gap = cx.theme().space.s4;
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(gap)
            .child(secondary(DISCOVER_ABOUT).readable("first-run-discover-about"))
            .child(
                button("first-run-browse", BROWSE)
                    .variant(ButtonStyle::Primary)
                    .icon(Icon::Compass)
                    .focusable(&self.browse)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Discover))),
            )
            .into_any_element()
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
            Choice::Create => self.create.clone().into_any_element(),
            Choice::Discover => self.discover(cx),
        };
        let joining = self.choice == Choice::Join && self.join_away;
        let not_now = (self.page && !joining).then(|| {
            button("first-run-not-now", NOT_NOW)
                .variant(ButtonStyle::Ghost)
                .focusable(&self.not_now)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::NotNow)))
        });
        // In the main pane its header names the place: the page says only what it is for.
        let title = if self.page {
            headline("first-run-title", TITLE)
                .intro(INTRO)
                .into_any_element()
        } else {
            kizuna_ui_kit::text::secondary(INTRO)
                .readable("first-run-intro")
                .into_any_element()
        };
        div().id("first-run").size_full().child(
            page_body("first-run-page")
                .kind(PageKind::Onboarding)
                .child(title)
                .child(group)
                .child(chosen)
                .children(not_now),
        )
    }
}
