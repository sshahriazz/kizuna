//! The Gallery pages of avatars, presence marks, avatar stacks and avatar buttons (docs/04
//! §9.7): every size and person hue, a picture and one that fails, each presence in the
//! identity's shape on each surface it sits on, stacks, and the button in every state. The
//! people and pictures here are made up; [`people`] and the pictures are shared with the rail
//! tile's page (`preview_tile.rs`) and the chips' and badges' pages.

use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, App, Div, FocusHandle, ImageFormat, ImageSource, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::{
    Avatar, AvatarButton, AvatarSize, AvatarStack, Ground, Hue, Person, Presence, PresenceMark,
    avatar, avatar_button, avatar_stack, presence_mark,
};
use crate::button::Popup;
use crate::button::preview::{row, stops};
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Disableable as _};
use crate::{ActiveTheme as _, Theme};

/// A made-up portrait (a person's shoulders on a plain ground), as an SVG the kit decodes.
const PORTRAIT: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'>\
    <rect width='64' height='64' fill='#6f8fa8'/>\
    <circle cx='32' cy='25' r='12' fill='#e9c9a8'/>\
    <path d='M10 64c2-15 11-22 22-22s20 7 22 22z' fill='#36536b'/></svg>";

/// A made-up workspace logo.
const LOGO: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'>\
    <rect width='64' height='64' fill='#2f3a56'/>\
    <path d='M14 46 32 14l18 32z' fill='#f2b84b'/>\
    <circle cx='32' cy='38' r='7' fill='#2f3a56'/></svg>";

static PORTRAIT_IMAGE: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
    Arc::new(gpui::Image::from_bytes(
        ImageFormat::Svg,
        PORTRAIT.as_bytes().to_vec(),
    ))
});

static LOGO_IMAGE: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
    Arc::new(gpui::Image::from_bytes(
        ImageFormat::Svg,
        LOGO.as_bytes().to_vec(),
    ))
});

/// Bytes that are no picture at all: decoding fails, so the initials show.
static BROKEN_IMAGE: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
    Arc::new(gpui::Image::from_bytes(
        ImageFormat::Png,
        b"not a picture".to_vec(),
    ))
});

/// A portrait for a person.
pub(crate) fn portrait() -> ImageSource {
    ImageSource::from(Arc::clone(&PORTRAIT_IMAGE))
}

/// A logo for a workspace.
pub(crate) fn logo() -> ImageSource {
    ImageSource::from(Arc::clone(&LOGO_IMAGE))
}

/// A picture that fails to load.
pub(crate) fn broken() -> ImageSource {
    ImageSource::from(Arc::clone(&BROKEN_IMAGE))
}

/// Seven made-up people, one in each person hue, then you.
pub(crate) fn people() -> [Person; 7] {
    let names = [
        "Mei Chen",
        "Aiko Tanaka",
        "Mateo Ruiz",
        "Kenji Sato",
        "Sora Kim",
        "Ren Ito",
    ];
    let mut slot = 0_u8;
    let others = names.map(|name| {
        let person = Person::new(name, name).in_hue(Hue::Slot(slot));
        slot += 1;
        person
    });
    let [a, b, c, d, e, f] = others;
    [a, b, c, d, e, f, Person::new("you", "Yuki Hayashi").you()]
}

/// A column of captioned rows, `space-6` apart.
fn page(rows: impl IntoIterator<Item = Div>, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s6)
        .children(rows)
        .into_any_element()
}

/// A plate of `ground`'s colour holding marks or faces.
fn plate(ground: Ground, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme.space.s3)
        .p(theme.space.s3)
        .rounded(theme.radius.md)
        .bg(ground.color(theme))
}

impl Component for Avatar {
    const NAME: &'static str = "Avatar";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A person's face (docs/04 §9.7): their picture, or their \
        initials on their person hue (yours is the accent's). Every size, every hue, a picture \
        and one that fails, and each presence.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let people = people();
        let sizes = AvatarSize::ALL.iter().enumerate().map(|(i, size)| {
            avatar(
                format!("avatar-{}", size.token()),
                &people[i % people.len()],
            )
            .avatar_size(*size)
        });
        let hues = people
            .iter()
            .enumerate()
            .map(|(i, person)| avatar(("avatar-hue", i), person));
        let pictured = Person::new("pictured", "Lena Park").picture(portrait());
        let failed = Person::new("failed", "Omar Haddad").picture(broken());
        let pictures = [
            avatar("avatar-picture-44", &pictured).avatar_size(AvatarSize::S44),
            avatar("avatar-picture-96", &pictured).avatar_size(AvatarSize::S96),
            avatar("avatar-failed-44", &failed).avatar_size(AvatarSize::S44),
        ];
        let presences = [AvatarSize::Row, AvatarSize::S32, AvatarSize::S64]
            .into_iter()
            .flat_map(|size| {
                Presence::ALL
                    .into_iter()
                    .zip(&people)
                    .map(move |(presence, person)| {
                        avatar(
                            format!("avatar-{}-{}", size.token(), presence.spoken()),
                            person,
                        )
                        .avatar_size(size)
                        .presence(presence)
                    })
            })
            .collect::<Vec<Avatar>>();
        page(
            [
                row(
                    "Sizes: 16 to 96, then the row's and the message's",
                    sizes,
                    t,
                ),
                row("Every person hue, then yours", hues, t),
                row("A picture, and one that failed: the initials", pictures, t),
                row(
                    "Online, away, do not disturb, offline: at the row's size, 32 and 64",
                    presences,
                    t,
                ),
            ],
            t,
        )
    }
}

