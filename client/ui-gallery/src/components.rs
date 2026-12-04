//! The component pages (slice 1.7): buttons, choices, people and status,
//! each in every state, all keyboard-operable and labelled.

use std::time::Duration;

use gpui::{
    App, ClickEvent, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, px,
};

use super::{Gallery, PEOPLE, caption, list, para, subheading};
use kizuna_ui_kit::avatar::{self, Presence, avatar, unread_dot, unread_pill};
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::choice::{Check, checkbox, radio_group, select_button, switch, tab_panel, tabs};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds, tooltip};
use kizuna_ui_kit::status::{
    Severity, banner, divider, empty_state, error_state, labelled_divider, loading, progress,
    skeleton, spinner,
};
use kizuna_ui_kit::theme::{ActiveTheme, Theme};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::typography::{self, TypographyExt};

/// Message display choices (the radio group).
pub const DISPLAY: [&str; 3] = ["Comfortable", "Compact", "Minimal"];
/// The demo channel's tabs.
pub const TABS: [&str; 3] = ["Messages", "Files", "Pins"];
/// Notification choices (the select): (menu id, label).
pub const NOTIFY: [(&str, &str); 3] = [
    ("notify-all", "All messages"),
    ("notify-mentions", "Mentions only"),
    ("notify-none", "Nothing"),
];
/// What "All notifications" stands for.
const KINDS: [&str; 3] = ["Mentions", "Replies", "Reactions"];
/// How long the loading button's save takes.
pub const SAVE_TIME: Duration = Duration::from_millis(1500);

/// The pages' controls and state.
pub(super) struct Components {
    primary: FocusHandle,
    secondary: FocusHandle,
    ghost: FocusHandle,
    danger: FocusHandle,
    compact: FocusHandle,
    archive: FocusHandle,
    save: FocusHandle,
    search: FocusHandle,
    settings: FocusHandle,
    bell: FocusHandle,
    pub(super) saving: bool,
    _saving: Option<Task<()>>,
    /// What the last button did.
    pub(super) pressed: Option<SharedString>,

    all: FocusHandle,
    kinds: [FocusHandle; 3],
    pub(super) kinds_on: [bool; 3],
    locked: FocusHandle,
    compact_mode: FocusHandle,
    pub(super) compact_on: bool,
    show_presence: FocusHandle,
    pub(super) presence_on: bool,
    cellular: FocusHandle,
    pub(super) display: RovingList,
    pub(super) display_selected: usize,
    pub(super) tabs: RovingList,
    pub(super) tab_selected: usize,
    select: FocusHandle,
    select_at: TriggerBounds,
    pub(super) select_menu: Slot<ContextMenu>,
    pub(super) notify: usize,

    retry: FocusHandle,
    write: FocusHandle,
    reload: FocusHandle,
    /// What the last status-page action did.
    pub(super) acted: Option<SharedString>,
}

impl Components {
    pub(super) fn new(cx: &mut Context<Gallery>) -> Self {
        let stop = |cx: &mut Context<Gallery>| cx.focus_handle().tab_stop(true);
        let labels = |items: &[&'static str]| items.iter().map(|&s| s.into()).collect();
        Self {
            primary: stop(cx),
            secondary: stop(cx),
            ghost: stop(cx),
            danger: stop(cx),
            compact: stop(cx),
            archive: stop(cx),
            save: stop(cx),
            search: stop(cx),
            settings: stop(cx),
            bell: stop(cx),
            saving: false,
            _saving: None,
            pressed: None,
            all: stop(cx),
            kinds: [stop(cx), stop(cx), stop(cx)],
            kinds_on: [true, false, false],
            locked: stop(cx),
            compact_mode: stop(cx),
            compact_on: false,
            show_presence: stop(cx),
            presence_on: true,
            cellular: stop(cx),
            display: RovingList::new(labels(&DISPLAY), true, cx),
            display_selected: 0,
            tabs: RovingList::new(labels(&TABS), true, cx),
            tab_selected: 0,
            select: stop(cx),
            select_at: TriggerBounds::default(),
            select_menu: Slot::default(),
            notify: 1,
            retry: stop(cx),
            write: stop(cx),
            reload: stop(cx),
            acted: None,
        }
    }

    /// Keeps the roving lists on what has focus (call at the start of render).
    pub(super) fn sync(&mut self, window: &Window) {
        self.display.sync(window);
        self.tabs.sync(window);
        // Tab enters a group at its selected item.
        if self.display.focused(window).is_none() {
            self.display.select(self.display_selected);
        }
        if self.tabs.focused(window).is_none() {
            self.tabs.select(self.tab_selected);
        }
    }

    /// The focused control of the pages, for [`Gallery::focused_name`].
    pub(super) fn focused_name(&self, window: &Window) -> Option<String> {
        if let Some(i) = self.display.focused(window) {
            return Some(format!("display:{}", DISPLAY[i]));
        }
        if let Some(i) = self.tabs.focused(window) {
            return Some(format!("tab:{}", TABS[i]));
        }
        let kinds = KINDS.iter().zip(&self.kinds).map(|(k, h)| (*k, h));
        [
            ("button:Send", &self.primary),
            ("button:Cancel", &self.secondary),
            ("button:Skip", &self.ghost),
            ("button:Delete channel", &self.danger),
            ("button:Reply", &self.compact),
            ("button:Archive", &self.archive),
            ("button:Save changes", &self.save),
            ("icon:Search", &self.search),
            ("icon:Settings", &self.settings),
            ("icon:Notifications", &self.bell),
            ("check:All notifications", &self.all),
            ("check:Direct messages", &self.locked),
            ("switch:Compact mode", &self.compact_mode),
            ("switch:Show presence", &self.show_presence),
            ("switch:Sync over cellular", &self.cellular),
            ("select:Notifications", &self.select),
            ("status:Retry now", &self.retry),
            ("status:Write a message", &self.write),
            ("status:Try again", &self.reload),
        ]
        .into_iter()
        .map(|(n, h)| (n.to_owned(), h))
        .chain(kinds.map(|(k, h)| (format!("check:{k}"), h)))
        .find(|(_, h)| h.is_focused(window))
        .map(|(name, _)| name)
    }

    /// "All notifications": on, off or mixed.
    #[must_use]
    pub(super) fn all_value(&self) -> Check {
        match self.kinds_on.iter().filter(|on| **on).count() {
            0 => Check::Off,
            n if n == KINDS.len() => Check::On,
            _ => Check::Mixed,
        }
    }
}

/// A row of controls that wraps.
fn row() -> Div {
    div().flex().flex_wrap().items_center().gap(px(space::S2))
}

/// A column of a page.
fn column() -> Div {
    div().flex().flex_col().gap(px(space::S3))
}

/// A one-line status a screen reader reads when it changes.
fn status_line(id: &'static str, text: SharedString, theme: &Theme) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Status)
        .aria_label(text.clone())
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_secondary)
        .child(text)
}

