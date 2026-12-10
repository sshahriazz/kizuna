//! Bodies of only emoji (docs/04 §8.8.2): their emoji, each as written,
//! for the kit to draw jumbo.

use super::*;

/// The emoji `text` is made of, if it is only emoji.
fn jumbo(text: &str) -> Vec<String> {
    Body::plain(text).form().only_emoji().to_vec()
}

#[test]
fn a_body_of_only_emoji_lists_them() {
    let scotland = "🏴\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}";
    for (written, emoji) in [
        ("🎉", vec!["🎉"]),
        (" 🎉 🚀\n\n🎉 ", vec!["🎉", "🚀", "🎉"]),
        ("🎉🚀", vec!["🎉", "🚀"]),
        ("👩\u{200D}💻", vec!["👩\u{200D}💻"]),
        ("👍🏽", vec!["👍🏽"]),
        ("🇯🇵🇰🇷", vec!["🇯🇵", "🇰🇷"]),
        (
            "1\u{FE0F}\u{20E3}#\u{20E3}",
            vec!["1\u{FE0F}\u{20E3}", "#\u{20E3}"],
        ),
        ("\u{2764}\u{FE0F}", vec!["\u{2764}\u{FE0F}"]),
        (scotland, vec![scotland]),
    ] {
        assert_eq!(jumbo(written), emoji, "{written}");
    }
    assert_eq!(jumbo(&"🎉".repeat(JUMBO_MAX)).len(), JUMBO_MAX);

    // Plain lines built one by one are the same as plain text.
    let lines = built(|b| {
        b.line(Line::Paragraph);
        b.text("🎉", &Marks::default());
        b.line(Line::Paragraph);
        b.text("🚀", &Marks::default());
    });
    assert_eq!(lines.only_emoji(), ["🎉", "🚀"]);
}

#[test]
fn anything_else_is_drawn_as_text() {
    let eleven = "🎉".repeat(JUMBO_MAX + 1);
    for written in [
        "",
        "   ",
        "hi 🎉",
        "🎉!",
        "1",
        "12",
        "🇯",
        "🎉\u{200D}",
        "🎉\u{200D}a",
        "a\u{20E3}",
        "<!here> 🎉",
        "https://kizuna.app 🎉",
        eleven.as_str(),
    ] {
        assert!(jumbo(written).is_empty(), "{written}");
    }

    // Formatted, or not a paragraph.
    let bold = built(|b| b.text("🎉", &with(|m| m.bold = true)));
    assert!(bold.only_emoji().is_empty());
    for line in [
        Line::Bullet { indent: 0 },
        Line::Quote,
        Line::Code {
            lang: String::new(),
        },
    ] {
        let form = built(|b| {
            b.line(line);
            b.text("🎉", &Marks::default());
        });
        assert!(form.only_emoji().is_empty(), "{:?}", form.blocks());
    }
}
