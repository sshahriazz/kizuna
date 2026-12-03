//! HTML on the clipboard: what browsers, Google Docs, Word, Notion, Slack and
//! GitHub put there when people copy formatted text, and what Kizuna writes
//! when people copy from it.
//!
//! Import parses with html5ever (the HTML5 parsing algorithm, so broken
//! markup is read as a browser would) and keeps only what the schema
//! supports: paragraphs, lists (nested up to 3), quotes, code blocks, bold,
//! italic, strikethrough, inline code, safe links and Kizuna mentions. Bold
//! and italic set through CSS (Google Docs, Word) count. Everything else
//! becomes plain text; scripts, styles and images are dropped.

use std::fmt::Write as _;

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

use crate::fragment::{Fragment, Inline, Line};
use crate::schema::{Block, ListKind, MAX_INDENT, Marks, Mention, MentionKind, safe_url};

/// Reads clipboard HTML into a fragment.
#[must_use]
pub fn import(html: &str) -> Fragment {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let mut w = Walker::default();
    w.node(&dom.document, &Marks::default());
    w.flush(false);
    collapse_blank_lines(Fragment { lines: w.lines }).trimmed()
}

#[derive(Default)]
struct Walker {
    lines: Vec<Line>,
    line: Line,
    /// Enclosing lists, outermost first.
    lists: Vec<ListKind>,
    quote: usize,
    /// Inside `<pre>` (or a code-styled block): the language, if given.
    pre: Option<String>,
    /// A language named by an enclosing element's class (GitHub puts
    /// `highlight-source-rust` on the `<div>` around the `<pre>`).
    lang_hint: Option<String>,
    /// The current line has text (or a mention).
    dirty: bool,
}

const SKIP: [&str; 12] = [
    "head", "script", "style", "meta", "title", "template", "noscript", "svg", "img", "video",
    "audio", "button",
];
const BLOCKS: [&str; 22] = [
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "ul",
    "ol",
    "blockquote",
    "pre",
    "section",
    "article",
    "header",
    "footer",
    "table",
    "tr",
    "dl",
    "dt",
    "dd",
];

impl Walker {
    fn block(&self) -> Block {
        if let Some(lang) = &self.pre {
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

    /// Ends the current line. `force` keeps an empty one (a `<br>`).
    fn flush(&mut self, force: bool) {
        if self.dirty || force {
            let mut line = std::mem::take(&mut self.line);
            trim_end(&mut line);
            line.block = self.block();
            self.lines.push(line);
        }
        self.line = Line::default();
        self.dirty = false;
    }

    fn text(&mut self, text: &str, marks: &Marks) {
        if self.pre.is_some() {
            let mut first = true;
            for part in text.split('\n') {
                if !first {
                    self.flush(true);
                }
                first = false;
                if !part.is_empty() {
                    self.line.push_text(part, &Marks::default());
                    self.dirty = true;
                }
            }
            return;
        }
        // HTML whitespace: runs collapse to one space; none at a line start.
        let mut out = String::with_capacity(text.len());
        let mut space = self.ends_with_space();
        for c in text.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                if !space {
                    out.push(' ');
                    space = true;
                }
            } else {
                out.push(if c == '\u{a0}' { ' ' } else { c });
                space = false;
            }
        }
        if out.trim().is_empty() && !self.dirty {
            return;
        }
        self.line.push_text(&out, marks);
        self.dirty = true;
    }

    fn ends_with_space(&self) -> bool {
        match self.line.inlines.last() {
            None => true,
            Some(Inline::Text { text, .. }) => text.ends_with(' '),
            Some(Inline::Mention(_)) => false,
        }
    }