impl Component for PresenceMark {
    const NAME: &'static str = "Presence";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Whether someone is around (docs/04 §9.7): online, away, \
        do not disturb or offline, each its own shape in the identity's round or square set, \
        ringed in the surface it sits on. On its own, as the presence picker shows it, and at \
        each avatar size.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let named = Presence::ALL.map(|presence| {
            presence_mark(presence).readable(format!("presence-{}", presence.spoken()))
        });
        let sizes = [
            AvatarSize::S16,
            AvatarSize::Row,
            AvatarSize::S32,
            AvatarSize::S64,
            AvatarSize::S96,
        ]
        .map(|size| {
            div()
                .flex()
                .items_center()
                .gap(t.space.s2)
                .children(Presence::ALL.map(|p| presence_mark(p).for_avatar(size)))
        });
        let grounds = [
            Ground::Sidebar,
            Ground::Raised,
            Ground::Overlay,
            Ground::Selected,
        ]
        .map(|ground| {
            plate(ground, t).children(Presence::ALL.map(|p| presence_mark(p).on(ground)))
        });
        page(
            [
                row("Online, away, do not disturb, offline", named, t),
                row("For avatars of 16, the row's size, 32, 64 and 96", sizes, t),
                row(
                    "On the sidebar, a card, a menu and a selected row",
                    grounds,
                    t,
                ),
            ],
            t,
        )
    }
}

impl Component for AvatarStack {
    const NAME: &'static str = "Avatar stack";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Who is in a channel or a thread (docs/04 §9.7): up to \
        three faces overlapping, the rest counted beside them. Decorative: the control holding \
        it is named instead.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let people = people();
        let stacks = |size: AvatarSize, key: &str| {
            [1_usize, 2, 3, 12].map(|total| {
                let shown = total.min(people.len());
                avatar_stack(format!("stack-{key}-{total}"), &people[..shown], total)
                    .avatar_size(size)
            })
        };
        // A stack inside the control it belongs to, which carries the name.
        let members = div()
            .id("stack-members")
            .role(Role::Group)
            .aria_label(SharedString::new_static("Members, 12"))
            .child(avatar_stack("stack-in-members", &people, 12));
        let on_raised = plate(Ground::Raised, t)
            .child(avatar_stack("stack-raised", &people, 5).on(Ground::Raised));
        page(
            [
                row(
                    "1, 2, 3 and 12 people at 20 px",
                    stacks(AvatarSize::S20, "20"),
                    t,
                ),
                row("At the row's size", stacks(AvatarSize::Row, "row"), t),
                row(
                    "Named by its control, and on a card",
                    [members.into_any_element(), on_raised.into_any_element()],
                    t,
                ),
            ],
            t,
        )
    }
}

/// Live Tab stops in the avatar button preview.
const BUTTON_STOPS: usize = 3;

/// The next Tab stop (the preview counts them, so there is always one).
fn next(stops: &mut impl Iterator<Item = FocusHandle>, cx: &mut App) -> FocusHandle {
    stops.next().unwrap_or_else(|| cx.focus_handle())
}

impl Component for AvatarButton {
    const NAME: &'static str = "Avatar button";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An avatar you can press: your account in the sidebar, a \
        face that opens a profile (docs/04 §9.7). A gutter round the face takes the hover and \
        the focus ring, never the picture. Every state.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("avatar-button-focus", BUTTON_STOPS, window, cx);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let people = people();
        let [mei, .., you] = &people;
        let live = [
            avatar_button("avatar-button-mei", mei)
                .presence(Presence::Online)
                .focusable(&next(&mut stops, cx))
                .on_click(|_, _, _| {}),
            avatar_button("avatar-button-account", you)
                .presence(Presence::DoNotDisturb)
                .label("Your account")
                .popup(Popup::Menu)
                .expanded(false)
                .focusable(&next(&mut stops, cx))
                .on_click(|_, _, _| {}),
            avatar_button("avatar-button-row", mei)
                .avatar_size(AvatarSize::Row)
                .focusable(&next(&mut stops, cx))
                .on_click(|_, _, _| {}),
        ];
        let held = Held::ALL.map(|held| {
            avatar_button(format!("avatar-button-{}", held.name()), mei)
                .presence(Presence::Online)
                .held(held)
        });
        let disabled = [avatar_button("avatar-button-disabled", mei).disabled(true)];
        page(
            [
                row(
                    "Live: a profile, your account's menu, a row's face",
                    live,
                    t,
                ),
                row("Hover, pressed, focus", held, t),
                row("Disabled", disabled, t),
            ],
            t,
        )
    }
}
