//! The Saved screen (slice 7.5; the sidebar's Saved): the tabs Saved, Completed and Scheduled
//! over their list (a list box: one Tab stop, ↑ ↓; Enter opens where the message is). A row's
//! actions show on hover and in its menu (right-click, Shift+F10): mark done or move back,
//! remind me (in an hour, tomorrow at 09:00, none), remove; a scheduled message's reschedule
//! and don't send. Scheduling is the composer's (its Add menu) and saving a message's (coming
//! soon); an empty list says so.

use gpui::{ClickEvent, Context, Entity, EventEmitter, FocusHandle, MouseButton, MouseDownEvent};
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::channels::words::{LOAD_MORE, SAVED_ACTIONS, SAVED_TABS};
use kizuna_client_view::channels::{Item, SavedArgs, SavedModel, SavedTab};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::OpenContextMenu;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::{tab, tabs};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::menu::{self as kit_menu, Menu};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};

use crate::ChannelsEvent;
use crate::clock::Clock;
use crate::names::SAVED_VIEW;
use crate::saved_rows::{self, Do};

/// The Saved screen.
pub struct SavedScreen {
    pub(crate) session: Entity<Session>,
    feed: Feed<SavedModel>,
    rows: RovingList,
    labelled: Option<u64>,
    pub(crate) menu: Slot<Menu>,
    /// The focused row's bounds: Shift+F10 opens its menu under it.
    row_bounds: TriggerBounds,
    more: FocusHandle,
    /// The screen's own focus: where a menu gives it back when its row is gone.
    root: FocusHandle,
}

impl EventEmitter<ChannelsEvent> for SavedScreen {}

fn feed(screen: &mut SavedScreen) -> &mut Feed<SavedModel> {
    &mut screen.feed
}

fn rows_of(screen: &mut SavedScreen) -> &mut RovingList {
    &mut screen.rows
}