    fn node(&mut self, handle: &Handle, marks: &Marks) {
        match &handle.data {
            NodeData::Text { contents } => {
                let text = contents.borrow().to_string();
                self.text(&text, marks);
            }
            NodeData::Document => self.children(handle, marks),
            NodeData::Element { name, attrs, .. } => {
                let tag = name.local.to_ascii_lowercase();
                let tag = tag.as_str();
                if SKIP.contains(&tag) {
                    return;
                }
                let attr = |key: &str| {
                    attrs
                        .borrow()
                        .iter()
                        .find(|a| str::eq_ignore_ascii_case(&a.name.local, key))
                        .map(|a| a.value.to_string())
                };
                if let Some(value) = attr("data-kizuna-mention")
                    && let Some(m) = mention_from(&value, handle)
                {
                    self.line.push_mention(m);
                    self.dirty = true;
                    return;
                }
                let mut m = marks.clone();
                inline_marks(tag, attr("style").as_deref(), &mut m);
                if tag == "a" {
                    m.link = attr("href").as_deref().and_then(safe_url);
                }
                if attr("data-kizuna-spoiler").is_some() {
                    m.spoiler = true;
                }
                match tag {
                    "br" => self.flush(true),
                    "hr" => self.flush(false),
                    "ul" | "ol" => {
                        self.flush(false);
                        self.lists.push(if tag == "ol" {
                            ListKind::Ordered
                        } else {
                            ListKind::Bullet
                        });
                        self.children(handle, &m);
                        self.flush(false);
                        self.lists.pop();
                    }
                    "blockquote" => {
                        self.flush(false);
                        self.quote += 1;
                        self.children(handle, &m);
                        self.flush(false);
                        self.quote -= 1;
                    }
                    "pre" => {
                        self.flush(false);
                        let lang = attr("lang")
                            .map(|l| language(&format!("lang-{l}")))
                            .filter(|l| !l.is_empty())
                            .or_else(|| {
                                attr("class")
                                    .map(|c| language(&c))
                                    .filter(|l| !l.is_empty())
                            })
                            .or_else(|| {
                                first_child_class(handle)
                                    .map(|c| language(&c))
                                    .filter(|l| !l.is_empty())
                            })
                            .or_else(|| self.lang_hint.clone())
                            .unwrap_or_default();
                        let outer = self.pre.replace(lang);
                        self.children(handle, &Marks::default());
                        self.flush(false);
                        self.pre = outer;
                    }
                    // Code editors (VS Code, JetBrains) copy a monospace,
                    // whitespace-preserving block of line `<div>`s.
                    _ if self.pre.is_none() && is_code_block_style(attr("style").as_deref()) => {
                        self.flush(false);
                        let outer = self.pre.replace(String::new());
                        self.children(handle, &Marks::default());
                        self.flush(false);
                        self.pre = outer;
                    }
                    "td" | "th" => {
                        if self.dirty {
                            self.line.push_text(" ", &Marks::default());
                        }
                        self.children(handle, &m);
                    }
                    "input" => {}
                    _ if BLOCKS.contains(&tag)
                        && let Some(hint) = attr("class")
                            .map(|c| language(&c))
                            .filter(|l| !l.is_empty()) =>
                    {
                        let outer = self.lang_hint.replace(hint);
                        self.flush(false);
                        self.children(handle, &m);
                        self.flush(false);
                        self.lang_hint = outer;
                    }
                    _ if BLOCKS.contains(&tag) => {
                        self.flush(false);
                        if tag.len() == 2 && tag.starts_with('h') {
                            // No headings in messages: keep them as bold lines.
                            m.bold = true;
                        }
                        self.children(handle, &m);
                        self.flush(false);
                    }
                    _ => self.children(handle, &m),
                }
            }
            _ => {}
        }
    }

    fn children(&mut self, handle: &Handle, marks: &Marks) {
        for child in handle.children.borrow().iter() {
            self.node(child, marks);
        }
    }
}

