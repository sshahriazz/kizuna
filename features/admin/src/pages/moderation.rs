//! Moderation (slice 10.4; the sample's `admin.moderation`): slow mode per channel (a select
//! each, applied at once); automod: links from new members and the word filter (switches,
//! applied at once), how long members count as new, and the listed words (one per line, saved
//! with "Save automod"). Then, in `moderation_parts`: the held messages, the bans and the
//! timeouts. A change that fails says why under the part it came from.

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Task, Window};
use kizuna_client_core::backend::conversation::limits::SLOWMODE_CHOICES;
use kizuna_client_core::backend::{AutomodChange, ChannelChange, ChannelId, HeldId, WorkspaceId};
use kizuna_client_engine::{AccessIntent, ConversationIntent, MessagingIntent};
use kizuna_client_view::admin::moderation::{
    Automod, ModerationArgs, ModerationModel, slowmode_label,
};
use kizuna_client_view::admin::{Loading, May, Page, words as w};
use kizuna_session::{CommandId, Feed, Intent, Session, rendered};
use kizuna_ui_kit::TextEditor;
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::form::{FormField, TextField, Trailing, setting_row};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::muted;

use super::form::Asking;
use super::keyed::{Keyed, refocus};
use super::moderation_parts::Act;
use super::{Changes, ask, body, fill, lock, minutes, now, typed};
use crate::names::MODERATION_VIEW;

/// Where each part's failures are said.
const AT_SLOW: &str = "moderation-slow";
const AT_AUTOMOD: &str = "moderation-automod";

/// The moderation page.
pub(crate) struct ModerationPage {
    pub(super) session: Entity<Session>,
    pub(super) feed: Feed<ModerationModel>,
    words: Entity<TextField>,
    /// The words the field was last filled with.
    filled: Option<String>,
    pub(super) changes: Changes,
    /// A line's change on its way (Approve, Reject, Unban, End timeout), and its command.
    pub(super) acting: Vec<(Act, CommandId)>,
    /// The lines' buttons' tab stops, by what each does to whom.
    pub(super) keyed: Keyed<Act>,
    /// The held lines themselves (not Tab stops): focus goes to the next one once the line
    /// acted on is gone.
    pub(super) held_lines: Keyed<HeldId>,
    /// The held lines as last drawn, in order.
    held_seen: Vec<HeldId>,
    /// An Approve or Reject on its way: its line, and what to say once it is done.
    pub(super) reviewing: Option<(CommandId, HeldId, String)>,
    /// A line approved or rejected: once it is gone, focus goes to the next line (its dialog
    /// gave focus back to a button that is going with it).
    reviewed: Option<HeldId>,
    /// The slow mode selects' tab stops, by channel.
    slow_keyed: Keyed<ChannelId>,
    pub(super) stops: Stops,
    /// Reject's question (with its reason), while open.
    pub(super) dialog: Slot<Dialog>,
    pub(super) asking: Asking,
    root: FocusHandle,
    _replies: Subscription,
    _minutes: Task<()>,
}

/// The page's Tab stops (the lists' buttons keep their own).
pub(super) struct Stops {
    block_links: FocusHandle,
    new_for: FocusHandle,
    word_filter: FocusHandle,
    save: FocusHandle,
    pub(super) held_more: FocusHandle,
    pub(super) bans_more: FocusHandle,
    pub(super) retry_automod: FocusHandle,
    pub(super) retry_held: FocusHandle,
    pub(super) retry_bans: FocusHandle,
    /// The lists, where focus goes when its line leaves (never to the next line's button).
    pub(super) held_list: FocusHandle,
    pub(super) bans_list: FocusHandle,
    pub(super) timeouts_list: FocusHandle,
}

fn feed(page: &mut ModerationPage) -> &mut Feed<ModerationModel> {
    &mut page.feed
}

/// Adds why `may` says no to `b`.
pub(super) fn with_why(b: Button, may: &May) -> Button {
    match may.why {
        Some(why) if !may.yes => b.reason(why).disabled(true),
        _ => b,
    }
}

