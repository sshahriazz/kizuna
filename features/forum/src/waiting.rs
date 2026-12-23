//! Your posts the server doesn't have yet, in the New post panel: where the one just sent is
//! (in the composer's place), and those sent before the panel closed ("Not posted yet", over the
//! form). A refused one goes again (Try again), goes back to the form to be changed (Edit: its
//! title, tags and words), or goes (Discard); one a moderator turned down can be edited or
//! discarded.

use gpui::{Context, FocusHandle};
use kizuna_client_view::forum::{LocalId, PostState, WaitingPost, words};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::{caption, muted, strong};

use crate::NewPostPanel;

/// A refused post's Tab stops.
pub struct Stops {
    pub retry: FocusHandle,
    pub edit: FocusHandle,
    pub discard: FocusHandle,
}

impl Stops {
    pub fn new(cx: &mut App) -> Self {
        let stop = |name: &'static str, cx: &mut App| {
            let stop = cx.focus_handle().tab_stop(true);
            focus::name_with(&stop, || format!("button:{name}"), cx);
            stop
        };
        Self {
            retry: stop("Try again", cx),
            edit: stop(words::EDIT_AGAIN, cx),
            discard: stop(words::DISCARD, cx),
        }
    }
}

/// The posts sent before, each with its stops; and the one whose Edit was pressed while the
/// form had another post in it.
#[derive(Default)]
pub struct Waiting {
    stops: Vec<(LocalId, Stops)>,
    pub blocked: Option<LocalId>,
}

impl Waiting {
    /// A post's stops, kept while it waits.
    fn follow(&mut self, posts: &[WaitingPost], cx: &mut App) {
        self.stops
            .retain(|(local, _)| posts.iter().any(|p| p.local == *local));
        for post in posts {
            if !self.stops.iter().any(|(local, _)| *local == post.local) {
                self.stops.push((post.local, Stops::new(cx)));
            }
        }
        self.blocked = self.blocked.filter(|b| posts.iter().any(|p| p.local == *b));
    }

    fn of(&self, local: LocalId) -> Option<&Stops> {
        self.stops
            .iter()
            .find(|(l, _)| *l == local)
            .map(|(_, stops)| stops)
    }
}

/// Where `state` is, in words, unless it was refused.
const fn on_its_way(state: &PostState) -> Option<&'static str> {
    match state {
        PostState::Sending => Some(words::POSTING),
        PostState::Queued => Some(words::POST_QUEUED),
        PostState::Held => Some(words::POST_HELD),
        _ => None,
    }
}

impl NewPostPanel {
    /// Where the post just sent is, heard as it changes; `None` while there is none.
    pub(crate) fn sent_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model();
        if let Some(words) = on_its_way(&model.state) {
            let line = div()
                .id("new-post-state")
                .role(Role::Status)
                .aria_label(SharedString::new_static(words))
                .child(muted(words));
            return Some(live(line, Politeness::Polite).into_any_element());
        }
        let post = (self.sent_post()?, &model.state, model.cant_edit);
        self.refused_line("new-post", post, self.stops(), cx)
    }

    /// The posts sent before that the server doesn't have yet, over the form.
    pub(crate) fn waiting_list(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let posts = self.model().waiting.clone();
        self.waiting.follow(&posts, cx);
        if posts.is_empty() {
            return None;
        }
        let s = cx.theme().space;
        let total = posts.len();
        let rows: Vec<AnyElement> = posts
            .iter()
            .enumerate()
            .filter_map(|(i, post)| {
                let id = format!("waiting-{}", post.local);
                let line = match on_its_way(&post.state) {
                    Some(words) => muted(words)
                        .readable(SharedString::from(format!("{id}-state")))
                        .into_any_element(),
                    None => {
                        let refused = (post.local, &post.state, post.cant_edit);
                        self.refused_line(&id, refused, self.waiting.of(post.local)?, cx)?
                    }
                };
                let blocked = (self.waiting.blocked == Some(post.local)).then(|| {
                    live(
                        div()
                            .id(SharedString::from(format!("{id}-blocked")))
                            .role(Role::Status)
                            .aria_label(SharedString::new_static(words::FORM_IN_USE))
                            .child(muted(words::FORM_IN_USE)),
                        Politeness::Polite,
                    )
                });
                Some(
                    div()
                        .id(SharedString::from(id))
                        .role(Role::ListItem)
                        .aria_label(SharedString::from(post.title.clone()))
                        .aria_position_in_set(i + 1)
                        .aria_size_of_set(total)
                        .flex()
                        .flex_col()
                        .gap(s.s1)
                        .child(strong(post.title.clone()).clamp(2))
                        .child(line)
                        .children(blocked)
                        .into_any_element(),
                )
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(s.s2)
                .child(caption(words::WAITING))
                .child(
                    div()
                        .id("new-post-waiting")
                        .role(Role::List)
                        .aria_label(SharedString::new_static(words::WAITING))
                        .flex()
                        .flex_col()
                        .gap(s.s3)
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// A refused post's line, with what can be done with it; `None` when it wasn't refused.
    fn refused_line(
        &self,
        id: &str,
        (local, state, cant_edit): (LocalId, &PostState, Option<&'static str>),
        stops: &Stops,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = |part: &str| SharedString::from(format!("{id}-{part}"));
        let error = match state {
            PostState::Failed(why) => {
                let me = cx.weak_entity();
                inline_error(id("failed"), words::post_failed(why))
                    .focusable(&stops.retry)
                    .on_retry(move |_, window, cx| {
                        let _ = me.update(cx, |panel, cx| panel.retry(local, window, cx));
                    })
            }
            // A moderator's no: the same post isn't tried again.
            PostState::Rejected(why) => inline_error(id("rejected"), words::post_rejected(why)),
            _ => return None,
        };
        let edit = button(id("edit"), words::EDIT_AGAIN)
            .variant(ButtonStyle::Soft)
            .size(Size::Small)
            .focusable(&stops.edit)
            .on_click(cx.listener(move |panel, _: &ClickEvent, window, cx| {
                panel.edit_again(local, window, cx);
            }));
        let edit = match cant_edit {
            Some(why) => edit.disabled(true).reason(why),
            None => edit,
        };
        let discard = button(id("discard"), words::DISCARD)
            .variant(ButtonStyle::Soft)
            .size(Size::Small)
            .focusable(&stops.discard)
            .on_click(cx.listener(move |panel, _: &ClickEvent, window, cx| {
                panel.discard(local, window, cx);
            }));
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(cx.theme().space.s2)
                .child(error)
                .child(edit)
                .child(discard)
                .into_any_element(),
        )
    }
}