/// Bold, italic, strikethrough and code from the tag and its inline style.
fn inline_marks(tag: &str, style: Option<&str>, m: &mut Marks) {
    match tag {
        "b" | "strong" => m.bold = true,
        "i" | "em" | "cite" | "var" => m.italic = true,
        "s" | "strike" | "del" => m.strike = true,
        "code" | "kbd" | "samp" | "tt" => m.code = true,
        _ => {}
    }
    let Some(style) = style else {
        return;
    };
    for decl in style.split(';') {
        let Some((prop, value)) = decl.split_once(':') else {
            continue;
        };
        let prop = prop.trim().to_ascii_lowercase();
        let value = value.trim().to_ascii_lowercase();
        match prop.as_str() {
            "font-weight" => {
                let weight = match value.as_str() {
                    "bold" | "bolder" => 700,
                    "normal" | "lighter" => 400,
                    v => v.parse().unwrap_or(400),
                };
                // Google Docs wraps everything in <b style="font-weight:normal">.
                m.bold = weight >= 600;
            }
            "font-style" => m.italic = value.starts_with("italic") || value.starts_with("oblique"),
            "text-decoration" | "text-decoration-line" if value.contains("line-through") => {
                m.strike = true;
            }
            "font-family"
                if ["mono", "courier", "consolas", "menlo"]
                    .iter()
                    .any(|f| value.contains(f)) =>
            {
                m.code = true;
            }
            _ => {}
        }
    }
}

fn mention_from(value: &str, handle: &Handle) -> Option<Mention> {
    let (kind, id) = value.split_once(':')?;
    let kind = match kind {
        "user" => MentionKind::User,
        "channel" => MentionKind::Channel,
        _ => return None,
    };
    let text = text_content(handle);
    let label = text.trim().trim_start_matches(['@', '#']).to_owned();
    (!id.is_empty() && !label.is_empty()).then(|| Mention {
        kind,
        id: id.to_owned(),
        label,
    })
}

fn text_content(handle: &Handle) -> String {
    let mut out = String::new();
    if let NodeData::Text { contents } = &handle.data {
        out.push_str(&contents.borrow());
    }
    for child in handle.children.borrow().iter() {
        out.push_str(&text_content(child));
    }
    out
}

fn first_child_class(handle: &Handle) -> Option<String> {
    handle.children.borrow().iter().find_map(|c| match &c.data {
        NodeData::Element { attrs, .. } => attrs
            .borrow()
            .iter()
            .find(|a| &*a.name.local == "class")
            .map(|a| a.value.to_string()),
        _ => None,
    })
}

/// A block styled like code: a monospace font and preserved whitespace.
fn is_code_block_style(style: Option<&str>) -> bool {
    let Some(style) = style.map(str::to_ascii_lowercase) else {
        return false;
    };
    let pre = style.contains("white-space: pre") || style.contains("white-space:pre");
    let mono = ["monospace", "menlo", "consolas", "courier", "mono"]
        .iter()
        .any(|f| style.contains(f));
    pre && mono
}

/// `language-rust` / `lang-rust` / `highlight-source-rust` → `rust`.
fn language(class: &str) -> String {
    class
        .split_whitespace()
        .find_map(|c| {
            c.strip_prefix("language-")
                .or_else(|| c.strip_prefix("lang-"))
                .or_else(|| c.strip_prefix("highlight-source-"))
        })
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '-' | '_'))
        .take(32)
        .collect()
}

fn trim_end(line: &mut Line) {
    while let Some(Inline::Text { text, .. }) = line.inlines.last_mut() {
        let trimmed = text.trim_end().len();
        if trimmed == 0 {
            line.inlines.pop();
        } else {
            text.truncate(trimmed);
            break;
        }
    }
}

/// At most one empty line in a row (pasted pages are full of spacers).
fn collapse_blank_lines(fragment: Fragment) -> Fragment {
    let mut lines: Vec<Line> = Vec::with_capacity(fragment.lines.len());
    for line in fragment.lines {
        let blank = line.is_empty() && line.block == Block::Paragraph;
        let prev_blank = lines
            .last()
            .is_some_and(|l| l.is_empty() && l.block == Block::Paragraph);
        if blank && prev_blank {
            continue;
        }
        lines.push(line);
    }
    Fragment { lines }
}

