//! Roles (slice 10.1; the sample's `admin.roles`; docs/04 §9.4 *Permission matrix* and
//! *Reordering*): the hierarchy, most powerful first (one Tab stop, ↑ ↓ between the roles,
//! Enter or a click selects one; a role dragged to another place moves there), "New role" and
//! a hint under it; beside it when there is room (under it when not), the selected role's
//! editor (`roles_editor`; the hierarchy is `roles_list`); then who can do what, by role: the kit's permission matrix, a box
//! a grant to a role (Zanzibar's way), the columns at or above yours locked. A change that
//! fails says why beside the part it came from: the hierarchy, the editor or the matrix.

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Window};
use kizuna_client_core::backend::access::limits::NOT_YOURS_TO_SHARE;
use kizuna_client_core::backend::{AccessReply, RoleDraft, RoleId, Subject, WorkspaceGrant};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::roles::{Matrix, MatrixColumn, RolesArgs, RolesModel};
use kizuna_client_view::admin::{Loading, Page, words as w};
use kizuna_session::{
    CommandId, Feed, Intent, Reply, Session, SessionEvent, WorkspaceId, rendered,
};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::RovingList;
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, screen_error, skeleton};
use kizuna_ui_kit::table::{MatrixEvent, MatrixRole, PermissionMatrix};
use kizuna_ui_kit::text::muted;

/// Where each part's failures are said.
pub(super) const AT_LIST: &str = "roles-list";
pub(super) const AT_EDITOR: &str = "role-editor";
const AT_MATRIX: &str = "roles-matrix";

use super::form::Asking;
use super::{Changes, ask, body};
use crate::names::ROLES_VIEW;

/// The roles page.
pub(crate) struct RolesPage {
    pub(super) session: Entity<Session>,
    pub(super) feed: Feed<RolesModel>,
    pub(super) rows: Entity<RovingList>,
    pub(super) role_name: Entity<TextField>,
    /// The role the name field was last filled for, and the name it was filled with.
    pub(super) named: Option<(RoleId, String)>,
    matrix: Option<(Entity<PermissionMatrix>, Vec<MatrixColumn>, Subscription)>,
    /// Boxes ticked or unticked whose grant is on its way: the matrix shows them as the
    /// person left them until the answer (then the store's value, which a refusal leaves).
    pending: Vec<Pending>,
    pub(super) changes: Changes,
    pub(super) asking: Asking,
    /// A role being made: select it once it comes.
    creating: Option<kizuna_session::CommandId>,
    /// The hierarchy row being dragged, while it is.
    pub(super) dragging: Option<usize>,
    /// The role last moved (dragged, or by ⌥⇧↑ ⌥⇧↓) and the row it goes to: once it stands
    /// there it shows the drop tint, and focus follows it after a move by keys (`follow`).
    pub(super) landing: Option<(RoleId, usize)>,
    pub(super) follow: bool,
    /// The reorder on its way: refused, its landing goes at once; answered, it goes with the
    /// next roles load if the new order still isn't shown (a push that never came).
    reordering: Option<CommandId>,
    pub(super) dialog: Slot<Dialog>,
    pub(super) stops: Stops,
    root: FocusHandle,
    _replies: Subscription,
}

/// The page's Tab stops.
pub(super) struct Stops {
    pub(super) new_role: FocusHandle,
    pub(super) save_name: FocusHandle,
    pub(super) mentionable: FocusHandle,
    pub(super) hoist: FocusHandle,
    pub(super) up: FocusHandle,
    pub(super) down: FocusHandle,
    pub(super) delete: FocusHandle,
    pub(super) retry: FocusHandle,
}

/// A box whose grant is on its way: its capability, its role, what the person chose, the
/// command.
struct Pending {
    capability: &'static str,
    role: RoleId,
    granted: bool,
    id: CommandId,
}

fn feed(page: &mut RolesPage) -> &mut Feed<RolesModel> {
    &mut page.feed
}

