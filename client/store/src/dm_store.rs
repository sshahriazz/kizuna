//! The person's DMs and group DMs (slices 9.1, 9.2), newest activity
//! first: the catalog's `dm_list`.
//!
//! - Fetched (`conversation.fetch_dms`, no query) when first asked for, a
//!   page at a time, and its first page again on every signed-in
//!   connection. A search (a query) is its screen's, not kept here.
//! - Opening, growing or renaming one (the answer, or `conversation.dm_updated`
//!   from another device or person) puts it in the list as it is now;
//!   leaving a group (the answer, or `conversation.dm_left`) takes it off.
//! - A new message in one (`messaging.channel_head_advanced` with no
//!   workspace) moves it up. One the list doesn't have yet (someone opened
//!   it with the person) makes the list stale: its first page is fetched
//!   again ([`Dms::take_stale`]).
//! - What an earlier run kept ([`Dms::restore`], O5) shows until the
//!   server's first page replaces it; it is fetched again on the first
//!   signed-in connection.
//! - Signing out or in forgets them.

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ConversationReply, Dm, DmQuery, PersonId, Push, Reply,
};

/// The DMs store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dms {
    list: Vec<Dm>,
    loaded: bool,
    /// More after the last one.
    more: bool,
    /// The fetch on its way, if any, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    /// The last fetch failed (the list is as it was before).
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    /// The list misses a DM with a new message: fetch its first page again.
    stale: bool,
}

impl Dms {
    /// The catalog's `dm_list`: the person's DMs and groups, newest
    /// activity first.
    #[must_use]
    pub fn list(&self) -> &[Dm] {
        &self.list
    }

    /// The server has answered a fetch since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Asked, not yet answered.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Asked for since signing in: fetched again on reconnecting.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// DM `channel`, if listed.
    #[must_use]
    pub fn get(&self, channel: ChannelId) -> Option<&Dm> {
        self.list.iter().find(|d| d.channel == channel)
    }

    /// The listed DM (or group) with exactly `people` besides the person:
    /// open it rather than ask.
    #[must_use]
    pub fn with_exactly(&self, people: &[PersonId]) -> Option<&Dm> {
        self.list.iter().find(|d| d.is_with(people))
    }

    /// The next page's query, when there is more.
    #[must_use]
    pub fn next_page(&self) -> Option<DmQuery> {
        let last = self.list.last().filter(|_| self.more)?;
        Some(DmQuery {
            after: Some((last.channel, last.activity_ms)),
            ..DmQuery::default()
        })
    }

    /// Fetch `id` went for the first page, or the next (`next`); true if
    /// loading starts to show.
    pub fn asked(&mut self, id: CommandId, next: bool) -> bool {
        self.wanted = true;
        self.fetching.replace((id, next)).is_none()
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The list an earlier run kept (O5), shown until the server's first
    /// page replaces it (what it no longer lists then goes), and fetched
    /// again on the first signed-in connection. Only into a store that
    /// knows nothing yet; true if it changed.
    pub fn restore(&mut self, list: Vec<Dm>) -> bool {
        if *self != Self::default() || list.is_empty() {
            return false;
        }
        self.list = list;
        self.sort();
        self.wanted = true;
        true
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        let fetch = self.fetching.filter(|(f, _)| *f == id);
        if fetch.is_some() {
            self.fetching = None;
        }
        match (fetch, result) {
            (Some((_, next)), Ok(Reply::Conversation(ConversationReply::Dms(page)))) => {
                if !next {
                    self.list.clear();
                }
                for dm in &page.dms {
                    self.put(dm);
                }
                self.more = page.more;
                self.loaded = true;
                self.error = None;
            }
            (Some(_), Err(e)) => self.error = Some(e.message().to_owned()),
            (None, Ok(Reply::Conversation(ConversationReply::Dm(dm)))) => self.put(dm),
            (None, Ok(Reply::Conversation(ConversationReply::LeftDm { channel }))) => {
                self.list.retain(|d| d.channel != *channel);
            }
            _ => {}
        }
        *self != before
    }

    /// Something the server pushed; true if the list changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let before = self.list.clone();
        match push {
            Push::DmUpdated(dm) => self.put(dm),
            Push::DmLeft { channel } => self.list.retain(|d| d.channel != *channel),
            Push::ChannelHeadAdvanced(head) if head.workspace_id.is_none() => {
                if let Some(dm) = self.list.iter_mut().find(|d| d.channel == head.channel_id) {
                    dm.last_seq = dm.last_seq.max(head.last_message_seq);
                    dm.activity_ms = dm.activity_ms.max(head.last_message_at_ms);
                    self.sort();
                } else if self.loaded {
                    // Someone opened it with the person.
                    self.stale = true;
                }
            }
            _ => {}
        }
        self.list != before
    }

    /// The list misses a DM with a new message (once): the caller fetches
    /// its first page again.
    pub fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    /// `dm` as it is now: replaced, or added, in its place.
    fn put(&mut self, dm: &Dm) {
        match self.list.iter_mut().find(|d| d.channel == dm.channel) {
            Some(have) => have.clone_from(dm),
            None => self.list.push(dm.clone()),
        }
        self.sort();
    }

