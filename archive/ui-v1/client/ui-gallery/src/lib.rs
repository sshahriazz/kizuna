//! The Gallery (§13): every token in the active theme, playable motion, and a
//! theme switch. It grows with every component and is the visual baseline.
//!
//! Responsive (§5.1): wide windows get a section index beside the content;
//! medium and compact windows stack everything in one column, and every grid
//! wraps, so nothing scrolls sideways down to the 360-px minimum width.
//!
//! Keyboard (§11, slice 1.2): everything works without a pointer. The theme
//! switch and the section index are one tab stop each (arrows inside, letters
//! jump); F6 cycles header → sections → content; ⌘/ opens the shortcut sheet.
//!
//! Text input (slice 1.4): a search field, a plain notes field and the rich
//! composer; what the composer sends is shown as markdown underneath.
//!
//! Composer commands (slice 1.5): `/` and `@` menus (made-up people), the
//! context menu, the selection toolbar, ⌘⇧U links, the block handle and a
//! custom `/shrug` command from the command registry.
//!
//! Overlays (slice 1.6): a menu button, a popover, a dialog, a sheet,
//! toasts, tooltips and a context-menu target, all keyboard-operable.
//!
//! Components (slice 1.7): buttons, choices (checkboxes, switches, a radio
//! group, tabs, a select), people (avatars, presence, unread) and status
//! (banners, progress, spinners, skeletons, empty and error states,
//! dividers), each in every state; the text fields gain error and disabled.
//!
//! Its own crate, so release builds leave it out: the desktop app depends
//! on it only with its `dev-tools` feature. Call [`init`] after the kit's.

mod components;
pub mod history;
pub mod inspector;
mod overlays;

use gpui::{
    AnimationExt, AnyElement, App, Context, Div, Entity, FocusHandle, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString, SpringAnimation,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::*,
    px, relative,
};

use crate::inspector::Inspector;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::contrast::{self, Kind};
use kizuna_ui_kit::focus::{self, Axis, Regions, RovingList};
use kizuna_ui_kit::motion::{self, DURATIONS, EASINGS, SPRINGS};
use kizuna_ui_kit::responsive::{SizeClass, is_short};
use kizuna_ui_kit::shortcut_sheet::{SheetSlot, keycap};
use kizuna_ui_kit::shortcuts;
use kizuna_ui_kit::text_editor::commands::{self as editor_commands, Command};
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource, TextEditor, TextEditorEvent};
use kizuna_ui_kit::theme::{self, ActiveTheme, Theme, ThemePreference};
use kizuna_ui_kit::tokens::{
    COLOR_TOKENS, Elevation, INK, LAYOUT, RADII, SCALE_STEPS, SCALES, SPACING, hsla, radius,
    shadow_token, space,
};
use kizuna_ui_kit::typography::{self, TYPE_STYLES, TypographyExt};
use kizuna_ui_kit::virtual_list::VirtualList;
use kizuna_ui_kit::{
    FocusGlow, FocusNext, FocusPrev, NextRegion, PrevRegion, Shortcut, ShowShortcuts,
};

gpui::actions!(
    kit,
    [
        /// Show or hide the accessibility inspector.
        ToggleInspector
    ]
);

/// The Gallery's shortcut (the inspector), added to the kit's registry.
#[must_use]
pub fn gallery_shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<ToggleInspector>(
        "kit.inspector",
        "Accessibility inspector",
        "Accessibility",
        "secondary-alt-i",
        None,
    )]
}

/// Registers the Gallery's shortcut (after [`kizuna_ui_kit::init`]).
pub fn init(cx: &mut App) {
    shortcuts::register(cx, gallery_shortcuts());
    shortcuts::apply(cx);
}

/// Gallery sections, in order (also the targets of the section index).
pub const SECTIONS: [&str; 16] = [
    "Colours",
    "Contrast",
    "Type",
    "Spacing and shape",
    "Depth",
    "Motion",
    "Keyboard",
    "Text input",
    "Overlays",
    "Buttons",
    "Choices",
    "People",
    "Status",
    "Virtual list",
    "Lists, cards and chips",
    "Text, badges and boxes",
];

/// The demo list on the Keyboard page (type a letter to jump).
pub const CHANNELS: [&str; 6] = ["general", "design", "dev-ops", "deploys", "music", "random"];

/// The window's panes, in F6 order.
/// The window's panes, in F6 order (the inspector only while it is open).
pub const REGIONS: [&str; 4] = [HEADER, INDEX, CONTENT, INSPECTOR];
const HEADER: &str = "Header";
const INDEX: &str = "Sections";
const CONTENT: &str = "Content";
const INSPECTOR: &str = "Inspector";

/// Elevations shown on the Depth page, with a short label.
const DEPTH: [(Elevation, &str); 9] = [
    (Elevation::Raised, "Level 1 · raised"),
    (Elevation::Lifted, "Level 2 · lifted"),
    (Elevation::Overlay, "Level 3 · overlay"),
    (Elevation::Modal, "Level 4 · modal"),
    (Elevation::Drag, "Level 5 · drag"),
    (Elevation::Button, "Button"),
    (Elevation::Pressed, "Pressed"),
    (Elevation::FocusGlow, "Focus glow (fields)"),
    (Elevation::FocusRing, "Focus ring (controls)"),
];

pub struct Gallery {
    root_focus: FocusHandle,
    regions: Regions,
    themes: RovingList,
    index: RovingList,
    channels: RovingList,
    press_focus: FocusHandle,
    play_focus: FocusHandle,
    spring_focus: FocusHandle,
    sheet_button: FocusHandle,
    inspector_button: FocusHandle,
    sheet: SheetSlot,
    inspector: Option<Entity<Inspector>>,
    presses: usize,
    opened_channel: Option<usize>,
    /// Bumped by "Play": a new animation id restarts every easing demo.
    play_generation: usize,
    springs_on: bool,
    scroll: ScrollHandle,
    search: Entity<TextEditor>,
    notes: Entity<TextEditor>,
    composer: Entity<TextEditor>,
    /// A field that checks what is typed (error state).
    channel: Entity<TextEditor>,
    /// A field that can't be edited (disabled state).
    workspace: Entity<TextEditor>,
    /// The last channel name accepted.
    created: Option<String>,
    /// The Overlays section.
    demo: overlays::Demo,
    /// The component sections.
    parts: components::Components,
    /// The Virtual list page: 100 000 messages, and "New message".
    history: Entity<VirtualList>,
    history_new: FocusHandle,
    _history: Subscription,
    /// The last search submitted with Enter.
    searched: Option<String>,
    /// Messages sent from the composer, as markdown.
    sent: Vec<String>,
    _fields: [Subscription; 3],
    /// Size class of the last render (read by tests).
    size_class: SizeClass,
    _appearance: Subscription,
    _focus_lost: Subscription,
    _text_size: Subscription,
}

/// Made-up people for the `@` picker (never real accounts).
struct MockPeople;

const PEOPLE: [(&str, &str, &str); 8] = [
    ("p1", "Mei Chen", "Design"),
    ("p2", "Mateo Silva", "Engineering"),
    ("p3", "Aiko Tanaka", "Research"),
    ("p4", "Nikos Papadakis", "Support"),
    ("p5", "Amara Okafor", "Product"),
    ("p6", "Lukas Becker", "Engineering"),
    ("p7", "Priya Raman", "Design"),
    ("p8", "Sofia Rossi", "Marketing"),
];

impl MentionSource for MockPeople {
    fn search(&self, query: &str, _: &App) -> Vec<MentionOption> {
        let q = query.to_lowercase();
        PEOPLE
            .iter()
            .filter(|(_, name, team)| {
                q.is_empty()
                    || name.to_lowercase().split(' ').any(|w| w.starts_with(&q))
                    || team.to_lowercase().starts_with(&q)
            })
            .map(|&(id, name, team)| MentionOption {
                mention: kizuna_rich_text::Mention::user(id, name),
                detail: Some(team.into()),
            })
            .collect()
    }
}

fn labels(items: impl IntoIterator<Item = &'static str>) -> Vec<SharedString> {
    items.into_iter().map(SharedString::from).collect()
}

impl Gallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let search =
            cx.new(|cx| TextEditor::single_line("Search", cx).placeholder("Search messages"));
        let notes = cx.new(|cx| {
            TextEditor::multi_line("Notes", cx).placeholder("Plain text: formatting is not kept")
        });
        // A custom command from the registry, as an app would add one.
        editor_commands::register(
            Command::custom("custom.shrug", "Shrug", "🤷", |e| {
                e.insert_text("¯\\_(ツ)_/¯")
            })
            .keywords(&["shrug", "whatever", "emoticon"]),
            cx,
        );
        let composer = cx.new(|cx| {
            TextEditor::rich("Message", cx)
                .placeholder("Message #design — type / for commands, @ to mention")
                .submit_on_enter(true)
                .mentions(MockPeople)
        });
        let channel = cx.new(|cx| {
            TextEditor::single_line("Channel name", cx).placeholder("e.g. design-reviews")
        });
        let workspace = cx.new(|cx| {
            let mut field = TextEditor::single_line("Workspace address", cx).disabled(true);
            field.update_editor(cx, |e| e.insert_text("design-team.kizuna.example"));
            field
        });
        let fields = [
            cx.subscribe(&channel, |view, field, event: &TextEditorEvent, cx| {
                let name = field.read(cx).editor().plain_text();
                let error = channel_name_error(&name).map(SharedString::from);
                match event {
                    TextEditorEvent::Submit => {
                        view.created = error.is_none().then_some(name);
                        field.update(cx, |f, cx| f.set_error(error, cx));
                        cx.notify();
                    }
                    // Once shown, the error follows the text and clears
                    // when it is fixed.
                    TextEditorEvent::Changed => {
                        if field.read(cx).error().is_some() {
                            field.update(cx, |f, cx| f.set_error(error, cx));
                        }
                    }
                }
            }),
            cx.subscribe(&search, |view, field, event: &TextEditorEvent, cx| {
                if *event == TextEditorEvent::Submit {
                    view.searched = Some(field.read(cx).editor().plain_text());
                    cx.notify();
                }
            }),
            cx.subscribe(&composer, |view, field, event: &TextEditorEvent, cx| {
                if *event == TextEditorEvent::Submit {
                    let message = field.read(cx).editor().to_fragment();
                    if message.is_empty() {
                        return;
                    }
                    view.sent.push(kizuna_rich_text::markdown::export(&message));
                    field.update(cx, |f, cx| {
                        f.update_editor(cx, |e| {
                            e.set_fragment(&kizuna_rich_text::Fragment::from_plain(""));
                        });
                    });
                    cx.notify();
                }
            }),
        ];
        let (history, older) = history::channel(cx);
        Self {
            root_focus: cx.focus_handle(),
            regions: Regions::new(&REGIONS, cx),
            themes: RovingList::new(
                labels(ThemePreference::ALL.iter().map(|p| p.label())),
                true,
                cx,
            ),
            index: RovingList::new(labels(SECTIONS), false, cx),
            channels: RovingList::new(labels(CHANNELS), false, cx),
            press_focus: stop(cx),
            play_focus: stop(cx),
            spring_focus: stop(cx),
            sheet_button: stop(cx),
            inspector_button: stop(cx),
            sheet: SheetSlot::default(),
            inspector: None,
            presses: 0,
            opened_channel: None,
            play_generation: 0,
            springs_on: false,
            scroll: ScrollHandle::new(),
            search,
            notes,
            composer,
            channel,
            workspace,
            created: None,
            demo: overlays::Demo::new(cx),
            parts: components::Components::new(cx),
            history,
            history_new: stop(cx),
            _history: older,
            searched: None,
            sent: Vec::new(),
            _fields: fields,
            size_class: SizeClass::of(window),
            _appearance: theme::follow_system_appearance(window, cx),
            // A pane vanished with focus in it (the index in a narrowing
            // window): continue in the content instead of nowhere.
            _focus_lost: cx.on_focus_lost(window, |view, window, cx| {
                view.regions.focus(CONTENT, window, cx);
            }),
            _text_size: a11y::follow(window, cx),
        }
    }

    /// Opens the accessibility inspector (focus moves into it) or closes it.
    pub fn toggle_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inspector.take().is_none() {
            let pane = cx.new(|cx| Inspector::new(window, cx));
            let first = pane.read(cx).first_focus().clone();
            self.inspector = Some(pane);
            window.focus(&first, cx);
        }
        cx.notify();
    }

    /// The open inspector, if any.
    #[must_use]
    pub fn inspector(&self) -> Option<&Entity<Inspector>> {
        self.inspector.as_ref()
    }

    #[must_use]
    pub fn root_focus(&self) -> &FocusHandle {
        &self.root_focus
    }

    #[must_use]
    pub fn size_class(&self) -> SizeClass {
        self.size_class
    }

    #[must_use]
    pub fn sheet(&self) -> &SheetSlot {
        &self.sheet
    }

    /// Opens or closes the ⌘/ sheet.
    /// Scrolls section `index` to the top (as picking it in the index does).
    pub fn show_section(&mut self, index: usize, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(index);
        cx.notify();
    }

    pub fn toggle_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet.toggle(|g: &mut Self| &mut g.sheet, window, cx);
    }

    #[must_use]
    pub fn opened_channel(&self) -> Option<&'static str> {
        self.opened_channel.map(|i| CHANNELS[i])
    }

    #[must_use]
    pub fn presses(&self) -> usize {
        self.presses
    }

    #[must_use]
    pub fn play_generation(&self) -> usize {
        self.play_generation
    }

    #[must_use]
    pub fn springs_on(&self) -> bool {
        self.springs_on
    }

    /// The region holding focus (`"Header"`, `"Sections"`, `"Content"`).
    #[must_use]
    pub fn current_region(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.regions.current(window, cx)
    }

    /// A stable name for the focused control, e.g. `"theme:Dark"`,
    /// `"section:Type"`, `"channel:design"`, `"sheet:close"` (for tests and the
    /// a11y inspector).
    #[must_use]
    pub fn focused_name(&self, window: &Window, cx: &App) -> Option<String> {
        if let Some(sheet) = self.sheet.sheet() {
            return sheet
                .read(cx)
                .focused_name(window)
                .map(|n| format!("sheet:{n}"));
        }
        if let Some(name) = self.demo.focused_name(window, cx) {
            return Some(name);
        }
        if let Some(name) = self.parts.focused_name(window) {
            return Some(name);
        }
        let history = self.history.read(cx);
        for (name, handle) in [
            ("messages", gpui::Focusable::focus_handle(history, cx)),
            ("jump", history.jump_focus().clone()),
            ("button:New message", self.history_new.clone()),
        ] {
            if handle.is_focused(window) {
                return Some(name.to_owned());
            }
        }
        if let Some(name) = self
            .inspector
            .as_ref()
            .and_then(|i| i.read(cx).focused_name(window))
        {
            return Some(format!("inspector:{name}"));
        }
        let lists = [
            ("theme", &self.themes),
            ("section", &self.index),
            ("channel", &self.channels),
        ];
        for (kind, list) in lists {
            if let Some(i) = list.focused(window) {
                return Some(format!("{kind}:{}", list.labels()[i]));
            }
        }
        [
            ("press", &self.press_focus),
            ("play", &self.play_focus),
            ("springs", &self.spring_focus),
            ("shortcuts", &self.sheet_button),
            ("inspector", &self.inspector_button),
            ("field:Search", self.search.read(cx).focus_handle()),
            ("field:Notes", self.notes.read(cx).focus_handle()),
            ("field:Message", self.composer.read(cx).focus_handle()),
            ("field:Channel name", self.channel.read(cx).focus_handle()),
            (
                "field:Workspace address",
                self.workspace.read(cx).focus_handle(),
            ),
            ("root", &self.root_focus),
        ]
        .into_iter()
        .find(|(_, h)| h.is_focused(window))
        .map(|(name, _)| name.to_owned())
    }

    fn page_padding(&self) -> f32 {
        if self.size_class == SizeClass::Compact {
            space::S4
        } else {
            space::S6
        }
    }
}

