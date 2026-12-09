//! Markdown in and out: pasting markdown text (from an editor, GitHub, a
//! README) gives formatted text, and "copy as markdown" writes it back.
//!
//! Parsing uses pulldown-cmark (CommonMark + strikethrough), with chat
//! conventions on top: every line break is a new line (as in Slack and
//! Discord), `||spoiler||` is a spoiler, headings become bold lines.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::fragment::{Fragment, Inline, Line};
use crate::schema::{Block, ListKind, MAX_INDENT, Marks, safe_url};

/// Reads markdown into a fragment.
#[must_use]
pub fn import(markdown: &str) -> Fragment {
    let mut r = Reader::default();
    let parser = Parser::new_ext(
        markdown,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    );
    for event in parser {
        r.event(event);
    }
    r.flush();
    Fragment { lines: r.lines }.trimmed()
}

#[derive(Default)]
struct Reader {
    lines: Vec<Line>,
    line: Line,
    dirty: bool,
    marks: Marks,
    /// Open inline formats, to undo them at their end tags.
    stack: Vec<Marks>,
    lists: Vec<ListKind>,
    quote: usize,
    code: Option<String>,
    spoiler: bool,
}

impl Reader {
    fn block(&self) -> Block {
        if let Some(lang) = &self.code {
            return Block::Code { lang: lang.clone() };
        }
        if let Some(kind) = self.lists.last() {
            let depth = u8::try_from(self.lists.len() - 1).unwrap_or(u8::MAX);
            return Block::List {
                kind: *kind,
                indent: depth.min(MAX_INDENT),
            };
        }
        if self.quote > 0 {
            return Block::Quote;
        }
        Block::Paragraph
    }

    fn flush(&mut self) {
        if self.dirty {
            let mut line = std::mem::take(&mut self.line);
            line.block = self.block();
            self.lines.push(line);
        }
        self.line = Line::default();
        self.dirty = false;
    }

    fn push(&mut self, f: impl FnOnce(&mut Marks)) {
        self.stack.push(self.marks.clone());
        f(&mut self.marks);
    }

    fn pop(&mut self) {
        if let Some(m) = self.stack.pop() {
            self.marks = m;
        }
    }

    /// Text with `||spoiler||` markers turned into the spoiler mark.
    fn text(&mut self, text: &str) {
        if self.code.is_some() {
            let mut first = true;
            for part in text.split('\n') {
                if !first {
                    // Keep blank lines inside code.
                    self.dirty = true;
                    self.flush();
                }
                first = false;
                if !part.is_empty() {
                    self.line.push_text(part, &Marks::default());
                    self.dirty = true;
                }
            }
            return;
        }
        let mut parts = text.split("||").peekable();
        while let Some(part) = parts.next() {
            if !part.is_empty() {
                let marks = Marks {
                    spoiler: self.marks.spoiler || self.spoiler,
                    ..self.marks.clone()
                };
                self.line.push_text(part, &marks);
                self.dirty = true;
            }
            if parts.peek().is_some() {
                self.spoiler = !self.spoiler;
            }
        }
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph | Tag::Heading { .. } | Tag::Item => {
                    self.flush();
                    if matches!(tag, Tag::Heading { .. }) {
                        self.push(|m| m.bold = true);
                    }
                }
                Tag::BlockQuote(_) => {
                    self.flush();
                    self.quote += 1;
                }
                Tag::CodeBlock(kind) => {
                    self.flush();
                    let lang = match kind {
                        CodeBlockKind::Fenced(info) => info
                            .split_whitespace()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .take(32)
                            .collect(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    self.code = Some(lang);
                }
                Tag::List(start) => {
                    self.flush();
                    self.lists.push(if start.is_some() {
                        ListKind::Ordered
                    } else {
                        ListKind::Bullet
                    });
                }
                Tag::Emphasis => self.push(|m| m.italic = true),
                Tag::Strong => self.push(|m| m.bold = true),
                Tag::Strikethrough => self.push(|m| m.strike = true),
                Tag::Link { dest_url, .. } => {
                    let url = safe_url(&dest_url);
                    self.push(|m| m.link = url);
                }
                _ => {}
            },
            Event::End(end) => match end {
                TagEnd::Paragraph | TagEnd::Item => {
                    self.flush();
                    self.spoiler = false;
                }
                TagEnd::Heading(_) => {
                    self.pop();
                    self.flush();
                }
                TagEnd::BlockQuote(_) => {
                    self.flush();
                    self.quote = self.quote.saturating_sub(1);
                }
                TagEnd::CodeBlock => {
                    // A fenced block's text ends with a newline: no empty last line.
                    if !self.dirty && self.lines.last().is_some_and(Line::is_empty) {
                        self.lines.pop();
                    }
                    self.flush();
                    self.code = None;
                }
                TagEnd::List(_) => {
                    self.flush();
                    self.lists.pop();
                }
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                    self.pop();
                }
                _ => {}
            },
            Event::Text(text) => self.text(&text),
            Event::Code(code) => {
                let marks = Marks {
                    code: true,
                    ..self.marks.clone()
                };
                self.line.push_text(&code, &marks);
                self.dirty = true;
            }
            Event::SoftBreak | Event::HardBreak => {
                self.dirty = true;
                self.flush();
            }
            Event::Html(html) | Event::InlineHtml(html) => self.text(&html),
            _ => {}
        }
    }
}

