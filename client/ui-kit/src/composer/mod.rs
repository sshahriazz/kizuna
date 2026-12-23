//! The composer's parts (docs/04 §9.3 "Composer" and "Upload tile"; work-list S5), drawn from
//! the theme so the composer screen only says what each part shows. The kit holds no words:
//! every label, name and sentence comes from the caller.
//!
//! - [`composer`]: the frame (`bg-raised`, `border-control`, `radius-composer`,
//!   `shadow-composer`; the keyboard's ring while its field has focus from the keyboard), set
//!   `space-composer-edge` from the pane's bottom (its owner sets its sides in the reading
//!   column, `layout::ReadingColumn`), stacking the context bar, the attachment tray, the field
//!   and the tool row.
//! - [`context_bar`]: the reply or edit bar at the frame's top, with its `x`.
//! - [`upload_tile`]: a file in the attachment tray: its kind, name, size or progress, a
//!   failure with "Try again", and its `x`.
//! - [`composer_tools`]: the tool row: `plus`, a divider, the tools, the status text and
//!   send at the end.
//! - [`composer_status`]: the status text (slow mode's countdown, offline).
//! - [`save_button`]: edit mode's Small primary "Save" with `check`.
//! - [`read_only_strip`]: what stands in for the frame when you may read but not post.
//! - [`file_drop`]: a pane that takes files dropped on it, and says so while they are over it.
//!
//! **Accessibility.** The frame is no node of its own and no Tab stop (the host names the region
//! around it): its field, tools and buttons are.
//! The context bar's words and the status text are labels read on their own; a tile is a
//! group named by what it says ("design.fig, 1.2 of 4.8 MB"), its progress bar named by the
//! caller ("Uploading design.fig"); the read-only strip is text, not a Tab stop. The tool row
//! is a plain row of Tab stops (docs/04 §11.2 lists the composer's tools as buttons; the kit's
//! `Toolbar` is the floating one with its own frame).

mod context_bar;
mod drop;
mod frame;
mod preview;
mod read_only;
mod status;
mod tile;
mod tools;

pub use context_bar::{ContextBar, ContextKind, context_bar};
pub use drop::{Dropping, file_drop};
pub use frame::{Composer, composer};
pub use read_only::{ReadOnlyStrip, read_only_strip};
pub use status::{ComposerStatus, StatusKind, composer_status};
pub use tile::{UploadTile, upload_tile};
pub use tools::{ComposerTools, composer_tools, save_button};

use gpui::{App, ElementId, FocusHandle, SharedString, Window};

/// `id`'s child named `name`: one id per part.
fn part_id(id: &ElementId, name: impl Into<SharedString>) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into())
}

/// A Tab stop kept across frames for the part `id` (its `x`, its link): the part's own, so a
/// caller never hands the kit focus handles for the pieces it draws.
fn tab_stop(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(part_id(id, "focus"), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone()
}
