//! The Threads inbox (§6.3 "Threads & DMs"): the threads you're in, most
//! recently active first, each with where it is, how it started and how
//! many replies it has. One tab stop: ↑ ↓ move, Enter opens the thread in
//! the right panel.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::{avatar, unread_dot};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::media::avatar_stack;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::{layout, space};
use kizuna_ui_kit::{ActiveTheme, Theme, TypographyExt, typography};

use crate::model::{Log, Message, Parent};
use crate::row::thread_text;

/// A thread is unread if its last reply came this many minutes ago or less.
const UNREAD_MINUTES: u32 = 120;
/// At most this many threads are listed.
const LIMIT: usize = 40;

/// A thread you're in.
#[derive(Debug, Clone)]
pub struct Followed {
    pub parent: Parent,
    pub root: Message,
    pub unread: bool,
}

impl Followed {
    fn place(&self) -> String {
        self.parent.conversation().title()
    }

    /// What a screen reader hears: "#design, Priya Raman: Much calmer…,
    /// 12 replies · last 3m ago, unread".
    fn label(&self) -> String {
        let t = self.root.thread.as_ref();
        let mut out = format!(
            "{}, {}: {}",
            self.place(),
            mock::person_by_id(self.root.author).name,
            self.root.plain_text()
        );
        if let Some(t) = t {
            out.push_str(&format!(", {}", thread_text(t.replies, t.last)));
        }
        if self.unread {
            out.push_str(", unread");
        }
        out
    }
}

/// The threads you're in (you started them or replied), newest activity
/// first.
#[must_use]
pub fn followed() -> Vec<Followed> {
    let mut parents: Vec<Parent> = mock::channels()
        .filter(|c| c.kind != mock::ChannelKind::Forum)
        .map(|c| Parent::Channel(c.id))
        .collect();
    parents.extend(mock::DMS.iter().map(|d| Parent::Dm(d.id)));
    let mut out: Vec<Followed> = parents
        .into_iter()
        .flat_map(|parent| {
            Log::mock(parent.conversation())
                .messages
                .into_iter()
                .filter(|m| {
                    m.thread
                        .as_ref()
                        .is_some_and(|t| t.people.contains(&mock::ME) || m.author == mock::ME)
                })
                .map(move |root| Followed {
                    parent,
                    unread: root
                        .thread
                        .as_ref()
                        .is_some_and(|t| t.last <= UNREAD_MINUTES),
                    root,
                })
        })
        .collect();
    out.sort_by_key(|f| f.root.thread.as_ref().map_or(u32::MAX, |t| t.last));
    out.truncate(LIMIT);
    out
}

/// What the inbox asks of the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadsEvent {
    /// Open the thread under `Message` of `Parent`.
    Open(Parent, Message),
}

pub struct ThreadsInbox {
    threads: Vec<Followed>,
    list: RovingList,
    mark_read: FocusHandle,
}

impl EventEmitter<ThreadsEvent> for ThreadsInbox {}

impl Focusable for ThreadsInbox {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.list.is_empty() {
            self.mark_read.clone()
        } else {
            self.list.handle(self.list.active())
        }
    }
}

