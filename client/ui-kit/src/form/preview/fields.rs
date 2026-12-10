//! The text field, copy field and form field pages: every kind and state, live (the Gallery's
//! switches redraw them in each identity, theme and density).

use std::sync::Arc;

use gpui::{AnyElement, App, Context, Entity, SharedString, Window};

use super::{captioned, page};
use crate::ActiveTheme as _;
use crate::TextEditor;
use crate::button::button;
use crate::form::{CopyField, FieldLayout, FormField, TextField, Trailing, form_field};
use crate::registry::{Component, Scope, Status};
use crate::traits::{Sizable as _, Size};

/// `field` holding `text`.
fn typed(field: TextField, text: &str, cx: &mut Context<TextField>) -> TextField {
    field.editor().update(cx, |e, cx| {
        e.update_editor(cx, |m| m.insert_text(text));
    });
    field
}

/// A text field with `trailing`, around the editor `make` builds.
fn with(
    trailing: Trailing,
    cx: &mut Context<TextField>,
    make: impl FnOnce(&mut Context<TextEditor>) -> TextEditor,
) -> TextField {
    TextField::new(trailing, cx, make)
}

type Make = fn(&mut Context<TextField>) -> TextField;

/// The text field page's samples, by caption.
const FIELDS: [(&str, Make); 9] = [
    ("Search, empty", |cx| {
        TextField::search("Search messages", cx)
    }),
    ("Search, with text: the clear button", |cx| {
        let field = TextField::search("Search people", cx);
        typed(field, "Aiko", cx)
    }),
    ("Search, waiting on the server", |cx| {
        let mut field = typed(TextField::search("Search files", cx), "spacing audit", cx);
        field.set_searching(true, cx);
        field
    }),
    ("A unit", |cx| {
        let field = with(Trailing::None, cx, |cx| {
            TextEditor::single_line("Upload limit", cx).unit("MB")
        });
        typed(field, "25", cx)
    }),
    ("Secret, hidden", |cx| {
        typed(TextField::secret("Token", cx), "4071-2208", cx)
    }),
    ("Secret, shown", |cx| {
        let field = typed(TextField::secret("Recovery key", cx), "4071-2208", cx);
        field.editor().update(cx, |e, cx| e.set_revealed(true, cx));
        field
    }),
    ("Read-only", |cx| {
        let field = with(Trailing::None, cx, |cx| {
            TextEditor::single_line("Workspace ID", cx).read_only(true)
        });
        field.editor().update(cx, |e, cx| {
            e.update_editor(cx, |m| m.insert_text("kizuna-core"));
        });
        field
    }),
    ("Disabled: no clear button", |cx| {
        let field = with(Trailing::Clear, cx, |cx| {
            TextEditor::single_line("Channel name", cx).disabled(true)
        });
        field.editor().update(cx, |e, cx| {
            e.update_editor(cx, |m| m.insert_text("launch-plan"));
        });
        field
    }),
    ("Multi-line", |cx| {
        with(Trailing::None, cx, |cx| {
            TextEditor::multi_line("Topic", cx).placeholder("What is this channel about?")
        })
    }),
];

impl Component for TextField {
    const NAME: &'static str = "Text field";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A text field (docs/04 §9.3): the editor's sunken box \
        with a leading icon, a unit, a clear button or a secret's show toggle; search fields \
        that sway while waiting and clear with Esc; read-only and disabled fields.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let items: Vec<_> = FIELDS
            .iter()
            .map(|&(caption, make)| {
                let field: Entity<TextField> =
                    window.use_keyed_state(caption, cx, move |_, cx| make(cx));
                captioned(caption, field, &theme)
            })
            .collect();
        page(items, &theme)
    }
}

impl Component for CopyField {
    const NAME: &'static str = "Copy field";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Something to copy (docs/04 §9.3): a read-only field \
        and a Small secondary Copy button whose icon turns to a check once it has copied. \
        Codes are drawn in the code role.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let link = window.use_keyed_state("copy-field-link", cx, |_, cx| {
            CopyField::new("Invite link", "https://kizuna.app/join/kz-Q4mR", cx)
        });
        let code = window.use_keyed_state("copy-field-code", cx, |_, cx| {
            CopyField::code("Recovery code", "kz-Q4mR-77Xa", cx)
        });
        page(
            [
                captioned("A link", link, &theme),
                captioned("A code", code, &theme),
            ],
            &theme,
        )
    }
}

/// A text field kept across frames under `key`, its editor built by `make`.
fn kept(
    key: &'static str,
    window: &mut Window,
    cx: &mut App,
    make: fn(&mut Context<TextEditor>) -> TextEditor,
) -> Entity<TextField> {
    window.use_keyed_state(key, cx, move |_, cx| with(Trailing::None, cx, make))
}

impl Component for FormField {
    const NAME: &'static str = "Form field";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A label, a control, a hint and the error line \
        (docs/04 §9.3, §5): above the control in dialogs and compact windows, in the label \
        column on settings pages. A text field is named and described by them.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let name = kept("form-name", window, cx, |cx| {
            TextEditor::single_line("Display name", cx).hint("Shown next to your messages.")
        });
        let username = kept("form-username", window, cx, |cx| {
            let mut field = TextEditor::single_line("Username", cx).hint("3 to 20 characters.");
            field.update_editor(cx, |m| m.insert_text("aiko tanaka"));
            field.set_error(Some(error()), cx);
            field
        });
        let url = kept("form-url", window, cx, |cx| {
            let mut field = TextEditor::single_line("Workspace URL", cx)
                .disabled(true)
                .hint("Only the owner can change it.");
            field.update_editor(cx, |m| m.insert_text("kizuna.app/core"));
            field
        });
        let id = kept("form-id", window, cx, |cx| {
            let mut field = TextEditor::single_line("Workspace ID", cx).read_only(true);
            field.update_editor(cx, |m| m.insert_text("kizuna-core"));
            field
        });
        let retention = kept("form-retention", window, cx, |cx| {
            let mut field = TextEditor::single_line("Keep messages for", cx)
                .unit("days")
                .hint("Older messages are deleted for everyone.");
            field.update_editor(cx, |m| m.insert_text("365"));
            field
        });
        page(
            [
                captioned(
                    "Above, with a hint",
                    FormField::text("f-name", &name),
                    &theme,
                ),
                captioned("An error", FormField::text("f-user", &username), &theme),
                captioned("Disabled", FormField::text("f-url", &url), &theme),
                captioned("Read-only", FormField::text("f-id", &id), &theme),
                captioned(
                    "In the label column (above in compact windows)",
                    FormField::text("f-retention", &retention).layout(FieldLayout::Columns),
                    &theme,
                ),
                captioned(
                    "Another control: its hint is read on its own",
                    form_field("f-photo", "Profile photo")
                        .control(button("photo", "Profile photo").size(Size::Small))
                        .hint("PNG or JPEG, up to 5 MB.")
                        .error(Some("This file is over 5 MB. Try a smaller one.".into())),
                    &theme,
                ),
            ],
            &theme,
        )
    }
}

/// The username sample's error (§12: what happened, then what to do).
fn error() -> SharedString {
    "Usernames have no spaces. Try aiko.tanaka.".into()
}