    /// Newest activity first, as the server pages them.
    fn sort(&mut self) {
        self.list
            .sort_by_key(|d| std::cmp::Reverse((d.activity_ms, d.channel)));
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, ChannelHead, DmPage, ErrorCode};

    use super::*;
    use crate::test_id as id;

    fn dm(channel: &str, with: &[&str], activity_ms: i64) -> Dm {
        Dm {
            channel: id(channel),
            participants: with.iter().map(|p| id(p)).collect(),
            created_by: None,
            created_at_ms: 1,
            last_seq: 0,
            last_message: None,
            activity_ms,
            group: with.len() > 1,
            name: String::new(),
        }
    }

    fn page(dms: Vec<Dm>, more: bool) -> Result<Reply, BackendError> {
        Ok(Reply::Conversation(ConversationReply::Dms(DmPage {
            dms,
            more,
        })))
    }

    fn channels(d: &Dms) -> Vec<ChannelId> {
        d.list().iter().map(|d| d.channel).collect()
    }

    fn head(channel: &str, at_ms: i64) -> Push {
        Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: None,
            channel_id: id(channel),
            last_seq: 7,
            last_message_seq: 7,
            last_message_id: None,
            last_message_at_ms: at_ms,
            pin_count: 0,
        })
    }

    #[test]
    fn the_list_pages_newest_first_and_moves_with_new_messages() {
        let mut d = Dms::default();
        assert!(!d.loaded() && d.next_page().is_none());
        assert!(d.asked(1, false));
        assert!(!d.asked(2, false), "already loading");
        assert!(
            !d.replied(1, &page(vec![dm("old", &["mei"], 5)], false)),
            "superseded"
        );
        assert!(d.replied(2, &page(vec![dm("mei", &["mei"], 30)], true)));
        assert!(d.loaded() && d.wanted() && !d.fetching());
        let next = d.next_page().expect("more");
        assert_eq!(next.after, Some((id("mei"), 30)));
        d.asked(3, true);
        d.replied(3, &page(vec![dm("group", &["mei", "priya"], 20)], false));
        assert_eq!(channels(&d), [id("mei"), id("group")]);
        assert!(d.next_page().is_none(), "no more");
        assert_eq!(
            d.with_exactly(&[id("priya"), id("mei")]).map(|g| g.channel),
            Some(id("group"))
        );
        assert!(d.with_exactly(&[id("priya")]).is_none());

        // A message in the group: up it goes.
        assert!(d.pushed(&head("group", 40)));
        assert_eq!(channels(&d), [id("group"), id("mei")]);
        assert_eq!(d.get(id("group")).map(|g| g.last_seq), Some(7));
        // In a DM the list hasn't got: fetched again.
        assert!(!d.pushed(&head("someone", 50)));
        assert!(d.take_stale());
        assert!(!d.take_stale(), "once");
        d.pushed(&head("mei", 50));
        assert!(!d.take_stale(), "listed");

        // A failed first page keeps the list and says why.
        d.asked(4, false);
        let down: Result<Reply, BackendError> =
            Err(ApiError::new(ErrorCode::Unavailable, "down").into());
        assert!(d.replied(4, &down));
        assert_eq!((d.error(), d.list().len()), (Some("down"), 2));
        d.clear();
        assert!(!d.loaded() && !d.wanted() && d.list().is_empty());
    }

    #[test]
    fn a_kept_list_shows_until_the_first_page_replaces_it() {
        let mut d = Dms::default();
        assert!(!d.restore(Vec::new()), "nothing kept");
        assert!(d.restore(vec![dm("mei", &["mei"], 10), dm("noah", &["noah"], 30)]));
        assert_eq!(channels(&d), [id("noah"), id("mei")], "newest first");
        assert!(d.wanted() && !d.loaded(), "fetched again on connecting");
        assert!(!d.restore(vec![dm("old", &["old"], 5)]), "it knows them");
        d.asked(1, false);
        d.replied(1, &page(vec![dm("mei", &["mei"], 40)], false));
        assert_eq!(channels(&d), [id("mei")], "noah's no longer listed");
        assert!(d.loaded());
    }

    #[test]
    fn opening_renaming_and_leaving_change_the_list() {
        let mut d = Dms::default();
        d.asked(1, false);
        d.replied(1, &page(vec![dm("mei", &["mei"], 30)], false));
        let opened = dm("priya", &["priya"], 40);
        let answer = Ok(Reply::Conversation(ConversationReply::Dm(opened.clone())));
        assert!(d.replied(2, &answer));
        assert!(!d.replied(2, &answer), "the same");
        assert_eq!(channels(&d), [id("priya"), id("mei")]);
        let mut named = dm("group", &["mei", "priya"], 10);
        named.name = "Plans".into();
        assert!(d.pushed(&Push::DmUpdated(named)));
        assert_eq!(d.get(id("group")).map(|g| g.name.as_str()), Some("Plans"));
        let left = Ok(Reply::Conversation(ConversationReply::LeftDm {
            channel: id("group"),
        }));
        assert!(d.replied(3, &left));
        assert!(d.pushed(&Push::DmLeft {
            channel: id("priya")
        }));
        assert!(!d.pushed(&Push::DmLeft {
            channel: id("priya")
        }));
        assert_eq!(channels(&d), [id("mei")]);
    }
}
