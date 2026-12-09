//! What component code and screens need, in one import: `use kizuna_ui_kit::prelude::*;`.
//!
//! The shared traits and their types, the theme as `cx.theme()`, and the GPUI items every
//! component touches. Nothing that names an identity or the raw tokens (screens read the
//! resolved theme only), and none of GPUI's raw-value helpers (`px`, `rems`, `rgb`, `hsla`):
//! sizes, colours and durations come from the theme (kit rule 1). `gpui::Size` is left out,
//! so [`Size`] is the kit's one size. The press core isn't here either: a screen never spells
//! a state (docs/04 §10), so only kit components use `crate::press`.

pub use gpui::prelude::*;
pub use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, Hsla, Pixels, Role, SharedString,
    Stateful, Window, div,
};

pub use crate::theme::{ActiveTheme, Elevation, Theme, Tone};
pub use crate::traits::{
    Clickable, Disableable, Selectable, Sizable, Size, ToggleState, Toggleable,
};
pub use crate::typography::{TypeStyle, TypographyExt};
