//! The registry entries of the editor's own overlays: the `/`, `@` and `:` lists and the selection
//! toolbar, held still for the Gallery. They open live in the text editor's preview (type `/`
//! or select text in its rich field).

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use kizuna_rich_text::Mention;

use super::list;
use super::mentions::{MentionOption, MentionSource};
use super::toolbar;
use super::{SelectionToolbar, Suggestions};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::registry::{Component, Scope, Status};

/// The people the `@` list's picture offers.
fn people() -> [MentionOption; 3] {
    [
        ("u1", "Mei Chen", "@mei"),
        ("u2", "Mateo Silva", "@mateo"),
        ("u3", "Aiko Tanaka", "@aiko"),
    ]
    .map(|(id, name, handle)| MentionOption {
        mention: Mention::user(id, name),
        detail: Some(handle.into()),
    })
}

/// The people the text editor's own preview offers after `@`: the same three, filtered by
/// name or username.
pub(in crate::text_editor) struct SamplePeople;

impl MentionSource for SamplePeople {
    fn search(&self, query: &str, _: &App) -> Vec<MentionOption> {
        let query = query.to_lowercase();
        people()
            .into_iter()
            .filter(|o| {
                o.mention.label.to_lowercase().contains(&query)
                    || o.detail
                        .as_ref()
                        .is_some_and(|d| d.to_lowercase().contains(&query))
            })
            .collect()
    }
}

impl Component for Suggestions {
    const NAME: &'static str = "Editor pickers";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The rich editor's `/` command list and `@` mention \
        picker (docs/04 §9.3) and its `:` emoji list (§8.8.4): menus at the caret that filter as you type while focus stays \
        in the editor, the highlighted option read as the field's active descendant. Each \
        command shows its icon and says what it does; each person their username; each emoji \
        its shortcode and name.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let commands = list::still(None, t, window, cx);
        let mut people = people().to_vec();
        people.push(MentionOption {
            mention: Mention::role("r1", "Design"),
            detail: Some("12 members".into()),
        });
        people.push(MentionOption {
            mention: Mention::here(),
            detail: Some("Everyone online in this channel".into()),
        });
        let mentions = list::still(Some(&people), t, window, cx);
        let emoji = list::still_emoji("part", t, window, cx);
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(t.space.s6)
            .child(row("Commands, after /", [commands], t))
            .child(row("People, roles and @here, after @", [mentions], t))
            .child(row("Emoji, after : and two characters", [emoji], t))
            .into_any_element()
    }
}

impl Component for SelectionToolbar {
    const NAME: &'static str = "Selection toolbar";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The tools over a selection in the rich editor \
        (docs/04 §9.3): bold, italic, strikethrough, code and link, reached with Alt-F10 and \
        moved through with ← →. Held still here: bold on, italic hovered, strikethrough with \
        the focus ring.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let bar = toolbar::still(&theme, cx);
        div()
            .child(row("Over a selection", [bar], &theme))
            .into_any_element()
    }
}
