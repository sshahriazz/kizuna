//! The colour pairs each registered component draws, declared by hand (T2).
//!
//! **Why declared.** A headless test window has no text system (GPUI's `NoopTextSystem`
//! shapes no glyphs), so the colour text is drawn in never reaches the frame. Fills and edges
//! do: `Window::painted_quads` lists every quad with its colour. So the contrast test
//! (`tests/contrast.rs`) checks both halves:
//!
//! - every pair declared here is one the tokens promise (it is in
//!   `docs/design/contrast-report.txt` for that identity and theme) and measures at least its
//!   minimum from the live theme's colours; and
//! - every fill and edge the preview actually paints is a surface or a shape declared here, so
//!   a component can't draw on a surface its text pairs don't cover.
//!
//! Backgrounds are token stacks written top first, `a@b` (`a` laid over `b`), as the report
//! writes them; edges and shapes are measured against what they sit on. A colour a person
//! chose (a role's dot) has no token: a preview's sample is written as it is drawn,
//! `#rrggbb`, and only in decorative pairs, which promise no minimum (the kit rings such a
//! part when it would not show, and its name always follows it). A component joins
//! with one entry; `tests/contrast.rs` fails while a registered component has none, so none
//! slips through.
//!
//! **Where they live.** Here, in the Gallery's tests, for now (lead, 2026-12-10): putting them
//! on the kit's `Component` trait would touch `registry.rs` while other components are being
//! added to it. They can move onto `Component` (a `CONTRAST` constant beside its preview) later.

use kizuna_ui_kit::contrast::Kind;

/// A foreground on a background.
#[derive(Debug, Clone, Copy)]
pub struct Pair {
    pub fg: &'static str,
    pub bg: &'static str,
    /// `None`: a decorative shape or edge, which has no minimum (docs/04 §2.3: edges of raised
    /// things at rest, where the fill marks the control; the subtle disabled edge).
    pub kind: Option<Kind>,
    /// Drawn see-through as well as whole (the typing dots' wave): any mix of `fg` over `bg`
    /// is allowed to be painted.
    pub faded: bool,
    /// Where the frame shows the shape, when that is not `bg`: it is painted over this stack
    /// but seen against `bg` beside it, so it is matched there and measured on `bg`. GPUI
    /// paints a border after the element's fill and children, and the frame reads what lies
    /// under the middle of each strip of it: a focused control's edge lies over its own fill
    /// there, yet the eye sees it against the focus ring's `bg-app` halo, which the frame
    /// doesn't list ([`ring_edge`]); a tab's bar lies over the rule along its foot, yet is
    /// seen against the tab beside it.
    pub over: Option<&'static str>,
}

/// Text in `fg` on `bg`.
const fn text(fg: &'static str, bg: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: Some(Kind::Text),
        faded: false,
        over: None,
    }
}

/// A UI part (an edge, the focus ring, a shape) in `fg` on `bg`.
const fn ui(fg: &'static str, bg: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: Some(Kind::Ui),
        faded: false,
        over: None,
    }
}

/// A decorative shape or edge in `fg` on `bg`: allowed to be drawn, with no minimum.
const fn decor(fg: &'static str, bg: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: None,
        faded: false,
        over: None,
    }
}

/// A decorative shape in `fg` on `bg` drawn at any opacity (the typing dots): every mix of the
/// two is allowed to be drawn, with no minimum.
const fn faded(fg: &'static str, bg: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: None,
        faded: true,
        over: None,
    }
}

/// A surface drawn with nothing on it (a pane's fill around empty content): allowed to be
/// drawn, with no pair to check.
const fn surface(bg: &'static str) -> Pair {
    Pair {
        fg: bg,
        bg,
        kind: None,
        faded: false,
        over: None,
    }
}

/// A UI part in `fg`, seen against `bg` beside it but painted over `under` (see
/// [`Pair::over`]): measured on `bg`, matched where the frame shows it.
const fn ui_over(fg: &'static str, bg: &'static str, under: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: Some(Kind::Ui),
        faded: false,
        over: Some(under),
    }
}

/// The edge of a control filled with `fill`, with keyboard focus: a bordered control's edge
/// turns `focus-ring` with the ring (docs/04 §10.2). The ring is drawn inside the control as
/// inset shadows, a `line-focus` line over a `line-halo` halo in `bg-app` (§4.1), and the edge
/// is painted over them, so it widens the ring's line, with the halo between it and `fill`.
/// The frame lists no shadows, so it shows the edge over `fill`; it is measured as the ring
/// is, `focus-ring` on the `bg-app` halo (on the surface outside, each component declares the
/// ring on its own surface).
const fn ring_edge(fill: &'static str) -> Pair {
    ui_over("focus-ring", PAGE, fill)
}

/// Foregrounds exempt from a minimum (docs/04 §2.3): disabled controls only.
pub const EXEMPT: [&str; 1] = ["text-disabled"];

