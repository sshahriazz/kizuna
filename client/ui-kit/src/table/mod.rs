//! Tables (docs/04 §9.4, K21): the data table and the permission matrix.
//!
//! [`DataTable`] is ours, on the same GPUI list the virtual list is built on (`list` and
//! `ListState`, every row `size-row-table` tall, our scrollbar): only the rows on screen are
//! laid out and only the columns on screen are drawn, so 100,000 rows scroll within the frame
//! budget (the Gallery's `table` bench). The owner keeps the rows and draws each [`Cell`] on
//! demand; every cell is made with the words a screen reader hears for it. The header row
//! stays on top and scrolls sideways with the body; it sorts ([`TableEvent::Sorted`], the
//! header saying "sorted ascending") and its columns resize by dragging their edge or with ⌥←
//! and ⌥→. The table is one Tab stop with a grid cursor (arrows, Home, End, Page Up, Page
//! Down, Ctrl+Home, Ctrl+End): its cell is the grid's active descendant, ringed while focus came
//! from the keyboard. Screen readers hear a grid with its row and column counts, rows, column
//! headers and cells. gpui-component's table was read for reference only; none of it is used.
//!
//! [`PermissionMatrix`] is the roles-by-permissions grid of checkboxes (v1's, as built).
//!
//! The column, cursor and scroll arithmetic ([`column`], [`grid`]) is plain numbers, tested
//! without a window.

mod body;
mod cell;
pub mod column;
pub mod grid;
mod keys;
mod matrix;
mod preview;
mod render;
mod resize;
mod sideways;
mod state;

pub use cell::Cell;
pub use column::{Align, Column, SortDirection};
pub use grid::GridCursor;
pub use matrix::{MatrixCursor, MatrixEvent, MatrixRole, PermissionMatrix};
pub use state::{DataTable, RenderCell, TableEvent};
