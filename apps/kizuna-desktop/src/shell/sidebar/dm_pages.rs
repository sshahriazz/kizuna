//! The sidebar's DMs past the first page (docs/04 §9.5 "DM rows", G146): the DMs are the
//! list's last rows, so nearing its end, by keys or the wheel, asks for the next page (the
//! engine asks once while one is on its way), as the DM list screen does.

use std::ops::Range;

use gpui::{Context, Window};
use kizuna_client_engine::ConversationIntent;
use kizuna_session::Intent;

use super::Sidebar;

/// Within this many rows of the last, the next page loads.
const LOAD_AHEAD: usize = 10;

impl Sidebar {
    /// The keyboard's place moved to row `index`: it is scrolled into view, and near the end
    /// the next page loads.
    pub(super) fn moved(sidebar: &mut Self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        sidebar.reveal(index);
        if sidebar.dms.model().more && index.saturating_add(LOAD_AHEAD) >= sidebar.rows.len() {
            sidebar.more_dms(cx);
        }
    }

    /// The wheel moved the rows (`seen`: the places now on screen): near the end, the next
    /// page.
    pub(super) fn scrolled(&mut self, seen: &Range<usize>, cx: &mut Context<Self>) {
        if self.dms.model().more && seen.end.saturating_add(LOAD_AHEAD) >= self.shape().len() {
            self.more_dms(cx);
        }
    }

    fn more_dms(&self, cx: &mut Context<Self>) {
        let intent = Intent::Conversation(ConversationIntent::FetchMoreDms);
        self.session.update(cx, |s, cx| s.handle(intent, cx));
    }
}
