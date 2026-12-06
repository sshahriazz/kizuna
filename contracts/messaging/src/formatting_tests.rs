use super::*;

fn rich(blocks: Vec<Block>) -> Body {
    Body {
        text: "ignored".into(),
        rich: Some(RichText { blocks }),
    }
}

fn plain(text: &str) -> Inline {
    run(text, |_| {})
}

fn mention(kind: MentionKind, id: &[u8]) -> Inline {
    Inline {
        node: Some(Node::Mention(MentionNode {
            kind: kind.into(),
            id: id.to_vec(),
        })),
    }
}

#[test]
fn a_formatted_body_keeps_its_blocks_and_gets_its_text_from_them() {
    let id = [7u8; 16];
    let mut item = block(
        BlockKind::Bullet,
        vec![plain("ask "), mention(MentionKind::User, &id)],
    );
    item.indent = 2;
    let mut code = block(BlockKind::Code, vec![plain("  let x = 1;")]);
    code.lang = "rust".into();
    let asked = rich(vec![
        block(BlockKind::Paragraph, vec![]),
        block(
            BlockKind::Paragraph,
            vec![plain("Hi "), run("there", |r| r.bold = true)],
        ),
        item,
        code,
        block(BlockKind::Quote, vec![mention(MentionKind::Here, &[])]),
        block(BlockKind::Paragraph, vec![plain("  ")]),
    ]);
    let out = checked(Some(&asked), false).unwrap();
    assert_eq!(
        out.text,
        format!(
            "Hi there\nask {}\n  let x = 1;\n<!here>",
            mentions::user_token(&id)
        )
    );
    let blocks = out.rich.unwrap().blocks;
    assert_eq!(blocks.len(), 4, "blank lines at either end dropped");
    // The text's mentions are what the nodes say.
    let asked_mentions = mentions::mentions(&out.text).unwrap();
    assert_eq!(asked_mentions.users, vec![id]);
    assert!(asked_mentions.here);
}

#[test]
fn plain_paragraphs_are_stored_as_plain_text() {
    let asked = rich(vec![
        block(BlockKind::Paragraph, vec![plain("  one")]),
        block(
            BlockKind::Paragraph,
            vec![plain("two "), mention(MentionKind::Everyone, &[])],
        ),
    ]);
    assert_eq!(
        checked(Some(&asked), false),
        Ok(Body {
            text: "one\ntwo <!channel>".into(),
            rich: None
        })
    );
    // Plain text as before.
    let text = Body {
        text: "  hi ".into(),
        rich: None,
    };
    assert_eq!(checked(Some(&text), false).unwrap().text, "hi");
}

#[test]
fn empty_bodies_only_with_files() {
    let blank = rich(vec![block(BlockKind::Paragraph, vec![plain(" ")])]);
    assert_eq!(checked(Some(&blank), false), Err(EMPTY_BODY));
    assert_eq!(checked(Some(&blank), true), Ok(Body::default()));
    assert_eq!(checked(None, false), Err(EMPTY_BODY));
    assert_eq!(checked(None, true), Ok(Body::default()));
    // An empty code line is something.
    let code = rich(vec![block(BlockKind::Code, vec![plain(" ")])]);
    assert!(checked(Some(&code), false).is_ok());
}