/// True when plain text looks like markdown worth converting on paste.
#[must_use]
pub fn looks_like_markdown(text: &str) -> bool {
    let block = text.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("> ")
            || t.starts_with("```")
            || t.starts_with("# ")
            || t.starts_with("## ")
            || t.split_once(". ").is_some_and(|(n, _)| {
                !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit())
            })
    });
    let inline = ["**", "~~", "||", "](http", "`"]
        .iter()
        .any(|m| text.matches(m).count() >= if *m == "](http" { 1 } else { 2 });
    block || inline
}

// ── export ──────────────────────────────────────────────────────────────────

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '*' | '_' | '~' | '`' | '[' | ']' | '|' | '<' | '>'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
}

fn inline_md(line: &Line, out: &mut String) {
    for inline in &line.inlines {
        match inline {
            Inline::Mention(m) => out.push_str(&m.display()),
            Inline::Text { text, marks } => {
                let mut body = String::new();
                if marks.code {
                    let fence = if text.contains('`') { "``" } else { "`" };
                    let pad = if text.starts_with('`') || text.ends_with('`') {
                        " "
                    } else {
                        ""
                    };
                    body = format!("{fence}{pad}{text}{pad}{fence}");
                } else {
                    escape(text, &mut body);
                }
                for (on, wrap) in [
                    (marks.strike, "~~"),
                    (marks.italic, "_"),
                    (marks.bold, "**"),
                    (marks.spoiler, "||"),
                ] {
                    if on {
                        body = format!("{wrap}{body}{wrap}");
                    }
                }
                if let Some(url) = &marks.link {
                    body = format!("[{body}]({url})");
                }
                out.push_str(&body);
            }
        }
    }
}

