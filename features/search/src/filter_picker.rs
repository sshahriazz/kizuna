//! What the From and In chips open (docs/04 §9.9 "Search overlay"): a popover with a field over
//! a list box of whom, or which channel, the messages are to be from. The options are the view
//! model's [`PickerModel`]; this view types, asks and draws.
//!
//! **Keys.** Focus stays in the field. ↑ ↓ move the keyboard's place among the options (kept in
//! view), Enter picks the one there, as a click on any does; Esc closes the popover (the
//! overlay's own rule), focus back on the chip.
//!
//! **What it asks.** The channels and conversations are here already. People are who is known
//! here, then who the server finds for the words once the typing pauses; an older answer never
//! replaces a newer one, and what shows stays while the next is on its way.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, ScrollHandle, SharedString, Styled as _,
    Subscription, Window, div,
};
use kizuna_client_core::backend::people::{PEOPLE_MAX, people_query};
use kizuna_client_engine::IdentityIntent;
use kizuna_client_view::search::{Filter, PickOption, PickerArgs, PickerModel, words};
use kizuna_session::{
    CommandId, Feed, IdentityReply, Intent, Outcome, Reply, Session, SessionEvent, WorkspaceId,
    rendered,
};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::form::{Debounce, FieldLayout, FormField, TextField};
use kizuna_ui_kit::list_item::{ListItem, RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::scroll::{IntoView, scroll_area};
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};

use crate::lead;
use crate::names::PICKER_VIEW;

/// What the picker tells the overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterPickerEvent {
    /// The word picked ("from:@mei"); empty: anyone, any channel.
    Picked(String),
}

/// The words of `filter`'s picker: its name, its field's, its list's.
pub(crate) const fn named(filter: Filter) -> (&'static str, &'static str, &'static str) {
    match filter {
        Filter::From => (words::PICK_PERSON, words::FIND_PERSON, words::PICK_PEOPLE),
        _ => (words::PICK_PLACE, words::FIND_PLACE, words::PICK_PLACES),
    }
}