/// What a hostile or broken app might send: each is refused, never
/// stored, never rendered.
#[test]
fn a_malicious_corpus_is_refused() {
    let one = |i: Inline| rich(vec![block(BlockKind::Paragraph, vec![i])]);
    let link = |url: &str| one(run("click", |r| r.link = url.into()));
    for url in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        " javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:msgbox",
        "file:///etc/passwd",
        "https://",
        "https://a b",
        "https://a\u{202E}b",
        "https://a\nb",
    ] {
        assert_eq!(checked(Some(&link(url)), false), Err(BAD_LINK), "{url:?}");
    }
    assert_eq!(
        checked(
            Some(&link(&format!("https://{}", "a".repeat(LINK_MAX)))),
            false
        ),
        Err(BAD_LINK)
    );
    for ok in ["https://kizuna.app/x?y=1#z", "http://a.b", "mailto:a@b.c"] {
        assert!(checked(Some(&link(ok)), false).is_ok(), "{ok}");
    }

    let refused = |b: Body| checked(Some(&b), false).is_err();
    // Inside runs: line breaks, control and hidden characters, nothing.
    assert!(refused(one(plain("a\nb"))));
    assert!(refused(one(plain("a\u{7}"))));
    assert!(refused(one(plain("invoice\u{202E}txt.exe"))));
    assert!(refused(one(plain(""))));
    assert!(refused(one(Inline { node: None })));
    // HTML is text, never markup: kept as typed.
    let html = one(run("<img src=x onerror=alert(1)>", |r| r.bold = true));
    assert_eq!(
        checked(Some(&html), false).unwrap().text,
        "<img src=x onerror=alert(1)>"
    );

    // Blocks: unknown kinds, nesting too deep, indent or language where
    // they don't belong, a bad language, formatting or mentions in code.
    let mut b = block(BlockKind::Paragraph, vec![plain("x")]);
    b.kind = 99;
    assert!(refused(rich(vec![b])));
    assert!(refused(rich(vec![block(
        BlockKind::Unspecified,
        vec![plain("x")]
    )])));
    let mut deep = block(BlockKind::Bullet, vec![plain("x")]);
    deep.indent = INDENT_MAX + 1;
    assert!(refused(rich(vec![deep])));
    let mut indented = block(BlockKind::Quote, vec![plain("x")]);
    indented.indent = 1;
    assert!(refused(rich(vec![indented])));
    let mut lang = block(BlockKind::Paragraph, vec![plain("x")]);
    lang.lang = "rust".into();
    assert!(refused(rich(vec![lang])));
    for bad in [
        "Rust",
        "c++ ",
        "x".repeat(LANG_MAX + 1).as_str(),
        "<script>",
    ] {
        let mut code = block(BlockKind::Code, vec![plain("x")]);
        code.lang = bad.into();
        assert!(refused(rich(vec![code])), "{bad}");
    }
    let marked = block(BlockKind::Code, vec![run("x", |r| r.bold = true)]);
    assert!(refused(rich(vec![marked])));
    let linked = block(
        BlockKind::Code,
        vec![run("x", |r| r.link = "https://a.b".into())],
    );
    assert!(refused(rich(vec![linked])));
    let at = block(BlockKind::Code, vec![mention(MentionKind::Here, &[])]);
    assert!(refused(rich(vec![at])));

    // Mentions: an id where needed, none where not, a known kind.
    assert!(refused(one(mention(MentionKind::User, &[1; 15]))));
    assert!(refused(one(mention(MentionKind::Here, &[1; 16]))));
    assert!(refused(one(mention(MentionKind::Unspecified, &[]))));
    let odd = MentionNode {
        kind: 42,
        ..MentionNode::default()
    };
    assert!(refused(one(Inline {
        node: Some(Node::Mention(odd))
    })));

    // Size: too many blocks or inlines, too much text.
    let many = (0..=BLOCKS_MAX)
        .map(|_| block(BlockKind::Bullet, vec![plain("x")]))
        .collect();
    assert_eq!(checked(Some(&rich(many)), false), Err(TOO_COMPLEX));
    let pieces = (0..=INLINES_MAX).map(|_| plain("x")).collect();
    assert_eq!(
        checked(Some(&rich(vec![block(BlockKind::Quote, pieces)])), false),
        Err(TOO_COMPLEX)
    );
    let long = block(BlockKind::Quote, vec![plain(&"a".repeat(BODY_MAX + 1))]);
    assert_eq!(checked(Some(&rich(vec![long])), false), Err(BODY_TOO_LONG));
}

/// A small deterministic generator of valid bodies: checking a checked
/// body again changes nothing, and its text never exceeds the limit.
#[test]
fn checking_is_idempotent_over_generated_bodies() {
    let mut seed: u64 = 0x5eed;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let words = ["hi", " ", "😀", "日本", "a_b", "**", "<x>", "\t"];
    for _ in 0..500 {
        let n = 1 + next(6);
        let blocks: Vec<Block> = (0..n)
            .map(|_| {
                let kind = [
                    BlockKind::Paragraph,
                    BlockKind::Bullet,
                    BlockKind::Ordered,
                    BlockKind::Quote,
                    BlockKind::Code,
                ][usize::try_from(next(5)).unwrap()];
                let code = kind == BlockKind::Code;
                let inlines = (0..1 + next(4))
                    .map(|_| {
                        if !code && next(5) == 0 {
                            mention(MentionKind::User, &[u8::try_from(next(255)).unwrap(); 16])
                        } else {
                            let w = words[usize::try_from(next(8)).unwrap()];
                            let bits = if code { 0 } else { next(64) };
                            run(w, |r| {
                                r.bold = bits & 1 != 0;
                                r.italic = bits & 2 != 0;
                                r.strike = bits & 4 != 0;
                                r.code = bits & 8 != 0;
                                r.spoiler = bits & 16 != 0;
                                if bits & 32 != 0 {
                                    r.link = "https://kizuna.app".into();
                                }
                            })
                        }
                    })
                    .collect();
                let mut b = block(kind, inlines);
                if matches!(kind, BlockKind::Bullet | BlockKind::Ordered) {
                    b.indent = u32::try_from(next(3)).unwrap();
                }
                if code && next(2) == 0 {
                    b.lang = "rust".into();
                }
                b
            })
            .collect();
        let Ok(once) = checked(Some(&rich(blocks)), true) else {
            continue;
        };
        assert!(once.text.chars().count() <= BODY_MAX);
        assert_eq!(checked(Some(&once), true), Ok(once.clone()));
    }
}

/// A code block (6.6) comes back byte for byte: tabs, leading and trailing
/// spaces and empty lines kept, up to the body's limits (BLOCKS_MAX lines,
/// BODY_MAX characters); one line more is refused.
#[test]
fn a_code_block_comes_back_byte_identical() {
    let line = |i: usize| -> Block {
        let mut b = if i % 7 == 3 {
            block(BlockKind::Code, Vec::new())
        } else {
            block(
                BlockKind::Code,
                vec![plain(&format!("\tfn f{i}() {{ }}  "))],
            )
        };
        b.lang = "rust".into();
        b
    };
    let lines: Vec<Block> = (0..BLOCKS_MAX).map(line).collect();
    let kept = checked(Some(&rich(lines.clone())), false).unwrap();
    assert_eq!(kept.rich.unwrap().blocks, lines);
    assert!(kept.text.starts_with("\tfn f0() { }  \n"));
    let too_many: Vec<Block> = (0..=BLOCKS_MAX).map(line).collect();
    assert_eq!(checked(Some(&rich(too_many)), false), Err(TOO_COMPLEX));
}
