//! A row of the message list (§9 Message): day dividers, the "New
//! messages" divider, and messages with everything they can carry.

use gpui::{
    AnyElement, ClickEvent, Div, ElementId, FontWeight, HighlightStyle, InteractiveElement,
    InteractiveText, IntoElement, ParentElement, Point, Role, SharedString,
    StatefulInteractiveElement, Styled, StyledText, UnderlineStyle, WeakEntity, Window, div,
    prelude::*, px, relative,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::Theme;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::status::labelled_divider;
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::typography::{self, TypographyExt};
use kizuna_ui_kit::virtual_list::Row;

use crate::MessagePane;
use crate::model::{
    Attachment, Block, Body, Delivery, Entry, Id, Inline, Log, Message, Unfurl, day_label,
    size_text,
};

/// Avatar size and the gap after it (§9 Message).
const AVATAR: f32 = 36.0;
const AVATAR_GAP: f32 = space::S3;
/// Widest an image attachment is drawn.
const IMAGE_MAX: f32 = 280.0;

/// How a row is drawn beyond its content.
pub(crate) struct Look {
    /// The floating action bar (hovered, or the keyboard's message).
    pub toolbar: bool,
    /// Offline or reconnecting: queued messages say so.
    pub offline: bool,
    /// In a thread: no thread button (threads don't nest).
    pub thread: bool,
}

/// The row at `position` of `log`.
pub(crate) fn row(
    log: &Log,
    position: usize,
    look: &Look,
    pane: &WeakEntity<MessagePane>,
    theme: &Theme,
) -> Row {
    let c = theme.colors;
    match log.entries.get(position) {
        Some(Entry::Day(days)) => {
            let label = day_label(*days);
            Row {
                label: label.clone().into(),
                element: div()
                    .px(px(space::S4))
                    .pt(px(space::S4))
                    .pb(px(space::S1))
                    .child(labelled_divider(("day", position), label, theme))
                    .into_any_element(),
            }
        }
        Some(Entry::Replies) => {
            let n = log.replies();
            let label = if n == 1 {
                "1 reply".to_owned()
            } else {
                format!("{n} replies")
            };
            Row {
                label: label.clone().into(),
                element: div()
                    .px(px(space::S4))
                    .pt(px(space::S2))
                    .debug_selector(|| "replies-divider".into())
                    .child(labelled_divider("replies", label, theme))
                    .into_any_element(),
            }
        }
        Some(Entry::New) => Row {
            label: "New messages".into(),
            element: div()
                .px(px(space::S4))
                .py(px(space::S1))
                .debug_selector(|| "new-messages".into())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S2))
                        .child(div().flex_1().h(px(1.0)).bg(c.danger))
                        .child(
                            div()
                                .type_style(&typography::CAPTION)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c.danger_text)
                                .child("New messages"),
                        ),
                )
                .into_any_element(),
        },
        Some(Entry::Message(ix)) => {
            let m = &log.messages[*ix];
            message(log, position, m, look, pane, theme)
        }
        None => Row {
            label: SharedString::default(),
            element: div().into_any_element(),
        },
    }
}

/// What a screen reader hears for message `m` (§11.3: author, time,
/// content, edited, reactions, thread).
pub(crate) fn label(log: &Log, m: &Message) -> String {
    let author = mock::person_by_id(m.author).name;
    let mut out = match &m.body {
        Body::System(text) => return format!("{author} {text} {}", m.time()),
        Body::Deleted => format!("{author}, {}, message deleted", m.time()),
        Body::Blocks(_) => format!("{author}, {}, {}", m.time(), m.plain_text()),
    };
    if let Some(to) = m.reply_to.and_then(|id| log.message(id)) {
        out = format!("Reply to {}: {out}", mock::person_by_id(to.author).name);
    }
    if m.edited {
        out.push_str(", edited");
    }
    for a in &m.attachments {
        out.push_str(&format!(", attachment {}", a.name()));
    }
    if let Some(u) = &m.unfurl {
        out.push_str(&format!(", link preview: {}", u.title));
    }
    if !m.reactions.is_empty() {
        let list: Vec<String> = m
            .reactions
            .iter()
            .map(|r| format!("{} {}", r.emoji, r.by.len()))
            .collect();
        out.push_str(&format!(", reactions: {}", list.join(", ")));
    }
    if let Some(t) = &m.thread {
        out.push_str(&format!(", {}", thread_text(t.replies, t.last)));
    }
    if m.pinned {
        out.push_str(", pinned");
    }
    match m.delivery {
        Delivery::Sent => {}
        Delivery::Sending => out.push_str(", sending"),
        Delivery::Queued => out.push_str(", queued"),
        Delivery::Failed => out.push_str(", couldn't send"),
    }
    out
}