impl RolesPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = RolesArgs {
            workspace,
            selected: None,
        };
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if let Some((id, ok)) = page.changes.heard(event) {
                page.pending.retain(|p| p.id != id);
                let failure = page.changes.failure.clone();
                page.asking.answered(id, ok, failure, &page.dialog, cx);
                if page.reordering.take_if(|r| *r == id).is_some() && !ok {
                    (page.landing, page.follow) = (None, false);
                }
                cx.notify();
            } else if let SessionEvent::Reply(_, Ok(Reply::Access(AccessReply::Roles(_)))) = event
                && page.reordering.is_none()
            {
                // The roles loaded again after the move was answered: a landing still waiting
                // for its order won't see it now, so focus never jumps later.
                (page.landing, page.follow) = (None, false);
            }
            if let SessionEvent::Reply(id, Ok(Reply::Access(AccessReply::Role(role)))) = event
                && page.creating == Some(*id)
            {
                page.creating = None;
                page.select(role.id, cx);
            }
        });
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            rows: cx.new(|cx| RovingList::new(Vec::new(), false, cx)),
            role_name: cx.new(|cx| TextField::single_line(w::ROLE_NAME, cx)),
            named: None,
            matrix: None,
            pending: Vec::new(),
            changes: Changes::default(),
            asking: Asking::default(),
            creating: None,
            dragging: None,
            landing: None,
            follow: false,
            reordering: None,
            dialog: Slot::new(&root),
            stops: Stops {
                new_role: stop(cx),
                save_name: stop(cx),
                mentionable: stop(cx),
                hoist: stop(cx),
                up: stop(cx),
                down: stop(cx),
                delete: stop(cx),
                retry: stop(cx),
            },
            root,
            _replies: replies,
        };
        page.fetch(cx);
        page
    }

    pub(super) fn workspace(&self) -> WorkspaceId {
        self.feed.model().workspace
    }

    fn fetch(&self, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        // The roles, and what the person may do (a box they can't share is locked).
        for intent in [
            AccessIntent::FetchRoles { workspace },
            AccessIntent::FetchPermissions { workspace },
        ] {
            let _ = ask(&self.session, Intent::Access(intent), cx);
        }
    }

    /// Sends the hierarchy's new `order` from `place`; `landing` (the role and the row it goes
    /// to) shows the drop tint there, and focus follows it there when `follow` (a move by keys).
    pub(super) fn reorder(
        &mut self,
        place: &'static str,
        workspace: WorkspaceId,
        order: Vec<RoleId>,
        landing: (RoleId, usize),
        follow: bool,
        cx: &mut Context<Self>,
    ) {
        let intent = Intent::Access(AccessIntent::ReorderRoles { workspace, order });
        self.reordering = self.changes.send_at(place, &self.session, intent, cx);
        (self.landing, self.follow) = (Some(landing), follow);
    }

    /// Selects `role`: its editor shows.
    pub(super) fn select(&mut self, role: RoleId, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        self.feed.set_args(
            RolesArgs {
                workspace,
                selected: Some(role),
            },
            feed,
            cx,
        );
        cx.notify();
    }

    pub(super) fn create(&mut self, cx: &mut Context<Self>) {
        let draft = RoleDraft {
            workspace: self.workspace(),
            name: w::NEW_ROLE_NAME.to_owned(),
            colour: None,
            mentionable: false,
            hoist: false,
        };
        let intent = Intent::Access(AccessIntent::CreateRole { draft });
        self.creating = self.changes.send_at(AT_LIST, &self.session, intent, cx);
    }

    /// A box of the matrix ticked or unticked: the grant given or taken.
    fn toggled(&mut self, permission: usize, role: usize, granted: bool, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let (Some((capability, _)), Some(column)) = (
            model.matrix.capabilities.get(permission),
            model.matrix.columns.get(role),
        ) else {
            return;
        };
        let (workspace, name, role) = (model.workspace, *capability, column.role);
        let (capability, to) = (name.to_owned(), Subject::Role(role));
        let intent = if granted {
            AccessIntent::Grant {
                grant: WorkspaceGrant {
                    workspace,
                    capability,
                    to,
                    until_ms: None,
                },
            }
        } else {
            AccessIntent::Revoke {
                workspace,
                capability,
                from: to,
            }
        };
        match self
            .changes
            .send_at(AT_MATRIX, &self.session, Intent::Access(intent), cx)
        {
            Some(id) => self.pending.push(Pending {
                capability: name,
                role,
                granted,
                id,
            }),
            // Refused before it went: the box goes back, the reason over the matrix.
            None => cx.notify(),
        }
    }

    /// What the person chose for the box at `p`, `r`, if its grant is on its way.
    fn pending(&self, m: &Matrix, p: usize, r: usize) -> Option<bool> {
        let (Some((capability, _)), Some(column)) = (m.capabilities.get(p), m.columns.get(r))
        else {
            return None;
        };
        self.pending
            .iter()
            .rfind(|x| x.capability == *capability && x.role == column.role)
            .map(|x| x.granted)
    }

    /// The box at `p`, `r` as it should show, and whether it is locked: the person's choice
    /// while its grant is on its way (locked till the answer), else the model's.
    fn wanted(&self, m: &Matrix, p: usize, r: usize) -> (bool, bool) {
        match self.pending(m, p, r) {
            Some(granted) => (granted, true),
            None => (m.is_granted(p, r), m.is_locked(p, r)),
        }
    }

    /// Whether the matrix differs from the model (its roles, a box not waiting for its
    /// answer, or a lock).
    fn matrix_stale(&self, model: &RolesModel, cx: &App) -> bool {
        let m = &model.matrix;
        let Some((matrix, columns, _)) = &self.matrix else {
            return true;
        };
        if *columns != m.columns {
            return true;
        }
        let matrix = matrix.read(cx);
        (0..m.capabilities.len()).any(|p| {
            (0..m.columns.len()).any(|r| {
                let (granted, locked) = self.wanted(m, p, r);
                matrix.is_granted(p, r) != granted || matrix.is_locked(p, r) != locked
            })
        })
    }

    /// The matrix as the model says: made again when the roles change, its boxes set to the
    /// grants (a refused change goes back). Run after a frame, never while drawing.
    fn sync_matrix(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        let m = &model.matrix;
        let stale = self
            .matrix
            .as_ref()
            .is_none_or(|(_, columns, _)| *columns != m.columns);
        if stale {
            let permissions = m.capabilities.iter().map(|(_, l)| (*l).into()).collect();
            let roles = m
                .columns
                .iter()
                .map(|c| {
                    let role = MatrixRole::new(c.name.clone()).colour(c.colour);
                    if c.locked { role.locked() } else { role }
                })
                .collect();
            let matrix = cx.new(|cx| PermissionMatrix::new(w::MATRIX, permissions, roles, cx));
            let heard = cx.subscribe(&matrix, |page: &mut Self, _, event: &MatrixEvent, cx| {
                let MatrixEvent::Toggled {
                    permission,
                    role,
                    granted,
                } = *event;
                page.toggled(permission, role, granted, cx);
            });
            self.matrix = Some((matrix, m.columns.clone(), heard));
        }
        // A box on its way keeps the person's choice, also in a matrix made again (a role
        // pushed meanwhile), and is locked till its answer.
        let wanted: Vec<Vec<(bool, bool)>> = (0..m.capabilities.len())
            .map(|p| (0..m.columns.len()).map(|r| self.wanted(m, p, r)).collect())
            .collect();
        if let Some((matrix, _, _)) = &self.matrix {
            matrix.update(cx, |matrix, cx| {
                for (p, row) in wanted.iter().enumerate() {
                    for (r, &(granted, locked)) in row.iter().enumerate() {
                        matrix.set_locked(p, r, locked, cx);
                        if matrix.is_granted(p, r) != granted {
                            matrix.set_granted(p, r, granted, cx);
                        }
                    }
                }
            });
        }
        if stale {
            cx.notify();
        }
    }
}

