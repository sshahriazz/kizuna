//! The editor's registry entry: every kind of field and its states, for the Gallery.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window,
    div,
};
use kizuna_rich_text::{Clip, Mention};

use super::{TextEditor, menus};
use crate::registry::{self, Component, Scope};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The rich editor's sample: every block and format the editor draws.
const SAMPLE: &str = ", the editor ships **today** with _italics_, ~~old plans~~, `inline code` \
and [a link](https://kizuna.app).\n\
- Lists nest\n  - a level deeper\n1. Numbers count\n2. per level\n\
> A quote, inset with its bar.\n\
```\nfn main() {}\n```";

type Make = fn(&mut Context<TextEditor>) -> TextEditor;

/// Each field shown, by its caption.
const SHOWN: [(&str, Make); 7] = [
    ("Single line, empty", |cx| {
        TextEditor::single_line("Search", cx).placeholder("Search messages")
    }),
    ("Single line, with text", |cx| {
        let mut field = TextEditor::single_line("Display name", cx);
        field.editor.insert_text("Aiko Tanaka");
        field
    }),
    ("Error", |cx| {
        let mut field = TextEditor::single_line("Username", cx);
        field.editor.insert_text("aiko tanaka");
        field.error = Some("Usernames have no spaces.".into());
        field
    }),
    ("Disabled", |cx| {
        let mut field = TextEditor::single_line("Workspace URL", cx).disabled(true);
        field.editor.insert_text("kizuna.app/design");
        field
    }),
    ("Secret", |cx| {
        let mut field = TextEditor::secret("Token", cx);
        field.editor.insert_text("4071-2208");
        field
    }),
    ("Multi-line", |cx| {
        TextEditor::multi_line("Description", cx).placeholder("What is this channel about?")
    }),
    ("Rich text", |cx| {
        let mut field = TextEditor::rich("Message", cx)
            .placeholder("Message #design")
            .mentions(menus::SamplePeople);
        field.editor.insert_text("Thanks ");
        field
            .editor
            .insert_mention(&Mention::user("aiko", "Aiko Tanaka"));
        field.editor.paste_clip(&Clip::text(SAMPLE), false);
        field
    }),
];

impl Component for TextEditor {
    const NAME: &'static str = "Text editor";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "The one view for typing: single-line, secret, \
        multi-line and rich-text fields, with selection, input methods, the clipboard and the \
        editor's shortcuts, its context menu, `/` and `@` lists, selection toolbar and link \
        dialog. The composer and every text field are built on it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let fields = SHOWN.iter().map(|&(caption, make)| {
            let field: Entity<TextEditor> =
                window.use_keyed_state(caption, cx, move |_, cx| make(cx));
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s1_5)
                .child(
                    div()
                        .type_style(&theme.text.caption)
                        .text_color(theme.colors.text_muted)
                        .child(caption),
                )
                .child(field)
        });
        let fields: Vec<_> = fields.collect();
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .w_full()
            .max_w(theme.layout.content_max)
            .children(fields)
            .into_any_element()
    }
}