/// "12 replies · last 3m ago".
pub(crate) fn thread_text(replies: u32, last: u32) -> String {
    let replies = if replies == 1 {
        "1 reply".to_owned()
    } else {
        format!("{replies} replies")
    };
    let last = match last {
        0 => "just now".to_owned(),
        m if m < 60 => format!("{m}m ago"),
        m => format!("{}h ago", m / 60),
    };
    format!("{replies} · last {last}")
}

fn message(
    log: &Log,
    position: usize,
    m: &Message,
    look: &Look,
    pane: &WeakEntity<MessagePane>,
    theme: &Theme,
) -> Row {
    let c = theme.colors;
    let id = m.id;
    let starts = log.starts_group(position);
    let person = mock::person_by_id(m.author);
    let me = m.mentions(mock::ME);

    let mut content = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(space::S1));
    if m.pinned {
        content = content.child(
            div()
                .debug_selector(move || format!("pinned-{id}"))
                .flex()
                .items_center()
                .gap(px(space::S1))
                .type_style(&typography::CAPTION)
                .text_color(c.text_muted)
                .child(icon::icon(Icon::Pin, c.text_muted))
                .child("Pinned"),
        );
    }
    if let Some(to) = m.reply_to.and_then(|r| log.message(r)) {
        content = content.child(reply_quote(id, to, pane, theme));
    }
    if starts && !m.is_system() {
        content = content.child(
            div()
                .flex()
                .items_baseline()
                .gap(px(space::S2))
                .child({
                    let pane = pane.clone();
                    let author = person.id;
                    div()
                        .id(("author", position))
                        .debug_selector(move || format!("author-{id}"))
                        .type_style(&typography::BODY_STRONG)
                        .text_color(c.text_primary)
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(move |e, _, cx| {
                            let at = gpui::Bounds::new(e.position(), gpui::size(px(1.0), px(1.0)));
                            pane.update(cx, |p, cx| p.show_profile(author, Some(at), cx))
                                .ok();
                        })
                        .child(person.name)
                })
                .child(
                    div()
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_muted)
                        .child(m.time()),
                ),
        );
    }
    content =
        content
            .child(body(id, m, theme))
            .children(delivery_note(id, m, look.offline, pane, theme));
    if !m.attachments.is_empty() {
        content = content.child(attachments(id, &m.attachments, theme));
    }
    if let Some(u) = &m.unfurl {
        content = content.child(unfurl(id, u, theme));
    }
    if !m.reactions.is_empty() {
        content = content.child(reactions(m, pane, theme));
    }
    if let Some(t) = &m.thread {
        content = content.child(thread_summary(id, t, pane, theme));
    }

    let gutter = if m.is_system() {
        div()
            .flex_none()
            .w(px(AVATAR))
            .flex()
            .justify_end()
            .pt(px(space::S0_5))
            .child(icon::icon(Icon::Info, c.text_muted))
    } else if starts {
        div()
            .flex_none()
            .child(avatar(("avatar", position), person.id, person.name, AVATAR).decorative())
    } else {
        div().flex_none().w(px(AVATAR))
    };

    let pane_hover = pane.clone();
    let element = div()
        .id(("message", position))
        .debug_selector(move || format!("message-{id}"))
        .relative()
        .flex()
        .gap(px(AVATAR_GAP))
        .px(px(space::S4))
        .pt(px(if starts { space::S4 } else { space::S0_5 }))
        .pb(px(space::S0_5))
        // Mentions of you: a tint and a bar down the left edge.
        .when(me, |d| {
            d.bg(c.mention_bg.opacity(0.35)).child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.0))
                    .bg(c.mention_text),
            )
        })
        .on_hover(move |hovered, _, cx| {
            pane_hover
                .update(cx, |p, cx| p.set_hovered(id, *hovered, cx))
                .ok();
        })
        .child(gutter)
        .child(content)
        .when(look.toolbar && !m.is_system() && !m.is_deleted(), |d| {
            d.child(toolbar(id, m.author == mock::ME, look.thread, pane, theme))
        });
    Row {
        label: label(log, m).into(),
        element: element.into_any_element(),
    }
}