impl SavedScreen {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let clock = Clock::current(cx);
        let args = SavedArgs {
            tab: SavedTab::Saved,
            calendar: clock.calendar().clone(),
            now_ms: clock.now_ms(),
            window: RowWindow::top(RowWindow::MAX_ROWS),
        };
        let root = cx.focus_handle();
        let mut screen = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            rows: RovingList::new(Vec::new(), false, cx),
            labelled: None,
            menu: Slot::new(&root),
            row_bounds: TriggerBounds::new(),
            more: cx.focus_handle().tab_stop(true),
            root,
        };
        screen.want(cx);
        screen
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &SavedModel {
        self.feed.model()
    }

    /// Shows `tab`'s list.
    pub fn choose(&mut self, tab: SavedTab, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        let clock = Clock::current(cx);
        args.tab = tab;
        args.now_ms = clock.now_ms();
        self.feed.set_args(args, feed, cx);
        self.want(cx);
        cx.notify();
    }

    /// Asks for the open tab's list if the store hasn't got it.
    fn want(&mut self, cx: &mut Context<Self>) {
        if !self.feed.model().wanted {
            return;
        }
        self.fetch(cx);
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let intent = match self.feed.model().tab {
            SavedTab::Saved => MessagingIntent::FetchSaved { done: false },
            SavedTab::Completed => MessagingIntent::FetchSaved { done: true },
            SavedTab::Scheduled => MessagingIntent::FetchScheduled,
        };
        self.send(intent, cx);
    }

    pub(crate) fn send(&self, intent: MessagingIntent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(Intent::Messaging(intent), cx);
        });
    }

    /// Does `what` to `item`.
    pub(crate) fn act(&mut self, item: Item, what: Do, cx: &mut Context<Self>) {
        // As the list has it now, not as it was when the menu opened (G148).
        let engine = self.session.read(cx).engine();
        let Some(item) = kizuna_client_view::channels::saved::current(engine, item) else {
            return;
        };
        let clock = Clock::current(cx);
        if let Some(intent) = saved_rows::intent(item, what, &clock) {
            self.send(intent, cx);
        }
    }

    /// Opens where row `index` is.
    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        let target = self.feed.model().rows.get(index).and_then(|r| r.target);
        if let Some(target) = target {
            cx.emit(ChannelsEvent::OpenTarget(target));
        }
    }

    /// Row `index`'s menu, at `at` (the pointer) or under the row.
    fn open_menu(
        &mut self,
        index: usize,
        at: Option<gpui::Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.feed.model().rows.get(index).cloned() else {
            return;
        };
        let entries = saved_rows::menu(&row, cx.weak_entity());
        let place = match at {
            Some(at) => kit_menu::at_pointer(at),
            None => kit_menu::below(self.row_bounds.get()),
        };
        let name = format!("{SAVED_ACTIONS}: {}", row.a11y_label);
        self.menu.open(
            Kind::Menu,
            |s: &mut Self| &mut s.menu,
            move |window, cx| Menu::new(name, entries, place, window, cx).context(),
            window,
            cx,
        );
    }

    fn relabel(&mut self, cx: &mut Context<Self>) {
        let builds = self.feed.memo().builds();
        if self.labelled == Some(builds) {
            return;
        }
        self.labelled = Some(builds);
        let labels = self
            .feed
            .model()
            .rows
            .iter()
            .map(|(_, r)| SharedString::from(format!("{} {}", r.place, r.text)))
            .collect();
        self.rows.set_labels(labels, cx);
    }

    fn list(
        &self,
        model: &SavedModel,
        focused: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = cx.theme().space;
        let mut list = div()
            .id("saved-list")
            .role(Role::ListBox)
            .aria_label(SharedString::new_static(model.tab.label()))
            .aria_description(SharedString::from(model.a11y_summary.clone()))
            .flex()
            .flex_col()
            .px(s.s2)
            .py(s.s2);
        for (i, row) in model.rows.iter().take(self.rows.len()) {
            let item = saved_rows::row(row, i, &self.rows.handle(i), cx)
                .on_click(cx.listener(move |s, _: &ClickEvent, _, cx| s.open(i, cx)));
            list = list.child(
                div()
                    .id(("saved-row-menu", i))
                    .relative()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                            s.open_menu(i, Some(e.position), window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_action(cx.listener(move |s, _: &OpenContextMenu, window, cx| {
                        s.open_menu(i, None, window, cx);
                    }))
                    .child(item)
                    .children((focused == Some(i)).then(|| self.row_bounds.track())),
            );
        }
        let list = focus::roving(list, Axis::Vertical, rows_of, |_, _, _, _| {}, cx);
        let more = model.more.then(|| {
            button("saved-more", LOAD_MORE)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.more)
                .on_click(cx.listener(|s, _, _, cx| s.send(MessagingIntent::FetchMoreSaved, cx)))
        });
        scroll_area("saved-scroll")
            .child(list)
            .child(div().px(s.s4).py(s.s2).children(more))
            .into_any_element()
    }

    fn body(
        &self,
        model: &SavedModel,
        focused: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match (&model.failed, model.note) {
            (Some(why), note) => {
                screen_error("saved-failed", note.unwrap_or_default(), why.clone())
                    .on_retry(cx.listener(|s, _: &ClickEvent, _, cx| s.fetch(cx)))
                    .into_any_element()
            }
            (None, Some(note)) if model.wanted || note == saved_rows::LOADING => {
                skeleton("saved-loading", note, SkeletonShape::Rows(6)).into_any_element()
            }
            (None, Some(note)) => empty_state("saved-empty", saved_rows::icon(model.tab), note)
                .level(2)
                .sentence(saved_rows::how(model.tab))
                .into_any_element(),
            (None, None) => self.list(model, focused, cx),
        }
    }
}

impl Render for SavedScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SAVED_VIEW, cx);
        self.rows.sync(window);
        self.relabel(cx);
        let focused = self.rows.focused(window);
        let model = self.feed.model().clone();
        let s = cx.theme().space;
        let this = cx.weak_entity();
        let index = SavedTab::ALL
            .iter()
            .position(|t| *t == model.tab)
            .unwrap_or_default();
        let bar = SavedTab::ALL
            .iter()
            .fold(tabs("saved-tabs", SAVED_TABS), |bar, t| {
                bar.child(tab(t.label()))
            })
            .selected(index)
            .on_change(move |i, _, cx| {
                if let Some(t) = SavedTab::ALL.get(i).copied() {
                    this.update(cx, |s, cx| s.choose(t, cx)).ok();
                }
            });
        div()
            .id("saved-screen")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_none().px(s.s4).pt(s.s3).child(bar))
            .child(
                div()
                    .id("saved-panel")
                    .role(Role::TabPanel)
                    .aria_label(SharedString::new_static(model.tab.label()))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.body(&model, focused, cx)),
            )
            .children(self.menu.render())
    }
}
