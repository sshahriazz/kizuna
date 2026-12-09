//! A form fixture: three single-line fields in a window that moves focus with Tab
//! (`focus::window_keys`), the last two inside a modal (`focus::modal_keys`) when asked.

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div,
};
use kizuna_ui_kit::TextEditor;
use kizuna_ui_kit::focus::{modal_keys, window_keys};
use kizuna_ui_kit::theme::Preferences;

pub struct Form {
    pub fields: [Entity<TextEditor>; 3],
    /// The modal's container, around the last two fields.
    modal: Option<FocusHandle>,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let [first, second, third] = self.fields.clone();
        let inner = div().flex().flex_col().child(second).child(third);
        let inner = match &self.modal {
            Some(container) => modal_keys(inner, container),
            None => inner,
        };
        window_keys(
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(first)
                .child(inner),
        )
    }
}

/// Opens the form, the last two fields in a modal if `modal`, with the first field focused.
pub fn open_form(
    cx: &mut TestAppContext,
    modal: bool,
) -> ([Entity<TextEditor>; 3], &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (form, cx) = cx.add_window_view(|_, cx| Form {
        fields: ["One", "Two", "Three"]
            .map(|label| cx.new(|cx| TextEditor::single_line(label, cx))),
        modal: modal.then(|| cx.focus_handle()),
    });
    let fields = form.read_with(cx, |f, _| f.fields.clone());
    super::focus(&fields[0], cx);
    (fields, cx)
}

/// Which field has focus, by index.
pub fn focused_field(
    fields: &[Entity<TextEditor>; 3],
    cx: &mut VisualTestContext,
) -> Option<usize> {
    fields.iter().position(|field| super::focused(field, cx))
}