/// The message's text: paragraphs and code blocks; "(edited)" after the
/// last line; a tombstone when deleted; a system message's sentence.
fn body(id: Id, m: &Message, theme: &Theme) -> Div {
    let c = theme.colors;
    let mut out = div().flex().flex_col().gap(px(space::S1));
    match &m.body {
        Body::Deleted => {
            out = out.child(
                div()
                    .debug_selector(move || format!("tombstone-{id}"))
                    .flex()
                    .items_center()
                    .gap(px(space::S1_5))
                    .type_style(&typography::BODY)
                    .italic()
                    .text_color(c.text_muted)
                    .child(icon::icon(Icon::Trash2, c.text_muted))
                    .child("This message was deleted."),
            );
        }
        Body::System(text) => {
            let name = mock::person_by_id(m.author).name;
            out = out.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap(px(space::S1))
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c.text_primary)
                            .child(name),
                    )
                    .child(text.clone())
                    .child(
                        div()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(m.time()),
                    ),
            );
        }
        Body::Blocks(blocks) => {
            let last = blocks.len().saturating_sub(1);
            for (i, block) in blocks.iter().enumerate() {
                let edited = m.edited && i == last;
                out = out.child(match block {
                    Block::Paragraph(inlines) => paragraph(id, i, inlines, edited, theme),
                    Block::Code { lang, text } => code_block(id, i, lang, text, edited, theme),
                });
            }
        }
    }
    out
}

/// Under your message while it isn't sent: sending, queued (while offline
/// or reconnecting) or failed, with Retry (also in its actions).
fn delivery_note(
    id: Id,
    m: &Message,
    offline: bool,
    pane: &WeakEntity<MessagePane>,
    theme: &Theme,
) -> Option<AnyElement> {
    let c = theme.colors;
    let note = |selector: String| {
        div()
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .gap(px(space::S1))
            .type_style(&typography::CAPTION)
    };
    Some(match m.delivery {
        Delivery::Sent => return None,
        Delivery::Queued if !offline => return None,
        Delivery::Sending => note(format!("sending-{id}"))
            .text_color(c.text_muted)
            .child("Sending…")
            .into_any_element(),
        Delivery::Queued => note(format!("queued-{id}"))
            .text_color(c.warning_text)
            .child(icon::icon(Icon::Clock, c.warning))
            .child("Queued: sends when you're back online")
            .into_any_element(),
        Delivery::Failed => {
            let pane = pane.clone();
            note(format!("failed-{id}"))
                .text_color(c.danger_text)
                .child(icon::icon(Icon::CircleAlert, c.danger))
                .child("Couldn't send.")
                .child(
                    div()
                        .id(("retry", id as usize))
                        .debug_selector(move || format!("retry-{id}"))
                        .role(Role::Button)
                        .aria_label("Retry sending")
                        .text_color(c.accent_text)
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(move |_, _, cx| {
                            let _ = pane.update(cx, |p, cx| p.retry(id, cx));
                        })
                        .child("Retry"),
                )
                .into_any_element()
        }
    })
}