impl ModerationPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let (now_ms, calendar) = now(cx);
        let args = ModerationArgs {
            workspace,
            calendar,
            now_ms,
        };
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if let Some((id, ok)) = page.changes.heard(event) {
                page.acting.retain(|(_, a)| *a != id);
                let failure = page.changes.failure.clone();
                page.asking.answered(id, ok, failure, &page.dialog, cx);
                if let Some((_, held, said)) = page.reviewing.take_if(|r| r.0 == id)
                    && ok
                {
                    page.reviewed = Some(held);
                    page.session.update(cx, |s, cx| s.announce(said, false, cx));
                }
                cx.notify();
            }
        });
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let root = cx.focus_handle();
        let page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            words: cx.new(|cx| {
                TextField::new(Trailing::None, cx, |cx| {
                    TextEditor::multi_line(w::WORDS, cx)
                })
            }),
            filled: None,
            changes: Changes::default(),
            acting: Vec::new(),
            keyed: Keyed::default(),
            held_lines: Keyed::default(),
            held_seen: Vec::new(),
            reviewing: None,
            reviewed: None,
            slow_keyed: Keyed::default(),
            stops: Stops {
                block_links: stop(cx),
                new_for: stop(cx),
                word_filter: stop(cx),
                save: stop(cx),
                held_more: stop(cx),
                bans_more: stop(cx),
                retry_automod: stop(cx),
                retry_held: stop(cx),
                retry_bans: stop(cx),
                held_list: cx.focus_handle(),
                bans_list: cx.focus_handle(),
                timeouts_list: cx.focus_handle(),
            },
            dialog: Slot::new(&root),
            asking: Asking::default(),
            root,
            _replies: replies,
            _minutes: minutes(cx, Self::tick),
        };
        page.fetch(cx);
        page
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        let mut args = self.feed.memo().args().clone();
        (args.now_ms, args.calendar) = (now_ms, calendar);
        self.feed.set_args(args, feed, cx);
    }

    pub(super) fn workspace(&self) -> WorkspaceId {
        self.feed.model().workspace
    }

    /// Everything the page shows, asked for.
    pub(super) fn fetch(&self, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        for intent in [
            Intent::Access(AccessIntent::FetchPermissions { workspace }),
            Intent::Access(AccessIntent::FetchAutomodRules { workspace }),
            Intent::Access(AccessIntent::FetchBans { workspace }),
            Intent::Messaging(MessagingIntent::FetchHeld { workspace }),
        ] {
            let _ = ask(&self.session, intent, cx);
        }
    }

    fn slow_mode(&mut self, channel: ChannelId, choice: usize, cx: &mut Context<Self>) {
        let mut change = ChannelChange::of(channel);
        change.slowmode_seconds = SLOWMODE_CHOICES.get(choice).copied();
        let intent = Intent::Conversation(ConversationIntent::UpdateChannel { change });
        self.changes.send_at(AT_SLOW, &self.session, intent, cx);
    }

    fn automod(&mut self, edit: impl FnOnce(&mut AutomodChange), cx: &mut Context<Self>) {
        let mut change = AutomodChange::of(self.workspace());
        edit(&mut change);
        let intent = Intent::Access(AccessIntent::UpdateAutomod { change });
        self.changes.send_at(AT_AUTOMOD, &self.session, intent, cx);
    }

    /// The listed words, saved: one per line, blank lines dropped.
    fn save_words(&mut self, cx: &mut Context<Self>) {
        let words: Vec<String> = typed(&self.words, cx)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        self.automod(|c| c.words = Some(words), cx);
    }

    fn slow(&self, model: &ModerationModel, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = model
            .slow
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let (channel, me) = (row.channel, cx.weak_entity());
                let choices = SLOWMODE_CHOICES.iter().map(|s| option(slowmode_label(*s)));
                let label = format!("{} {}", w::SLOW_MODE_IN, row.label);
                setting_row(("slow-row", i), row.label.clone())
                    .control(
                        select(("slow", i), label, choices)
                            .value(Some(row.choice))
                            .disabled(!row.may.yes)
                            .focusable(&self.slow_keyed.get(channel, cx))
                            .on_change(move |choice, _, cx| {
                                let _ = me.update(cx, |p, cx| p.slow_mode(channel, choice, cx));
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        let list = if rows.is_empty() {
            muted(w::NO_CHANNELS)
                .readable("slow-none")
                .into_any_element()
        } else {
            panel().rows().children(rows).into_any_element()
        };
        section(AT_SLOW, w::SLOW_MODE)
            .about(w::SLOW_MODE_ABOUT)
            .child(list)
            .children(self.changes.error_at(AT_SLOW, "slow-failed"))
            .into_any_element()
    }

    fn automod_section(&mut self, model: &ModerationModel, cx: &mut Context<Self>) -> AnyElement {
        let inner = match (model.automod_state, model.automod.clone()) {
            (_, Some(automod)) => self.automod_rows(&automod, cx),
            (Loading::Failed, None) => inline_error("automod-failed", w::LOADING_FAILED)
                .focusable(&self.stops.retry_automod)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
            _ => skeleton("automod-loading", w::AUTOMOD, SkeletonShape::Rows(3)).into_any_element(),
        };
        section(AT_AUTOMOD, w::AUTOMOD)
            .child(inner)
            .children(self.changes.error_at(AT_AUTOMOD, "automod-failed-change"))
            .into_any_element()
    }

    fn automod_rows(&mut self, a: &Automod, cx: &mut Context<Self>) -> AnyElement {
        if self.filled.as_deref() != Some(a.words.as_str()) {
            // New words from the server: put in the field unless the person is editing it
            // (what they typed stays; it is theirs to save or not).
            let text = typed(&self.words, cx);
            let clean = self.filled.as_ref().is_none_or(|f| *f == text);
            if clean || same_words(&text, &a.words) {
                if text != a.words {
                    fill(&self.words, &a.words, cx);
                }
                self.filled = Some(a.words.clone());
            }
        }
        let locked = !a.may.yes;
        let _ = lock(&self.words, locked, cx);
        let me = cx.weak_entity();
        let links = switch("automod-links", w::BLOCK_LINKS)
            .label_shown(false)
            .toggle_state(a.block_links)
            .disabled(locked)
            .focusable(&self.stops.block_links)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |p, cx| {
                    p.automod(|c| c.block_links_from_new_members = Some(on), cx);
                });
            });
        let me = cx.weak_entity();
        let new_for = select(
            "automod-new-for",
            w::NEW_FOR,
            w::NEW_MEMBER_MINUTES.iter().map(|m| option(w::span(*m))),
        )
        .value(
            w::NEW_MEMBER_MINUTES
                .iter()
                .position(|m| *m == a.new_member_minutes),
        )
        .placeholder(w::span(a.new_member_minutes))
        .disabled(locked)
        .focusable(&self.stops.new_for)
        .on_change(move |i, _, cx| {
            let minutes = w::NEW_MEMBER_MINUTES.get(i).copied();
            let _ = me.update(cx, |p, cx| {
                p.automod(|c| c.new_member_minutes = minutes, cx)
            });
        });
        let me = cx.weak_entity();
        let filter = switch("automod-filter", w::FILTER_WORDS)
            .label_shown(false)
            .toggle_state(a.word_filter)
            .disabled(locked)
            .focusable(&self.stops.word_filter)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |p, cx| {
                    p.automod(|c| c.word_filter_enabled = Some(on), cx)
                });
            });
        let save = button("automod-save", w::SAVE_AUTOMOD)
            .variant(ButtonStyle::Primary)
            .focusable(&self.stops.save)
            .on_click(cx.listener(|p, _, _, cx| p.save_words(cx)));
        let why = a
            .may
            .why
            .filter(|_| locked)
            .map(|why| muted(why).readable("automod-why"));
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .children(why)
            .child(
                panel()
                    .rows()
                    .child(
                        setting_row("automod-links-row", w::BLOCK_LINKS)
                            .about(a.links_about.clone())
                            .control(links),
                    )
                    .child(setting_row("automod-new-for-row", w::NEW_FOR).control(new_for))
                    .child(
                        setting_row("automod-filter-row", w::FILTER_WORDS)
                            .about(w::FILTER_ABOUT)
                            .control(filter),
                    ),
            )
            .child(FormField::text("automod-words", &self.words))
            .child(div().flex().child(with_why(save, &a.may)))
            .into_any_element()
    }
}