/// A focusable control with the theme's hover, keyboard focus glow and a role.
pub(crate) fn control(
    id: impl Into<gpui::ElementId>,
    focus: &FocusHandle,
    role: Role,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    div()
        .id(id)
        .track_focus(focus)
        .role(role)
        .cursor_pointer()
        .px(px(space::S3))
        .py(px(space::S1_5))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY_STRONG)
        .hover(move |s| s.bg(c.bg_hover))
        .focus_glow(theme)
}

pub(crate) fn heading(text: &'static str, id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(text)
        .type_style(&typography::TITLE_2)
        .child(text)
}

/// A sub-heading (level 3) inside a section.
pub(crate) fn subheading(id: &'static str, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(text)
        .type_style(&typography::TITLE_3)
        .child(text)
}

/// Caption text inside something that already has an accessible name.
pub(crate) fn caption(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .type_style(&typography::CAPTION)
        .text_color(color)
        .child(text.into())
}

/// Caption text a screen reader reads on its own (`id` unique in its section).
pub(crate) fn para(id: &'static str, text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .type_style(&typography::CAPTION)
        .text_color(color)
        .child(a11y::text(id, text))
}

/// A list a screen reader announces with its name and size.
pub(crate) fn list(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div().id(id).role(Role::List).aria_label(label)
}

/// One entry of a [`list`]: its name is what a sighted person reads in it.
pub(crate) fn item(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    div().id(id).role(Role::ListItem).aria_label(label)
}

/// What is wrong with a new channel's name, if anything.
#[must_use]
pub fn channel_name_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a name for the channel.")
    } else if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        Some("Use lowercase letters, numbers and hyphens, like design-reviews.")
    } else {
        None
    }
}

/// Id of the help text under a field's heading.
fn help_id(heading: &'static str) -> &'static str {
    match heading {
        "h-search" => "help-search",
        "h-notes" => "help-notes",
        "h-channel" => "help-channel",
        "h-workspace" => "help-workspace",
        _ => "help-composer",
    }
}

fn hex_label(value: u32) -> String {
    if value & 0xff == 0xff {
        format!("#{:06x}", value >> 8)
    } else {
        format!("#{value:08x}")
    }
}

/// A wrapping list of equal-width cards (one column on the narrowest windows).
fn grid(id: &'static str, label: impl Into<SharedString>, min_width: f32) -> Stateful<Div> {
    list(id, label)
        .flex()
        .flex_wrap()
        .gap(px(space::S3))
        .w_full()
        .min_w(px(min_width.min(280.0)))
}

fn card(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
    basis: f32,
) -> Stateful<Div> {
    item(id, label)
        .flex_basis(px(basis))
        .flex_grow(1.0)
        .min_w(px(basis.min(140.0)))
        .flex()
        .flex_col()
        .gap(px(space::S1))
        .p(px(space::S3))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.colors.border_subtle)
        .bg(theme.colors.bg_raised)
}