/// A paragraph as one wrapped text with styled runs: bold, inline code,
/// links and mention chips.
fn paragraph(id: Id, ix: usize, inlines: &[Inline], edited: bool, theme: &Theme) -> AnyElement {
    let c = theme.colors;
    let mut text = String::new();
    let mut highlights = Vec::new();
    let mut fonts = Vec::new();
    let mut links = Vec::new();
    for inline in inlines {
        let start = text.len();
        match inline {
            Inline::Text(t) => text.push_str(t),
            Inline::Bold(t) => {
                text.push_str(t);
                highlights.push((
                    start..text.len(),
                    HighlightStyle {
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..HighlightStyle::default()
                    },
                ));
            }
            Inline::Code(t) => {
                text.push_str(t);
                highlights.push((
                    start..text.len(),
                    HighlightStyle {
                        background_color: Some(c.bg_sunken),
                        ..HighlightStyle::default()
                    },
                ));
                fonts.push((start..text.len(), SharedString::from(typography::MONO)));
            }
            Inline::Link { text: t, url } => {
                text.push_str(t);
                highlights.push((
                    start..text.len(),
                    HighlightStyle {
                        color: Some(c.accent_text),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(c.accent_text),
                            wavy: false,
                        }),
                        ..HighlightStyle::default()
                    },
                ));
                links.push((start..text.len(), url.clone()));
            }
            Inline::Mention(person) => {
                text.push('@');
                text.push_str(mock::person_by_id(person).name);
                highlights.push((
                    start..text.len(),
                    HighlightStyle {
                        color: Some(c.mention_text),
                        background_color: Some(c.mention_bg),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..HighlightStyle::default()
                    },
                ));
            }
        }
    }
    if edited {
        let start = text.len();
        text.push_str(" (edited)");
        highlights.push((
            start..text.len(),
            HighlightStyle {
                color: Some(c.text_muted),
                ..HighlightStyle::default()
            },
        ));
    }
    let styled = StyledText::new(text)
        .with_highlights(highlights)
        .with_font_family_overrides(fonts);
    let ranges: Vec<_> = links.iter().map(|(r, _)| r.clone()).collect();
    let urls: Vec<String> = links.into_iter().map(|(_, u)| u).collect();
    div()
        .type_style(&typography::BODY)
        .text_color(c.text_primary)
        .child(
            InteractiveText::new(ElementId::Name(format!("text-{id}-{ix}").into()), styled)
                .on_click(ranges, move |link, _, cx| {
                    if let Some(url) = urls.get(link) {
                        cx.open_url(url);
                    }
                }),
        )
        .into_any_element()
}

fn code_block(
    id: Id,
    ix: usize,
    lang: &str,
    text: &str,
    edited: bool,
    theme: &Theme,
) -> AnyElement {
    let c = theme.colors;
    let label = if lang.is_empty() {
        "Code".to_owned()
    } else {
        format!("Code, {lang}")
    };
    div()
        .flex()
        .flex_col()
        .gap(px(space::S1))
        .child(
            div()
                .id(ElementId::Name(format!("code-{id}-{ix}").into()))
                .role(Role::Code)
                .aria_label(label)
                .max_w(px(640.0))
                .p(px(space::S3))
                .rounded(px(radius::MD))
                .bg(c.bg_sunken)
                .border_1()
                .border_color(c.border_subtle)
                .type_style(&typography::CODE)
                .text_color(c.text_primary)
                .overflow_x_hidden()
                .children(text.lines().map(|l| div().child(l.to_owned()))),
        )
        .when(edited, |d| {
            d.child(
                div()
                    .type_style(&typography::CAPTION)
                    .text_color(c.text_muted)
                    .child("(edited)"),
            )
        })
        .into_any_element()
}