/// A picker's content. Make it with `cx.new` and [`FilterPicker::new`].
pub struct FilterPicker {
    session: Entity<Session>,
    field: Entity<TextField>,
    feed: Feed<PickerModel>,
    /// The keyboard's place among the options.
    current: usize,
    into_view: IntoView,
    typing: Debounce,
    /// The people search on its way.
    asked: Option<CommandId>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<FilterPickerEvent> for FilterPicker {}

impl FilterPicker {
    /// `filter`'s picker, the search field saying `text`, `workspace` open.
    pub fn new(
        session: Entity<Session>,
        filter: Filter,
        text: String,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::filter(named(filter).1, cx));
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_placeholder(named(filter).1, cx));
        let subscriptions = [
            cx.subscribe_in(
                &editor,
                window,
                |view: &mut Self, _, event: &TextEditorEvent, _, cx| match event {
                    TextEditorEvent::Changed => view.typed(cx),
                    TextEditorEvent::Submit => view.pick(view.current, cx),
                },
            ),
            cx.subscribe(&session, |view: &mut Self, _, event: &SessionEvent, cx| {
                view.replied(event, cx);
            }),
        ];
        let args = PickerArgs {
            filter,
            text,
            query: String::new(),
            workspace,
            found: Vec::new(),
            waiting: false,
        };
        let feed = Feed::new(&session, args, |v: &mut Self| &mut v.feed, cx);
        // The keyboard starts on what is picked now.
        let current = feed
            .model()
            .options
            .iter()
            .position(|o| o.chosen)
            .unwrap_or(0);
        let into_view = IntoView::of(&ScrollHandle::new());
        into_view.moved_to(current);
        Self {
            session,
            field,
            feed,
            current,
            into_view,
            typing: Debounce::default(),
            asked: None,
            _subscriptions: subscriptions,
        }
    }

    /// Where focus starts: the field.
    #[must_use]
    pub fn field_focus(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).editor().read(cx).focus_handle().clone()
    }

    /// The options as last built (tests).
    #[must_use]
    pub fn model(&self) -> &PickerModel {
        self.feed.model()
    }

    fn change(&mut self, change: impl FnOnce(&mut PickerArgs), cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        change(&mut args);
        self.feed.set_args(args, |v: &mut Self| &mut v.feed, cx);
        cx.notify();
    }

    /// The field changed: the options follow it, and once the typing pauses the server is asked
    /// for people.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let query = self.field.read(cx).editor().read(cx).editor().plain_text();
        let asks = self.feed.memo().args().filter == Filter::From && people_query(&query).is_ok();
        self.asked = None;
        self.change(
            |args| {
                args.query = query;
                args.waiting = asks;
                if !asks {
                    args.found.clear();
                }
            },
            cx,
        );
        self.go(0);
        if asks {
            self.typing.restart(cx, Self::ask);
        } else {
            self.typing.cancel();
        }
    }

    /// Asks the server for the people the field's words find.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let typed = self.feed.memo().args().query.clone();
        let Ok(query) = people_query(&typed) else {
            return;
        };
        let search = IdentityIntent::SearchPeople {
            query: query.to_owned(),
            workspace: None,
            limit: PEOPLE_MAX,
        };
        let answer = self
            .session
            .update(cx, |s, cx| s.handle(Intent::Identity(search), cx));
        match answer {
            Outcome::Sent(id) => self.asked = Some(id),
            _ => self.change(|args| args.waiting = false, cx),
        }
    }

    /// The latest search was answered (a failed one leaves who is known here).
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if self.asked.take_if(|asked| *asked == *id).is_none() {
            return;
        }
        // The keyboard's place stays on its option as others join.
        let at = self.option(self.current).map(|o| o.said.clone());
        let found = match result {
            Ok(Reply::Identity(IdentityReply::People(found))) => found.clone(),
            _ => Vec::new(),
        };
        self.change(
            |args| {
                args.waiting = false;
                args.found = found;
            },
            cx,
        );
        let options = &self.feed.model().options;
        let at = at.and_then(|said| options.iter().position(|o| o.said == said));
        self.current = at.unwrap_or(0);
    }

    fn option(&self, index: usize) -> Option<&PickOption> {
        self.feed.model().options.get(index)
    }

    /// The keyboard's place goes to option `index`, scrolled into view.
    fn go(&mut self, index: usize) {
        self.current = index;
        self.into_view.moved_to(index);
    }

    /// ↑ ↓ in the field.
    fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(last) = self.feed.model().options.len().checked_sub(1) else {
            return;
        };
        let next = self.current.saturating_add_signed(delta).min(last);
        if next != self.current {
            self.go(next);
            cx.notify();
        }
    }

    fn pick(&self, index: usize, cx: &mut Context<Self>) {
        if let Some(option) = self.option(index) {
            cx.emit(FilterPickerEvent::Picked(option.said.clone()));
        }
    }

    fn row(&self, index: usize, option: &PickOption, cx: &Context<Self>) -> ListItem {
        let item = list_item(("filter-option", index), option.label.clone())
            .kind(RowKind::Menu)
            .role(RowRole::Option)
            .detail(option.detail.clone())
            .selected(option.chosen)
            .current(index == self.current)
            .on_click(cx.listener(move |view: &mut Self, _, _, cx| view.pick(index, cx)));
        match &option.lead {
            Some(lead) => lead::on(item, "filter-face", index, lead),
            None => item,
        }
    }
}

impl Render for FilterPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PICKER_VIEW, cx);
        let theme = std::sync::Arc::clone(cx.theme());
        let filter = self.feed.memo().args().filter;
        let rows: Vec<Div> = self
            .feed
            .model()
            .options
            .iter()
            .enumerate()
            .map(|(i, option)| {
                self.into_view
                    .row(i == self.current, self.row(i, option, cx))
            })
            .collect();
        let empty = self.feed.model().empty.map(|empty| {
            live(
                div()
                    .id("filter-empty")
                    .role(Role::Status)
                    .aria_label(empty)
                    .child(muted(empty)),
                Politeness::Polite,
            )
        });
        div()
            .id("filter-picker")
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .on_action(cx.listener(|view: &mut Self, _: &MoveDown, _, cx| view.move_by(1, cx)))
            .on_action(cx.listener(|view: &mut Self, _: &MoveUp, _, cx| view.move_by(-1, cx)))
            .child(FormField::text("filter-find", &self.field).layout(FieldLayout::Hidden))
            .children(empty)
            .child(
                scroll_area("filter-options-scroll")
                    .track(self.into_view.handle())
                    .max_height(theme.layout.menu_max_height)
                    .contain()
                    .child(
                        div()
                            .id("filter-options")
                            .role(Role::ListBox)
                            .aria_label(SharedString::new_static(named(filter).2))
                            .flex()
                            .flex_col()
                            .children(rows),
                    ),
            )
    }
}
