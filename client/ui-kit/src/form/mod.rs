//! Forms (docs/04 §9.3 *Text entry*, §9.4 *Setting row*, §5 *Label columns and forms*).
//!
//! - [`TextField`]: the editor ([`TextEditor`](crate::TextEditor)) with what sits at its end, a
//!   clear button or a secret's show toggle; search fields; read-only fields.
//! - [`CopyField`]: a read-only field and its Copy button.
//! - [`FormField`]: a label, a control, a hint and the error line, above the control or in a
//!   label column.
//! - [`Rules`]: the checklist of rules a value must meet, ticking as people type.
//! - [`SettingRow`]: a setting's name, a line about it and its control.
//! - [`FieldTrigger`]: a button drawn as a field, which opens the real one.
//! - [`Debounce`]: the pause (`delay-search`) before a field that asks the server sends.
//!
//! The text field's own parts (read-only, the leading icon, a unit, the hint and the error in
//! its description, a secret shown in clear) are the editor's, in `text_editor/field.rs`.

mod copy_field;
mod debounce;
mod field;
pub(crate) mod lines;
mod preview;
mod rules;
mod setting_row;
mod text_field;
mod trigger;

pub use copy_field::CopyField;
pub use debounce::Debounce;
pub use field::{FieldLayout, FormField, form_field};
pub use rules::{Rules, rules};
pub use setting_row::{SettingRow, setting_row};
pub use text_field::{TextField, Trailing};
pub use trigger::{FieldTrigger, TriggerPlace, field_trigger};