/// "↩ Priya Shah  Much calmer. @Ada…": the message replied to; a click
/// goes to it.
fn reply_quote(
    id: Id,
    to: &Message,
    pane: &WeakEntity<MessagePane>,
    theme: &Theme,
) -> impl IntoElement {
    let c = theme.colors;
    let who = mock::person_by_id(to.author);
    let target = to.id;
    let pane = pane.clone();
    div()
        .id(("reply-quote", id as usize))
        .debug_selector(move || format!("reply-quote-{id}"))
        .flex()
        .items_center()
        .gap(px(space::S1_5))
        .min_w_0()
        .cursor_pointer()
        .type_style(&typography::SMALL)
        .text_color(c.text_secondary)
        .child(icon::icon(Icon::Reply, c.text_muted))
        .child(avatar(("reply-avatar", id as usize), who.id, who.name, 16.0).decorative())
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(who.name),
        )
        .child(div().flex_1().min_w_0().truncate().child(to.plain_text()))
        .on_click(move |_, window, cx| {
            pane.update(cx, |p, cx| p.go_to(target, window, cx)).ok();
        })
}

/// Images in a grid of two columns (one alone is drawn wider); files as
/// cards.
fn attachments(id: Id, items: &[Attachment], theme: &Theme) -> impl IntoElement {
    let c = theme.colors;
    let images: Vec<&Attachment> = items
        .iter()
        .filter(|a| matches!(a, Attachment::Image { .. }))
        .collect();
    let files: Vec<&Attachment> = items
        .iter()
        .filter(|a| matches!(a, Attachment::File { .. }))
        .collect();
    let single = images.len() == 1;
    let grid = (!images.is_empty()).then(|| {
        div()
            .debug_selector(move || format!("attachments-{id}"))
            .flex()
            .flex_wrap()
            .gap(px(space::S2))
            .children(images.into_iter().enumerate().map(|(i, a)| {
                let Attachment::Image {
                    name,
                    width,
                    height,
                } = a
                else {
                    unreachable!()
                };
                let w = if single { IMAGE_MAX * 1.4 } else { IMAGE_MAX };
                #[allow(clippy::cast_precision_loss)]
                let h = w * (*height as f32) / (*width as f32).max(1.0);
                let tint = [
                    c.avatar_1, c.avatar_2, c.avatar_3, c.avatar_4, c.avatar_5, c.avatar_6,
                ][(i + id as usize) % 6];
                div()
                    .id(ElementId::Name(format!("image-{id}-{i}").into()))
                    .role(Role::Image)
                    .aria_label(format!("Image {name}, {width} by {height}"))
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .rounded(px(radius::LG))
                    .overflow_hidden()
                    .bg(tint.opacity(0.35))
                    .border_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon::icon(Icon::Image, c.text_secondary).size(px(icon::LARGE))),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(px(space::S2))
                            .left(px(space::S2))
                            .px(px(space::S1_5))
                            .rounded(px(radius::SM))
                            .bg(c.bg_raised.opacity(0.9))
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_primary)
                            .child(name.clone()),
                    )
            }))
    });
    let cards = files.into_iter().enumerate().map(move |(i, a)| {
        let Attachment::File { name, bytes } = a else {
            unreachable!()
        };
        div()
            .id(ElementId::Name(format!("file-{id}-{i}").into()))
            .debug_selector(move || format!("file-{id}-{i}"))
            .role(Role::Group)
            .aria_label(format!("File {name}, {}", size_text(*bytes)))
            .flex()
            .items_center()
            .gap(px(space::S3))
            .w(px(320.0))
            .max_w(relative(1.0))
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(c.border_subtle)
            .shadow(theme.shadow(Elevation::Raised))
            .child(
                div()
                    .flex_none()
                    .size(px(36.0))
                    .rounded(px(radius::MD))
                    .bg(c.accent_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon::icon(Icon::File, c.accent_text)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .type_style(&typography::BODY_STRONG)
                            .text_color(c.text_primary)
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(size_text(*bytes)),
                    ),
            )
            .child(icon::icon(Icon::Download, c.text_secondary))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(space::S2))
        .pt(px(space::S1))
        .children(grid)
        .children(cards)
}