/// A click handler that reports `label` as pressed.
fn press(
    label: &'static str,
    cx: &mut Context<Gallery>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |g: &mut Gallery, _: &ClickEvent, _, cx| {
        g.pressed(format!("Pressed {label}"), cx);
    })
}

impl Gallery {
    /// Text roles, headings, badges, pictures, notices and form rows: what a
    /// feature composes to show things.
    pub(super) fn display(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use kizuna_ui_kit::badge::{self, Tone};
        use kizuna_ui_kit::card::{panel_row, table, well};
        use kizuna_ui_kit::form::{copy_field, setting_row};
        use kizuna_ui_kit::heading::{group_label, page_title, section};
        use kizuna_ui_kit::media::{avatar_stack, icon_tile, monogram};
        use kizuna_ui_kit::status::{callout, inline_empty, live_line};
        use kizuna_ui_kit::text;
        use kizuna_ui_kit::toolbar::{actions, floating, tool};

        let theme = cx.theme().clone();
        let c = theme.colors;
        let roles = column()
            .gap(px(space::S1))
            .child(text::strong("Strong: a title in a row", &theme))
            .child(text::secondary(
                "Secondary: detail that carries meaning",
                &theme,
            ))
            .child(text::muted("Muted: help and supporting detail", &theme))
            .child(text::caption("Caption: timestamps and counts", &theme))
            .child(text::mono("kz-Q4mR", &theme))
            .child(text::meta(["Mac", "Lisbon", "now"], &theme))
            .child(div().max_w(px(360.0)).child(text::two_lines(
                "Two lines",
                "A title over a line of detail; both truncate",
                &theme,
            )))
            .child(text::quote("“Quoted text sits behind a rule.”", &theme))
            .child(text::code_block(
                "code",
                "pub const RAIL: f32 = 64.0;\nlet gap = 8.0;",
                &theme,
            ))
            .child(
                row()
                    .child(text::keycap("⌘K", &theme))
                    .child(text::keycap("Esc", &theme)),
            );
        let headings = column()
            .child(page_title(
                "demo-page",
                "Page title",
                Some("One or two sentences about the page.".into()),
                &theme,
            ))
            .child(
                section(
                    "demo-section",
                    "Section",
                    Some("A line about the section.".into()),
                    &theme,
                )
                .child(text::secondary("The section's content.", &theme)),
            )
            .child(group_label("demo-group", "Group label", 3, &theme));
        let tones = [
            Tone::Neutral,
            Tone::Accent,
            Tone::Good,
            Tone::Warning,
            Tone::Danger,
        ];
        let names = ["Neutral", "Accent", "Good", "Warning", "Danger"];
        let badges = column()
            .child(
                row().children(
                    tones
                        .iter()
                        .zip(names)
                        .map(|(&t, n)| badge::tag(n, t, &theme)),
                ),
            )
            .child(
                row().children(
                    tones
                        .iter()
                        .zip(names)
                        .map(|(&t, n)| badge::pill(n, t, &theme)),
                ),
            )
            .child(
                row().children(
                    tones
                        .iter()
                        .zip(names)
                        .map(|(&t, n)| badge::status(n, t, &theme)),
                ),
            )
            .child(
                row()
                    .child(badge::label("Admin", &theme))
                    .child(badge::label("PDF", &theme))
                    .child(badge::count(3, Tone::Danger, &theme))
                    .child(badge::count(12, Tone::Accent, &theme))
                    .child(badge::count(120, Tone::Neutral, &theme))
                    .child(badge::dot(c.avatar_3, 8.0)),
            );
        let media = row()
            .gap(px(space::S3))
            .child(icon_tile(Icon::Monitor, 40.0, Tone::Neutral, false, &theme))
            .child(icon_tile(Icon::Bell, 32.0, Tone::Accent, false, &theme))
            .child(icon_tile(Icon::CircleCheck, 32.0, Tone::Good, true, &theme))
            .child(monogram("K", c.avatar_8, 40.0, &theme))
            .child(avatar_stack(
                "stack",
                &PEOPLE.map(|(id, name, _)| (id, name)),
                24.0,
                4,
            ));
        let notices = column()
            .max_w(px(520.0))
            .child(callout(
                "demo-callout",
                Severity::Warning,
                "Messages older than 90 days are deleted.",
                &theme,
            ))
            .child(well(&theme).child(text::secondary(
                "A well: a recessed box for a preview or a value.",
                &theme,
            )))
            .child(table(&theme).child(inline_empty("Nothing here yet.", &theme)))
            .child(live_line("demo-live", "Changes saved.", Tone::Good, &theme));
        let rows = table(&theme)
            .max_w(px(520.0))
            .child(
                panel_row(true, &theme).child(div().flex_1().child(setting_row(
                    "Show link previews",
                    Some("Under messages that link to a page.".into()),
                    text::muted("On", &theme),
                    &theme,
                ))),
            )
            .child(
                panel_row(false, &theme)
                    .child(copy_field(
                        "demo-copy",
                        "https://kizuna.app/i/kz-Q4mR",
                        true,
                        &theme,
                    ))
                    .child(text::muted("A copy field", &theme)),
            );
        let bars = row()
            .gap(px(space::S4))
            .child(
                floating("demo-toolbar", "Message actions", &theme)
                    .child(tool("demo-tool-react", Icon::SmilePlus, "Add a reaction"))
                    .child(tool("demo-tool-reply", Icon::Reply, "Reply"))
                    .child(tool("demo-tool-more", Icon::Ellipsis, "More")),
            )
            .child(actions().child(text::muted("Actions sit on the right", &theme)));
        let emphasis = column()
            .gap(px(space::S1))
            .max_w(px(360.0))
            .child(
                row()
                    .gap(px(space::S3))
                    .type_style(&typography::BODY)
                    .text_color(c.text_secondary)
                    .child(text::name(
                        "design (unread)",
                        text::Emphasis::Unread,
                        &theme,
                    ))
                    .child(text::name("random", text::Emphasis::Normal, &theme))
                    .child(text::name("muted-room", text::Emphasis::Dimmed, &theme)),
            )
            .child(
                row()
                    .gap(px(space::S3))
                    .child(text::toned(
                        "Queued: sends when you're back online",
                        Tone::Warning,
                        Some(Icon::Clock),
                        &theme,
                    ))
                    .child(text::toned("81 / 80", Tone::Danger, None, &theme)),
            )
            .child(kizuna_ui_kit::status::toned_divider(
                "new-divider",
                "New messages",
                Tone::Danger,
                &theme,
            ))
            .child(
                kizuna_ui_kit::card::toned_panel(Tone::Danger, &theme)
                    .child(text::strong("Stop every agent", &theme))
                    .child(text::muted(
                        "A toned panel: for the one block that warns.",
                        &theme,
                    )),
            )
            .child(
                kizuna_ui_kit::screen::header("demo-header", "Members", 2, &theme)
                    .count(14)
                    .subtitle("demo-header-about", "A header with a count and a subtitle")
                    .border_1()
                    .rounded(px(radius::MD)),
            );
        column()
            .gap(px(space::S4))
            .child(para(
                "display-intro",
                "What a feature composes to show things. Features never pick a size, a colour, a border or a shadow by hand.",
                c.text_secondary,
            ))
            .child(subheading("h-text-roles", "Text roles"))
            .child(roles)
            .child(subheading("h-emphasis", "Names, tones and headers"))
            .child(emphasis)
            .child(subheading("h-headings", "Headings"))
            .child(headings)
            .child(subheading("h-badges", "Badges"))
            .child(badges)
            .child(subheading("h-media", "Tiles, monograms and stacks"))
            .child(media)
            .child(subheading("h-notices", "Notices and boxes"))
            .child(notices)
            .child(subheading("h-rows", "Rows and fields"))
            .child(rows)
            .child(subheading("h-bars", "Toolbars"))
            .child(bars)
    }

