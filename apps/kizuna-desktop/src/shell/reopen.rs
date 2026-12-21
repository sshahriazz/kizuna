//! ⌘. after the right panel closed fully (owner decision 16, 2026-12-21; as the v1 sample did):
//! it reopens what it last showed (the thread, the member list, a profile or the pins), made
//! afresh; the details open only when nothing else was open before. Closing it remembers what
//! it showed. The header's Details button is ⌘.'s, so it does the same; Channel details (a
//! row's menu) always shows the details.

use gpui::{App, Context, Window};
use kizuna_feature_threads::ThreadRef;
use kizuna_session::{PersonId, WorkspaceId};

use super::Shell;
use super::people::RightContent;

/// What the right panel showed as it closed, to show again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LastContent {
    Members,
    Profile(PersonId, Option<WorkspaceId>),
    Thread(ThreadRef),
    Pins,
}

impl LastContent {
    /// `content` to show again (a new post's isn't: its form is gone).
    pub(super) fn of(content: &RightContent, cx: &App) -> Option<Self> {
        match content {
            RightContent::Members(_) => Some(Self::Members),
            RightContent::Profile(full) => {
                let full = full.read(cx);
                Some(Self::Profile(full.person(), full.workspace()))
            }
            RightContent::Thread(panel) => Some(Self::Thread(panel.read(cx).thread())),
            RightContent::Pins(_) => Some(Self::Pins),
            RightContent::NewPost(_) => None,
        }
    }
}

impl Shell {
    /// The right panel has opened with nothing in place of the details (⌘. after a full
    /// close): what it showed last comes back, if anything did.
    pub(super) fn reopen_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.right_content.is_some() {
            return;
        }
        match self.right_last.take() {
            Some(LastContent::Members) => {
                if let Some(workspace) = self.nav.read(cx).workspace() {
                    self.show_members(workspace, window, cx);
                    self.open_right(window, cx);
                }
            }
            Some(LastContent::Profile(person, workspace)) => {
                self.show_profile(person, workspace, window, cx);
            }
            Some(LastContent::Thread(thread)) => self.open_thread(thread, window, cx),
            Some(LastContent::Pins) => self.show_pins(window, cx),
            None => {}
        }
    }
}