/// A link's card: site, title (a link) and a line about it, behind an
/// accent bar.
fn unfurl(id: Id, u: &Unfurl, theme: &Theme) -> impl IntoElement {
    let c = theme.colors;
    let url = u.url;
    div()
        .id(("unfurl", id as usize))
        .debug_selector(move || format!("unfurl-{id}"))
        .role(Role::Link)
        .aria_label(format!("{}: {}", u.site, u.title))
        .aria_description(u.text)
        .flex()
        .max_w(px(480.0))
        .rounded(px(radius::MD))
        .overflow_hidden()
        .bg(c.bg_raised)
        .border_1()
        .border_color(c.border_subtle)
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(div().flex_none().w(px(3.0)).bg(c.accent_solid))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .p(px(space::S3))
                .child(
                    div()
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_muted)
                        .child(u.site),
                )
                .child(
                    div()
                        .type_style(&typography::BODY_STRONG)
                        .text_color(c.accent_text)
                        .child(u.title),
                )
                .child(
                    div()
                        .type_style(&typography::SMALL)
                        .text_color(c.text_secondary)
                        .child(u.text),
                ),
        )
}

/// "👍 3" pills (yours outlined in the accent), then "add a reaction".
fn reactions(m: &Message, pane: &WeakEntity<MessagePane>, theme: &Theme) -> impl IntoElement {
    let c = theme.colors;
    let id = m.id;
    let pills = m.reactions.iter().enumerate().map(|(i, r)| {
        let mine = r.by.contains(&mock::ME);
        let emoji = r.emoji;
        let pane = pane.clone();
        let count = r.by.len();
        let who = if mine && count == 1 {
            "you".to_owned()
        } else if mine {
            format!("{count}, including you")
        } else {
            count.to_string()
        };
        div()
            .id(ElementId::Name(format!("reaction-{id}-{i}").into()))
            .debug_selector(move || format!("reaction-{id}-{emoji}"))
            .role(Role::Button)
            .aria_label(format!("{emoji} {who}"))
            .flex()
            .items_center()
            .gap(px(space::S1))
            .h(px(24.0))
            .px(px(space::S2))
            .rounded_full()
            .border_1()
            .cursor_pointer()
            .map(|d| {
                if mine {
                    d.bg(c.accent_subtle).border_color(c.accent_solid)
                } else {
                    d.bg(c.bg_raised).border_color(c.border_subtle)
                }
            })
            .hover(|s| s.bg(c.bg_hover))
            .on_click(move |_, _, cx| {
                pane.update(cx, |p, cx| p.toggle_reaction(id, emoji, cx))
                    .ok();
            })
            .child(div().type_style(&typography::SMALL).child(emoji))
            .child(
                div()
                    .type_style(&typography::CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if mine {
                        c.accent_text
                    } else {
                        c.text_secondary
                    })
                    .child(count.to_string()),
            )
    });
    let add_pane = pane.clone();
    div()
        .debug_selector(move || format!("reactions-{id}"))
        .flex()
        .flex_wrap()
        .gap(px(space::S1))
        .pt(px(space::S1))
        .children(pills)
        .child(
            div()
                .id(("add-reaction", id as usize))
                .role(Role::Button)
                .aria_label("Add a reaction")
                .flex()
                .items_center()
                .justify_center()
                .h(px(24.0))
                .w(px(32.0))
                .rounded_full()
                .border_1()
                .border_color(c.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(c.bg_hover))
                .on_click(move |e: &ClickEvent, window, cx| {
                    let at = e.position();
                    add_pane
                        .update(cx, |p, cx| p.open_reactions(id, Some(at), window, cx))
                        .ok();
                })
                .child(icon::icon(Icon::SmilePlus, c.text_secondary)),
        )
}

