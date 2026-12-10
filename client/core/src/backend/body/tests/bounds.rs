//! The bound, and input no server should send: every body the server can
//! store fits whole; past that the form is cut, at a character, linearly.

use super::*;
use crate::backend::Id;

#[test]
fn every_body_the_server_can_store_fits_whole() {
    let one_line = "a".repeat(FORM_MAX);
    let form = Body::plain(one_line.as_str()).shared_form();
    assert!(!form.is_cut());
    assert_eq!(shown(&form), one_line);

    // Line breaks count as the server counts them: one character each.
    let lines = format!("{}ab", "ab\n".repeat((FORM_MAX - 2) / 3));
    assert_eq!(lines.chars().count(), FORM_MAX);
    let form = Body::plain(lines.as_str()).shared_form();
    assert!(!form.is_cut());
    assert_eq!(form.blocks().len(), lines.split('\n').count());
    assert_eq!(shown(&form), lines.replace('\n', ""));

    // A token is one mention however long it is written.
    let ada = "01934f2a-7c10-7d3e-9abc-001122334455";
    let tokens = format!("<@{ada}>").repeat(FORM_MAX / 40);
    assert!(!Body::plain(tokens).form().is_cut());
}

#[test]
fn past_the_bound_is_cut_at_a_character() {
    let huge = "é😀é".repeat(350_000);
    assert!(huge.len() > 1 << 20, "more than a frame holds");
    let body = Body::plain(huge.as_str());
    let form = body.form();
    assert!(form.is_cut());
    let kept = shown(form);
    assert_eq!(kept.chars().count(), FORM_MAX);
    assert!(huge.starts_with(&kept), "whole characters, in order");
    assert_eq!(body.text(), huge, "the server's text stays as it came");

    // One past the bound.
    let over = "a".repeat(FORM_MAX + 1);
    assert!(Body::plain(over).form().is_cut());
    let over_by_a_line = format!("{}\n", "a".repeat(FORM_MAX));
    assert!(Body::plain(over_by_a_line).form().is_cut());
}

#[test]
fn no_link_is_made_from_a_cut_word() {
    let cut_link = format!("{} https://kizuna.app/notes", "a".repeat(FORM_MAX - 12));
    let form = Body::plain(cut_link).shared_form();
    assert!(form.is_cut());
    let Some(Block::Paragraph(spans)) = form.blocks().first() else {
        panic!("one paragraph: {form:?}");
    };
    assert!(
        spans
            .iter()
            .all(|s| matches!(s, Span::Text { marks, .. } if marks.is_plain())),
        "https://kiz is no link: {spans:?}"
    );
}

#[test]
fn floods_of_lines_and_mentions_are_bounded() {
    let form = Body::plain("\n".repeat(1 << 20)).shared_form();
    assert!(form.is_cut());
    assert_eq!(form.blocks().len(), FORM_MAX + 1, "the first line is free");

    let form = built(|b| {
        for _ in 0..100_000 {
            b.line(Line::Bullet { indent: 9 });
            b.mention(Mention::Person(Id::from_u128(7)));
        }
    });
    assert!(form.is_cut());
    let items = form.blocks().len();
    let mentions = form.mentions().count();
    assert!(
        items + mentions <= FORM_MAX + 1,
        "{items} items, {mentions} mentions"
    );
    assert!(
        form.blocks()
            .iter()
            .all(|b| matches!(b, Block::Item { indent: 2, .. })),
        "no deeper than the third level"
    );

    // Tokens with nothing between them, past the bound.
    let tokens = "<!here>".repeat(FORM_MAX * 2);
    let form = Body::plain(tokens).shared_form();
    assert!(form.is_cut());
    assert_eq!(form.mentions().count(), FORM_MAX);
}

#[test]
fn what_is_not_drawn_is_left_out() {
    let form = built(|b| {
        b.text(
            "a\u{0}b\r\u{1b}[31mc\u{202E}d\u{200B}e\u{FEFF}\tf\u{200D}g\n",
            &Marks::default(),
        );
    });
    assert_eq!(
        form.blocks(),
        [Block::Paragraph(vec![text("ab[31mcde\tf\u{200D}g")])],
        "control and hidden characters out; tabs and joiners stay"
    );
    // Nothing left: no span (and no line was started).
    let form = built(|b| b.text("\u{0}\u{202E}", &Marks::default()));
    assert!(form.is_empty());

    // A body of only what isn't drawn spends nothing on it.
    let unseen = "\u{200B}".repeat(FORM_MAX * 4);
    let form = Body::plain(format!("{unseen}hi")).shared_form();
    assert!(!form.is_cut());
    assert_eq!(shown(&form), "hi");
}
