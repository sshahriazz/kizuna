//! What screen readers get (docs/04 §11.3): the field's role, name and value, one text run per
//! line (mentions read as `@label`, a secret as dots), and the selection inside those runs.
//! The runs are synthetic children, added through the press core, which owns that slot.

use gpui::{A11ySubtreeBuilder, Role, accesskit};

use super::TextEditor;
use super::sources::MASK;

/// The text a screen reader reads, one run per line, and the selection in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessibleText {
    /// Each line as read (a line break ends every line but the last).
    pub runs: Vec<String>,
    /// Where the selection starts, as `(line, character)`.
    pub anchor: (usize, usize),
    /// Where the selection ends (the caret), as `(line, character)`.
    pub focus: (usize, usize),
}

impl TextEditor {
    /// The field's role: a password, a multi-line or a one-line text input.
    pub(super) fn role(&self) -> Role {
        if self.secret {
            Role::PasswordInput
        } else if self.editor.config().multiline {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        }
    }

    /// The field's value as screen readers get it: its text, or a dot per character of a
    /// secret.
    pub(super) fn accessible_value(&self) -> String {
        let text = self.editor.plain_text();
        if self.masked() {
            MASK.repeat(text.chars().count())
        } else {
            text
        }
    }

    /// The text as screen readers read it, with the selection.
    #[must_use]
    pub fn accessible_text(&self) -> AccessibleText {
        let doc = self.editor.document();
        let text = doc.text();
        let lines = doc.lines();
        let slice = |range: std::ops::Range<usize>| text.get(range).unwrap_or_default();
        let position = |pos: usize| {
            let i = doc.line_at(pos);
            let mut chars = 0;
            for span in lines.get(i).map(|l| l.spans.as_slice()).unwrap_or_default() {
                if pos <= span.range.start {
                    break;
                }
                chars += match &span.mention {
                    Some(m) => m.display().chars().count(),
                    None => slice(span.range.start..pos.min(span.range.end))
                        .chars()
                        .count(),
                };
            }
            (i, chars)
        };
        let runs = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let mut s = String::new();
                for span in &line.spans {
                    match &span.mention {
                        Some(m) => s.push_str(&m.display()),
                        None if self.masked() => {
                            s.push_str(&MASK.repeat(slice(span.range.clone()).chars().count()));
                        }
                        None => s.push_str(slice(span.range.clone())),
                    }
                }
                if i + 1 < lines.len() {
                    s.push('\n');
                }
                s
            })
            .collect();
        let sel = self.editor.selection();
        AccessibleText {
            runs,
            anchor: position(sel.anchor),
            focus: position(sel.head),
        }
    }
}

/// Adds the runs and the selection as synthetic children of the field's node; `invalid`
/// flags a value with an error, `read_only` a value that can't be changed.
pub(super) fn children(
    builder: &mut A11ySubtreeBuilder,
    text: AccessibleText,
    invalid: bool,
    read_only: bool,
) {
    mark_invalid(builder.parent_node(), invalid);
    if read_only {
        builder.parent_node().set_read_only();
    }
    let ids: Vec<accesskit::NodeId> = text
        .runs
        .into_iter()
        .enumerate()
        .map(|(i, run)| {
            let id = builder.synthetic_node_id(i);
            builder.push_child(id, run_node(run));
            id
        })
        .collect();
    let at = |(line, character_index): (usize, usize)| {
        ids.get(line).map(|&node| accesskit::TextPosition {
            node,
            character_index,
        })
    };
    if let (Some(anchor), Some(focus)) = (at(text.anchor), at(text.focus)) {
        builder
            .parent_node()
            .set_text_selection(accesskit::TextSelection { anchor, focus });
    }
}

/// Flags a value with an error (`aria-invalid`), or clears the flag.
fn mark_invalid(node: &mut accesskit::Node, invalid: bool) {
    if invalid {
        node.set_invalid(accesskit::Invalid::True);
    } else {
        node.clear_invalid();
    }
}

/// One line as a text run: its text, and each character's length in bytes.
fn run_node(run: String) -> accesskit::Node {
    let mut node = accesskit::Node::new(Role::TextRun);
    node.set_character_lengths(
        run.chars()
            .map(|c| u8::try_from(c.len_utf8()).unwrap_or(4))
            .collect::<Vec<u8>>(),
    );
    node.set_value(run);
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_marks_the_value_invalid_and_runs_count_bytes() {
        let mut node = accesskit::Node::new(Role::TextInput);
        mark_invalid(&mut node, false);
        assert_eq!(node.invalid(), None, "no error, no flag");
        mark_invalid(&mut node, true);
        assert_eq!(node.invalid(), Some(accesskit::Invalid::True));
        mark_invalid(&mut node, false);
        assert_eq!(node.invalid(), None, "fixed, the flag goes");
        let run = run_node("aé🙂".to_owned());
        assert_eq!(run.value(), Some("aé🙂"));
        assert_eq!(run.character_lengths(), &[1u8, 2, 4][..]);
    }
}
