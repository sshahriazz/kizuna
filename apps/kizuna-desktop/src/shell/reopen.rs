//! ⌘. after the right panel closed fully (owner decision 16, 2026-12-21; as the v1 sample did):
//! it reopens what it last showed (the thread, the member list, a profile, the pins, the files
//! or a new post half way), made afresh; the details open only when nothing else was open
//! before. Closing it remembers what it showed, in the workspace it was in: leaving that
//! workspace forgets it. The header's Details button is ⌘.'s, so it does the same, and so does
//! the panel opened from another device (focus staying where it is); Channel details (a row's
//! menu) always shows the details.

use gpui::{App, Context, Window};
use kizuna_client_view::forum::PostState;
use kizuna_feature_threads::ThreadRef;
use kizuna_session::{ChannelId, PersonId, WorkspaceId};

use super::Shell;
use super::people::RightContent;

/// What the right panel showed as it closed, to show again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LastContent {
    Members,
    Profile(PersonId, Option<WorkspaceId>),
    Thread(ThreadRef),
    Pins,
    Files,
    /// A new post half way: its form comes back with what was written.
    NewPost(ChannelId, Option<WorkspaceId>),
}

impl LastContent {
    /// `content` to show again (a new post isn't, once the server has it).
    pub(super) fn of(content: &RightContent, cx: &App) -> Option<Self> {
        match content {
            RightContent::Members(_) => Some(Self::Members),
            RightContent::Profile(full) => {
                let full = full.read(cx);
                Some(Self::Profile(full.person(), full.workspace()))
            }
            RightContent::Thread(panel) => Some(Self::Thread(panel.read(cx).thread())),
            RightContent::Pins(_) => Some(Self::Pins),
            RightContent::Files(_) => Some(Self::Files),
            RightContent::NewPost(panel) => {
                let panel = panel.read(cx);
                (*panel.state() != PostState::Posted)
                    .then(|| Self::NewPost(panel.forum(), panel.workspace()))
            }
        }
    }
}

impl Shell {
    /// The right panel has just opened with nothing in place of the details (⌘. after a full
    /// close, or another device): what it showed last comes back, if anything did. It is
    /// open already, so this moves no focus (⌘.'s own opening put it on the close button).
    pub(super) fn reopen_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.right_content.is_some() {
            return;
        }
        let Some((last, _)) = self.right_last.take() else {
            return;
        };
        match last {
            LastContent::Members => {
                if let Some(workspace) = self.nav.read(cx).workspace() {
                    self.show_members(workspace, window, cx);
                }
            }
            LastContent::Profile(person, workspace) => {
                self.profile_content(person, workspace, window, cx);
            }
            LastContent::Thread(thread) => self.thread_content(thread, window, cx),
            LastContent::Pins => {
                self.pins_follow(window, cx);
            }
            LastContent::Files => {
                self.files_follow(window, cx);
            }
            LastContent::NewPost(forum, workspace) => {
                self.new_post_content(forum, workspace, window, cx);
            }
        }
    }

    /// Another workspace opened: what the panel showed in the last one isn't brought back here.
    pub(super) fn forget_elsewhere(&mut self, cx: &App) {
        let here = self.nav.read(cx).workspace();
        if self
            .right_last
            .as_ref()
            .is_some_and(|(_, there)| *there != here)
        {
            self.right_last = None;
        }
    }
}
