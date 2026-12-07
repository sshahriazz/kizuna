//! A page's card (slice 11.3): its head's OpenGraph and Twitter meta tags
//! and its `<title>`, read with html5ever's tokenizer (the HTML5
//! tokenizing rules, so a script's or a style's text is never taken for
//! tags). Nothing else of the page is kept; reading stops at the head's
//! end. No images.

use std::cell::{Cell, RefCell};

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use kizuna_contract_messaging::link_cards::{
    self as lc, DESCRIPTION_MAX, LinkCard, SITE_MAX, TITLE_MAX,
};
use reqwest::Url;

/// What the head says, as the tokenizer goes.
#[derive(Default)]
struct Head {
    title: RefCell<String>,
    in_title: Cell<bool>,
    done: Cell<bool>,
    /// `property` or `name` (lower case) and `content`, in order.
    meta: RefCell<Vec<(String, String)>>,
}

impl TokenSink for Head {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        if self.done.get() {
            return TokenSinkResult::Continue;
        }
        match token {
            Token::TagToken(tag) => match (tag.kind, &*tag.name) {
                (TagKind::StartTag, "title") => {
                    self.in_title.set(true);
                    return TokenSinkResult::RawData(RawKind::Rcdata);
                }
                (TagKind::EndTag, "title") => self.in_title.set(false),
                (TagKind::StartTag, "meta") => {
                    let attr = |want: &str| {
                        tag.attrs
                            .iter()
                            .find(|a| &*a.name.local == want)
                            .map(|a| a.value.to_string())
                    };
                    if let (Some(key), Some(content)) =
                        (attr("property").or_else(|| attr("name")), attr("content"))
                    {
                        self.meta
                            .borrow_mut()
                            .push((key.to_ascii_lowercase(), content));
                    }
                }
                (TagKind::StartTag, "script") => {
                    return TokenSinkResult::RawData(RawKind::ScriptData);
                }
                (TagKind::StartTag, "style" | "noscript" | "noframes" | "iframe" | "xmp") => {
                    return TokenSinkResult::RawData(RawKind::Rawtext);
                }
                (TagKind::StartTag, "textarea") => {
                    return TokenSinkResult::RawData(RawKind::Rcdata);
                }
                (TagKind::EndTag, "head") | (TagKind::StartTag, "body") => self.done.set(true),
                _ => {}
            },
            Token::CharacterTokens(text) if self.in_title.get() => {
                let mut title = self.title.borrow_mut();
                if title.len() < 4 * TITLE_MAX {
                    title.push_str(&text);
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

impl Head {
    /// The first meta tag's content among `keys`, if not blank.
    fn first(&self, keys: &[&str]) -> Option<String> {
        let meta = self.meta.borrow();
        keys.iter().find_map(|k| {
            meta.iter()
                .find(|(key, content)| key == k && !content.trim().is_empty())
                .map(|(_, content)| content.clone())
        })
    }
}

/// The card of `html` (the page `url` ended at) for `link` (as the
/// message has it); `None` when it has no title.
#[must_use]
pub fn card(link: &str, url: &Url, html: &str) -> Option<LinkCard> {
    let head = Head::default();
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(html));
    let tokenizer = Tokenizer::new(head, TokenizerOpts::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let head = &tokenizer.sink;
    let title = head
        .first(&["og:title", "twitter:title"])
        .unwrap_or_else(|| head.title.borrow().clone());
    let title = lc::clip(&title, TITLE_MAX);
    if title.is_empty() {
        return None;
    }
    let host = url.host_str().unwrap_or_default();
    let site = head
        .first(&["og:site_name"])
        .unwrap_or_else(|| host.strip_prefix("www.").unwrap_or(host).to_owned());
    let description = head
        .first(&["og:description", "twitter:description", "description"])
        .unwrap_or_default();
    Some(LinkCard {
        url: link.to_owned(),
        site: lc::clip(&site, SITE_MAX),
        title,
        description: lc::clip(&description, DESCRIPTION_MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn open_graph_wins_over_the_title() {
        let html = r#"<!doctype html><html><head>
            <title>Fallback &amp; more</title>
            <meta property="og:title" content="Rail spacing, take three">
            <meta property="og:site_name" content="Kizuna design">
            <META NAME="description" content="Icons at 40 px &mdash; 8 px apart.">
            </head><body><meta property="og:title" content="not in the head"></body>"#;
        let c = card("https://x.example/a", &at("https://x.example/a"), html).unwrap();
        assert_eq!(c.title, "Rail spacing, take three");
        assert_eq!(c.site, "Kizuna design");
        assert_eq!(c.description, "Icons at 40 px — 8 px apart.");
        assert_eq!(c.url, "https://x.example/a");
    }

    #[test]
    fn the_title_and_host_do_without_meta_tags() {
        let html = "<html><head><title>\n  A   page\n</title></head>";
        let c = card(
            "http://www.example.org",
            &at("https://www.example.org/"),
            html,
        )
        .unwrap();
        assert_eq!(
            (c.title.as_str(), c.site.as_str()),
            ("A page", "example.org")
        );
        assert_eq!(c.description, "");
    }

    #[test]
    fn scripts_and_styles_are_not_read_as_tags() {
        let html = r#"<head><script>document.write('<meta property="og:title" content="evil">')</script>
            <style>/* <title>evil</title> */</style><title>Real</title></head>"#;
        let c = card("https://a.dev", &at("https://a.dev"), html).unwrap();
        assert_eq!(c.title, "Real");
    }

    #[test]
    fn no_title_no_card_and_long_text_is_clipped() {
        assert_eq!(
            card("https://a.dev", &at("https://a.dev"), "<p>hi</p>"),
            None
        );
        let long = format!("<title>{}</title>", "word ".repeat(400));
        let c = card("https://a.dev", &at("https://a.dev"), &long).unwrap();
        assert_eq!(c.title.chars().count(), TITLE_MAX);
    }
}