impl ModerationPage {
    /// Drops the stops of lines that left; if one held focus, focus goes to the next held
    /// line (else the last; never its buttons), or to its list.
    fn refocus_gone(
        &mut self,
        model: &ModerationModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gone = self.keyed.prune(
            |act| match *act {
                Act::Review(id, _) => model.held.iter().any(|h| h.id == id),
                Act::Unban(p) => model.bans.iter().any(|b| b.person == p),
                Act::EndTimeout(p) => model.timeouts.iter().any(|t| t.person == p),
                Act::MoreHeld | Act::MoreBans => true,
            },
            window,
        );
        self.held_lines
            .prune(|id| model.held.iter().any(|h| h.id == *id), window);
        let seen = std::mem::replace(
            &mut self.held_seen,
            model.held.iter().map(|h| h.id).collect(),
        );
        // A line approved or rejected through its dialog, now gone, counts as the focused one.
        let reviewed = self
            .reviewed
            .take_if(|id| !model.held.iter().any(|h| h.id == *id));
        let gone = gone.or(reviewed.map(|id| Act::Review(id, true)));
        let next_line = match gone {
            Some(Act::Review(id, _)) => seen
                .iter()
                .position(|s| *s == id)
                .and_then(|at| model.held.get(at).or_else(|| model.held.last()))
                .map(|h| self.held_lines.untabbed(h.id, cx)),
            _ => None,
        };
        let to = match gone {
            Some(Act::Review(..)) => Some(next_line.as_ref().unwrap_or(&self.stops.held_list)),
            Some(Act::Unban(_)) => Some(&self.stops.bans_list),
            Some(Act::EndTimeout(_)) => Some(&self.stops.timeouts_list),
            _ => None,
        };
        let slow = self
            .slow_keyed
            .prune(|c| model.slow.iter().any(|r| r.channel == *c), window);
        if let Some(to) = to.or(slow.map(|_| &self.root)) {
            refocus(to, window, cx);
        }
    }
}

/// Whether `typed` lists the same words as `saved` (one per line, blanks and spaces aside).
fn same_words(typed: &str, saved: &str) -> bool {
    let words = |s: &str| {
        s.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    words(typed) == words(saved)
}

impl Render for ModerationPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(MODERATION_VIEW, cx);
        let model = self.feed.model().clone();
        self.refocus_gone(&model, window, cx);
        let slow = self.slow(&model, cx);
        let automod = self.automod_section(&model, cx);
        let held = self.held(&model, cx);
        let bans = self.bans(&model, cx);
        let timeouts = self.timeouts(&model, cx);
        div()
            .id("admin-moderation")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Moderation)
                    .children(self.changes.error("moderation-failed-change"))
                    .child(slow)
                    .child(automod)
                    .child(held)
                    .child(bans)
                    .child(timeouts),
            )
            .children(self.dialog.render())
    }
}