// ── export ──────────────────────────────────────────────────────────────────

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

fn inline_html(line: &Line, out: &mut String) {
    for inline in &line.inlines {
        match inline {
            Inline::Text { text, marks } => {
                let mut open = String::new();
                let mut close = Vec::new();
                if let Some(url) = &marks.link {
                    open.push_str("<a href=\"");
                    escape(url, &mut open);
                    open.push_str("\">");
                    close.push("</a>");
                }
                for (on, tag, end) in [
                    (marks.bold, "<strong>", "</strong>"),
                    (marks.italic, "<em>", "</em>"),
                    (marks.strike, "<s>", "</s>"),
                    (marks.code, "<code>", "</code>"),
                    (marks.spoiler, "<span data-kizuna-spoiler>", "</span>"),
                ] {
                    if on {
                        open.push_str(tag);
                        close.push(end);
                    }
                }
                out.push_str(&open);
                escape(text, out);
                for end in close.iter().rev() {
                    out.push_str(end);
                }
            }
            Inline::Mention(m) => {
                let kind = match m.kind {
                    MentionKind::User => "user",
                    MentionKind::Channel => "channel",
                };
                out.push_str("<span data-kizuna-mention=\"");
                escape(&format!("{kind}:{}", m.id), out);
                out.push_str("\">");
                escape(&m.display(), out);
                out.push_str("</span>");
            }
        }
    }
}