    /// Lists, cards and chips: every clickable surface a feature composes.
    pub(super) fn collections(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use kizuna_ui_kit::card::{card, panel};
        use kizuna_ui_kit::chip::{chip, icon_chip, reaction, removable_chip};
        use kizuna_ui_kit::link::{link, text_link};
        use kizuna_ui_kit::list_item::{Density, list_item, nav_heading, nav_item};
        use kizuna_ui_kit::segmented::{segment, segmented, swatch};

        let theme = cx.theme().clone();
        let c = theme.colors;
        let said = self
            .parts
            .pressed
            .clone()
            .unwrap_or_else(|| "Nothing pressed yet".into());
        let mut item = |id: &'static str, text: &'static str, density: Density| {
            list_item(id, Role::ListItem, text)
                .debug_selector(move || id.into())
                .density(density)
                .on_click(press(text, cx))
                .child(text)
        };
        let rows = column()
            .max_w(px(360.0))
            .gap(px(space::S0_5))
            .child(item("li-line", "One line (36 px)", Density::Line))
            .child(item("li-nav", "Navigation (30 px)", Density::Nav))
            .child(
                list_item("li-tall", Role::ListItem, "Two lines")
                    .density(Density::Tall)
                    .on_click(press("Two lines", cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child("Two lines")
                            .child(caption("As tall as its content", c.text_muted)),
                    ),
            )
            .child(
                list_item("li-selected", Role::ListBoxOption, "Selected")
                    .selected(true)
                    .on_click(press("Selected", cx))
                    .child("Selected"),
            )
            .child(
                list_item(
                    "li-current",
                    Role::ListBoxOption,
                    "Current (the keyboard's row)",
                )
                .current(true)
                .on_click(press("Current", cx))
                .child("Current (the keyboard's row)"),
            )
            .child(
                list_item("li-disabled", Role::ListItem, "Disabled")
                    .debug_selector(|| "li-disabled".into())
                    .on_click(press("Disabled", cx))
                    .disabled(true)
                    .child("Disabled"),
            );
        let nav = column()
            .w(px(kizuna_ui_kit::list_item::NAV_WIDTH))
            .gap(px(space::S0_5))
            .p(px(space::S2))
            .rounded(px(radius::LG))
            .bg(c.bg_sidebar)
            .child(nav_heading("nav-h", "Workspace", true, &theme))
            .child(
                nav_item("nav-a", "Overview", true)
                    .on_click(press("Overview", cx))
                    .child("Overview"),
            )
            .child(
                nav_item("nav-b", "Members", false)
                    .on_click(press("Members", cx))
                    .child("Members"),
            );
        let cards = row()
            .items_start()
            .gap(px(space::S3))
            .child(
                card("card-plain", Role::ListItem, "A card")
                    .debug_selector(|| "card-plain".into())
                    .w(px(220.0))
                    .on_click(press("a card", cx))
                    .child(div().type_style(&typography::BODY_STRONG).child("A card"))
                    .child(caption("One thing you can open.", c.text_secondary)),
            )
            .child(
                card("card-on", Role::RadioButton, "Chosen")
                    .checked(true)
                    .w(px(220.0))
                    .on_click(press("a chosen card", cx))
                    .child(div().type_style(&typography::BODY_STRONG).child("Chosen"))
                    .child(caption("A card that is a radio option.", c.text_secondary)),
            )
            .child(
                card("card-off", Role::RadioButton, "Not chosen")
                    .checked(false)
                    .w(px(220.0))
                    .on_click(press("an unchosen card", cx))
                    .child(
                        div()
                            .type_style(&typography::BODY_STRONG)
                            .child("Not chosen"),
                    )
                    .child(caption("Hover it: the border comes up.", c.text_secondary)),
            )
            .child(
                panel(&theme)
                    .w(px(220.0))
                    .child(div().type_style(&typography::BODY_STRONG).child("A panel"))
                    .child(caption(
                        "The same block, only a container.",
                        c.text_secondary,
                    )),
            );
        let chips = row()
            .child(chip("chip-on", "Has files", true).on_click(press("Has files", cx)))
            .child(
                chip("chip-off", "Has links", false)
                    .debug_selector(|| "chip-off".into())
                    .on_click(press("Has links", cx)),
            )
            .child(removable_chip("chip-remove", "Ada Okafor").on_click(press("Remove Ada", cx)))
            .child(
                reaction("chip-mine", "🎉", 3, true)
                    .aria_label("🎉 3, including you")
                    .on_click(press("🎉", cx)),
            )
            .child(
                reaction("chip-theirs", "👀", 1, false)
                    .debug_selector(|| "chip-theirs".into())
                    .aria_label("👀 1")
                    .on_click(press("👀", cx)),
            )
            .child(
                icon_chip("chip-add", Icon::SmilePlus, "Add a reaction")
                    .on_click(press("Add a reaction", cx)),
            );
        let links = row()
            .gap(px(space::S4))
            .child(
                link("link-a", "Open the spec")
                    .on_click(press("the link", cx))
                    .child("Open the spec"),
            )
            .child(
                text_link("link-b", "Ada Okafor")
                    .type_style(&typography::BODY_STRONG)
                    .on_click(press("the name", cx))
                    .child("Ada Okafor"),
            );
        let options = row()
            .gap(px(space::S4))
            .child(
                segmented("seg", "Permission", &theme)
                    .child(
                        segment("seg-a", "Allow", false)
                            .on_click(press("Allow", cx))
                            .child("Allow"),
                    )
                    .child(
                        segment("seg-b", "Inherit", true)
                            .on_click(press("Inherit", cx))
                            .child("Inherit"),
                    )
                    .child(
                        segment("seg-c", "Deny", false)
                            .debug_selector(|| "seg-c".into())
                            .on_click(press("Deny", cx))
                            .child("Deny"),
                    ),
            )
            .child(
                row()
                    .gap(px(space::S1))
                    .child(swatch("sw-a", c.avatar_1, "Red", true).on_click(press("Red", cx)))
                    .child(
                        swatch("sw-b", c.avatar_4, "Teal", false)
                            .debug_selector(|| "sw-b".into())
                            .on_click(press("Teal", cx)),
                    )
                    .child(
                        swatch("sw-c", c.avatar_8, "Indigo", false).on_click(press("Indigo", cx)),
                    ),
            );
        let tiles = row()
            .gap(px(space::S3))
            .items_center()
            .child(
                kizuna_ui_kit::tile::tile("tile-a", Role::ListBoxOption, "Kizuna")
                    .selected(true)
                    .on_click(press("the Kizuna tile", cx))
                    .child("KZ"),
            )
            .child(
                kizuna_ui_kit::tile::tile("tile-b", Role::ListBoxOption, "Design guild")
                    .selected(false)
                    .debug_selector(|| "tile-b".into())
                    .on_click(press("the Design guild tile", cx))
                    .child("DG"),
            )
            .child(
                kizuna_ui_kit::tile::avatar_button("tile-me", "You: Ada Okafor, online")
                    .on_click(press("your avatar", cx))
                    .child(avatar("tile-me-avatar", "u-ada", "Ada Okafor", 36.0).decorative()),
            )
            .child(
                kizuna_ui_kit::form::field_trigger(
                    "field-trigger",
                    "Search",
                    Icon::Search,
                    "Search",
                    &theme,
                )
                .w(px(220.0))
                .on_click(press("search", cx))
                .child(kizuna_ui_kit::text::keycap("⌘K", &theme)),
            );
        let grid = row()
            .gap(px(space::S1))
            .h(px(36.0))
            .w(px(220.0))
            .child(
                kizuna_ui_kit::choice::check_cell("cell-a", "Manage channels, Admin", true)
                    .flex_1()
                    .current(true)
                    .on_click(press("a cell", cx)),
            )
            .child(
                kizuna_ui_kit::choice::check_cell("cell-b", "Manage channels, Member", false)
                    .flex_1()
                    .on_click(press("a cell", cx)),
            )
            .child(
                kizuna_ui_kit::choice::check_cell("cell-c", "Manage channels, Owner", true)
                    .flex_1()
                    .disabled(true),
            );
        column()
            .gap(px(space::S4))
            .child(para(
                "collections-intro",
                "Everything a feature makes clickable is one of these (or a button, a menu item, a field or a choice). They share one set of states: hover, pressed, the focus ring and disabled.",
                c.text_secondary,
            ))
            .child(subheading("h-list-items", "List items"))
            .child(rows)
            .child(subheading("h-side-nav", "Side navigation"))
            .child(nav)
            .child(subheading("h-cards", "Cards and panels"))
            .child(cards)
            .child(subheading("h-chips", "Chips and reactions"))
            .child(chips)
            .child(subheading("h-links", "Links"))
            .child(links)
            .child(subheading("h-segmented", "Segmented control and swatches"))
            .child(options)
            .child(subheading("h-tiles", "Tiles and field triggers"))
            .child(tiles)
            .child(subheading("h-grid-cells", "Grid cells (the current one ringed)"))
            .child(grid)
            .child(status_line("collections-status", said, &theme))
    }

    fn pressed(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.parts.pressed = Some(what.into());
        cx.notify();
    }

    fn acted(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.parts.acted = Some(what.into());
        cx.notify();
    }

    /// "Save changes": loads for [`SAVE_TIME`], then says so.
    fn save(&mut self, cx: &mut Context<Self>) {
        self.parts.saving = true;
        self.parts.pressed = Some("Saving…".into());
        self.parts._saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_TIME).await;
            this.update(cx, |g, cx| {
                g.parts.saving = false;
                g.pressed("Saved", cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn open_notify_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.parts.select_at.get();
        let current = self.parts.notify;
        let items = || {
            NOTIFY
                .iter()
                .enumerate()
                .map(|(i, (id, label))| MenuItem::new(*id, *label).checked(i == current))
                .collect::<Vec<_>>()
        };
        let menu = self.parts.select_menu.open(
            Kind::Menu,
            |g: &mut Self| &mut g.parts.select_menu,
            move |window, cx| ContextMenu::below("Notifications", items(), trigger, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |g, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            if let Some(i) = NOTIFY.iter().position(|(n, _)| id.as_ref() == *n) {
                g.parts.notify = i;
            }
            g.parts.select_menu.close(window, cx);
            cx.notify();
        });
        self.parts.select_menu.keep(picked);
    }

    // ── Buttons ──────────────────────────────────────────────────────────────

    pub(super) fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let k = &self.parts;
        let styles = row()
            .child(
                button("btn-send", "Send", ButtonStyle::Primary, &k.primary, &theme)
                    .on_click(press("Send", cx)),
            )
            .child(
                button(
                    "btn-cancel",
                    "Cancel",
                    ButtonStyle::Secondary,
                    &k.secondary,
                    &theme,
                )
                .on_click(press("Cancel", cx)),
            )
            .child(
                button("btn-skip", "Skip", ButtonStyle::Ghost, &k.ghost, &theme)
                    .on_click(press("Skip", cx)),
            )
            .child(
                button(
                    "btn-delete",
                    "Delete channel",
                    ButtonStyle::Danger,
                    &k.danger,
                    &theme,
                )
                .on_click(press("Delete channel", cx)),
            );
        let states = row()
            .child(
                button(
                    "btn-reply",
                    "Reply",
                    ButtonStyle::Secondary,
                    &k.compact,
                    &theme,
                )
                .compact()
                .on_click(press("Reply", cx)),
            )
            .child(tooltip(
                "tip-archive",
                "Only admins can archive channels",
                None,
                &k.archive,
                button(
                    "btn-archive",
                    "Archive",
                    ButtonStyle::Secondary,
                    &k.archive,
                    &theme,
                )
                .debug_selector(|| "btn-archive".into())
                .disabled(true)
                .on_click(press("Archive", cx)),
            ))
            .child(
                button(
                    "btn-save",
                    "Save changes",
                    ButtonStyle::Primary,
                    &k.save,
                    &theme,
                )
                .loading(k.saving)
                .on_click(cx.listener(|g, _, _, cx| g.save(cx))),
            );
        let icons = row()
            .gap(px(space::S1))
            .child(tooltip(
                "tip-search",
                "Search",
                None,
                &k.search,
                icon_button("icon-search", Icon::Search, "Search", &k.search, &theme)
                    .on_click(press("Search", cx)),
            ))
            .child(tooltip(
                "tip-settings",
                "Settings",
                None,
                &k.settings,
                icon_button(
                    "icon-settings",
                    Icon::Settings,
                    "Settings",
                    &k.settings,
                    &theme,
                )
                .on_click(press("Settings", cx)),
            ))
            .child(tooltip(
                "tip-bell",
                "Notifications are paused until 9:00",
                None,
                &k.bell,
                icon_button("icon-bell", Icon::BellOff, "Notifications", &k.bell, &theme)
                    .disabled(true),
            ));
        let pressed = k
            .pressed
            .clone()
            .unwrap_or_else(|| "Nothing pressed yet".into());
        column()
            .child(para(
                "buttons-intro",
                "Primary for the one main action, secondary for the rest, ghost for low emphasis, danger only for what can't be undone. Disabled buttons are skipped by Tab (a tooltip says why); a loading button keeps its place and its focus.",
                c.text_muted,
            ))
            .child(subheading("h-button-styles", "Styles"))
            .child(styles)
            .child(subheading("h-button-states", "Compact, disabled, loading"))
            .child(states)
            .child(subheading("h-icon-buttons", "Icon buttons"))
            .child(icons)
            .child(status_line("button-status", pressed, &theme))
    }

    // ── Choices ──────────────────────────────────────────────────────────────

    pub(super) fn choices(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let k = &self.parts;
        let all = k.all_value();
        let checks = column()
            .gap(px(space::S0_5))
            .child(
                checkbox("cb-all", "All notifications", all, &k.all).on_click(cx.listener(
                    move |g, _, _, cx| {
                        let on = all.next() == Check::On;
                        g.parts.kinds_on = [on; 3];
                        cx.notify();
                    },
                )),
            )
            .child(column().gap(px(space::S0_5)).pl(px(space::S6)).children(
                KINDS.iter().enumerate().map(|(i, &kind)| {
                    let value = if k.kinds_on[i] { Check::On } else { Check::Off };
                    checkbox(("cb-kind", i), kind, value, &k.kinds[i]).on_click(cx.listener(
                        move |g, _, _, cx| {
                            g.parts.kinds_on[i] = !g.parts.kinds_on[i];
                            cx.notify();
                        },
                    ))
                }),
            ))
            .child(
                div().debug_selector(|| "cb-locked".into()).child(
                    checkbox(
                        "cb-locked",
                        "Direct messages (always on)",
                        Check::On,
                        &k.locked,
                    )
                    .disabled(true),
                ),
            );
        let switches = column()
            .gap(px(space::S0_5))
            .child(
                switch("sw-compact", "Compact mode", k.compact_on, &k.compact_mode).on_click(
                    cx.listener(|g, _, _, cx| {
                        g.parts.compact_on = !g.parts.compact_on;
                        cx.notify();
                    }),
                ),
            )
            .child(
                switch(
                    "sw-presence",
                    "Show presence",
                    k.presence_on,
                    &k.show_presence,
                )
                .on_click(cx.listener(|g, _, _, cx| {
                    g.parts.presence_on = !g.parts.presence_on;
                    cx.notify();
                })),
            )
            .child(div().debug_selector(|| "sw-cellular".into()).child(
                switch("sw-cellular", "Sync over cellular", false, &k.cellular).disabled(true),
            ));

        let this = cx.entity().downgrade();
        let display = radio_group(
            "display-group",
            "Message display",
            k.display.labels(),
            k.display_selected,
            &k.display,
            move |i, _, cx| {
                this.update(cx, |g, cx| {
                    g.parts.display_selected = i;
                    cx.notify();
                })
                .ok();
            },
            &theme,
            window,
            cx,
        );
        let display = focus::roving(
            display,
            Axis::Both,
            |g: &mut Self| &mut g.parts.display,
            |g, i, _, _| g.parts.display_selected = i,
            cx,
        );

        let this = cx.entity().downgrade();
        let tab_list = tabs(
            "channel-tabs",
            "Channel",
            k.tabs.labels(),
            k.tab_selected,
            &k.tabs,
            move |i, _, cx| {
                this.update(cx, |g, cx| {
                    g.parts.tab_selected = i;
                    cx.notify();
                })
                .ok();
            },
            &theme,
            window,
            cx,
        );
        let tab_list = focus::roving(
            tab_list,
            Axis::Horizontal,
            |g: &mut Self| &mut g.parts.tabs,
            |g, i, _, _| g.parts.tab_selected = i,
            cx,
        );
        let panel_text = match k.tab_selected {
            0 => "12 messages today, 3 of them unread.",
            1 => "3 files: design-review.pdf, tokens.json, gallery.png.",
            _ => "Nothing pinned yet. Pin a message to keep it here.",
        };
        let panel = tab_panel("channel-panel", TABS[k.tab_selected])
            .p(px(space::S3))
            .type_style(&typography::BODY)
            .text_color(c.text_secondary)
            .child(kizuna_ui_kit::a11y::text("channel-panel-text", panel_text));

        let select = select_button(
            "notify-select",
            "Notifications",
            NOTIFY[k.notify].1,
            &k.select,
            &theme,
        )
        .aria_expanded(k.select_menu.is_open())
        .child(k.select_at.track())
        .on_click(cx.listener(|g, _, window, cx| g.open_notify_menu(window, cx)));

        column()
            .child(para(
                "choices-intro",
                "Space toggles a checkbox or switch; a radio group and a tab list are one Tab stop each, and the arrow keys move and select inside them.",
                c.text_muted,
            ))
            .child(subheading("h-checkboxes", "Checkboxes"))
            .child(checks)
            .child(subheading("h-switches", "Switches"))
            .child(switches)
            .child(subheading("h-radios", "Radio group"))
            .child(display)
            .child(subheading("h-tabs", "Tabs"))
            .child(div().max_w(px(480.0)).child(tab_list).child(panel))
            .child(subheading("h-select", "Select"))
            .child(row().child(select))
    }

    // ── People ───────────────────────────────────────────────────────────────

    pub(super) fn people(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let labelled = |el: gpui::AnyElement, text: SharedString| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(space::S1))
                .child(el)
                .child(caption(text, c.text_muted))
        };
        let sizes =
            row()
                .gap(px(space::S4))
                .items_end()
                .children(avatar::SIZES.iter().enumerate().map(|(i, &size)| {
                    let (id, name, _) = PEOPLE[i];
                    labelled(
                        avatar(("size", i), id, name, size)
                            .presence(Presence::ALL[i % 4])
                            .into_any_element(),
                        format!("{size:.0}").into(),
                    )
                }));
        let presence = row()
            .gap(px(space::S4))
            .children(Presence::ALL.iter().enumerate().map(|(i, &p)| {
                let (id, name, _) = PEOPLE[i];
                labelled(
                    avatar(("presence", i), id, name, 40.0)
                        .presence(p)
                        .into_any_element(),
                    p.label().into(),
                )
            }));
        let members = list("members", "Members")
            .flex()
            .flex_col()
            .max_w(px(360.0))
            .children(PEOPLE.iter().enumerate().map(|(i, &(id, name, team))| {
                let p = Presence::ALL[i % 4];
                super::item(
                    ("member", i),
                    kizuna_ui_kit::avatar::Avatar::label(name, Some(p)),
                )
                .flex()
                .items_center()
                .gap(px(space::S3))
                .px(px(space::S2))
                .py(px(space::S1_5))
                .rounded(px(radius::MD))
                .child(
                    avatar(("member-avatar", i), id, name, 32.0)
                        .presence(p)
                        .decorative(),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().type_style(&typography::BODY_STRONG).child(name))
                        .child(caption(format!("{team} · {}", p.label()), c.text_muted)),
                )
            }));
        let unread = row()
            .gap(px(space::S4))
            .child(labelled(
                unread_pill("pill-1", 1, &theme).into_any_element(),
                "1".into(),
            ))
            .child(labelled(
                unread_pill("pill-12", 12, &theme).into_any_element(),
                "12".into(),
            ))
            .child(labelled(
                unread_pill("pill-120", 120, &theme).into_any_element(),
                "120".into(),
            ))
            .child(labelled(
                unread_dot("unread-dot", &theme).into_any_element(),
                "no count".into(),
            ));
        column()
            .child(para(
                "people-intro",
                "Without a picture, an avatar shows initials on a colour picked from the person's ID. Presence is a shape as well as a colour, and screen readers hear it with the name.",
                c.text_muted,
            ))
            .child(subheading("h-avatar-sizes", "Sizes"))
            .child(sizes)
            .child(subheading("h-presence", "Presence"))
            .child(presence)
            .child(subheading("h-members", "In a list"))
            .child(members)
            .child(subheading("h-unread", "Unread"))
            .child(unread)
    }

    // ── Status ───────────────────────────────────────────────────────────────

    pub(super) fn status(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let k = &self.parts;
        let banners = column()
            .gap(px(space::S2))
            .child(
                banner(
                    "banner-offline",
                    Severity::Warning,
                    "You're offline. Messages will send when you reconnect.",
                    &theme,
                )
                .child(
                    button(
                        "banner-retry",
                        "Retry now",
                        ButtonStyle::Ghost,
                        &k.retry,
                        &theme,
                    )
                    .compact()
                    .on_click(cx.listener(|g, _, _, cx| g.acted("Reconnecting…", cx))),
                ),
            )
            .child(banner(
                "banner-update",
                Severity::Info,
                "Kizuna was updated. It will restart when you're idle.",
                &theme,
            ))
            .child(banner(
                "banner-degraded",
                Severity::Danger,
                "Search is unavailable right now. Messages still send.",
                &theme,
            ));
        let bars = column()
            .max_w(px(360.0))
            .child(caption(
                "Uploading design-review.pdf (40 %)",
                c.text_secondary,
            ))
            .child(progress("upload", "Uploading design-review.pdf", Some(0.4)))
            .child(caption("Syncing messages", c.text_secondary))
            .child(progress("sync", "Syncing messages", None));
        let spinners = row()
            .gap(px(space::S4))
            .child(spinner(16.0).label("spinner-small", "Loading channels"))
            .child(spinner(24.0).label("spinner-large", "Loading members"));
        let message = |i: usize, width: f32| {
            div()
                .flex()
                .gap(px(space::S3))
                .child(skeleton().size(px(36.0)).rounded_full())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::S2))
                        .pt(px(space::S1))
                        .child(skeleton().w(px(96.0 + 24.0 * i as f32)))
                        .child(skeleton().w(px(width))),
                )
        };
        let skeletons = loading("skeleton-demo", "Loading messages")
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .max_w(px(420.0))
            .child(message(0, 280.0))
            .child(message(1, 220.0))
            .child(message(2, 300.0));
        let empty = empty_state(
            "empty-demo",
            Icon::Inbox,
            "No messages yet",
            "Say hello: everyone in #design will see it.",
            &theme,
        )
        .rounded(px(radius::LG))
        .border_1()
        .border_dashed()
        .border_color(c.border_subtle)
        .max_w(px(480.0))
        .child(
            button(
                "empty-write",
                "Write a message",
                ButtonStyle::Primary,
                &k.write,
                &theme,
            )
            .on_click(cx.listener(|g, _, _, cx| g.acted("Writing a message", cx))),
        );
        let error = error_state(
            "error-demo",
            "Couldn't load pinned messages. Check your connection, then try again.",
            &theme,
        )
        .max_w(px(480.0))
        .child(
            button(
                "error-retry",
                "Try again",
                ButtonStyle::Secondary,
                &k.reload,
                &theme,
            )
            .compact()
            .on_click(cx.listener(|g, _, _, cx| g.acted("Loading pinned messages…", cx))),
        );
        let dividers = column()
            .max_w(px(480.0))
            .child(divider(&theme))
            .child(labelled_divider("divider-today", "Today", &theme))
            .child(labelled_divider("divider-new", "New messages", &theme));
        let acted = k.acted.clone().unwrap_or_else(|| "Nothing yet".into());
        column()
            .child(para(
                "status-intro",
                "Loading never takes over the screen: skeletons stand in for content and shimmer in step (they stand still when the system asks for less motion). Banners and errors say what happened and what to do.",
                c.text_muted,
            ))
            .child(subheading("h-banners", "Banners"))
            .child(banners)
            .child(subheading("h-progress", "Progress"))
            .child(bars)
            .child(subheading("h-spinners", "Spinners"))
            .child(spinners)
            .child(subheading("h-skeletons", "Skeletons"))
            .child(skeletons)
            .child(subheading("h-empty", "Empty state"))
            .child(empty)
            .child(subheading("h-error", "Error state"))
            .child(error)
            .child(subheading("h-dividers", "Dividers"))
            .child(dividers)
            .child(status_line("status-status", acted, &theme))
    }
}