impl Gallery {
    fn render_header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let current = theme::preference(cx);
        let viewport = window.viewport_size();
        let status = format!(
            "{} theme · {} window ({:.0} × {:.0})",
            theme.variant.label(),
            self.size_class.label(),
            f32::from(viewport.width),
            f32::from(viewport.height)
        );
        let switch = div()
            .id("theme-switch")
            .role(Role::RadioGroup)
            .aria_label("Theme")
            .flex()
            .flex_wrap()
            .gap(px(space::S1))
            .p(px(space::S0_5))
            .rounded(px(radius::LG))
            .bg(c.bg_sunken)
            .border_1()
            .border_color(c.border_subtle)
            .children(
                ThemePreference::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, &preference)| {
                        let selected = preference == current;
                        control(
                            ("theme", i),
                            &self.themes.handle(i),
                            Role::RadioButton,
                            &theme,
                        )
                        .aria_label(preference.label())
                        .aria_toggled(if selected {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .aria_position_in_set(i + 1)
                        .aria_size_of_set(ThemePreference::ALL.len())
                        .type_style(&typography::SMALL)
                        .when(selected, |d| {
                            d.bg(c.bg_selected)
                                .text_color(c.text_primary)
                                .font_weight(gpui::FontWeight(600.0))
                        })
                        .when(!selected, |d| d.text_color(c.text_secondary))
                        .focus_glow_on(&theme, if selected { c.bg_selected } else { c.bg_hover })
                        .active(|s| s.opacity(0.75))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| theme::set_preference(preference, cx))
                        .child(preference.label())
                    }),
            );
        // Arrows move and select (WAI-ARIA radio group); the group is one tab stop.
        let switch = focus::roving(
            switch,
            Axis::Horizontal,
            |g: &mut Self| &mut g.themes,
            |_, i, _, cx| theme::set_preference(ThemePreference::ALL[i], cx),
            cx,
        );

        div()
            .id("gallery-header")
            .track_focus(self.regions.container(HEADER))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(space::S3))
            .px(px(self.page_padding()))
            .py(px(if is_short(window) {
                space::S2
            } else {
                space::S4
            }))
            .border_b_1()
            .border_color(c.border_subtle)
            .bg(c.bg_sidebar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("gallery-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label("Gallery")
                            .type_style(&typography::TITLE_1)
                            .child("Gallery"),
                    )
                    .child(
                        div()
                            .id("gallery-status")
                            .role(Role::Status)
                            .aria_label(status.clone())
                            .type_style(&typography::SMALL)
                            .text_color(c.text_muted)
                            .child(status),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S2))
                    .child(switch)
                    .child(
                        control(
                            "inspector-toggle",
                            &self.inspector_button,
                            Role::Button,
                            &theme,
                        )
                        .aria_label(inspector::LANDMARK)
                        .aria_toggled(if self.inspector.is_some() {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .aria_keyshortcuts(
                            shortcuts::aria_keys(cx, "kit.inspector").unwrap_or_default(),
                        )
                        .type_style(&typography::SMALL)
                        .when(self.inspector.is_some(), |d| d.bg(c.bg_selected))
                        .active(|s| s.opacity(0.75))
                        .cursor_pointer()
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.toggle_inspector(window, cx);
                        }))
                        .child("Accessibility"),
                    ),
            )
    }

    fn render_index(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let nav = div()
            .id("section-index")
            .track_focus(self.regions.container(INDEX))
            .role(Role::Navigation)
            .aria_label("Sections")
            .flex_none()
            .w(px(200.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .p(px(space::S3))
            .border_r_1()
            .border_color(c.border_subtle)
            .bg(c.bg_sidebar)
            .children(SECTIONS.iter().enumerate().map(|(i, &title)| {
                control(("section", i), &self.index.handle(i), Role::Link, &theme)
                    .aria_label(format!("Go to {title}"))
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(SECTIONS.len())
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .active(move |s| s.bg(c.bg_pressed))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.scroll.scroll_to_item(i);
                        cx.notify();
                    }))
                    .child(title)
            }));
        // ↑ ↓ Home End move; a letter jumps ("m" → Motion); Enter scrolls there.
        focus::roving(
            nav,
            Axis::Vertical,
            |g: &mut Self| &mut g.index,
            |_, _, _, _| {},
            cx,
        )
    }

    fn section(&self, index: usize, theme: &Theme, body: impl IntoElement) -> AnyElement {
        let ids = [
            "h-colours",
            "h-contrast",
            "h-type",
            "h-spacing",
            "h-depth",
            "h-motion",
            "h-keyboard",
            "h-text",
            "h-overlays",
            "h-buttons",
            "h-choices",
            "h-people",
            "h-status",
            "h-virtual-list",
            "h-collections",
            "h-display",
        ];
        div()
            .id(("section", index))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .p(px(self.page_padding()))
            .border_b_1()
            .border_color(theme.colors.border_subtle)
            .child(heading(SECTIONS[index], ids[index]))
            .child(body)
            .into_any_element()
    }

    fn colours(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let semantic = grid("semantic", "Semantic colour tokens", 160.0).children(
            COLOR_TOKENS.iter().enumerate().map(|(i, token)| {
                let value = token.value(theme.variant);
                card(
                    ("token", i),
                    format!("{} {}", token.name, hex_label(value)),
                    theme,
                    160.0,
                )
                .child(
                    div()
                        .h(px(40.0))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(c.border_strong)
                        .bg(hsla(value)),
                )
                .child(div().type_style(&typography::SMALL).child(token.name))
                .child(caption(hex_label(value), c.text_muted))
            }),
        );
        let scales = SCALES
            .iter()
            .map(|scale| {
                (
                    scale.name,
                    scale.steps.to_vec(),
                    SCALE_STEPS.map(|s| s.to_string()).to_vec(),
                )
            })
            .chain(std::iter::once((
                "ink",
                INK.to_vec(),
                (0..INK.len()).map(|i| i.to_string()).collect(),
            )))
            .enumerate()
            .map(|(row, (name, steps, labels))| {
                div()
                    .id(("scale", row))
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(div().type_style(&typography::BODY_STRONG).child(name))
                    .child(
                        div()
                            .id("steps")
                            .role(Role::List)
                            .aria_label(format!("{name} scale"))
                            .flex()
                            .flex_wrap()
                            .gap(px(space::S1))
                            .children(steps.into_iter().zip(labels).enumerate().map(
                                move |(i, (value, label))| {
                                    item(
                                        ("step", i),
                                        format!("{name} {label} {}", hex_label(value)),
                                    )
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(space::S0_5))
                                    .child(
                                        div()
                                            .w(px(44.0))
                                            .h(px(28.0))
                                            .rounded(px(radius::SM))
                                            .border_1()
                                            .border_color(c.border_subtle)
                                            .bg(hsla(value)),
                                    )
                                    .child(caption(label, c.text_muted))
                                },
                            )),
                    )
            });
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(para(
                "colours-intro",
                "Semantic tokens: what views use. Values change with the theme.",
                c.text_muted,
            ))
            .child(semantic)
            .child(subheading("h-scales", "Scales"))
            .child(div().flex().flex_col().gap(px(space::S3)).children(scales))
    }

    fn contrast(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let outcomes = contrast::audit(theme.variant);
        let failures = outcomes.iter().filter(|o| !o.passes()).count();
        let summary = format!(
            "{} pairs checked against WCAG 2.2 {} · {failures} failing",
            outcomes.len(),
            if theme.variant == kizuna_ui_kit::Variant::HighContrast {
                "(7:1 text, 4.5:1 UI)"
            } else {
                "AA (4.5:1 text, 3:1 UI)"
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .child(para("contrast-summary", summary, c.text_muted))
            .child(grid("checks", "Contrast checks", 220.0).children(
                outcomes.into_iter().enumerate().map(|(i, o)| {
                    let fg = kizuna_ui_kit::tokens::color_token(o.check.fg)
                        .map_or(0, |t| t.value(theme.variant));
                    let bg = kizuna_ui_kit::tokens::color_token(o.check.bg)
                        .map_or(0, |t| t.value(theme.variant));
                    let verdict = if o.passes() { "pass" } else { "fail" };
                    card(
                        ("check", i),
                        format!(
                            "{} on {}: {:.2} to 1, minimum {}, {verdict}",
                            o.check.fg, o.check.bg, o.ratio, o.minimum
                        ),
                        theme,
                        220.0,
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(36.0))
                            .rounded(px(radius::MD))
                            .bg(hsla(bg))
                            .text_color(hsla(fg))
                            .type_style(&typography::BODY_STRONG)
                            .child(if o.check.kind == Kind::Text {
                                "Aa text"
                            } else {
                                "■ ● ◆"
                            }),
                    )
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .child(format!("{} on {}", o.check.fg, o.check.bg)),
                    )
                    .child(caption(
                        format!(
                            "{:.2}:1 (min {}) {}",
                            o.ratio,
                            o.minimum,
                            if o.passes() { "✓ Pass" } else { "✗ Fail" }
                        ),
                        if o.passes() {
                            c.success_text
                        } else {
                            c.danger_text
                        },
                    ))
                }),
            ))
    }

    fn type_ramp(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        list("type-ramp", "Type ramp")
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .children(TYPE_STYLES.iter().enumerate().map(|(i, style)| {
                let spec = format!(
                    "{} {}/{} · {}{}",
                    style.family.name(),
                    style.size,
                    style.line_height,
                    style.weight,
                    if style.tabular { " · tabular" } else { "" }
                );
                item(
                    ("style", i),
                    format!("{}: {spec}. {}", style.name, style.sample),
                )
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(px(space::S3))
                .child(
                    div()
                        .flex_basis(px(220.0))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .child(div().type_style(&typography::SMALL).child(style.name))
                        .child(caption(spec, c.text_muted)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.0))
                        .type_style(style)
                        .child(style.sample),
                )
            }))
    }

    fn spacing_and_shape(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let row = |i: usize, name: &'static str, value: f32, visual: AnyElement| {
            item(("space", i), format!("{name} {value} px"))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(space::S3))
                .child(
                    div()
                        .w(px(200.0))
                        .flex()
                        .flex_col()
                        .child(div().type_style(&typography::SMALL).child(name))
                        .child(caption(format!("{value} px"), c.text_muted)),
                )
                .child(visual)
        };
        let spacing = SPACING.iter().enumerate().map(move |(i, t)| {
            row(
                i,
                t.name,
                t.px,
                div()
                    .w(px(t.px.max(1.0)))
                    .h(px(12.0))
                    .rounded(px(radius::SM))
                    .bg(c.accent_solid)
                    .into_any_element(),
            )
        });
        let radii = grid("radii", "Corner radii", 120.0).children(RADII.iter().enumerate().map(
            move |(i, t)| {
                item(("radius", i), format!("{} {} px", t.name, t.px))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S1))
                    .child(
                        div()
                            .w(px(96.0))
                            .h(px(64.0))
                            .rounded(px(t.px))
                            .border_2()
                            .border_color(c.accent_solid)
                            .bg(c.accent_subtle),
                    )
                    .child(div().type_style(&typography::SMALL).child(t.name))
                    .child(caption(format!("{} px", t.px), c.text_muted))
            },
        ));
        let layout = list("layout", "Layout sizes")
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .children(LAYOUT.iter().enumerate().map(move |(i, t)| {
                item(("size", i), format!("{} {} px: {}", t.name, t.px, t.usage))
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .w(px(220.0))
                            .type_style(&typography::SMALL)
                            .child(t.name),
                    )
                    .child(caption(format!("{} px · {}", t.px, t.usage), c.text_muted))
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(
                list("spacing", "Spacing scale")
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .children(spacing),
            )
            .child(subheading("h-radius", "Corner radius"))
            .child(radii)
            .child(subheading("h-layout", "Layout and size classes"))
            .child(layout)
    }

    fn depth(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &cx.theme().clone();
        let c = theme.colors;
        let pressed = theme.shadow(Elevation::Pressed);
        let cards = DEPTH.iter().enumerate().map(|(i, &(elevation, label))| {
            let surface = match elevation {
                Elevation::Overlay | Elevation::Modal | Elevation::Drag => c.bg_overlay,
                Elevation::Button | Elevation::Pressed => c.accent_solid,
                _ => c.bg_raised,
            };
            let on_accent = matches!(elevation, Elevation::Button | Elevation::Pressed);
            item(
                ("level", i),
                format!("{label}, {}", shadow_token(elevation).name),
            )
            .flex_basis(px(168.0))
            .flex_grow(1.0)
            .max_w(px(240.0))
            .h(px(96.0))
            .flex()
            .flex_col()
            .justify_end()
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .when(
                !matches!(elevation, Elevation::FocusGlow | Elevation::FocusRing) && !on_accent,
                |d| d.border_1().border_color(c.border_subtle),
            )
            .bg(surface)
            .shadow(theme.shadow(elevation))
            .child(
                div()
                    .type_style(&typography::SMALL)
                    .text_color(if on_accent {
                        c.text_on_accent
                    } else {
                        c.text_primary
                    })
                    .child(label),
            )
            .child(caption(
                shadow_token(elevation).name,
                if on_accent {
                    c.text_on_accent
                } else {
                    c.text_muted
                },
            ))
        });
        let button = div()
            .id("press-demo")
            .track_focus(&self.press_focus)
            .role(Role::Button)
            .aria_label("Press me: primary button demo")
            .cursor_pointer()
            .relative()
            .px(px(space::S3))
            .py(px(space::S1_5))
            .rounded(px(radius::MD))
            .bg(c.accent_solid)
            .text_color(c.text_on_accent)
            .type_style(&typography::BODY_STRONG)
            .shadow(theme.shadow(Elevation::Button))
            .hover(move |s| s.bg(c.accent_solid_hover))
            .active(move |s| s.shadow(pressed.clone()).top(px(1.0)))
            .focus_glow_on(theme, c.accent_solid)
            .on_click(cx.listener(|view, _, _, cx| {
                view.presses += 1;
                cx.notify();
            }))
            .child("Press me");
        let presses = match self.presses {
            0 => "Not pressed yet".to_owned(),
            1 => "Pressed once".to_owned(),
            n => format!("Pressed {n} times"),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(para(
                "depth-intro",
                "One light source above: two shadow layers per level, a hairline edge, rim light in dark, outlines in high contrast.",
                c.text_muted,
            ))
            .child(
                list("levels", "Depth levels")
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S8))
                    .p(px(space::S6))
                    .rounded(px(radius::LG))
                    .bg(c.bg_app)
                    .children(cards),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S3))
                    .child(button)
                    .child(
                        div()
                            .id("press-status")
                            .role(Role::Status)
                            .aria_label(presses.clone())
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(presses),
                    ),
            )
    }

    /// The keyboard walkthrough: how to drive everything without a pointer.
    /// Slice 1.4: every kind of text field, and what the composer sends.
    fn text_input(&self, theme: &Theme) -> impl IntoElement + use<> {
        let c = theme.colors;
        let field = |id: &'static str,
                     title: &'static str,
                     help: &'static str,
                     editor: &Entity<TextEditor>| {
            div()
                .flex()
                .flex_col()
                .gap(px(space::S2))
                .max_w(px(640.0))
                .child(subheading(id, title))
                .child(para(help_id(id), help, c.text_muted))
                .child(editor.clone())
        };
        let searched = self.searched.as_ref().map_or_else(
            || "Press Enter to search.".to_owned(),
            |s| format!("Searched for “{s}”."),
        );
        let sent = list("sent", "Sent messages")
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .max_w(px(640.0))
            .children(self.sent.iter().enumerate().map(|(i, md)| {
                item(("sent", i), md.clone())
                    .p(px(space::S2))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(c.border_subtle)
                    .font_family(typography::MONO)
                    .text_color(c.text_secondary)
                    .child(md.clone())
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(
                field(
                    "h-search",
                    "Single line",
                    "Enter submits; pasted lines join with spaces.",
                    &self.search,
                )
                .child(para("searched", searched, c.text_secondary)),
            )
            .child(field(
                "h-notes",
                "Plain, several lines",
                "Pasting formatted text keeps only the words.",
                &self.notes,
            ))
            .child(
                field(
                    "h-composer",
                    "Rich (the composer)",
                    "Markdown turns into formatting as you type. Enter sends, Shift-Enter starts a new line, Tab nests list items. Paste from a browser, Docs or a code editor keeps the formatting; ⌘⇧V pastes plain text. Type / for commands (try /shrug) and @ to mention someone (made-up people). Select text for the toolbar (Alt-F10 reaches it by keyboard), ⌘⇧U adds a link, right-click or Shift-F10 opens the menu, drag the ⠿ handle or press ⌥⇧↑ ↓ to move blocks.",
                    &self.composer,
                )
                .child(sent),
            )
            .child(
                field(
                    "h-channel",
                    "With an error",
                    "Press Enter to create the channel: lowercase letters, numbers and hyphens. Once an error shows, it updates as you type.",
                    &self.channel,
                )
                .child(para(
                    "created",
                    self.created.as_ref().map_or_else(
                        || "No channel created yet.".to_owned(),
                        |name| format!("Created #{name}."),
                    ),
                    c.text_secondary,
                )),
            )
            .child(field(
                "h-workspace",
                "Disabled",
                "Only an owner can change the address. Tab skips it; screen readers still read it.",
                &self.workspace,
            ))
    }

    fn keyboard(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        // (key cap, spoken form) per shortcut.
        let keys = |ids: &[&str], cx: &App| -> Vec<(String, String)> {
            ids.iter()
                .filter_map(|id| Some((shortcuts::display(cx, id)?, shortcuts::aria_keys(cx, id)?)))
                .collect()
        };
        let steps: [(&str, Vec<(String, String)>); 6] = [
            (
                "Move between controls",
                keys(&["kit.focus-next", "kit.focus-prev"], cx),
            ),
            (
                "Move inside a list or option group (one tab stop each)",
                keys(
                    &[
                        "kit.list-prev",
                        "kit.list-next",
                        "kit.row-prev",
                        "kit.row-next",
                        "kit.list-first",
                        "kit.list-last",
                    ],
                    cx,
                ),
            ),
            (
                "Jump to an item: type its first letters",
                vec![("a–z".into(), "letters".into())],
            ),
            (
                "Move between panes (header, sections, content)",
                keys(&["kit.region-next", "kit.region-prev"], cx),
            ),
            ("Show every shortcut", keys(&["kit.shortcuts"], cx)),
            (
                "Close an overlay; focus goes back",
                keys(&["kit.dismiss"], cx),
            ),
        ];
        let steps = list("keyboard-steps", "Keyboard basics")
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .children(steps.into_iter().enumerate().map(|(i, (what, caps))| {
                let spoken: Vec<&str> = caps.iter().map(|(_, aria)| aria.as_str()).collect();
                item(
                    ("step", i),
                    format!("{}. {what}: {}", i + 1, spoken.join(", ")),
                )
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(space::S2))
                .child(
                    div()
                        .flex_basis(px(320.0))
                        .flex_grow(1.0)
                        .type_style(&typography::BODY)
                        .child(format!("{}. {what}", i + 1)),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(space::S1))
                        .children(caps.into_iter().map(|(k, _)| keycap(k, &theme))),
                )
            }));

        let sheet_keys = shortcuts::display(cx, "kit.shortcuts").unwrap_or_default();
        let sheet_button = control("show-shortcuts", &self.sheet_button, Role::Button, &theme)
            .aria_label("Show keyboard shortcuts")
            .aria_keyshortcuts(shortcuts::aria_keys(cx, "kit.shortcuts").unwrap_or_default())
            .flex()
            .items_center()
            .gap(px(space::S2))
            .bg(c.bg_hover)
            .on_click(cx.listener(|view, _, window, cx| {
                view.sheet.toggle(|g: &mut Self| &mut g.sheet, window, cx);
            }))
            .child("Show keyboard shortcuts")
            .child(keycap(sheet_keys, &theme));

        let opened = self.opened_channel;
        let channel_list = div()
            .id("channel-demo")
            .role(Role::ListBox)
            .aria_label("Demo channels")
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .p(px(space::S2))
            .max_w(px(320.0))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_sidebar)
            .children(CHANNELS.iter().enumerate().map(|(i, &name)| {
                let selected = opened == Some(i);
                control(
                    ("channel", i),
                    &self.channels.handle(i),
                    Role::ListBoxOption,
                    &theme,
                )
                .aria_label(format!("# {name}"))
                .aria_selected(selected)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(CHANNELS.len())
                .type_style(&typography::BODY)
                .when(selected, |d| d.bg(c.bg_selected).text_color(c.text_primary))
                .when(!selected, |d| d.text_color(c.text_secondary))
                .focus_glow_on(&theme, if selected { c.bg_selected } else { c.bg_hover })
                .active(|s| s.opacity(0.75))
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.opened_channel = Some(i);
                    cx.notify();
                }))
                .child(format!("# {name}"))
            }));
        let channel_list = focus::roving(
            channel_list,
            Axis::Vertical,
            |g: &mut Self| &mut g.channels,
            |_, _, _, _| {},
            cx,
        );
        let status = match self.opened_channel {
            Some(i) => format!("Opened #{}", CHANNELS[i]),
            None => "Nothing opened yet: Enter or Space opens the focused channel".to_owned(),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(para(
                "keyboard-intro",
                "Everything in Kizuna works without a pointer. A visible glow marks keyboard focus.",
                c.text_muted,
            ))
            .child(steps)
            .child(div().flex().child(sheet_button))
            .child(subheading("h-try", "Try it: a channel list"))
            .child(para(
                "try-intro",
                "Tab into the list, move with ↑ ↓ Home End, type \"m\" for #music or \"dep\" for #deploys.",
                c.text_muted,
            ))
            .child(channel_list)
            .child(
                div()
                    .id("channel-status")
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(status),
            )
    }

    fn motion(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let reduce = cx.reduce_motion();
        let generation = self.play_generation;
        let target = if self.springs_on { 1.0_f32 } else { 0.0 };
        let track =
            |id: (&'static str, usize), label: String, usage: &'static str, dot: AnyElement| {
                item(id, format!("{label}: {usage}"))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .flex_basis(px(220.0))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .child(div().type_style(&typography::SMALL).child(label))
                            .child(caption(usage, c.text_muted)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.0))
                            .h(px(24.0))
                            .relative()
                            .rounded(px(radius::FULL))
                            .bg(c.bg_sunken)
                            .border_1()
                            .border_color(c.border_subtle)
                            .child(dot),
                    )
            };
        let dot = || {
            div()
                .absolute()
                .top(px(3.0))
                .size(px(16.0))
                .rounded(px(radius::FULL))
                .bg(c.accent_solid)
        };
        let easings = EASINGS.iter().enumerate().map(|(i, token)| {
            let curve = token.curve;
            track(
                ("easing", i),
                format!("{} (shown over 1.2 s)", token.name),
                token.usage,
                dot()
                    .with_animation(
                        ("ease", generation * 100 + i),
                        gpui::Animation::new(motion::LOOP).with_easing(curve.easing()),
                        |d, t| d.left(relative(t * 0.9)),
                    )
                    .into_any_element(),
            )
        });
        let durations = DURATIONS.iter().take(6).enumerate().map(|(i, token)| {
            track(
                ("duration", i),
                format!("{} · {} ms", token.name, token.duration.as_millis()),
                token.usage,
                dot()
                    .with_animation(
                        ("duration", generation * 100 + i),
                        gpui::Animation::new(token.duration)
                            .with_easing(motion::EASE_STANDARD.easing()),
                        |d, t| d.left(relative(t * 0.9)),
                    )
                    .into_any_element(),
            )
        });
        let springs = SPRINGS.iter().enumerate().map(|(i, token)| {
            track(
                ("spring", i),
                token.name.to_owned(),
                token.usage,
                dot()
                    .with_spring(
                        ("spring", i),
                        SpringAnimation::new(token.config)
                            .to(target)
                            .with_epsilon(0.001),
                        |d, v: f32| d.left(relative(v * 0.9)),
                    )
                    .into_any_element(),
            )
        });
        let button = |id: &'static str, focus: &FocusHandle, label: &'static str| {
            control(id, focus, Role::Button, &theme)
                .aria_label(label)
                .bg(c.bg_hover)
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .when(reduce, |d| {
                d.child(para(
                    "reduce-motion",
                    "Reduce motion is on: animations show their end state.",
                    c.warning_text,
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S2))
                    .child(
                        button(
                            "play-motion",
                            &self.play_focus,
                            "Play easing and duration demos",
                        )
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.play_generation += 1;
                            cx.notify();
                        })),
                    )
                    .child(
                        button("toggle-springs", &self.spring_focus, "Toggle springs").on_click(
                            cx.listener(|view, _, _, cx| {
                                view.springs_on = !view.springs_on;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(subheading("h-easing", "Easing"))
            .child(
                list("easings", "Easing curves")
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .children(easings),
            )
            .child(subheading("h-durations", "Durations"))
            .child(
                list("durations", "Durations")
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .children(durations),
            )
            .child(subheading("h-springs", "Springs"))
            .child(
                list("springs", "Springs")
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .children(springs),
            )
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.size_class = SizeClass::of(window);
        for list in [&mut self.themes, &mut self.index, &mut self.channels] {
            list.sync(window);
        }
        self.parts.sync(window);
        // The theme switch's tab stop is the selected theme (unless it has focus).
        if self.themes.focused(window).is_none() {
            let current = theme::preference(cx);
            if let Some(i) = ThemePreference::ALL.iter().position(|p| *p == current) {
                self.themes.select(i);
            }
        }
        let theme = cx.theme().clone();
        let c = theme.colors;
        let header = self.render_header(window, cx);
        let sections = vec![
            self.section(0, &theme, Self::colours(&theme)),
            self.section(1, &theme, Self::contrast(&theme)),
            self.section(2, &theme, Self::type_ramp(&theme)),
            self.section(3, &theme, Self::spacing_and_shape(&theme)),
            self.section(4, &theme, self.depth(cx)),
            self.section(5, &theme, self.motion(cx)),
            self.section(6, &theme, self.keyboard(cx)),
            self.section(7, &theme, self.text_input(&theme)),
            self.section(8, &theme, self.overlays(cx)),
            self.section(9, &theme, self.buttons(cx)),
            self.section(10, &theme, self.choices(window, cx)),
            self.section(11, &theme, self.people(cx)),
            self.section(12, &theme, self.status(cx)),
            self.section(13, &theme, self.virtual_list(cx)),
            self.section(14, &theme, self.collections(cx)),
            self.section(15, &theme, self.display(cx)),
        ];
        let wide = self.size_class == SizeClass::Wide;
        // Beside the content when wide, below it otherwise.
        let inspector = self.inspector.clone().map(|pane| {
            div()
                .id("inspector-pane")
                .track_focus(self.regions.container(INSPECTOR))
                .flex_none()
                .border_color(c.border_subtle)
                .when(wide, |d| d.w(px(360.0)).h_full().border_l_1())
                .when(!wide, |d| d.w_full().h(relative(0.45)).border_t_1())
                .child(pane)
        });
        let content = div()
            .id("gallery-content")
            .track_focus(self.regions.container(CONTENT))
            .role(Role::Main)
            .aria_label("Gallery content")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .children(sections);

        div()
            .id("gallery")
            .track_focus(&self.root_focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|view, _: &NextRegion, window, cx| {
                view.regions.cycle(true, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &PrevRegion, window, cx| {
                view.regions.cycle(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &ShowShortcuts, window, cx| {
                view.sheet.toggle(|g: &mut Self| &mut g.sheet, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ToggleInspector, window, cx| {
                view.toggle_inspector(window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(!wide, |d| d.flex_col())
                    .when(wide, |d| d.child(self.render_index(cx)))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(content)
                            .child(kizuna_ui_kit::scroll::scrollbar(
                                "content-scrollbar",
                                &self.scroll,
                            )),
                    )
                    .children(inspector),
            )
            .children(self.demo.menu.render())
            .children(self.demo.popover.render())
            .children(self.demo.dialog.render())
            .children(self.demo.sheet.render())
            .children(self.parts.select_menu.render())
            .children(self.sheet.render())
            .child(self.demo.toaster.clone())
    }
}

/// Opens the Gallery in its own window. The window opens when the task
/// runs (GPUI 0.3.16); dropping the task before then cancels it.
pub fn open(cx: &mut App) -> gpui::Task<anyhow::Result<()>> {
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(1100.0), px(820.0)),
            cx,
        ))),
        window_min_size: Some(kizuna_ui_kit::responsive::window_min_size()),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Kizuna Gallery".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| Gallery::new(window, cx));
        let root = view.read(cx).root_focus().clone();
        window.focus(&root, cx);
        view
    });
    cx.spawn(async move |_| window.await.map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Entity, Focusable, KeyUpEvent, Keystroke, MouseButton, Pixels, TestAppContext,
        VisualTestContext, size,
    };
    use kizuna_ui_kit::Variant;
    use kizuna_ui_kit::overlay::Tone;

    /// Opens the Gallery at `width` with focus on its root, like a fresh window.
    fn open(cx: &mut TestAppContext, width: f32) -> (Entity<Gallery>, &mut VisualTestContext) {
        cx.update(|cx| {
            kizuna_ui_kit::init(cx);
            crate::init(cx);
        });
        let (view, cx) = cx.add_window_view(Gallery::new);
        cx.simulate_resize(size(px(width), px(800.0)));
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn focused(view: &Entity<Gallery>, cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| view.read(cx).focused_name(window, cx))
            .unwrap_or_else(|| "nothing".into())
    }

    #[gpui::test]
    fn an_open_context_menu_blocks_scrolling_the_gallery(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let composer = view.read_with(cx, |g, _| g.composer.clone());
        // Scroll the composer into view, then open its menu with a right-click.
        view.update(cx, |g, cx| {
            g.scroll.scroll_to_item(0);
            cx.notify();
        });
        cx.update(|window, cx| window.focus(&composer.read(cx).focus_handle().clone(), cx));
        cx.run_until_parked();
        let before = view.read_with(cx, |g, _| g.scroll.offset());
        cx.simulate_keystrokes("shift-f10");
        assert!(composer.read_with(cx, |c, _| c.overlay_open()));
        let menu = cx.debug_bounds("context-menu").expect("menu drawn");
        for p in [menu.center(), gpui::point(px(600.0), px(700.0))] {
            cx.simulate_event(gpui::ScrollEvent {
                position: p,
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-300.0))),
                ..Default::default()
            });
        }
        assert_eq!(
            view.read_with(cx, |g, _| g.scroll.offset()),
            before,
            "page still"
        );
        assert_eq!(cx.debug_bounds("context-menu"), Some(menu), "menu still");
    }

    /// A trackpad swipe at `at`: started, moved `n` times, ended.
    fn swipe(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, dy: f32, n: usize) {
        use gpui::TouchPhase;
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        let phases = std::iter::once(TouchPhase::Started)
            .chain(std::iter::repeat_n(TouchPhase::Moved, n))
            .chain(std::iter::once(TouchPhase::Ended));
        for phase in phases {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(dy))),
                touch_phase: phase,
                ..Default::default()
            });
        }
        cx.run_until_parked();
    }

    #[gpui::test]
    fn scrolling_the_composer_or_its_menu_never_scrolls_the_page(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let composer = view.read_with(cx, |g, _| g.composer.clone());
        cx.update(|window, cx| window.focus(&composer.read(cx).focus_handle().clone(), cx));
        for _ in 0..30 {
            cx.simulate_input("a line of a long message");
            cx.simulate_keystrokes("shift-enter");
        }
        cx.run_until_parked();
        // Put the composer in the middle of the window.
        let top = composer.read_with(cx, |c, _| c.text_box().expect("laid out").0);
        view.update(cx, |g, cx| {
            let off = g.scroll.offset();
            g.scroll
                .set_offset(gpui::point(off.x, off.y - (top - px(200.0))));
            cx.notify();
        });
        cx.run_until_parked();
        let page = |cx: &mut VisualTestContext| view.read_with(cx, |g, _| g.scroll.offset().y);
        let inner = |cx: &mut VisualTestContext| {
            composer.read_with(cx, |c, _| c.text_box().expect("laid out").2)
        };
        let (top, visible, _) = composer.read_with(cx, |c, _| c.text_box().expect("laid out"));
        let over = gpui::point(px(700.0), top + visible / 2.0);
        // The composer scrolls up, the page does not (until the composer's top).
        let p0 = page(cx);
        let i0 = inner(cx);
        assert!(i0 > px(0.0));
        swipe(cx, over, 20.0, 3);
        assert!(inner(cx) < i0, "composer scrolled");
        assert_eq!(page(cx), p0, "page still while the composer scrolls");
        swipe(cx, over, 400.0, 20);
        assert_eq!(inner(cx), px(0.0), "composer at its top");
        assert_eq!(page(cx), p0, "page still past the composer's top");
        // Right-click opens the menu; swiping over it or the page moves nothing.
        cx.simulate_mouse_down(over, MouseButton::Right, gpui::Modifiers::none());
        cx.simulate_mouse_up(over, MouseButton::Right, gpui::Modifiers::none());
        assert!(composer.read_with(cx, |c, _| c.overlay_open()));
        let menu = cx.debug_bounds("context-menu").expect("menu drawn");
        let i1 = inner(cx);
        for at in [menu.center(), over, gpui::point(px(700.0), px(700.0))] {
            swipe(cx, at, -40.0, 5);
            swipe(cx, at, 40.0, 5);
        }
        assert_eq!(page(cx), p0, "page still under the menu");
        assert_eq!(inner(cx), i1, "composer still under the menu");
        assert_eq!(cx.debug_bounds("context-menu"), Some(menu), "menu still");
        // In a short window the menu is taller than the window and scrolls
        // itself, still without moving the page.
        cx.simulate_keystrokes("escape");
        cx.simulate_resize(gpui::size(px(1200.0), px(260.0)));
        cx.run_until_parked();
        let p0 = page(cx);
        cx.simulate_keystrokes("shift-f10");
        let menu = cx.debug_bounds("context-menu").expect("menu drawn");
        let first = cx.debug_bounds("menu-row-0").expect("first row");
        swipe(cx, menu.center(), -30.0, 3);
        let moved = cx.debug_bounds("menu-row-0").expect("first row");
        assert!(
            moved.top() < first.top(),
            "the menu scrolled: {first:?} → {moved:?}"
        );
        assert_eq!(page(cx), p0, "page still");
    }

    /// Tabs forward until `name` has focus.
    fn tab_to(view: &Entity<Gallery>, cx: &mut VisualTestContext, name: &str) {
        for _ in 0..100 {
            if key(view, cx, "tab") == name {
                return;
            }
        }
        panic!("never reached {name}");
    }

    fn status(view: &Entity<Gallery>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |g, _| {
            g.demo.result.clone().unwrap_or_default().to_string()
        })
    }

    #[gpui::test]
    fn every_overlay_opens_and_closes_by_keyboard_and_focus_returns(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let open_menu = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            view.read_with(cx, |g, _| g.demo.menu.is_open())
        };

        // Menu button: Enter opens, Esc closes, focus is back on the button.
        tab_to(&view, cx, "overlay:menu");
        activate(cx, "enter");
        assert!(open_menu(&view, cx));
        assert_ne!(
            focused(&view, cx),
            "overlay:menu",
            "focus moved into the menu"
        );
        assert_eq!(key(&view, cx, "escape"), "overlay:menu");
        assert!(!open_menu(&view, cx));
        // Picking an item closes it too.
        activate(cx, "enter");
        cx.simulate_keystrokes("down");
        activate(cx, "enter");
        assert_eq!(status(&view, cx), "Menu: Copy link");
        assert!(!open_menu(&view, cx));
        assert_eq!(focused(&view, cx), "overlay:menu");

        // Popover: focus on its first option; Tab moves inside; Esc returns.
        assert_eq!(key(&view, cx, "tab"), "overlay:popover");
        activate(cx, "enter");
        let inside = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                view.read(cx)
                    .demo
                    .popover
                    .view()
                    .is_some_and(|p| p.read(cx).focus_handle(cx).contains_focused(window, cx))
            })
        };
        assert!(inside(&view, cx), "focus in the popover");
        cx.simulate_keystrokes("tab");
        assert!(inside(&view, cx), "Tab moves inside it");
        assert_eq!(key(&view, cx, "escape"), "overlay:popover");
        assert!(!view.read_with(cx, |g, _| g.demo.popover.is_open()));
        activate(cx, "enter");
        activate(cx, "enter");
        assert_eq!(status(&view, cx), "Snoozed for 30 minutes");
        assert_eq!(focused(&view, cx), "overlay:popover");

        // Dialog: focus on the safe action, Tab and F6 stay inside, Esc
        // closes, a press on the scrim does not (it is an alert).
        assert_eq!(key(&view, cx, "tab"), "overlay:dialog");
        activate(cx, "enter");
        assert_eq!(focused(&view, cx), "dialog:cancel");
        assert_eq!(
            walk(&view, cx, "tab", 3),
            ["dialog:delete", "dialog:cancel", "dialog:delete"]
        );
        assert_eq!(key(&view, cx, "shift-tab"), "dialog:cancel");
        assert_eq!(key(&view, cx, "f6"), "dialog:cancel", "F6 stays in a modal");
        cx.simulate_mouse_down(
            gpui::point(px(10.0), px(790.0)),
            MouseButton::Left,
            gpui::Modifiers::none(),
        );
        assert!(
            view.read_with(cx, |g, _| g.demo.dialog.is_open()),
            "alerts stay"
        );
        assert_eq!(key(&view, cx, "escape"), "overlay:dialog");
        activate(cx, "enter");
        cx.simulate_keystrokes("tab");
        activate(cx, "enter");
        assert_eq!(status(&view, cx), "Deleted the draft");
        assert_eq!(focused(&view, cx), "overlay:dialog");

        // Sheet: focus on Done; Shift-Tab reaches Leave and Close, wraps.
        assert_eq!(key(&view, cx, "tab"), "overlay:sheet");
        activate(cx, "enter");
        assert_eq!(focused(&view, cx), "side:done");
        assert_eq!(
            walk(&view, cx, "shift-tab", 3),
            ["side:leave", "side:close", "side:done"]
        );
        assert_eq!(key(&view, cx, "escape"), "overlay:sheet");
        assert!(!view.read_with(cx, |g, _| g.demo.sheet.is_open()));

        // The "?" icon button opens the shortcut sheet; Esc comes back to it.
        tab_to(&view, cx, "overlay:help");
        activate(cx, "enter");
        assert!(view.read_with(cx, |g, _| g.sheet.is_open()));
        assert_eq!(key(&view, cx, "escape"), "overlay:help");

        // The context-menu target: Shift-F10 opens its menu at it.
        assert_eq!(key(&view, cx, "tab"), "overlay:target");
        cx.simulate_keystrokes("shift-f10");
        assert!(open_menu(&view, cx));
        assert_eq!(key(&view, cx, "escape"), "overlay:target");
    }

    /// The sheet's Leave keeps it open while busy ("Leaving…", focus
    /// kept, a second press does nothing), then closes it.
    #[gpui::test]
    fn a_busy_action_keeps_the_sheet_open_until_done(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        view.update_in(cx, |g, window, cx| g.open_sheet(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "side:leave");
        activate(cx, "enter");
        assert!(
            view.read_with(cx, |g, _| g.demo.sheet.is_open()),
            "stays open"
        );
        assert_eq!(focused(&view, cx), "side:leave", "focus kept while busy");
        let busy = view.read_with(cx, |g, cx| {
            g.demo
                .sheet
                .view()
                .and_then(|d| d.read(cx).action_state("leave").cloned())
        });
        let busy = busy.expect("the action");
        assert!(busy.loading);
        assert_eq!(busy.label.as_ref(), "Leaving…");
        activate(cx, "enter");
        assert_eq!(status(&view, cx), "", "not yet");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert!(!view.read_with(cx, |g, _| g.demo.sheet.is_open()));
        assert_eq!(status(&view, cx), "Left #design");
    }

    #[gpui::test]
    fn an_open_modal_blocks_the_page_and_toasts_stay_on_top(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        tab_to(&view, cx, "overlay:toast");
        activate(cx, "enter");
        assert_eq!(
            view.read_with(cx, |g, cx| g.demo.toaster.read(cx).messages()),
            [("Message sent to #design".into(), Tone::Success)]
        );
        assert_eq!(
            focused(&view, cx),
            "overlay:toast",
            "toasts never take focus"
        );
        // Open a modal sheet over the page: the page no longer scrolls.
        let page = view.read_with(cx, |g, _| g.scroll.offset());
        view.update_in(cx, |g, window, cx| g.open_sheet(window, cx));
        cx.run_until_parked();
        cx.simulate_event(gpui::ScrollEvent {
            position: gpui::point(px(300.0), px(400.0)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-200.0))),
            ..Default::default()
        });
        assert_eq!(view.read_with(cx, |g, _| g.scroll.offset()), page);
        // The toast is over the scrim: its close button still works.
        let toast = cx.debug_bounds("toast-0").expect("toast drawn");
        let close = gpui::point(toast.right() - px(20.0), toast.center().y);
        cx.simulate_mouse_down(close, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(close, MouseButton::Left, gpui::Modifiers::none());
        assert!(view.read_with(cx, |g, cx| g.demo.toaster.read(cx).messages().is_empty()));
        assert!(
            view.read_with(cx, |g, _| g.demo.sheet.is_open()),
            "the sheet stays"
        );
    }

    #[gpui::test]
    fn toasts_leave_after_five_seconds_but_errors_stay(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        tab_to(&view, cx, "overlay:toast");
        activate(cx, "enter");
        let count = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            view.read_with(cx, |g, cx| g.demo.toaster.read(cx).messages().len())
        };
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(4));
        cx.run_until_parked();
        assert_eq!(count(&view, cx), 1, "still there after 4 s");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(count(&view, cx), 0, "gone after 5 s");
        assert_eq!(key(&view, cx, "tab"), "overlay:error");
        activate(cx, "enter");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(60));
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |g, cx| g.demo.toaster.read(cx).messages()),
            [(
                "Couldn't send your message. Check your connection.".into(),
                Tone::Error
            )],
            "errors stay until dismissed"
        );
        // Its action runs and closes it.
        tab_to(&view, cx, "toast-action");
        activate(cx, "enter");
        assert_eq!(status(&view, cx), "Retried sending");
        assert_eq!(count(&view, cx), 0);
    }

    #[gpui::test]
    fn a_clicked_toast_still_leaves(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        tab_to(&view, cx, "overlay:toast");
        activate(cx, "enter");
        cx.run_until_parked();
        let toast = cx.debug_bounds("toast-0").expect("shown");
        // A click on its text (left of the buttons), then the pointer leaves.
        let text = gpui::point(toast.left() + px(24.0), toast.center().y);
        cx.simulate_mouse_move(text, None, gpui::Modifiers::none());
        cx.simulate_click(text, gpui::Modifiers::none());
        cx.simulate_mouse_move(
            gpui::point(px(10.0), px(10.0)),
            None,
            gpui::Modifiers::none(),
        );
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(8));
        cx.run_until_parked();
        assert!(
            view.read_with(cx, |g, cx| g.demo.toaster.read(cx).messages().is_empty()),
            "a click does not pause it for good"
        );
    }

    #[gpui::test]
    fn a_dismissed_toast_fades_out_then_goes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        tab_to(&view, cx, "overlay:toast");
        activate(cx, "enter");
        tab_to(&view, cx, "toast-close");
        activate(cx, "enter");
        // Closed at once for everything that asks (and screen readers)…
        assert!(view.read_with(cx, |g, cx| g.demo.toaster.read(cx).messages().is_empty()));
        // …but still drawn while it fades…
        cx.run_until_parked();
        assert!(cx.debug_bounds("toast-0").is_some(), "fading out");
        // …and gone once it has.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(400));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("toast-0").is_none(), "gone");
    }

    #[gpui::test]
    fn a_closed_menu_fades_out_and_tab_never_lands_in_it(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        tab_to(&view, cx, "overlay:menu");
        activate(cx, "enter");
        let mut items = vec![focused(&view, cx)];
        items.extend(walk(&view, cx, "down", 8));
        assert_eq!(key(&view, cx, "escape"), "overlay:menu");
        assert!(!view.read_with(cx, |g, _| g.demo.menu.is_open()));
        // Closed for everything that asks, but still drawn while it fades…
        assert!(cx.debug_bounds("context-menu").is_some(), "fading out");
        // …and never a place Tab goes: once round the whole window.
        let mut round = 0;
        loop {
            let at = key(&view, cx, "tab");
            assert!(!items.contains(&at), "Tab reached {at} in the closed menu");
            if at == "overlay:menu" {
                break;
            }
            round += 1;
            assert!(round < 2000, "Tab never came back round");
        }
        assert!(
            cx.debug_bounds("context-menu").is_some(),
            "the clock stood still"
        );
        wait(cx, 200);
        assert!(cx.debug_bounds("context-menu").is_none(), "gone");
    }

    #[gpui::test]
    fn tab_never_lands_in_a_fading_popover(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        tab_to(&view, cx, "overlay:popover");
        activate(cx, "enter");
        // Tab through it; past its end it closes and focus is back.
        let mut inside = vec![focused(&view, cx)];
        loop {
            let at = key(&view, cx, "tab");
            if at == "overlay:popover" {
                break;
            }
            assert!(inside.len() < 50, "Tab never left the popover");
            inside.push(at);
        }
        assert!(cx.debug_bounds("popover").is_some(), "fading out");
        let mut round = 0;
        loop {
            let at = key(&view, cx, "tab");
            assert!(
                !inside.contains(&at),
                "Tab reached {at} in the closed popover"
            );
            if at == "overlay:popover" {
                break;
            }
            round += 1;
            assert!(round < 2000, "Tab never came back round");
        }
        wait(cx, 200);
        assert!(cx.debug_bounds("popover").is_none(), "gone");
    }

    /// The Gallery in a window tall enough to show every section at once
    /// (so the pointer can reach anything).
    fn open_tall(cx: &mut TestAppContext) -> (Entity<Gallery>, &mut VisualTestContext) {
        let (view, cx) = open(cx, 1200.0);
        cx.simulate_resize(size(px(1200.0), px(20_000.0)));
        cx.run_until_parked();
        (view, cx)
    }

    fn parts<R>(
        view: &Entity<Gallery>,
        cx: &mut VisualTestContext,
        f: impl FnOnce(&components::Components) -> R,
    ) -> R {
        view.read_with(cx, |g, _| f(&g.parts))
    }

    /// Lets time pass and draws the next frame.
    fn wait(cx: &mut VisualTestContext, ms: u64) {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn every_kit_surface_answers_a_click_and_disabled_ones_do_not(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        let pressed = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            parts(view, cx, |p| p.pressed.as_ref().map(ToString::to_string)).unwrap_or_default()
        };
        for (selector, said) in [
            ("li-line", "Pressed One line (36 px)"),
            ("card-plain", "Pressed a card"),
            ("chip-off", "Pressed Has links"),
            ("chip-theirs", "Pressed 👀"),
            ("seg-c", "Pressed Deny"),
            ("sw-b", "Pressed Teal"),
        ] {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
            assert_eq!(pressed(&view, cx), said, "{selector}");
        }
        let disabled = cx.debug_bounds("li-disabled").expect("drawn").center();
        cx.simulate_click(disabled, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            pressed(&view, cx),
            "Pressed Teal",
            "a disabled row ignores clicks"
        );
    }

    #[gpui::test]
    fn buttons_work_by_keyboard_and_disabled_or_loading_ones_ignore_presses(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = open_tall(cx);
        let pressed = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            parts(view, cx, |p| p.pressed.as_ref().map(ToString::to_string)).unwrap_or_default()
        };
        tab_to(&view, cx, "button:Send");
        activate(cx, "enter");
        assert_eq!(pressed(&view, cx), "Pressed Send");
        assert_eq!(key(&view, cx, "tab"), "button:Cancel");
        activate(cx, "space");
        assert_eq!(pressed(&view, cx), "Pressed Cancel");

        // Disabled: a click does nothing and does not focus it.
        let archive = cx.debug_bounds("btn-archive").expect("drawn");
        cx.simulate_click(archive.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(pressed(&view, cx), "Pressed Cancel");
        assert_ne!(focused(&view, cx), "button:Archive");

        // Loading: busy until the save is done; a press meanwhile does
        // nothing (it would start the wait again) and focus stays.
        tab_to(&view, cx, "button:Save changes");
        activate(cx, "enter");
        assert!(parts(&view, cx, |p| p.saving));
        assert_eq!(pressed(&view, cx), "Saving…");
        wait(cx, components::SAVE_TIME.as_millis() as u64 / 2);
        activate(cx, "enter");
        assert_eq!(focused(&view, cx), "button:Save changes");
        wait(cx, components::SAVE_TIME.as_millis() as u64 / 2 + 10);
        assert!(!parts(&view, cx, |p| p.saving));
        assert_eq!(pressed(&view, cx), "Saved");
    }

    #[gpui::test]
    fn choices_toggle_and_select_by_keyboard(cx: &mut TestAppContext) {
        use kizuna_ui_kit::choice::Check;
        let (view, cx) = open(cx, 1200.0);
        let all = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            parts(view, cx, components::Components::all_value)
        };
        assert_eq!(all(&view, cx), Check::Mixed, "one of three is on");
        tab_to(&view, cx, "check:All notifications");
        activate(cx, "space");
        assert_eq!(all(&view, cx), Check::On, "mixed turns everything on");
        activate(cx, "space");
        assert_eq!(all(&view, cx), Check::Off);
        assert_eq!(key(&view, cx, "tab"), "check:Mentions");
        activate(cx, "space");
        assert_eq!(parts(&view, cx, |p| p.kinds_on), [true, false, false]);
        assert_eq!(all(&view, cx), Check::Mixed);

        tab_to(&view, cx, "switch:Compact mode");
        activate(cx, "space");
        assert!(parts(&view, cx, |p| p.compact_on));

        // A radio group is one stop; ↑ ↓ and ← → move and select, wrapping.
        assert_eq!(key(&view, cx, "tab"), "switch:Show presence");
        assert_eq!(key(&view, cx, "tab"), "display:Comfortable");
        assert_eq!(
            walk(&view, cx, "down", 2),
            ["display:Compact", "display:Minimal"]
        );
        assert_eq!(key(&view, cx, "right"), "display:Comfortable");
        assert_eq!(key(&view, cx, "left"), "display:Minimal");
        assert_eq!(parts(&view, cx, |p| p.display_selected), 2);

        // Tabs follow focus with ← →; ↑ ↓ are not theirs.
        assert_eq!(key(&view, cx, "tab"), "tab:Messages");
        assert_eq!(key(&view, cx, "right"), "tab:Files");
        assert_eq!(key(&view, cx, "down"), "tab:Files");
        assert_eq!(parts(&view, cx, |p| p.tab_selected), 1);
        // Shift-Tab comes back to the chosen radio.
        assert_eq!(key(&view, cx, "shift-tab"), "display:Minimal");

        // The select opens its menu; the pick closes it and focus returns.
        tab_to(&view, cx, "select:Notifications");
        activate(cx, "enter");
        assert!(parts(&view, cx, |p| p.select_menu.is_open()));
        cx.simulate_keystrokes("end");
        activate(cx, "enter");
        assert_eq!(parts(&view, cx, |p| p.notify), 2);
        assert!(!parts(&view, cx, |p| p.select_menu.is_open()));
        assert_eq!(focused(&view, cx), "select:Notifications");
    }

    #[gpui::test]
    fn disabled_controls_ignore_the_pointer_and_typing(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        let before = parts(&view, cx, |p| p.presence_on);
        for selector in ["cb-locked", "sw-cellular", "field:Workspace address"] {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
            let name = focused(&view, cx);
            assert!(
                ![
                    "check:Direct messages",
                    "switch:Sync over cellular",
                    "field:Workspace address"
                ]
                .contains(&name.as_str()),
                "{selector} took focus"
            );
        }
        cx.simulate_input("typed");
        cx.run_until_parked();
        let address = view.read_with(cx, |g, cx| g.workspace.read(cx).editor().plain_text());
        assert_eq!(address, "design-team.kizuna.example");
        assert_eq!(parts(&view, cx, |p| p.presence_on), before);
    }

    #[gpui::test]
    fn a_field_shows_its_error_and_clears_it_once_fixed(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let error = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            view.read_with(cx, |g, cx| {
                g.channel.read(cx).error().map(ToString::to_string)
            })
        };
        tab_to(&view, cx, "field:Channel name");
        cx.simulate_input("Design Team");
        assert_eq!(error(&view, cx), None, "no error while typing at first");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            error(&view, cx).as_deref(),
            Some("Use lowercase letters, numbers and hyphens, like design-reviews.")
        );
        assert_eq!(view.read_with(cx, |g, _| g.created.clone()), None);
        // Once shown, the error follows the text.
        for _ in 0.."Design Team".len() {
            cx.simulate_keystrokes("backspace");
        }
        cx.run_until_parked();
        assert_eq!(
            error(&view, cx).as_deref(),
            Some("Enter a name for the channel.")
        );
        cx.simulate_input("design-team");
        cx.run_until_parked();
        assert_eq!(error(&view, cx), None);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |g, _| g.created.clone()).as_deref(),
            Some("design-team")
        );
    }

    #[gpui::test]
    fn loops_and_transitions_stand_still_under_reduce_motion(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        let shimmer =
            |cx: &mut VisualTestContext| cx.debug_bounds("skeleton-shimmer").map(|b| b.origin.x);
        let knob =
            |cx: &mut VisualTestContext| cx.debug_bounds("sw-compact-knob").expect("knob").origin.x;

        // With motion: the shimmer sweeps, the bar sweeps, the knob slides.
        let x0 = shimmer(cx).expect("shimmer drawn");
        assert!(cx.debug_bounds("progress-sweep").is_some());
        wait(cx, 300);
        assert_ne!(shimmer(cx), Some(x0), "the shimmer moves");
        tab_to(&view, cx, "switch:Compact mode");
        let off = knob(cx);
        activate(cx, "space");
        wait(cx, 30);
        let moving = knob(cx);
        assert!(
            moving > off && moving < off + px(12.0),
            "mid-slide: {moving:?}"
        );
        wait(cx, 1000);
        assert_eq!(knob(cx), off + px(12.0), "settles on");

        // Reduce motion: no shimmer or sweep, and the knob jumps.
        cx.update(|window, cx| {
            cx.set_reduce_motion(true);
            window.refresh();
        });
        cx.run_until_parked();
        assert_eq!(shimmer(cx), None, "skeletons stand still");
        assert!(cx.debug_bounds("progress-sweep").is_none());
        activate(cx, "space");
        assert_eq!(knob(cx), off, "the knob jumps straight back");
    }

    #[gpui::test]
    fn the_scrollbar_drags_jumps_and_takes_the_wheel(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let (view, cx) = open(cx, 1200.0);
        let handle = view.read_with(cx, |g, _| g.scroll.clone());
        let bounds = handle.bounds();
        let viewport = f32::from(bounds.size.height);
        let max = f32::from(handle.max_offset().y);
        let scrolled = || -f32::from(handle.offset().y);
        let (top, height) =
            kizuna_ui_kit::scroll::thumb(viewport, max, 0.0).expect("the page overflows");
        let x = bounds.right() - px(5.0);
        let on_thumb = gpui::point(x, bounds.top() + px(top + height / 2.0));

        // Drag the thumb down 100 px: the page follows.
        cx.simulate_mouse_move(on_thumb, None, Modifiers::none());
        cx.simulate_mouse_down(on_thumb, MouseButton::Left, Modifiers::none());
        let to = gpui::point(x, on_thumb.y + px(100.0));
        cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        let expected = kizuna_ui_kit::scroll::scrolled_for(viewport, max, 100.0);
        assert!(
            (scrolled() - expected).abs() < 1.0,
            "{} vs {expected}",
            scrolled()
        );

        // A press near the bottom of the track jumps (almost) to the end.
        let near_end = gpui::point(x, bounds.bottom() - px(4.0));
        cx.simulate_mouse_move(near_end, None, Modifiers::none());
        cx.simulate_mouse_down(near_end, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(near_end, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert!(scrolled() > max * 0.95, "jumped to {} of {max}", scrolled());

        // The wheel over the bar scrolls the page too.
        let before = scrolled();
        cx.simulate_event(gpui::ScrollEvent {
            position: near_end,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(300.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert!(scrolled() < before - 200.0, "{before} → {}", scrolled());
        assert_eq!(focused(&view, cx), "root", "the bar never takes focus");
    }

    #[gpui::test]
    fn tooltips_show_on_keyboard_focus_and_esc_hides_them(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        assert_eq!(cx.debug_bounds("tooltip"), None);
        tab_to(&view, cx, "overlay:new");
        let tip = cx.debug_bounds("tooltip").expect("shown on keyboard focus");
        assert_eq!(key(&view, cx, "escape"), "overlay:new", "Esc keeps focus");
        assert_eq!(cx.debug_bounds("tooltip"), None, "Esc hides it");
        assert_eq!(key(&view, cx, "tab"), "overlay:help");
        let help = cx
            .debug_bounds("tooltip")
            .expect("shown again on the next focus");
        assert!(help.center().x > tip.center().x, "under its own button");
        cx.simulate_keystrokes("tab");
        assert_eq!(cx.debug_bounds("tooltip"), None, "gone when focus leaves");
    }

    /// Presses `key` and returns what has focus afterwards.
    fn key(view: &Entity<Gallery>, cx: &mut VisualTestContext, key: &str) -> String {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        focused(view, cx)
    }

    /// Presses `key` `n` times and records focus after each press.
    fn walk(view: &Entity<Gallery>, cx: &mut VisualTestContext, k: &str, n: usize) -> Vec<String> {
        (0..n).map(|_| key(view, cx, k)).collect()
    }

    /// Enter / Space click on key-up, so send both halves.
    fn activate(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    fn system() -> String {
        format!("theme:{}", ThemePreference::System.label())
    }

    /// The platform's primary modifier (`secondary-` in bindings).
    macro_rules! primary {
        ($keys:literal) => {
            if cfg!(target_os = "macos") {
                concat!("cmd-", $keys)
            } else {
                concat!("ctrl-", $keys)
            }
        };
    }

    const SHEET_KEYS: &str = primary!("/");

    #[gpui::test]
    fn tab_walks_the_exact_focus_order_and_wraps(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let forward = [
            system().as_str(),
            "inspector",
            "section:Colours",
            "press",
            "play",
            "springs",
            "shortcuts",
            "channel:general",
            "field:Search",
            "field:Notes",
            "field:Message",
            "field:Channel name",
            "overlay:menu",
            "overlay:popover",
            "overlay:dialog",
            "overlay:sheet",
            "overlay:toast",
            "overlay:error",
            "overlay:new",
            "overlay:help",
            "overlay:target",
            // Disabled controls (Archive, the bell, Direct messages, Sync
            // over cellular, the workspace field) are skipped.
            "button:Send",
            "button:Cancel",
            "button:Skip",
            "button:Delete channel",
            "button:Reply",
            "button:Save changes",
            "icon:Search",
            "icon:Settings",
            "check:All notifications",
            "check:Mentions",
            "check:Replies",
            "check:Reactions",
            "switch:Compact mode",
            "switch:Show presence",
            "display:Comfortable",
            "tab:Messages",
            "select:Notifications",
            "status:Retry now",
            "status:Write a message",
            "status:Try again",
            "messages",
            "button:New message",
            system().as_str(),
        ]
        .map(str::to_owned);
        assert_eq!(walk(&view, cx, "tab", forward.len()), forward);
        // Shift-Tab walks the same stops backwards: no keyboard trap anywhere.
        let mut backward: Vec<String> = forward[..forward.len() - 1].to_vec();
        backward.reverse();
        assert_eq!(walk(&view, cx, "shift-tab", backward.len()), backward);
    }

    #[gpui::test]
    fn compact_windows_drop_the_index_from_the_tab_order(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 360.0);
        let order = [
            system().as_str(),
            "inspector",
            "press",
            "play",
            "springs",
            "shortcuts",
            "channel:general",
            "field:Search",
            "field:Notes",
            "field:Message",
            "field:Channel name",
            "overlay:menu",
            "overlay:popover",
            "overlay:dialog",
            "overlay:sheet",
            "overlay:toast",
            "overlay:error",
            "overlay:new",
            "overlay:help",
            "overlay:target",
            // Disabled controls (Archive, the bell, Direct messages, Sync
            // over cellular, the workspace field) are skipped.
            "button:Send",
            "button:Cancel",
            "button:Skip",
            "button:Delete channel",
            "button:Reply",
            "button:Save changes",
            "icon:Search",
            "icon:Settings",
            "check:All notifications",
            "check:Mentions",
            "check:Replies",
            "check:Reactions",
            "switch:Compact mode",
            "switch:Show presence",
            "display:Comfortable",
            "tab:Messages",
            "select:Notifications",
            "status:Retry now",
            "status:Write a message",
            "status:Try again",
            "messages",
            "button:New message",
            system().as_str(),
        ]
        .map(str::to_owned);
        assert_eq!(walk(&view, cx, "tab", order.len()), order);
    }

    #[gpui::test]
    fn arrows_home_end_and_type_ahead_move_inside_lists(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let theme_label = |p: ThemePreference| format!("theme:{}", p.label());

        // The theme switch is a radio group: arrows move *and* select, wrapping.
        assert_eq!(key(&view, cx, "tab"), system());
        assert_eq!(key(&view, cx, "right"), theme_label(ThemePreference::Light));
        assert_eq!(key(&view, cx, "right"), theme_label(ThemePreference::Dark));
        cx.update(|_, cx| assert_eq!(cx.theme().variant, Variant::Dark));
        assert_eq!(
            key(&view, cx, "end"),
            theme_label(ThemePreference::HighContrast)
        );
        cx.update(|_, cx| assert_eq!(cx.theme().variant, Variant::HighContrast));
        assert_eq!(key(&view, cx, "right"), system(), "radio groups wrap");
        assert_eq!(
            key(&view, cx, "left"),
            theme_label(ThemePreference::HighContrast)
        );
        assert_eq!(
            key(&view, cx, "down"),
            theme_label(ThemePreference::HighContrast),
            "↓ is not for rows"
        );

        // The section index: a list that stops at the ends, with type-ahead.
        assert_eq!(key(&view, cx, "tab"), "inspector");
        assert_eq!(key(&view, cx, "tab"), "section:Colours");
        assert_eq!(key(&view, cx, "up"), "section:Colours", "lists do not wrap");
        assert_eq!(
            walk(&view, cx, "down", 2),
            ["section:Contrast", "section:Type"]
        );
        assert_eq!(key(&view, cx, "end"), "section:Text, badges and boxes");
        assert_eq!(key(&view, cx, "m"), "section:Motion", "type-ahead");
        assert_eq!(key(&view, cx, "home"), "section:Colours");
        assert_eq!(
            key(&view, cx, "c"),
            "section:Contrast",
            "same letter cycles"
        );
        activate(cx, "enter"); // scrolls to Contrast; focus stays

        // Tab leaves the list (one tab stop); Shift-Tab comes back to the same item.
        assert_eq!(key(&view, cx, "tab"), "press");
        assert_eq!(key(&view, cx, "shift-tab"), "section:Contrast");
        assert_eq!(key(&view, cx, "shift-tab"), "inspector");
        // A focused radio group keeps the chosen theme as its tab stop.
        assert_eq!(
            key(&view, cx, "shift-tab"),
            theme_label(ThemePreference::HighContrast)
        );
    }

    #[gpui::test]
    fn f6_cycles_panes_and_remembers_where_focus_was(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let region = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| view.read(cx).current_region(window, cx))
        };
        assert_eq!(key(&view, cx, "f6"), system());
        assert_eq!(region(cx), Some(HEADER));
        assert_eq!(key(&view, cx, "f6"), "section:Colours");
        assert_eq!(region(cx), Some(INDEX));
        assert_eq!(key(&view, cx, "down"), "section:Contrast");
        assert_eq!(
            key(&view, cx, "f6"),
            "press",
            "first control in the content"
        );
        assert_eq!(key(&view, cx, "tab"), "play");
        assert_eq!(key(&view, cx, "f6"), system(), "wraps to the header");
        assert_eq!(
            key(&view, cx, "f6"),
            "section:Contrast",
            "back where it was"
        );
        assert_eq!(key(&view, cx, "f6"), "play", "back where it was");
        assert_eq!(key(&view, cx, "shift-f6"), "section:Contrast");

        // Compact: the index disappears with focus in it. Focus continues in the
        // content (not nowhere), and F6 skips the missing pane.
        cx.simulate_resize(size(px(360.0), px(800.0)));
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "play");
        assert_eq!(key(&view, cx, "shift-f6"), system());
        assert_eq!(key(&view, cx, "f6"), "play", "index skipped");
    }

    #[gpui::test]
    fn the_shortcut_sheet_traps_focus_and_gives_it_back(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let open = |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).sheet().is_open());
        // Focus the demo list's third channel, then open the sheet.
        cx.update(|window, cx| view.update(cx, |g, cx| g.channels.focus(2, window, cx)));
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "channel:dev-ops");

        let first = key(&view, cx, SHEET_KEYS);
        assert!(open(cx));
        assert_eq!(first, "sheet:row:Show keyboard shortcuts");
        // Tab and Shift-Tab stay inside the modal; so does F6.
        assert_eq!(key(&view, cx, "tab"), "sheet:close");
        assert_eq!(key(&view, cx, "tab"), first);
        assert_eq!(key(&view, cx, "shift-tab"), "sheet:close");
        assert_eq!(key(&view, cx, "shift-tab"), first);
        assert_eq!(key(&view, cx, "f6"), first);
        // Rows are a roving list too.
        assert_eq!(key(&view, cx, "down"), "sheet:row:Close or go back");
        // Esc closes it and focus goes back to the channel.
        assert_eq!(key(&view, cx, "escape"), "channel:dev-ops");
        assert!(!open(cx));

        // ⌘/ toggles; the Close button works by keyboard as well.
        key(&view, cx, SHEET_KEYS);
        assert_eq!(key(&view, cx, SHEET_KEYS), "channel:dev-ops");
        key(&view, cx, SHEET_KEYS);
        key(&view, cx, "tab");
        activate(cx, "enter");
        assert!(!open(cx));
        assert_eq!(focused(&view, cx), "channel:dev-ops");
    }

    #[gpui::test]
    fn every_action_is_reachable_without_a_pointer(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        // Theme: Tab to the switch, arrow to Dark.
        key(&view, cx, "tab");
        key(&view, cx, "right");
        key(&view, cx, "right");
        cx.update(|_, cx| assert_eq!(theme::preference(cx), ThemePreference::Dark));
        // Section index: Enter on an item.
        assert_eq!(key(&view, cx, "tab"), "inspector");
        key(&view, cx, "tab");
        key(&view, cx, "end");
        activate(cx, "enter");
        // Press, play, springs: Enter or Space.
        assert_eq!(key(&view, cx, "tab"), "press");
        activate(cx, "enter");
        activate(cx, "space");
        assert_eq!(key(&view, cx, "tab"), "play");
        activate(cx, "enter");
        assert_eq!(key(&view, cx, "tab"), "springs");
        activate(cx, "space");
        // Sheet button: opens the sheet; Esc closes it back onto the button.
        assert_eq!(key(&view, cx, "tab"), "shortcuts");
        activate(cx, "enter");
        cx.update(|_, cx| assert!(view.read(cx).sheet().is_open()));
        assert_eq!(key(&view, cx, "escape"), "shortcuts");
        // Channel list: type to jump, Enter to open.
        assert_eq!(key(&view, cx, "tab"), "channel:general");
        assert_eq!(key(&view, cx, "m"), "channel:music");
        activate(cx, "enter");

        cx.update(|_, cx| {
            let g = view.read(cx);
            assert_eq!(g.presses(), 2);
            assert_eq!(g.play_generation(), 1);
            assert!(g.springs_on());
            assert_eq!(g.opened_channel(), Some("music"));
        });
    }

    #[gpui::test]
    fn the_inspector_opens_by_keyboard_and_is_a_pane(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let is_open =
            |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).inspector().is_some());
        let region = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| view.read(cx).current_region(window, cx))
        };
        // ⌘⌥I opens it with focus on its first control.
        assert_eq!(key(&view, cx, primary!("alt-i")), "inspector:smaller");
        assert!(is_open(cx));
        assert_eq!(region(cx), Some(INSPECTOR));
        assert_eq!(key(&view, cx, "tab"), "inspector:bigger");
        // It is the last F6 pane, and F6 comes back to where focus was.
        assert_eq!(key(&view, cx, "f6"), system(), "wraps to the header");
        assert_eq!(key(&view, cx, "shift-f6"), "inspector:bigger");
        // Its buttons work by keyboard: Enter makes text bigger.
        activate(cx, "enter");
        cx.update(|window, cx| {
            assert!((a11y::prefs(cx).text_scale() - 1.1).abs() < 1e-4);
            assert!((f32::from(window.rem_size()) - 17.6).abs() < 1e-3);
        });
        // Without a screen-reader platform the tree stays off, and says so.
        cx.update(|_, cx| {
            let inspector = view.read(cx).inspector().unwrap().read(cx);
            assert!(inspector.tree().is_none());
        });
        // ⌘⌥I again closes it; focus continues in the content.
        assert_eq!(key(&view, cx, primary!("alt-i")), "press");
        assert!(!is_open(cx));
        // The header button toggles it too.
        assert_eq!(key(&view, cx, "f6"), system());
        assert_eq!(key(&view, cx, "tab"), "inspector");
        activate(cx, "enter");
        assert!(is_open(cx));
        assert_eq!(focused(&view, cx), "inspector:smaller");
    }

    #[gpui::test]
    fn text_size_keys_scale_text_between_90_and_130_percent(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        let size = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| (a11y::prefs(cx).text_scale(), f32::from(window.rem_size())))
        };
        assert_eq!(size(cx), (1.0, 16.0));
        for _ in 0..6 {
            key(&view, cx, primary!("="));
        }
        let (scale, rem) = size(cx);
        assert!((scale - 1.3).abs() < 1e-4, "stops at 130 %: {scale}");
        assert!((rem - 20.8).abs() < 1e-3);
        key(&view, cx, primary!("0"));
        assert_eq!(size(cx), (1.0, 16.0), "back to the system's size");
        for _ in 0..3 {
            key(&view, cx, primary!("-"));
        }
        let (scale, _) = size(cx);
        assert!((scale - 0.9).abs() < 1e-4, "stops at 90 %: {scale}");
    }

    #[gpui::test]
    fn os_settings_reduce_motion_and_raise_contrast(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, 1200.0);
        cx.update(|_, cx| {
            theme::set_preference(ThemePreference::System, cx);
            a11y::set_os_prefs(
                a11y::OsPrefs {
                    reduce_motion: true,
                    increase_contrast: true,
                    reduce_transparency: true,
                    text_scale: 1.0,
                },
                cx,
            );
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(cx.reduce_motion());
            assert_eq!(cx.theme().variant, Variant::HighContrast);
            // An explicit theme still wins over the OS.
            theme::set_preference(ThemePreference::Light, cx);
            assert_eq!(cx.theme().variant, Variant::Light);
        });
    }

    #[gpui::test]
    fn the_layout_adapts_to_the_window_size(cx: &mut TestAppContext) {
        cx.update(|cx| {
            kizuna_ui_kit::init(cx);
            crate::init(cx);
        });
        let (view, cx) = cx.add_window_view(Gallery::new);
        for (width, class) in [
            (1200.0, SizeClass::Wide),
            (800.0, SizeClass::Medium),
            (360.0, SizeClass::Compact),
        ] {
            cx.simulate_resize(size(px(width), px(700.0)));
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(view.read(cx).size_class(), class, "{width} px"));
        }
        // Every theme renders at the minimum size without panicking.
        for preference in ThemePreference::ALL {
            cx.update(|_, cx| theme::set_preference(preference, cx));
            cx.run_until_parked();
        }
    }

    // ── Virtual list (slice 1.8) ────────────────────────────────────────────

    fn history<R>(
        view: &Entity<Gallery>,
        cx: &mut VisualTestContext,
        f: impl FnOnce(&VirtualList) -> R,
    ) -> R {
        view.read_with(cx, |g, cx| f(g.history.read(cx)))
    }

    fn row_bounds(cx: &mut VisualTestContext, position: usize) -> Option<gpui::Bounds<Pixels>> {
        // Selectors are `&'static str`; a few leaked bytes per test.
        cx.debug_bounds(Box::leak(format!("row-{position}").into_boxed_str()))
    }

    /// Whether the row at `position` is drawn wholly inside the list.
    fn shows(cx: &mut VisualTestContext, position: usize) -> bool {
        let frame = cx.debug_bounds("history-frame").expect("list drawn");
        row_bounds(cx, position).is_some_and(|b| {
            b.top() >= frame.top() - px(1.0) && b.bottom() <= frame.bottom() + px(1.0)
        })
    }

    fn wheel_list(cx: &mut VisualTestContext, dy: f32) {
        let frame = cx.debug_bounds("history-frame").expect("list drawn");
        cx.simulate_event(gpui::ScrollEvent {
            position: frame.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(dy))),
            ..Default::default()
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_list_opens_at_the_newest_and_lays_out_only_what_shows(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        let newest = history::MESSAGES - 1;
        assert!(shows(cx, newest), "newest message at the bottom");
        assert_eq!(
            history(&view, cx, |l| (l.total(), l.loaded(), l.first_loaded())),
            (
                history::MESSAGES,
                history::PAGE,
                history::MESSAGES - history::PAGE
            )
        );
        let on_screen = history(&view, cx, VirtualList::rows_on_screen);
        assert!(
            (5..40).contains(&on_screen.len()),
            "a screenful, not the page: {on_screen:?}"
        );
        assert_eq!(on_screen.last(), Some(&newest));
        // Far rows were never drawn.
        assert!(row_bounds(cx, history::MESSAGES - history::PAGE).is_none());
    }

    #[gpui::test]
    fn prepending_history_keeps_what_you_read_in_place(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        // Scrolled up a little: reading, not at the bottom.
        wheel_list(cx, 300.0);
        let reading = history(&view, cx, VirtualList::rows_on_screen);
        let anchor = reading[reading.len() / 2];
        let before = row_bounds(cx, anchor).expect("drawn");
        let page = view.read_with(cx, |g, _| g.scroll.offset());

        view.update(cx, |g, cx| {
            g.history.update(cx, |l, cx| l.prepend(history::PAGE, cx))
        });
        // Known at once, before the next frame.
        assert_eq!(history(&view, cx, VirtualList::rows_on_screen), reading);
        cx.run_until_parked();
        assert_eq!(row_bounds(cx, anchor), Some(before), "no jump");
        assert_eq!(history(&view, cx, VirtualList::rows_on_screen), reading);
        assert_eq!(
            history(&view, cx, VirtualList::first_loaded),
            history::MESSAGES - 2 * history::PAGE
        );
        assert_eq!(
            view.read_with(cx, |g, _| g.scroll.offset()),
            page,
            "the page stays still"
        );
    }

    #[gpui::test]
    fn scrolling_up_loads_older_pages_without_jumping(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        let first = history(&view, cx, VirtualList::first_loaded);
        let mut loads = 0;
        for _ in 0..200 {
            let reading = history(&view, cx, VirtualList::rows_on_screen);
            let anchor = reading[0];
            let before = row_bounds(cx, anchor).expect("drawn");
            let loaded = history(&view, cx, VirtualList::loaded);
            wheel_list(cx, 400.0);
            if history(&view, cx, VirtualList::loaded) > loaded {
                loads += 1;
                // The wheel moved the view 400 px; the load moved it no
                // further.
                let after = row_bounds(cx, anchor).expect("still drawn");
                assert!(
                    (f32::from(after.top() - before.top()) - 400.0).abs() < 1.0,
                    "{before:?} → {after:?}"
                );
            }
            if loads == 2 {
                break;
            }
        }
        assert_eq!(loads, 2, "two older pages loaded");
        assert_eq!(
            history(&view, cx, VirtualList::first_loaded),
            first - 2 * history::PAGE
        );
    }

    #[gpui::test]
    fn arrows_page_keys_home_and_end_move_between_messages(cx: &mut TestAppContext) {
        let (view, cx) = open_tall(cx);
        let newest = history::MESSAGES - 1;
        tab_to(&view, cx, "messages");
        let active = |view: &Entity<Gallery>, cx: &mut VisualTestContext| {
            history(view, cx, VirtualList::active).expect("a message is active")
        };
        assert_eq!(active(&view, cx), newest, "arriving starts at the newest");

        // ↑ onto a message already in view moves nothing on screen.
        let still = row_bounds(cx, newest).expect("drawn");
        assert_eq!(key(&view, cx, "up"), "messages");
        assert_eq!(active(&view, cx), newest - 1);
        assert_eq!(row_bounds(cx, newest), Some(still), "no scroll");

        // Far enough up, the active message is always brought into view.
        for n in 2..=60 {
            key(&view, cx, "up");
            assert_eq!(active(&view, cx), newest - n);
            assert!(shows(cx, newest - n), "message {} shows", newest - n);
        }
        // ↓ onto the next message, already in view: nothing moves.
        let from = active(&view, cx);
        let still = row_bounds(cx, from + 1).expect("drawn");
        key(&view, cx, "down");
        assert_eq!(active(&view, cx), from + 1);
        assert_eq!(row_bounds(cx, from + 1), Some(still), "no scroll");
        key(&view, cx, "up");
        // Page Up moves a screenful, less one row kept for context.
        let screen = history(&view, cx, VirtualList::rows_on_screen).len();
        let from = active(&view, cx);
        key(&view, cx, "pageup");
        let paged = active(&view, cx);
        assert_eq!(paged, from - (screen - 1));
        assert!(shows(cx, paged));
        // (The screenful is measured each time: rows cut off at an edge
        // don't count.)
        let screen = history(&view, cx, VirtualList::rows_on_screen).len();
        key(&view, cx, "pagedown");
        let paged_down = active(&view, cx);
        assert_eq!(paged_down, paged + (screen - 1));
        assert!(shows(cx, paged_down));
        key(&view, cx, "down");
        assert_eq!(active(&view, cx), paged_down + 1);
        assert!(shows(cx, paged_down + 1));

        // End: the newest, back at the bottom.
        key(&view, cx, "end");
        assert_eq!(active(&view, cx), newest);
        assert!(shows(cx, newest));
        assert!(history(&view, cx, VirtualList::is_at_bottom));
        key(&view, cx, "down");
        assert_eq!(active(&view, cx), newest, "stops at the end");

        // Home: the oldest loaded; nearing it loads the page before, and
        // the active message stays the same message.
        let oldest = history(&view, cx, VirtualList::first_loaded);
        key(&view, cx, "home");
        assert_eq!(active(&view, cx), oldest);
        assert!(shows(cx, oldest));
        assert!(
            history(&view, cx, VirtualList::first_loaded) < oldest,
            "older page loaded"
        );
        assert!(shows(cx, oldest), "and it did not move");
        // Far from the newest: Tab reaches "Jump to present", then leaves.
        assert!(cx.debug_bounds("jump-to-latest").is_some());
        assert_eq!(key(&view, cx, "tab"), "jump");
        assert_eq!(key(&view, cx, "tab"), "button:New message");
    }

    #[gpui::test]
    fn an_arriving_message_fades_in_and_rises_but_a_sent_one_is_there_at_once(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = open_tall(cx);
        let newest = history::MESSAGES - 1;
        let row = |cx: &mut VisualTestContext, position: usize| {
            row_bounds(cx, position).expect("row drawn")
        };
        // Someone else's: 4 px low at first, then in its place.
        view.update(cx, |g, cx| g.history.update(cx, |l, cx| l.arrive(1, cx)));
        cx.run_until_parked();
        let first = row(cx, newest + 1);
        wait(cx, 300);
        let settled = row(cx, newest + 1);
        assert_eq!(first.size, settled.size);
        let rise = first.origin.y - settled.origin.y;
        assert!((rise - px(4.0)).abs() < px(0.5), "rose {rise:?}");
        // Yours: in its place from the first frame.
        view.update(cx, |g, cx| g.history.update(cx, |l, cx| l.push(1, cx)));
        cx.run_until_parked();
        let first = row(cx, newest + 2);
        wait(cx, 300);
        assert_eq!(first, row(cx, newest + 2));
    }

    #[gpui::test]
    fn new_messages_follow_at_the_bottom_and_wait_on_a_pill_when_scrolled_up(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = open_tall(cx);
        let newest = history::MESSAGES - 1;
        let push = |view: &Entity<Gallery>, cx: &mut VisualTestContext, n: usize| {
            view.update(cx, |g, cx| g.history.update(cx, |l, cx| l.push(n, cx)));
            cx.run_until_parked();
        };
        // At the bottom: the new message comes into view.
        push(&view, cx, 1);
        assert!(shows(cx, newest + 1));
        assert_eq!(history(&view, cx, VirtualList::unseen), 0);
        assert!(cx.debug_bounds("jump-to-latest").is_none());

        // Scrolled up: what you read stays; the pill counts what arrived.
        wheel_list(cx, 600.0);
        let reading = history(&view, cx, VirtualList::rows_on_screen);
        push(&view, cx, 2);
        assert_eq!(history(&view, cx, VirtualList::rows_on_screen), reading);
        assert_eq!(history(&view, cx, VirtualList::unseen), 2);
        wait(cx, 600);
        let pill = cx.debug_bounds("jump-to-latest").expect("pill shows");
        assert!(!shows(cx, newest + 3));

        // The pill jumps back down, and new messages follow again.
        let target = pill.center();
        cx.simulate_mouse_down(target, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(target, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(shows(cx, newest + 3));
        assert_eq!(history(&view, cx, VirtualList::unseen), 0);
        assert!(cx.debug_bounds("jump-to-latest").is_none());
        assert_eq!(focused(&view, cx), "messages", "focus lands in the list");
        push(&view, cx, 1);
        assert!(shows(cx, newest + 4));
    }

    #[gpui::test]
    fn the_wheel_over_the_list_never_scrolls_the_page(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0);
        // Bring the list into the 800-px window.
        cx.update(|window, cx| {
            view.update(cx, |g, _| {
                g.scroll.scroll_to_item(13);
            });
            window.refresh();
        });
        cx.run_until_parked();
        let page = view.read_with(cx, |g, _| g.scroll.offset());
        let reading = history(&view, cx, VirtualList::rows_on_screen);
        wheel_list(cx, 300.0);
        assert_eq!(view.read_with(cx, |g, _| g.scroll.offset()), page);
        assert_ne!(
            history(&view, cx, VirtualList::rows_on_screen),
            reading,
            "the list scrolled"
        );
    }
}
