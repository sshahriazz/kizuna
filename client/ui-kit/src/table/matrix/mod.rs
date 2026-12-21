//! The permission matrix (docs/04 §9.4 *Permission matrix*): roles across the top, permissions
//! down the side, and in each cell a checkbox saying whether the role has the permission. The
//! grid is one Tab stop; its cursor cell shows `bg-hover` and, while focus came from the
//! keyboard, `ring-focus`; ← → ↑ ↓ move it, Home and End to the row's ends, Ctrl+Home and
//! Ctrl+End (⌘↑ and ⌘↓) to the corners, and Space or Enter toggle it (v1, as built). A role
//! that can't be changed (the owner's) carries `lock` in its header and its boxes are disabled,
//! still read by the cursor; so is a single box locked with [`PermissionMatrix::set_locked`]
//! (a permission the person can't share). Screen readers hear a grid of rows: a row header naming the
//! permission, then a cell per role holding a checkbox named "Manage channels, Admin".
//! Each role's column is at least `size-matrix-column` wide: with more roles than fit, the
//! grid scrolls sideways inside its container, with the sideways bar along its bottom edge,
//! and the arrows keep the cursor's column in view. Only a sideways wheel scrolls it; an
//! up-and-down wheel goes on to the page around it. The permissions' names stay put while the
//! roles scroll under them. A role's header starts with its colour dot.

mod preview;
mod render;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels, ScrollHandle,
    SharedString, Window, point,
};

use crate::ActiveTheme as _;

/// A role: one column of the matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixRole {
    name: SharedString,
    locked: bool,
    /// Its colour (`0xRRGGBB`), drawn as a dot before its name; `None`: none of its own.
    colour: Option<u32>,
}

impl MatrixRole {
    #[must_use]
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            locked: false,
            colour: None,
        }
    }

    /// The role's colour (`0xRRGGBB`): a dot before its name in the header.
    #[must_use]
    pub const fn colour(mut self, colour: Option<u32>) -> Self {
        self.colour = colour;
        self
    }

    #[must_use]
    pub const fn role_colour(&self) -> Option<u32> {
        self.colour
    }

    /// Its permissions can't be changed here (the owner can always do everything): `lock` in
    /// its header, its boxes disabled.
    #[must_use]
    pub const fn locked(mut self) -> Self {
        self.locked = true;
        self
    }

    #[must_use]
    pub const fn name(&self) -> &SharedString {
        &self.name
    }

    #[must_use]
    pub const fn is_locked(&self) -> bool {
        self.locked
    }
}

/// What the matrix tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatrixEvent {
    /// A box was ticked or unticked (a click, Space or Enter). The matrix shows it at once;
    /// the owner saves it, or puts it back with [`PermissionMatrix::set_granted`].
    Toggled {
        permission: usize,
        role: usize,
        granted: bool,
    },
}

/// The keyboard's cell: a permission (row) and a role (column).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MatrixCursor {
    pub permission: usize,
    pub role: usize,
}

/// Who can do what, by role. Make it with `cx.new` and [`PermissionMatrix::new`]; subscribe to
/// [`MatrixEvent`].
pub struct PermissionMatrix {
    label: SharedString,
    permissions: Vec<SharedString>,
    roles: Vec<MatrixRole>,
    /// By permission, then role.
    granted: Vec<bool>,
    /// Boxes locked one by one, by permission, then role.
    locked: Vec<bool>,
    focus: FocusHandle,
    cursor: MatrixCursor,
    /// Its sideways scroll, when its roles don't fit (docs/04 §5.1).
    scroll: ScrollHandle,
}

impl EventEmitter<MatrixEvent> for PermissionMatrix {}

impl Focusable for PermissionMatrix {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PermissionMatrix {
    /// A matrix named `label` ("Who can do what, by role") of `permissions` by `roles`, none
    /// granted yet.
    pub fn new(
        label: impl Into<SharedString>,
        permissions: Vec<SharedString>,
        roles: Vec<MatrixRole>,
        cx: &mut Context<Self>,
    ) -> Self {
        let granted = vec![false; permissions.len() * roles.len()];
        Self {
            label: label.into(),
            locked: granted.clone(),
            permissions,
            roles,
            granted,
            focus: cx.focus_handle().tab_stop(true),
            cursor: MatrixCursor::default(),
            scroll: ScrollHandle::new(),
        }
    }

    #[must_use]
    pub fn permissions(&self) -> &[SharedString] {
        &self.permissions
    }

