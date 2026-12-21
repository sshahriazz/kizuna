//! Jumps: back to the newest page, to the page around a message (a
//! search result, a reply's original, a pin: S15), or around the first
//! unread message (G48); and calling a jump off.

use kizuna_client_core::backend::{ChannelId, MessageId};

use super::{Messages, Page};

impl Messages {
    /// Back to the newest: wants the newest page again unless the window
    /// already reaches it (and loaded fine); false if nothing is asked.
    pub fn want_present(&mut self, channel: ChannelId) -> bool {
        let Some(w) = self.windows.get_mut(&channel) else {
            return false;
        };
        // Back to the present instead of a message on its way (its page
        // no longer fits when it comes).
        let jumping = w.around.take().is_some();
        self.wanted_pages
            .retain(|(c, p)| *c != channel || !p.is_jump());
        if (w.at_latest && w.loaded) || (!w.loaded && w.newer.is_some()) {
            return jumping;
        }
        if w.error.as_ref().is_some_and(|(p, _)| p.replaces()) {
            w.error = None;
        }
        self.want(channel, Page::Latest)
    }

    /// Jumping to `message` of `channel` (opened): wants the page around
    /// it unless the window has it loaded already (the list shows it
    /// there); false if nothing is asked. The newest page still to be
    /// asked for (just opened) gives way to it, and one on its way no
    /// longer fits when it arrives.
    pub fn want_around(&mut self, channel: ChannelId, message: MessageId) -> bool {
        let here = self
            .windows
            .get(&channel)
            .is_some_and(|w| w.loaded && w.messages.iter().any(|m| m.id == message));
        self.want_jump(channel, Page::Around(message), here)
    }

    /// Jumping to the first unread message of `channel` (opened), whose
    /// seq is `seq` (the one after the last read, G48): wants the page
    /// around it, so the "New messages" divider comes in one page however
    /// far back it is, unless the window holds it already (or reaches the
    /// newest and nothing is unread). As [`Messages::want_around`]
    /// otherwise.
    pub fn want_around_seq(&mut self, channel: ChannelId, seq: u64) -> bool {
        let here = self
            .windows
            .get(&channel)
            .is_some_and(|w| w.loaded && w.first_seq() <= seq && (seq <= w.hi || w.at_latest));
        self.want_jump(channel, Page::AroundSeq(seq), here)
    }

    /// A jump to `page` of `channel`; `here`: the window shows its place
    /// already.
    fn want_jump(&mut self, channel: ChannelId, page: Page, here: bool) -> bool {
        let Some(w) = self.windows.get_mut(&channel) else {
            return false;
        };
        if here {
            // Shown where it is: a jump elsewhere still to come is off.
            w.around = None;
            self.wanted_pages
                .retain(|(c, p)| *c != channel || !p.is_jump());
            return false;
        }
        let on_its_way = w
            .around
            .and_then(|id| self.asked.get(&id))
            .is_some_and(|a| a.page == page);
        if on_its_way || self.wanted_pages.contains(&(channel, page)) {
            return false;
        }
        if w.error.as_ref().is_some_and(|(p, _)| p.replaces()) {
            w.error = None;
        }
        self.wanted_pages
            .retain(|(c, p)| *c != channel || !p.replaces());
        self.want(channel, page)
    }

    /// The jump to a message of `channel` is called off (the reader moved
    /// the list, or left the channel): its page, still to be asked for or
    /// on its way, no longer replaces the window when it comes. A window
    /// with no page yet wants the newest again. False if no jump was on.
    pub fn stop_around(&mut self, channel: ChannelId) -> bool {
        let Some(w) = self.windows.get_mut(&channel) else {
            return false;
        };
        let on = w.around.take().is_some();
        let before = self.wanted_pages.len();
        self.wanted_pages
            .retain(|(c, p)| *c != channel || !p.is_jump());
        let wanted = self.wanted_pages.len() != before;
        if on || wanted {
            self.want_latest(channel);
        }
        on || wanted
    }
}
