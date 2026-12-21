//! The Gallery pages of tags, status words, icon tiles and monograms (docs/04 §9.7): every
//! tone, forum tags with their emoji, a neutral tag on a selected row, "Coming soon" beside a
//! disabled button and on a disabled choice card, and tiles at every size.

use std::sync::Arc;

use gpui::{AnyElement, App, Div, IntoElement, ParentElement as _, Styled as _, Window, div};

use super::{IconTile, StatusLabel, Tag, TileSize, coming_soon, icon_tile, monogram, status, tag};
use crate::avatar::{AvatarSize, Hue, Person};
use crate::button::preview::row;
use crate::button::{ButtonStyle, button};
use crate::card::card;
use crate::icon::Icon;
use crate::registry::{Component, Scope, Status};
use crate::theme::Tone;
use crate::traits::{Clickable as _, Disableable as _};
use crate::{ActiveTheme as _, Theme};

/// A column of captioned rows, `space-6` apart.
fn page(rows: impl IntoIterator<Item = Div>, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s6)
        .children(rows)
        .into_any_element()
}

/// The toned tones, in order.
const TONED: [(Tone, &str); 5] = [
    (Tone::Accent, "New"),
    (Tone::Success, "Verified"),
    (Tone::Warning, "Expiring"),
    (Tone::Danger, "Expired"),
    (Tone::Info, "Beta"),
];

impl Component for Tag {
    const NAME: &'static str = "Tag";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A short label saying what something is (docs/04 §9.7): \
        neutral, or in a status's colours; a forum tag with its emoji first. It never \
        truncates. \"Coming soon\" follows a control that isn't there yet.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let neutral = ["Agent", "Bot", "Owner", "Admin", "Private", "PDF"]
            .map(|label| tag(format!("tag-{label}"), label));
        let toned = TONED.map(|(tone, label)| tag(format!("tag-{label}"), label).tone(tone));
        let forum = [("🐛", "Bug"), ("💡", "Idea"), ("📣", "Announcement")]
            .map(|(emoji, label)| tag(format!("tag-forum-{label}"), label).emoji(emoji));
        let roles = [
            (Some(0x00e0_5a47), "Admin"),
            (Some(0x003b_82f6), "Moderator"),
            (None, "Member"),
        ]
        .map(|(colour, label)| tag(format!("tag-role-{label}"), label).role(colour));
        // A selected row: the neutral tag drops its fill, a toned one keeps its own.
        let selected = div()
            .flex()
            .items_center()
            .gap(t.space.s2)
            .px(t.space.s3)
            .h(t.size.row_nav)
            .rounded(t.radius.sm)
            .bg(t.colors.bg_selected)
            .child(tag("tag-selected-bot", "Bot").bare(true))
            .child(
                tag("tag-selected-expired", "Expired")
                    .tone(Tone::Danger)
                    .bare(true),
            );
        let soon = div()
            .flex()
            .items_center()
            .gap(t.space.s1_5)
            .child(
                button("tag-soon-call", "Start a call")
                    .variant(ButtonStyle::Ghost)
                    .disabled(true),
            )
            .child(coming_soon("tag-soon"));
        // A choice card that isn't there yet: disabled, the tag at its top right.
        let soon_card = card("tag-soon-card", "Voice workspace")
            .choice(false)
            .on_click(|_, _, _| {})
            .disabled(true)
            .child("Voice workspace")
            .child(coming_soon("tag-soon-corner").corner());
        let soon_card = div().w(t.size.dialog_sm).child(soon_card);
        page(
            [
                row("Neutral", neutral, t),
                row("New, verified, expiring, expired, beta", toned, t),
                row("Forum tags", forum, t),
                row("Roles, with their colour", roles, t),
                row("On a selected row", [selected], t),
                row(
                    "Coming soon: after a disabled button, on a disabled choice card",
                    [soon, soon_card],
                    t,
                ),
            ],
            t,
        )
    }
}

impl Component for StatusLabel {
    const NAME: &'static str = "Status";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A state in a dot and a word (docs/04 §9.7): the dot in a \
        tone's solid colour, the word in small secondary text, so colour is never the only \
        signal.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let words = [
            (Tone::Success, "Active"),
            (Tone::Warning, "Paused"),
            (Tone::Danger, "Revoked"),
            (Tone::Info, "Syncing"),
            (Tone::Accent, "Invited"),
            (Tone::Neutral, "Draft"),
        ]
        .map(|(tone, word)| status(format!("status-{word}"), tone, word));
        page(
            [row(
                "Active, paused, revoked, syncing, invited, draft",
                words,
                t,
            )],
            t,
        )
    }
}

impl Component for IconTile {
    const NAME: &'static str = "Icon tile and monogram";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An icon on a rounded square in a tone's colours, or \
        initials on a colour for an integration or an agent with no picture (docs/04 §9.7). \
        Small corners and a medium icon under 40 px, larger ones from 40.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let sizes = [
            TileSize::Small,
            TileSize::Default,
            TileSize::Avatar(AvatarSize::S44),
            TileSize::Avatar(AvatarSize::S64),
        ];
        let neutral = sizes.map(|size| icon_tile(Icon::File).tile_size(size));
        let toned = [
            (Icon::File, Tone::Info, "Document"),
            (Icon::Photo, Tone::Info, "Image"),
            (Icon::CircleCheck, Tone::Success, "Approved"),
            (Icon::AlertTriangle, Tone::Warning, "Needs review"),
            (Icon::AlertCircle, Tone::Danger, "Failed"),
            (Icon::Bell, Tone::Accent, "Reminder"),
        ]
        .map(|(icon, tone, label)| {
            icon_tile(icon)
                .tone(tone)
                .label(format!("tile-{label}"), label)
        });
        let deploy = Person::new("deploy", "Deploy Bot").in_hue(Hue::Slot(2));
        let github = Person::new("github", "GitHub").in_hue(Hue::Slot(5));
        let monograms = sizes
            .map(|size| monogram(&deploy).tile_size(size))
            .into_iter()
            .chain([monogram(&github)
                .tile_size(TileSize::Avatar(AvatarSize::S44))
                .label("tile-github", "GitHub")])
            // A workspace in its chosen icon colour, grey (colour 0: secondary on a control).
            .chain([
                monogram(&Person::workspace("ws-quiet", "Quiet Room", Some(0)))
                    .tile_size(TileSize::Avatar(AvatarSize::S44))
                    .label("tile-quiet", "Quiet Room, grey"),
            ]);
        page(
            [
                row("Neutral: small, default, 44 and 64", neutral, t),
                row("Toned, named on their own", toned, t),
                row(
                    "Monograms: one initial under 28 px, two from 28; a workspace in grey",
                    monograms,
                    t,
                ),
            ],
            t,
        )
    }
}