impl Render for RolesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(ROLES_VIEW, cx);
        let model = self.feed.model().clone();
        let content: Vec<AnyElement> = match model.state {
            Loading::Loading => {
                vec![skeleton("roles-loading", w::ROLES, SkeletonShape::Rows(4)).into_any_element()]
            }
            Loading::Failed => vec![
                screen_error(
                    "roles-failed",
                    w::LOADING_FAILED,
                    model.error.clone().unwrap_or_default(),
                )
                .focusable(&self.stops.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
            ],
            Loading::Ready => {
                let hierarchy = self.hierarchy(&model, window, cx);
                let editor = self.editor(&model, cx);
                if self.matrix_stale(&model, cx) {
                    cx.defer_in(window, |page, _, cx| page.sync_matrix(cx));
                }
                let matrix = self.matrix.as_ref().map(|(m, _, _)| m.clone());
                // What the person can't share themself is locked, row by row.
                let why = model
                    .matrix
                    .not_yours
                    .iter()
                    .any(|n| *n)
                    .then(|| muted(NOT_YOURS_TO_SHARE).readable("roles-matrix-why"));
                let theme = cx.theme();
                let (space, layout) = (theme.space, theme.layout);
                // Side by side when there is room; the editor drops under the hierarchy in
                // a narrow pane rather than being squeezed (the sample's).
                let top = div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(space.s6)
                    .child(
                        div()
                            .debug_selector(|| "roles-hierarchy-column".into())
                            .flex_grow_1()
                            .flex_shrink_0()
                            .flex_basis(layout.sidebar)
                            .max_w(layout.sidebar_max)
                            .min_w_0()
                            .child(hierarchy),
                    )
                    .child(
                        div()
                            .debug_selector(|| "roles-editor-column".into())
                            .flex_grow(4.)
                            .flex_shrink_1()
                            .flex_basis(layout.sidebar)
                            .min_w_0()
                            .child(editor),
                    );
                vec![
                    top.into_any_element(),
                    section(AT_MATRIX, w::MATRIX)
                        .child(muted(w::MATRIX_HINT).readable("roles-matrix-hint"))
                        .children(why)
                        .children(self.changes.error_at(AT_MATRIX, "roles-matrix-failed"))
                        .child(panel().children(matrix))
                        .into_any_element(),
                ]
            }
        };
        div()
            .id("admin-roles")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Roles)
                    .children(self.changes.error("roles-failed-change"))
                    .children(content),
            )
            .children(self.dialog.render())
    }
}