/// The page a preview sits on (the Gallery's main pane).
pub const PAGE: &str = "bg-app";

mod choices;
mod composer;
mod controls;
mod editor_overlays;
mod emoji;
mod join;
mod lists;
mod media;
mod menus;
mod messages;
mod overlays;
mod people;
mod status;
mod tables;
mod text_entry;

/// Every registered component's pairs, by its registry name (a family with many components
/// keeps its own in a file beside this one; [`declared`] reads them all).
pub const DECLARED: &[(&str, &[Pair])] = &[
    (
        "Text editor",
        &[
            // The captions above the fields, on the page.
            text("text-muted", PAGE),
            // A field: its text, placeholder, list markers and links on the sunken fill.
            text("text-primary", "bg-sunken"),
            text("text-muted", "bg-sunken"),
            text("text-secondary", "bg-sunken"),
            text("accent-text", "bg-sunken"),
            text("text-disabled", "bg-sunken"),
            // A mention, inline code and a code block in the rich field.
            text("mention-pill-text", "mention-pill-bg"),
            text("code-inline-text", "code-inline-bg"),
            text("code-text", "code-bg"),
            // The field's edge, and its error edge, against the page and the field's own fill.
            ui("border-control", PAGE),
            ui("border-control", "bg-sunken"),
            ui("danger-solid", PAGE),
            ui("danger-solid", "bg-sunken"),
            // A disabled field's edge (on the page and seen from inside, on its fill), and a
            // quote's bar on the field.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sunken"),
            decor("border-strong", "bg-sunken"),
        ],
    ),
    (
        "Pane",
        &[
            // The rail, the sidebar and the main pane around empty content.
            surface("bg-rail"),
            surface("bg-sidebar"),
            surface(PAGE),
            // The panes' edges.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sidebar"),
            decor("border-subtle", "bg-rail"),
        ],
    ),
    (
        "Splitter",
        &[
            surface("bg-sidebar"),
            surface(PAGE),
            // The line at rest.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sidebar"),
            // The line while it has focus or is dragged.
            ui("focus-ring", PAGE),
            ui("focus-ring", "bg-sidebar"),
        ],
    ),
    (
        "Pane header",
        &[
            // The title, its count and the topic.
            text("text-primary", PAGE),
            text("text-muted", PAGE),
            // The line under it and the topic's divider.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Workspace head",
        &[
            // The workspace's name and the chevron after it.
            text("text-primary", PAGE),
            ui("text-muted", PAGE),
            // The line under it.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Scrollbar",
        &[
            // The scrolled lines.
            text("text-secondary", PAGE),
            // The thumb at rest (decorative: the content scrolls by wheel and keys; the hovered
            // thumb is the one to grab) and hovered.
            decor("border-strong", PAGE),
            ui("text-muted", PAGE),
            // The scroll area's edge.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Scroll area",
        &[
            // A log in a well: its lines, and a line that fits.
            text("text-primary", "bg-sunken"),
            text("text-secondary", "bg-sunken"),
            // The thumb on the well, at rest (decorative, docs/04 §9.5) and hovered.
            decor("border-strong", "bg-sunken"),
            ui("text-muted", "bg-sunken"),
            // The wells' edges, on the page and seen from inside.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sunken"),
        ],
    ),
    (
        "Kizuna mark",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // The mark (a graphic, docs/04 §8.1) on the launch screen's bg-app and on the other
            // surfaces accent-solid is checked on; each plate is that surface's fill.
            ui("accent-solid", PAGE),
            ui("accent-solid", "bg-sidebar"),
            ui("accent-solid", "bg-raised"),
            ui("accent-solid", "bg-rail"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Identity sample",
        &[
            // The crop's panes: the main pane is the page's own surface.
            surface("bg-rail"),
            surface("bg-sidebar"),
            // The sidebar's open row.
            decor("bg-selected", "bg-sidebar"),
            // The message: a name and a line beside the avatar.
            text("text-primary", PAGE),
            text("text-secondary", PAGE),
            ui("accent-solid", PAGE),
            // The primary button's label.
            text("text-on-accent", "accent-solid"),
            // The crop's edge, round its three panes.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-rail"),
            decor("border-subtle", "bg-sidebar"),
        ],
    ),
    (
        "Virtual list",
        &[
            // A row's title and its detail.
            text("text-primary", PAGE),
            text("text-secondary", PAGE),
            // Its scrollbar's thumb, at rest and hovered.
            decor("border-strong", PAGE),
            ui("text-muted", PAGE),
            // The list's edge.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Card",
        &[
            // A card's title, excerpt and meta line, at rest and pressed.
            text("text-primary", "bg-raised"),
            text("text-secondary", "bg-raised"),
            text("text-muted", "bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            text("text-secondary", "bg-pressed@bg-raised"),
            text("text-muted", "bg-pressed@bg-raised"),
            // A chosen choice card, at rest and pressed (a title and a description only).
            text("text-primary", "accent-subtle"),
            text("text-secondary", "accent-subtle"),
            text("text-primary", "bg-pressed@accent-subtle"),
            text("text-secondary", "bg-pressed@accent-subtle"),
            // A disabled card's content.
            text("text-disabled", "bg-raised"),
            // The ring of keyboard focus, inside the card.
            ui("focus-ring", "bg-raised"),
            // The chosen edge tells the choice apart, on the page and on the card's own fill.
            ui("accent-solid", PAGE),
            ui("accent-solid", "accent-subtle"),
            // The edge at rest (border-strong in high contrast), hovered, and disabled, on the
            // page and seen from inside (disabled is the header's rule's pair below).
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
            decor("border-edge", "bg-raised"),
            decor("border-strong", "bg-raised"),
            // The header's rule.
            decor("border-subtle", "bg-raised"),
        ],
    ),
    (
        "Panel and well",
        &[
            // A panel's rows.
            text("text-primary", "bg-raised"),
            text("text-secondary", "bg-raised"),
            // A well's lines.
            text("text-primary", "bg-sunken"),
            text("text-secondary", "bg-sunken"),
            // The panel's edge (border-strong in high contrast) and the well's, on the page and
            // seen from inside.
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
            decor("border-edge", "bg-raised"),
            decor("border-strong", "bg-raised"),
            decor("border-subtle", "bg-sunken"),
        ],
    ),
    (
        "Divider",
        &[
            // The rules, plain and strong.
            decor("border-subtle", PAGE),
            decor("border-strong", PAGE),
            // The words either side of the rule down a row.
            text("text-secondary", PAGE),
            // A label on its chip, or at the start with no chip; plain and strong.
            text("text-muted", "bg-raised"),
            text("text-primary", "bg-raised"),
            text("text-muted", PAGE),
            text("text-primary", PAGE),
            // The chip's edge (border-strong in high contrast), on the page and seen from
            // inside.
            decor("border-edge", PAGE),
            decor("border-edge", "bg-raised"),
            decor("border-strong", "bg-raised"),
        ],
    ),
    (
        "Overlay stack",
        &[
            // The triggers: press specimens at rest on the page, their edge seen from inside.
            text("text-secondary", "bg-raised"),
            decor("border-edge", PAGE),
            decor("border-edge", "bg-raised"),
            // The open overlay: its panel, its label and its plates.
            text("text-primary", "bg-overlay"),
            decor("border-edge", "bg-overlay"),
            // A plate shown disabled (the press core's subtle edge).
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Text",
        &[
            // Strong, secondary, muted, caption, mono, meta and the names.
            text("text-primary", PAGE),
            text("text-secondary", PAGE),
            text("text-muted", PAGE),
            // Toned text: neutral is text-secondary, accent and every status its -text.
            text("accent-text", PAGE),
            text("success-text", PAGE),
            text("warning-text", PAGE),
            text("danger-text", PAGE),
            text("info-text", PAGE),
            // The frame round the narrow column.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Heading",
        &[
            // The titles, the page title's intro and the headline's.
            text("text-primary", PAGE),
            text("text-muted", PAGE),
            text("text-secondary", PAGE),
            // The dividers between the samples.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Section",
        &[
            // The headings, the line about a section, its text; the group label and its rows.
            text("text-primary", PAGE),
            text("text-secondary", PAGE),
            text("text-muted", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Page body",
        &[
            // The page titles, intros, headings and text.
            text("text-primary", PAGE),
            text("text-secondary", PAGE),
            text("text-muted", PAGE),
            // The onboarding screen's own bg-app.
            surface(PAGE),
            // The frames standing for panes.
            decor("border-subtle", PAGE),
            // The page's thumb when it overflows its frame, at rest and hovered.
            decor("border-strong", PAGE),
            ui("text-muted", PAGE),
        ],
    ),
];

/// Every declared component with its pairs: [`DECLARED`], then each family's file.
pub fn declared() -> impl Iterator<Item = &'static (&'static str, &'static [Pair])> {
    DECLARED
        .iter()
        .chain(controls::PAIRS)
        .chain(choices::PAIRS)
        .chain(text_entry::PAIRS)
        .chain(editor_overlays::PAIRS)
        .chain(menus::PAIRS)
        .chain(lists::PAIRS)
        .chain(people::PAIRS)
        .chain(status::PAIRS)
        .chain(tables::PAIRS)
        .chain(overlays::PAIRS)
        .chain(media::PAIRS)
        .chain(emoji::PAIRS)
        .chain(messages::PAIRS)
        .chain(composer::PAIRS)
}

/// The pairs `component` declares.
pub fn of(component: &str) -> Option<&'static [Pair]> {
    declared()
        .find(|(name, _)| *name == component)
        .map(|(_, pairs)| *pairs)
}