/// "12 replies · last 3m ago" with who replied; a click opens the thread.
fn thread_summary(
    id: Id,
    t: &crate::model::Thread,
    pane: &WeakEntity<MessagePane>,
    theme: &Theme,
) -> impl IntoElement {
    let c = theme.colors;
    let pane = pane.clone();
    let text = thread_text(t.replies, t.last);
    div()
        .id(("thread", id as usize))
        .debug_selector(move || format!("thread-{id}"))
        .role(Role::Button)
        .aria_label(format!("Open thread: {text}"))
        .flex()
        .items_center()
        .gap(px(space::S2))
        .mt(px(space::S1))
        .py(px(space::S1))
        .px(px(space::S1_5))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .hover(|s| s.bg(c.bg_raised))
        .on_click(move |_, _, cx| {
            pane.update(cx, |p, cx| p.open_thread(id, cx)).ok();
        })
        .child(
            div()
                .flex()
                .gap(px(-4.0))
                .children(t.people.iter().take(3).enumerate().map(|(i, p)| {
                    let who = mock::person_by_id(p);
                    avatar(
                        ElementId::Name(format!("thread-{id}-{i}").into()),
                        who.id,
                        who.name,
                        20.0,
                    )
                    .decorative()
                })),
        )
        .child(
            div()
                .type_style(&typography::SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.accent_text)
                .child(text),
        )
}

/// The floating action bar (§9): react · reply · thread · more, plus edit
/// on your own messages. Mouse only: the keyboard has R, T, E, + and Enter.
fn toolbar(
    id: Id,
    own: bool,
    in_thread: bool,
    pane: &WeakEntity<MessagePane>,
    theme: &Theme,
) -> impl IntoElement {
    let c = theme.colors;
    type Act =
        fn(&mut MessagePane, Id, Point<gpui::Pixels>, &mut Window, &mut gpui::Context<MessagePane>);
    let tool = |name: &'static str, label: &'static str, ic: Icon, act: Act| {
        let pane = pane.clone();
        div()
            .id(ElementId::Name(format!("tool-{name}-{id}").into()))
            .debug_selector(move || format!("tool-{name}"))
            .role(Role::Button)
            .aria_label(label)
            .size(px(28.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .on_click(move |e: &ClickEvent, window, cx| {
                let at = e.position();
                pane.update(cx, |p, cx| act(p, id, at, window, cx)).ok();
            })
            .child(icon::icon(ic, c.text_secondary))
    };
    div()
        .id(("toolbar", id as usize))
        .debug_selector(|| "message-toolbar".into())
        .role(Role::Toolbar)
        .aria_label("Message actions")
        .absolute()
        .top(px(-space::S2))
        .right(px(space::S4))
        .flex()
        .gap(px(space::S0_5))
        .p(px(space::S0_5))
        .rounded(px(radius::MD))
        .bg(c.bg_raised)
        .border_1()
        .border_color(c.border_subtle)
        .shadow(theme.shadow(Elevation::Raised))
        .child(tool(
            "react",
            "Add a reaction",
            Icon::SmilePlus,
            |p, id, at, w, cx| {
                p.open_reactions(id, Some(at), w, cx);
            },
        ))
        .child(tool("reply", "Reply", Icon::Reply, |p, id, _, w, cx| {
            p.reply(id, w, cx);
        }))
        .when(!in_thread, |d| {
            d.child(tool(
                "thread",
                "Reply in thread",
                Icon::MessageSquare,
                |p, id, _, _, cx| {
                    p.open_thread(id, cx);
                },
            ))
        })
        .when(own, |d| {
            d.child(tool("edit", "Edit", Icon::Pencil, |p, id, _, w, cx| {
                p.edit(id, w, cx);
            }))
        })
        .child(tool(
            "more",
            "More actions",
            Icon::Ellipsis,
            |p, id, at, w, cx| {
                p.open_actions(id, Some(at), w, cx);
            },
        ))
}