impl ThreadsInbox {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let threads = followed();
        let list = Self::list_for(&threads, cx);
        Self {
            threads,
            list,
            mark_read: cx.focus_handle().tab_stop(true),
        }
    }

    fn list_for(threads: &[Followed], cx: &mut App) -> RovingList {
        let labels = threads
            .iter()
            .map(|f| {
                SharedString::from(format!(
                    "{} {}",
                    f.place(),
                    mock::person_by_id(f.root.author).name
                ))
            })
            .collect();
        RovingList::new(labels, false, cx)
    }

    #[must_use]
    pub fn threads(&self) -> &[Followed] {
        &self.threads
    }

    #[must_use]
    pub fn unread(&self) -> usize {
        self.threads.iter().filter(|f| f.unread).count()
    }

    /// Opens thread `ix` (Enter or a click): it's read now.
    pub fn open(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(f) = self.threads.get_mut(ix) else {
            return;
        };
        f.unread = false;
        cx.emit(ThreadsEvent::Open(f.parent, f.root.clone()));
        cx.notify();
    }

    /// A reply was sent in the thread under `root` of `conversation`.
    pub fn note_reply(&mut self, parent: Parent, root: u32, cx: &mut Context<Self>) {
        if let Some(f) = self
            .threads
            .iter_mut()
            .find(|f| f.parent == parent && f.root.id == root)
            && let Some(t) = f.root.thread.as_mut()
        {
            t.replies += 1;
            t.last = 0;
            cx.notify();
        }
    }

    pub fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        for f in &mut self.threads {
            f.unread = false;
        }
        cx.notify();
    }

    fn item(
        &self,
        ix: usize,
        f: &Followed,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme.colors;
        let who = mock::person_by_id(f.root.author);
        let handle = self.list.handle(ix);
        let summary = f
            .root
            .thread
            .as_ref()
            .map(|t| thread_text(t.replies, t.last))
            .unwrap_or_default();
        let people: Vec<(&str, &str)> = f
            .root
            .thread
            .as_ref()
            .map(|t| {
                t.people
                    .iter()
                    .map(|p| {
                        let p = mock::person_by_id(p);
                        (p.id, p.name)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let place = f.place();
        focus::name(&handle, format!("thread:{place}:{}", who.name), cx);
        card(("followed", ix), Role::ListItem, f.label())
            .debug_selector(move || format!("followed-{ix}"))
            .focusable(&handle)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.threads.len())
            .on_click(cx.listener(move |v, _, _, cx| v.open(ix, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .type_style(&typography::CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text_secondary)
                    .child(place)
                    .when(f.unread, |d| d.child(unread_dot(("unread", ix), theme))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .min_w_0()
                    .child(avatar(("root-avatar", ix), who.id, who.name, 24.0).decorative())
                    .child(text::strong(who.name, theme).flex_none())
                    .child(text::caption(f.root.time(), theme).flex_none()),
            )
            .child(
                div()
                    .truncate()
                    .type_style(&typography::BODY)
                    .text_color(c.text_primary)
                    .child(f.root.plain_text()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(avatar_stack(
                        gpui::ElementId::Name(format!("followed-{ix}-people").into()),
                        &people,
                        20.0,
                        4,
                    ))
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c.accent_text)
                            .child(summary),
                    ),
            )
    }
}

impl Render for ThreadsInbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let unread = self.unread();
        focus::name(&self.mark_read, "button:Mark all read", cx);
        let items: Vec<_> = self
            .threads
            .clone()
            .iter()
            .enumerate()
            .map(|(i, f)| self.item(i, f, &theme, cx).into_any_element())
            .collect();
        let list = focus::roving(
            div()
                .id("threads-list")
                .role(Role::List)
                .aria_label("Threads you're in")
                .flex()
                .flex_col()
                .gap(px(space::S2))
                .children(items),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, _| {},
            cx,
        );
        div()
            .id("threads-inbox")
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("threads-title", "Threads", 1, &theme)
                    .child(
                        text::muted(
                            if unread == 0 {
                                "All caught up".to_owned()
                            } else {
                                format!("{unread} with new replies")
                            },
                            &theme,
                        )
                        .flex_none(),
                    )
                    .child(
                        button(
                            "mark-all-read",
                            "Mark all read",
                            ButtonStyle::Ghost,
                            &self.mark_read,
                            &theme,
                        )
                        .compact()
                        .leading_icon(Icon::Check)
                        .disabled(unread == 0)
                        .on_click(cx.listener(|v, _, _, cx| v.mark_all_read(cx))),
                    ),
            )
            .child(
                div()
                    .id("threads-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(layout::READING_MAX))
                            .p(px(space::S4))
                            .child(
                                screen::frame("messaging.threads", "threads", cx)
                                    .h_auto()
                                    .empty(
                                        Icon::MessagesSquare,
                                        "No threads yet",
                                        "Threads you start or reply to show here.",
                                    )
                                    .when(self.threads.is_empty(), |f| {
                                        f.state(screen::ScreenState::Empty)
                                    })
                                    .child(list),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    #[test]
    fn you_follow_threads_you_started_or_joined_newest_first() {
        let threads = followed();
        assert!(threads.len() > 5);
        let first = &threads[0];
        assert_eq!(first.parent, Parent::Channel("design"));
        assert!(
            first.root.plain_text().starts_with("Much calmer"),
            "the 3-minute-old thread"
        );
        assert!(first.unread);
        assert!(threads.iter().all(|f| {
            f.root.author == mock::ME || f.root.thread.as_ref().unwrap().people.contains(&mock::ME)
        }));
        let lasts: Vec<u32> = threads
            .iter()
            .map(|f| f.root.thread.as_ref().unwrap().last)
            .collect();
        assert!(lasts.windows(2).all(|w| w[0] <= w[1]));
    }

    #[gpui::test]
    fn arrows_move_and_enter_opens(cx: &mut TestAppContext) {
        cx.update(kizuna_ui_kit::init);
        let (view, cx) = cx.add_window_view(|_, cx| ThreadsInbox::new(cx));
        let cx: &mut VisualTestContext = cx;
        cx.update(|window, cx| {
            let h = view.read(cx).focus_handle(cx);
            window.focus(&h, cx);
        });
        cx.run_until_parked();
        let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = opened.clone();
        let _sub = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &ThreadsEvent, _| {
                seen.borrow_mut().push(e.clone())
            })
        });
        cx.simulate_keystrokes("down");
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        let second = view.read_with(cx, |v, _| v.threads()[1].clone());
        assert_eq!(
            *opened.borrow(),
            [ThreadsEvent::Open(second.parent, second.root)]
        );
        assert!(
            !view.read_with(cx, |v, _| v.threads()[1].unread),
            "opened: read"
        );
        let before = view.read_with(cx, |v, _| v.unread());
        assert!(before > 0);
        view.update(cx, |v, cx| v.mark_all_read(cx));
        assert_eq!(view.read_with(cx, |v, _| v.unread()), 0);
    }
}