    #[must_use]
    pub fn roles(&self) -> &[MatrixRole] {
        &self.roles
    }

    #[must_use]
    pub const fn cursor(&self) -> MatrixCursor {
        self.cursor
    }

    /// Whether `role` has `permission`.
    #[must_use]
    pub fn is_granted(&self, permission: usize, role: usize) -> bool {
        self.index(permission, role)
            .and_then(|i| self.granted.get(i).copied())
            .unwrap_or(false)
    }

    /// Gives `role` `permission` or takes it away, without an event.
    pub fn set_granted(
        &mut self,
        permission: usize,
        role: usize,
        granted: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(slot) = self
            .index(permission, role)
            .and_then(|i| self.granted.get_mut(i))
        {
            *slot = granted;
            cx.notify();
        }
    }

    /// Locks or unlocks one box (`role`'s `permission`): disabled, still read by the cursor.
    pub fn set_locked(
        &mut self,
        permission: usize,
        role: usize,
        locked: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(slot) = self
            .index(permission, role)
            .and_then(|i| self.locked.get_mut(i))
            && *slot != locked
        {
            *slot = locked;
            cx.notify();
        }
    }

    /// Whether `role`'s `permission` can't be changed: its role is locked, or the box is.
    #[must_use]
    pub fn is_locked(&self, permission: usize, role: usize) -> bool {
        self.roles.get(role).is_none_or(MatrixRole::is_locked)
            || self
                .index(permission, role)
                .and_then(|i| self.locked.get(i).copied())
                .unwrap_or(true)
    }

    fn index(&self, permission: usize, role: usize) -> Option<usize> {
        (permission < self.permissions.len() && role < self.roles.len())
            .then(|| permission * self.roles.len() + role)
    }

    /// Ticks or unticks the box at `cursor`, unless it is locked.
    fn toggle(&mut self, cursor: MatrixCursor, cx: &mut Context<Self>) {
        let MatrixCursor { permission, role } = cursor;
        if self.is_locked(permission, role) {
            return;
        }
        let granted = !self.is_granted(permission, role);
        self.set_granted(permission, role, granted, cx);
        cx.emit(MatrixEvent::Toggled {
            permission,
            role,
            granted,
        });
    }

    /// A click on a cell: the cursor goes there, focus comes to the grid, the box toggles.
    fn click(&mut self, cursor: MatrixCursor, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor = cursor;
        window.focus(&self.focus, cx);
        self.toggle(cursor, cx);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        if m.alt {
            return;
        }
        let jump = m.control || m.platform;
        let (rows, columns) = (self.permissions.len(), self.roles.len());
        if rows == 0 || columns == 0 {
            return;
        }
        let MatrixCursor { permission, role } = self.cursor;
        let (last_row, last_column) = (rows - 1, columns - 1);
        let to = match key {
            "space" | "enter" if !jump => {
                self.toggle(self.cursor, cx);
                cx.stop_propagation();
                return;
            }
            "up" if m.platform => (0, 0),
            "down" if m.platform => (last_row, last_column),
            "home" if jump => (0, 0),
            "end" if jump => (last_row, last_column),
            "left" => (permission, role.saturating_sub(1)),
            "right" => (permission, (role + 1).min(last_column)),
            "up" => (permission.saturating_sub(1), role),
            "down" => ((permission + 1).min(last_row), role),
            "home" => (permission, 0),
            "end" => (permission, last_column),
            _ => return,
        };
        self.cursor = MatrixCursor {
            permission: to.0,
            role: to.1,
        };
        self.reveal(to.1, cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// Scrolls sideways so `role`'s column shows whole (the keyboard's cell is kept in view).
    /// While the roles overflow, every column is `size-matrix-column` wide.
    fn reveal(&self, role: usize, cx: &App) {
        let size = &cx.theme().size;
        let view = self.scroll.bounds().size.width;
        if self.scroll.max_offset().x <= Pixels::ZERO || view <= Pixels::ZERO {
            return;
        }
        let column = size.matrix_column;
        let left = size.label_column + column * f32::from(u16::try_from(role).unwrap_or(u16::MAX));
        let at = -self.scroll.offset().x;
        let to = if left < at + size.label_column.min(left) {
            left - size.label_column.min(left)
        } else if left + column > at + view {
            left + column - view
        } else {
            return;
        };
        let to = to.clamp(Pixels::ZERO, self.scroll.max_offset().x);
        self.scroll.set_offset(point(-to, self.scroll.offset().y));
    }
}
