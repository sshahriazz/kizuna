//! Choices (docs/04 §9.2, §10.3): checkboxes, radio groups, switches, segmented controls and
//! tabs. The kit knows nothing of what is chosen: each takes its value and a callback, and the
//! caller keeps the value. Only the motion is the kit's, kept beside the control by its id.
//!
//! - **Checkbox** ([`checkbox`]): a `size-check` box (`radius-xs`, a `line-control` edge in
//!   `border-control`, `bg-sunken`) and its `body` label `space-2` after it; checked or mixed,
//!   `accent-solid` with `check` or `minus` in `text-on-accent`. The whole row is the target and
//!   is heard as one checkbox; hover, pressed and the ring show on the box.
//! - **Radio group** ([`radio_group`]): circles that hold a `size-dot` dot when chosen, in a
//!   column (`space-2` apart) or a row (`space-4`), under the group's `small` label. One Tab
//!   stop: the arrows move and choose, wrapping.
//! - **Switch** ([`switch`]): a 36 × 22 track and a 16 px knob 3 px inside it; on, the track is
//!   `accent-solid` and the knob `text-on-accent`. Only for a setting that applies at once.
//! - **Segmented control** ([`segmented`]): equal options on a `bg-control` track, the chosen
//!   one on a raised `bg-raised` plate. A radio group to assistive technology.
//! - **Tabs** ([`tabs`]): a `size-tab` bar over a `border-subtle` rule; the selected tab's
//!   `line-selected` bar in `accent-solid`. One Tab stop; ← → move and select.
//!
//! **Motion** (§7.3 rows 42–44), all caller-owned samplers kept by the control's id, so
//! nothing moves on first appearance and a second change while one runs turns it back from
//! where it is (§7.1 rule 6):
//! - the check mark grows in and fades out ([`IconMoment`](crate::icon::IconMoment), a leaf
//!   view), and a radio's dot grows like it (its own leaf view, `dot.rs`);
//! - the switch's knob slides on `spring-snug` while the track's colour changes over
//!   `duration-small`;
//! - the segmented plate and the tab bar move to the new choice on `spring-snug`, in units of
//!   options, so an identity, density or text-size change (which resizes them) never animates.
//!
//! Under reduce motion every one of them is at its end at once.

mod checkbox;
pub(crate) mod dot;
mod glide;
mod preview;
mod preview_options;
mod radio;
mod rove;
mod segmented;
mod style;
mod switch;
mod tabs;

use gpui::{App, Window};

pub use checkbox::{Checkbox, checkbox};
/// A checkbox's box, its mark and its looks, for boxes drawn elsewhere: the permission
/// matrix's cells (K21).
pub(crate) use checkbox::{choice_box, live_mark};
pub use radio::{Radio, RadioGroup, radio, radio_group};
pub use segmented::{Segment, SegmentedControl, segment, segmented};
pub(crate) use style::mark_in_cell;
pub use switch::{Switch, switch};
pub use tabs::{Tab, Tabs, tab, tabs};

use crate::traits::ToggleState;

/// Hears a toggle's next value (a press: off and mixed turn on, on turns off).
pub type OnToggle = Box<dyn Fn(ToggleState, &mut Window, &mut App)>;

/// Hears which option of a set was chosen, by its index.
pub type OnChoose = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;