/// Writes a fragment as HTML other apps understand (copy).
#[must_use]
pub fn export(fragment: &Fragment) -> String {
    let mut out = String::new();
    // Open lists as (kind, indent), innermost last.
    let mut lists: Vec<ListKind> = Vec::new();
    let mut in_quote = false;
    let mut in_code = false;
    for line in &fragment.lines {
        let (list_depth, kind) = match &line.block {
            Block::List { kind, indent } => (usize::from(*indent) + 1, Some(*kind)),
            _ => (0, None),
        };
        // Close lists deeper than this line, or of another kind.
        while lists.len() > list_depth
            || (lists.len() == list_depth && kind.is_some() && lists.last() != kind.as_ref())
        {
            let k = lists.pop();
            out.push_str(if k == Some(ListKind::Ordered) {
                "</li></ol>"
            } else {
                "</li></ul>"
            });
        }
        if in_code && !line.block.is_code() {
            out.push_str("</code></pre>");
            in_code = false;
        }
        if in_quote && line.block != Block::Quote {
            out.push_str("</blockquote>");
            in_quote = false;
        }
        match &line.block {
            Block::List { .. } => {
                let kind = kind.unwrap_or(ListKind::Bullet);
                if lists.len() == list_depth {
                    out.push_str("</li><li>");
                } else {
                    while lists.len() < list_depth {
                        out.push_str(if kind == ListKind::Ordered {
                            "<ol><li>"
                        } else {
                            "<ul><li>"
                        });
                        lists.push(kind);
                    }
                }
                inline_html(line, &mut out);
            }
            Block::Code { lang } => {
                if in_code {
                    out.push('\n');
                } else {
                    out.push_str("<pre><code");
                    if !lang.is_empty() {
                        let _ = write!(out, " class=\"language-");
                        escape(lang, &mut out);
                        out.push('"');
                    }
                    out.push('>');
                    in_code = true;
                }
                escape(&line.plain_text(), &mut out);
            }
            Block::Quote => {
                if !in_quote {
                    out.push_str("<blockquote>");
                    in_quote = true;
                }
                out.push_str("<p>");
                inline_html(line, &mut out);
                out.push_str("</p>");
            }
            Block::Paragraph => {
                out.push_str("<p>");
                inline_html(line, &mut out);
                out.push_str("</p>");
            }
        }
    }
    while let Some(k) = lists.pop() {
        out.push_str(if k == ListKind::Ordered {
            "</li></ol>"
        } else {
            "</li></ul>"
        });
    }
    if in_code {
        out.push_str("</code></pre>");
    }
    if in_quote {
        out.push_str("</blockquote>");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;
    use crate::editor::Config;

    /// What a paste of `html` looks like, in the editor's debug notation.
    fn pasted(html: &str) -> String {
        let mut e = Editor::new(Config::RICH);
        e.paste(&import(html));
        e.debug_text()
    }

    #[test]
    fn browsers_tags_become_formatting() {
        assert_eq!(
            pasted("<p>Hello <b>bold</b> <i>it</i> <s>old</s> <code>x()</code></p><p>Two</p>"),
            "Hello **bold** _it_ ~~old~~ `x()`\nTwo\n"
        );
        assert_eq!(pasted("a<br>b<br><br><br>c"), "a\nb\n\nc\n");
        assert_eq!(pasted("<h1>Title</h1><p>body</p>"), "**Title**\nbody\n");
    }

    #[test]
    fn google_docs_bold_and_italic_come_from_css() {
        // The shape Google Docs writes: an outer <b> that is *not* bold.
        let html = r#"<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><p dir="ltr"><span style="font-weight:700;">Bold</span><span style="font-weight:400;"> plain </span><span style="font-style:italic;">ital</span><span style="text-decoration:line-through;">gone</span></p></b>"#;
        assert_eq!(pasted(html), "**Bold** plain _ital_~~gone~~\n");
    }

    #[test]
    fn code_copied_from_editors_and_github_becomes_a_code_block() {
        // VS Code: a monospace `white-space: pre` block of line divs.
        let vscode = r#"<meta charset='utf-8'><div style="color: #d4d4d4;background-color: #1e1e1e;font-family: Menlo, Monaco, 'Courier New', monospace;font-weight: normal;font-size: 12px;line-height: 18px;white-space: pre;"><div><span style="color: #569cd6;">fn</span><span style="color: #d4d4d4;"> </span><span style="color: #dcdcaa;">main</span><span style="color: #d4d4d4;">() {</span></div><div><br></div><div><span style="color: #d4d4d4;">    x</span></div><div><span style="color: #d4d4d4;">}</span></div></div>"#;
        assert_eq!(pasted(vscode), "    fn main() {\n    \n        x\n    }\n");
        let f = import(vscode);
        assert!(f.lines.iter().all(|l| l.block.is_code()));
        // GitHub: the language is on the div around the <pre>.
        let github = r#"<div class="highlight highlight-source-rust notranslate"><pre>let a = 1;
let b = 2;</pre></div>"#;
        let f = import(github);
        assert_eq!(f.lines.len(), 2);
        assert_eq!(
            f.lines[0].block,
            Block::Code {
                lang: "rust".into()
            }
        );
        // GitHub markdown-rendered code: <pre lang="python">.
        let f = import(r#"<pre lang="python"><code>print(1)</code></pre>"#);
        assert_eq!(
            f.lines[0].block,
            Block::Code {
                lang: "python".into()
            }
        );
    }

    #[test]
    fn slack_and_github_messages_keep_their_formatting() {
        let slack = r#"<meta charset='utf-8'><b data-stringify-type="bold">Deploy</b><span> at </span><code data-stringify-type="code" class="c-mrkdwn__code">5pm</code><br><ul data-stringify-type="unordered-list" class="p-rich_text_list"><li data-stringify-indent="0">check <i data-stringify-type="italic">logs</i></li><li data-stringify-indent="0">ping <a href="https://kizuna.app" target="_blank" class="c-link">ops</a></li></ul><pre class="c-mrkdwn__pre" data-stringify-type="pre">just deploy</pre>"#;
        assert_eq!(
            pasted(slack),
            "**Deploy** at `5pm`\n- check _logs_\n- ping ops\n    just deploy\n"
        );
        let link = import(slack).lines[2].inlines.iter().find_map(|i| match i {
            Inline::Text { marks, .. } => marks.link.clone(),
            Inline::Mention(_) => None,
        });
        assert_eq!(link.as_deref(), Some("https://kizuna.app"));
        let github = r#"<h2 dir="auto">Setup</h2><ol dir="auto"><li>Install <code>just</code></li><li>Run <strong>doctor</strong><ul dir="auto"><li>fix what fails</li></ul></li></ol><blockquote><p dir="auto">Note: needs macOS</p></blockquote>"#;
        assert_eq!(
            pasted(github),
            "**Setup**\n1. Install `just`\n1. Run **doctor**\n  - fix what fails\n> Note: needs macOS\n"
        );
    }

    #[test]
    fn word_and_notion_lists_quotes_and_code_keep_their_shape() {
        let html = "<ul><li>one<ul><li>nested<ul><li>deep<ul><li>deeper</li></ul></li></ul></li></ul></li><li>two</li></ul>\
                    <ol><li>first</li></ol><blockquote><p>quoted</p></blockquote>\
                    <pre><code class=\"language-rust\">fn main() {\n    go();\n}</code></pre>";
        assert_eq!(
            pasted(html),
            "- one\n  - nested\n    - deep\n    - deeper\n- two\n1. first\n> quoted\n    fn main() {\n        go();\n    }\n"
        );
        let f = import(html);
        assert!(f.lines.iter().any(|l| l.block
            == Block::Code {
                lang: "rust".into()
            }));
    }

    #[test]
    fn links_are_kept_only_when_safe() {
        let f = import(
            r#"<a href="https://kizuna.app">site</a> <a href="javascript:alert(1)">bad</a>"#,
        );
        let links: Vec<_> = f.lines[0]
            .inlines
            .iter()
            .filter_map(|i| match i {
                Inline::Text { marks, text } => Some((text.clone(), marks.link.clone())),
                Inline::Mention(_) => None,
            })
            .collect();
        assert_eq!(
            links,
            [
                ("site".into(), Some("https://kizuna.app".into())),
                (" bad".into(), None)
            ]
        );
    }

    #[test]
    fn scripts_styles_and_images_are_dropped() {
        assert_eq!(
            pasted(
                "<style>p{}</style><script>alert(1)</script><p>ok<img src=x onerror=alert(1)></p>"
            ),
            "ok\n"
        );
    }

    #[test]
    fn whitespace_collapses_like_a_browser_but_not_in_code() {
        assert_eq!(pasted("<p>  a \n  b&nbsp;&nbsp;c  </p>"), "a b  c\n");
        assert_eq!(pasted("<pre>a  b\n  c</pre>"), "    a  b\n      c\n");
    }

    #[test]
    fn kizuna_html_round_trips_with_mentions_and_spoilers() {
        let mut e = Editor::new(Config::RICH);
        for c in "- **bold** and ||secret||".chars() {
            e.insert_text(&c.to_string());
        }
        e.insert_mention(&Mention::user("u-1", "Mei Chen"));
        // (Trailing spaces are not significant in HTML.)
        e.delete(crate::Unit::Grapheme, false);
        e.newline();
        e.newline();
        for c in "> quote".chars() {
            e.insert_text(&c.to_string());
        }
        let original = e.to_fragment();
        let html = export(&original);
        assert!(html.contains("data-kizuna-mention=\"user:u-1\""), "{html}");
        let back = import(&html);
        assert_eq!(back, original.trimmed(), "{html}");
    }

    #[test]
    fn export_nests_lists_and_escapes_text() {
        let mut f = Fragment::from_plain("a<b>\nc\nd");
        f.lines[0].block = Block::bullet();
        f.lines[1].block = Block::List {
            kind: ListKind::Bullet,
            indent: 1,
        };
        f.lines[2].block = Block::ordered();
        assert_eq!(
            export(&f),
            "<ul><li>a&lt;b&gt;<ul><li>c</li></ul></li></ul><ol><li>d</li></ol>"
        );
    }
}
