//! The permission matrix's Gallery page: a community's roles and what each may do, with the
//! owner's column locked (the owner can always do everything).

use std::sync::Arc;

use gpui::{
    AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div,
};

use super::{MatrixRole, PermissionMatrix};
use crate::ActiveTheme as _;
use crate::registry::{Component, Scope, Status};

const PERMISSIONS: [&str; 6] = [
    "See channels",
    "Send messages",
    "Manage messages",
    "Ban members",
    "Manage channels",
    "Manage roles",
];

/// How many of the permissions, from the top, each role has.
const GRANTED: [usize; 4] = [6, 6, 4, 2];

impl Component for PermissionMatrix {
    const NAME: &'static str = "Permission matrix";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Who can do what, by role (docs/04 §9.4): roles across \
        the top, permissions down the side and a checkbox in each cell. One Tab stop: the \
        arrows, Home and End move its cursor cell, Space or Enter tick it. A role that can't \
        be changed carries a lock.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let matrix = window.use_keyed_state("permission-matrix-preview", cx, |_, cx| {
            let permissions = PERMISSIONS.into_iter().map(SharedString::from).collect();
            let roles = vec![
                MatrixRole::new("Owner").locked(),
                MatrixRole::new("Admin"),
                MatrixRole::new("Moderator"),
                MatrixRole::new("Member"),
            ];
            let mut matrix =
                PermissionMatrix::new("Who can do what, by role", permissions, roles, cx);
            for (role, &count) in GRANTED.iter().enumerate() {
                for permission in 0..count {
                    matrix.set_granted(permission, role, true, cx);
                }
            }
            matrix
        });
        let theme = Arc::clone(cx.theme());
        div()
            .w_full()
            .max_w(theme.layout.reading_max)
            .child(matrix)
            .into_any_element()
    }
}
