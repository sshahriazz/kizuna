//! The view: the field's box (docs/04 §9.3, *Text field*) through the press core, the keys
//! bound to the model, the pointer, and the element that draws the text.

use std::sync::Arc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder,
};
use kizuna_rich_text::{Block, Editor, Mark, Unit};

use super::actions as act;
use super::element::EditorElement;
use super::{CONTEXT, TextEditor, a11y};
use crate::press::{Layers, Paint, Press};
use crate::traits::Disableable as _;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A field's layers (§10.3, *Text fields*): sunken with a control edge; an error turns the
/// edge `danger-solid`; no hover and no pressed state; disabled keeps the fill with a subtle
/// edge.
fn layers(theme: &Theme, invalid: bool) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_sunken)
            .edge(c.border_control)
            .content(c.text_primary),
        value: if invalid {
            Paint::CLEAR.edge(c.danger_solid)
        } else {
            Paint::CLEAR
        },
        hover: Paint::CLEAR,
        pressed: Paint::CLEAR,
        disabled: Paint::CLEAR.edge(c.border_subtle).content(c.text_disabled),
    }
}

impl Render for TextEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let config = self.editor.config();
        let (disabled, invalid) = (self.disabled, self.error.is_some());
        crate::focus::name_with(&self.focus, || format!("field:{}", self.label), cx);
        let text = self.accessible_text();
        let label = self.label.clone();
        let el = div()
            .id("text-editor")
            .debug_selector(move || format!("field:{label}"))
            .key_context(CONTEXT)
            .role(self.role())
            .aria_label(self.label.clone())
            .when_some(self.error.clone(), |d, error| d.aria_description(error))
            .aria_value(SharedString::from(self.accessible_value()))
            .when(!self.placeholder.is_empty(), |d| {
                d.aria_placeholder(self.placeholder.clone())
            })
            .relative()
            .w_full()
            .px(theme.space.s3)
            // The rich editor's text starts after the block handle's gutter (K8b draws it).
            .when(config.rich, |d| d.pl(theme.space.s6))
            .when(config.multiline, |d| d.py(theme.space.s2))
            .when(!config.multiline, |d| {
                d.h(theme.size.control).flex().flex_col().justify_center()
            })
            .when(!self.frameless, |d| {
                d.rounded(theme.radius.sm).border(theme.line.control)
            })
            .type_style(&theme.text.body)
            .child(EditorElement::new(cx.entity()));
        // A disabled field still scrolls, so all of its text stays readable.
        let el = if disabled {
            el.on_scroll(cx.listener(Self::wheel))
        } else {
            self.listen(el, cx)
        };
        let layers = layers(&theme, invalid);
        Press::default()
            .focusable(&self.focus)
            .disabled(disabled)
            .a11y_children(move |b| a11y::children(b, text, invalid))
            .wire_field(el, (!self.frameless).then_some(&layers), window, cx)
    }
}

type Field = gpui::Stateful<gpui::Div>;

impl TextEditor {
    /// The keys and the pointer, on an enabled field.
    fn listen(&self, el: Field, cx: &mut Context<Self>) -> Field {
        let el = Self::caret_keys(el, cx);
        let el = Self::editing_keys(el, cx);
        Self::format_keys(el, cx)
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
    }