/// Writes a fragment as markdown ("copy as markdown").
#[must_use]
pub fn export(fragment: &Fragment) -> String {
    let mut out = String::new();
    let mut prev: Option<&Block> = None;
    // Running numbers of ordered lists, per indent level.
    let mut numbers = [0_u32; MAX_INDENT as usize + 1];
    for line in &fragment.lines {
        let block = &line.block;
        let was_code = prev.is_some_and(Block::is_code);
        if was_code && !block.is_code() {
            out.push_str("```\n");
        }
        // A paragraph after a list or quote needs a blank line, or markdown
        // would continue the list or quote.
        if block == &Block::Paragraph
            && prev.is_some_and(|p| matches!(p, Block::List { .. } | Block::Quote))
        {
            out.push('\n');
        }
        match block {
            Block::Paragraph => inline_md(line, &mut out),
            Block::Quote => {
                out.push_str("> ");
                inline_md(line, &mut out);
            }
            Block::List { kind, indent } => {
                // A hand-built indent past MAX_INDENT is the deepest level
                // (the document stores it clamped too; it used to panic here).
                let i = usize::from((*indent).min(MAX_INDENT));
                for n in numbers.iter_mut().skip(i + 1) {
                    *n = 0;
                }
                out.push_str(&"   ".repeat(i));
                match kind {
                    ListKind::Bullet => out.push_str("- "),
                    ListKind::Ordered => {
                        if let Some(n) = numbers.get_mut(i) {
                            *n += 1;
                            out.push_str(&format!("{n}. "));
                        }
                    }
                }
                inline_md(line, &mut out);
            }
            Block::Code { lang } => {
                if !was_code {
                    out.push_str("```");
                    out.push_str(lang);
                    out.push('\n');
                }
                out.push_str(&line.plain_text());
            }
        }
        if !matches!(block, Block::List { .. }) {
            numbers = [0; MAX_INDENT as usize + 1];
        }
        out.push('\n');
        prev = Some(block);
    }
    if prev.is_some_and(Block::is_code) {
        out.push_str("```\n");
    }
    out.trim_end_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Config, Editor};
    use crate::schema::Mark;

    fn pasted(md: &str) -> String {
        let mut e = Editor::new(Config::RICH);
        e.paste(&import(md));
        e.debug_text()
    }

    #[test]
    fn markdown_formatting_arrives_formatted() {
        assert_eq!(
            pasted("Hello **bold** _it_ ~~old~~ `x()` ||boo||\nnext line"),
            "Hello **bold** _it_ ~~old~~ `x()` ||boo||\nnext line\n"
        );
        assert_eq!(
            pasted("- a\n  - b\n- c\n\n1. one\n2. two\n\n> quote\n\n# Title"),
            "- a\n  - b\n- c\n1. one\n1. two\n> quote\n**Title**\n"
        );
        assert_eq!(
            pasted("```rust\nfn main() {\n\n}\n```"),
            "    fn main() {\n    \n    }\n"
        );
    }

    #[test]
    fn unsafe_links_lose_their_target() {
        let f = import("[ok](https://kizuna.app) [bad](javascript:alert(1))");
        let links: Vec<_> = f.lines[0]
            .inlines
            .iter()
            .filter_map(|i| match i {
                Inline::Text { marks, .. } => marks.link.clone(),
                Inline::Mention(_) => None,
            })
            .collect();
        assert_eq!(links, ["https://kizuna.app"]);
    }

    #[test]
    fn plain_text_is_not_mistaken_for_markdown() {
        assert!(!looks_like_markdown("Meeting at 3. Bring snacks"));
        assert!(!looks_like_markdown("2 * 3 = 6"));
        assert!(looks_like_markdown("- milk\n- eggs"));
        assert!(looks_like_markdown("see **this**"));
        assert!(looks_like_markdown("[docs](https://kizuna.app)"));
    }

    #[test]
    fn an_indent_past_the_deepest_level_exports_at_it() {
        // A hand-built fragment (the document never stores one): this panicked.
        let item = |indent: u8, text: &str| {
            let mut line = Line::new(Block::List {
                kind: ListKind::Ordered,
                indent,
            });
            line.push_text(text, &Marks::default());
            line
        };
        let f = Fragment {
            lines: vec![item(0, "a"), item(7, "b"), item(8, "c"), item(2, "d")],
        };
        assert_eq!(export(&f), "1. a\n      1. b\n      2. c\n      3. d");
    }

    #[test]
    fn export_then_import_gives_the_same_document() {
        let mut e = Editor::new(Config::RICH);
        for c in "Some **bold** and _it_ with `a*b` and ~~x~~".chars() {
            e.insert_text(&c.to_string());
        }
        e.newline();
        for c in "- one".chars() {
            e.insert_text(&c.to_string());
        }
        e.newline();
        e.indent(true);
        for c in "two [x] 1*2".chars() {
            e.insert_text(&c.to_string());
        }
        e.newline();
        e.newline();
        e.newline();
        for c in "1. first".chars() {
            e.insert_text(&c.to_string());
        }
        e.newline();
        for c in "second".chars() {
            e.insert_text(&c.to_string());
        }
        e.newline();
        e.newline();
        for c in "```".chars() {
            e.insert_text(&c.to_string());
        }
        for c in "let x = a * b;".chars() {
            e.insert_text(&c.to_string());
        }
        e.newline();
        e.newline();
        for c in "end".chars() {
            e.insert_text(&c.to_string());
        }
        e.select(0, 4);
        e.toggle_mark(Mark::Spoiler);
        let original = e.to_fragment();
        let md = export(&original);
        assert_eq!(import(&md), original, "\n{md}");
    }
}
