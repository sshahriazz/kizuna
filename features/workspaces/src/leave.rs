//! Leave workspace (docs/04 §9.9 "alert dialog", §12.2): "Leave Kizuna Core? You'll need a
//! new invite to come back.", focus on Cancel, the danger button named by its verb. It waits
//! for the server (busy: nothing closes it meanwhile); once it answers the dialog closes, the
//! store drops the workspace and the shell opens the first one left. A failure stays in the
//! dialog, which can be tried again.

use gpui::Context;
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::workspaces::failure::{Failure, sent};
use kizuna_client_view::workspaces::menu::{CANCEL, LEAVE, LEAVE_BODY};
use kizuna_session::{BackendError, CommandId, DirectoryReply, Intent, Reply, WorkspaceId};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;

use crate::head::SidebarHead;
use crate::words;

/// The leave on its way, and what failed.
#[derive(Debug, Default)]
pub(crate) struct Leaving {
    /// The command, the workspace and its name.
    sent: Option<(CommandId, WorkspaceId, String)>,
    /// The last try failed: the words, shown in the dialog.
    pub(crate) failure: Option<Failure>,
}

impl SidebarHead {
    /// The confirmation, for the open workspace.
    pub(crate) fn open_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        let Some(workspace) = model.workspace.filter(|_| model.leave.enabled) else {
            return;
        };
        self.leaving = Leaving::default();
        let this = cx.weak_entity();
        let (body_of, press) = (this.clone(), this);
        let name = model.name.clone();
        self.dialog.open(
            Kind::Dialog,
            |head: &mut Self| &mut head.dialog,
            move |_, cx| {
                Dialog::new(model.leave_title.clone(), cx)
                    .alert()
                    .body(move |_, cx| {
                        let failure = body_of
                            .upgrade()
                            .and_then(|h| h.read(cx).leaving.failure.clone());
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s3)
                            .child(a11y::text("leave-body", LEAVE_BODY))
                            .children(failure.map(|f| inline_error("leave-failed", f.text)))
                            .into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("leave-cancel", CANCEL).safe(),
                            dialog_action("leave-confirm", LEAVE)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    let name = name.clone();
                                    press
                                        .update(cx, |head, cx| head.leave(workspace, name, cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
            },
            window,
            cx,
        );
    }

    /// "Leave workspace" pressed: sent, and the dialog waits for the answer.
    fn leave(&mut self, workspace: WorkspaceId, name: String, cx: &mut Context<Self>) -> Outcome {
        let intent = Intent::Directory(DirectoryIntent::LeaveWorkspace { workspace });
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        let result = sent(&outcome);
        cx.notify();
        match result {
            Ok(Some(id)) => {
                self.leaving.sent = Some((id, workspace, name));
                self.leaving.failure = None;
                Outcome::Busy
            }
            Ok(None) => Outcome::Stay,
            Err(failure) => {
                self.leaving.failure = Some(failure);
                Outcome::Stay
            }
        }
    }

    /// The server answered command `id`: if it was the leave, the dialog closes (left) or
    /// says why not.
    pub(crate) fn leave_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        let Some((_, workspace, name)) = self.leaving.sent.take_if(|(sent, ..)| *sent == id) else {
            return;
        };
        let left = match result {
            Ok(Reply::Directory(DirectoryReply::Left(gone))) => gone.workspace == workspace,
            Ok(_) => true,
            Err(error) => {
                self.leaving.failure = Some(Failure::of(error));
                false
            }
        };
        if left {
            self.session
                .update(cx, |s, cx| s.announce(words::left(&name), false, cx));
        }
        if let Some(dialog) = self.dialog.view().cloned() {
            dialog.update(cx, |d, cx| d.finish(left, cx));
        }
        cx.notify();
    }
}