    /// Moving the caret and extending the selection.
    fn caret_keys(el: Field, cx: &mut Context<Self>) -> Field {
        el.on_action(cx.listener(|t, _: &act::MoveLeft, w, cx| {
            t.step(Unit::Grapheme, false, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::MoveRight, w, cx| {
            t.step(Unit::Grapheme, true, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::SelectLeft, w, cx| {
            t.step(Unit::Grapheme, false, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::SelectRight, w, cx| {
            t.step(Unit::Grapheme, true, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::WordLeft, w, cx| {
            t.step(Unit::Word, false, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::WordRight, w, cx| {
            t.step(Unit::Word, true, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::SelectWordLeft, w, cx| {
            t.step(Unit::Word, false, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::SelectWordRight, w, cx| {
            t.step(Unit::Word, true, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::DocStart, w, cx| {
            t.step(Unit::Document, false, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::DocEnd, w, cx| {
            t.step(Unit::Document, true, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::SelectDocStart, w, cx| {
            t.step(Unit::Document, false, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::SelectDocEnd, w, cx| {
            t.step(Unit::Document, true, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::LineStart, w, cx| t.row_edge(false, false, w, cx)))
        .on_action(cx.listener(|t, _: &act::LineEnd, w, cx| t.row_edge(true, false, w, cx)))
        .on_action(cx.listener(|t, _: &act::SelectLineStart, w, cx| t.row_edge(false, true, w, cx)))
        .on_action(cx.listener(|t, _: &act::SelectLineEnd, w, cx| t.row_edge(true, true, w, cx)))
        .on_action(cx.listener(|t, _: &act::MoveUp, w, cx| t.vertical(false, false, w, cx)))
        .on_action(cx.listener(|t, _: &act::MoveDown, w, cx| t.vertical(true, false, w, cx)))
        .on_action(cx.listener(|t, _: &act::SelectUp, w, cx| t.vertical(false, true, w, cx)))
        .on_action(cx.listener(|t, _: &act::SelectDown, w, cx| t.vertical(true, true, w, cx)))
        .on_action(cx.listener(|t, _: &act::SelectAll, w, cx| t.format(w, cx, Editor::select_all)))
    }

    /// Deleting, new lines, nesting, the clipboard and undo.
    fn editing_keys(el: Field, cx: &mut Context<Self>) -> Field {
        el.on_action(cx.listener(|t, _: &act::Backspace, w, cx| {
            t.delete(Unit::Grapheme, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::Delete, w, cx| {
            t.delete(Unit::Grapheme, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::DeleteWordLeft, w, cx| {
            t.delete(Unit::Word, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::DeleteWordRight, w, cx| {
            t.delete(Unit::Word, true, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::DeleteToLineStart, w, cx| {
            t.delete(Unit::Line, false, w, cx);
        }))
        .on_action(cx.listener(|t, _: &act::Newline, w, cx| t.enter(false, w, cx)))
        .on_action(cx.listener(|t, _: &act::SoftNewline, w, cx| t.enter(true, w, cx)))
        .on_action(cx.listener(|t, _: &act::Indent, w, cx| t.indent(true, w, cx)))
        .on_action(cx.listener(|t, _: &act::Outdent, w, cx| t.indent(false, w, cx)))
        .on_action(cx.listener(|t, _: &act::Copy, _, cx| t.copy(cx)))
        .on_action(cx.listener(|t, _: &act::Cut, w, cx| t.cut(w, cx)))
        .on_action(cx.listener(|t, _: &act::Paste, w, cx| t.paste(false, w, cx)))
        .on_action(cx.listener(|t, _: &act::PastePlain, w, cx| t.paste(true, w, cx)))
        .on_action(cx.listener(|t, _: &act::Undo, w, cx| {
            t.format(w, cx, |e| {
                e.undo();
            });
        }))
        .on_action(cx.listener(|t, _: &act::Redo, w, cx| {
            t.format(w, cx, |e| {
                e.redo();
            });
        }))
    }

    /// Formats, block types and whole-block moves (rich editors; the model ignores them in a
    /// plain field).
    fn format_keys(el: Field, cx: &mut Context<Self>) -> Field {
        let mark = |mark: Mark| {
            move |t: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
                t.format(w, cx, |e| e.toggle_mark(mark));
            }
        };
        let block = |block: fn() -> Block| {
            move |t: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
                t.format(w, cx, |e| e.toggle_block(&block()));
            }
        };
        let (bold, italic, strike, code, spoiler) = (
            mark(Mark::Bold),
            mark(Mark::Italic),
            mark(Mark::Strike),
            mark(Mark::Code),
            mark(Mark::Spoiler),
        );
        let (bullet, numbered, quote, code_block) = (
            block(Block::bullet),
            block(Block::ordered),
            block(|| Block::Quote),
            block(Block::code),
        );
        el.on_action(cx.listener(move |t, _: &act::Bold, w, cx| bold(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::Italic, w, cx| italic(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::Strikethrough, w, cx| strike(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::InlineCode, w, cx| code(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::Spoiler, w, cx| spoiler(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::BulletList, w, cx| bullet(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::NumberedList, w, cx| numbered(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::Quote, w, cx| quote(t, w, cx)))
            .on_action(cx.listener(move |t, _: &act::CodeBlock, w, cx| code_block(t, w, cx)))
            .on_action(cx.listener(|t, _: &act::MentionSomeone, w, cx| t.mention_someone(w, cx)))
            .on_action(cx.listener(|t, _: &act::MoveBlockUp, w, cx| {
                t.format(w, cx, |e| {
                    e.move_blocks(false);
                });
            }))
            .on_action(cx.listener(|t, _: &act::MoveBlockDown, w, cx| {
                t.format(w, cx, |e| {
                    e.move_blocks(true);
                });
            }))
            .on_action(cx.listener(|t, _: &act::DuplicateBlock, w, cx| {
                t.format(w, cx, Editor::duplicate_blocks);
            }))
    }
}
