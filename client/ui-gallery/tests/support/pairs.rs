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
//! writes them; edges and shapes are measured against what they sit on. A component joins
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
}

/// Text in `fg` on `bg`.
const fn text(fg: &'static str, bg: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: Some(Kind::Text),
    }
}

/// A UI part (an edge, the focus ring, a shape) in `fg` on `bg`.
const fn ui(fg: &'static str, bg: &'static str) -> Pair {
    Pair {
        fg,
        bg,
        kind: Some(Kind::Ui),
    }
}

/// A decorative shape or edge in `fg` on `bg`: allowed to be drawn, with no minimum.
const fn decor(fg: &'static str, bg: &'static str) -> Pair {
    Pair { fg, bg, kind: None }
}

/// A surface drawn with nothing on it (a pane's fill around empty content): allowed to be
/// drawn, with no pair to check.
const fn surface(bg: &'static str) -> Pair {
    Pair {
        fg: bg,
        bg,
        kind: None,
    }
}

/// Foregrounds exempt from a minimum (docs/04 §2.3): disabled controls only.
pub const EXEMPT: [&str; 1] = ["text-disabled"];

/// The page a preview sits on (the Gallery's main pane).
pub const PAGE: &str = "bg-app";

mod choices;
mod join;
mod lists;
mod menus;
mod overlays;
mod people;
mod text_entry;

/// Every registered component's pairs, by its registry name (a family with many components
/// keeps its own in a file beside this one; [`declared`] reads them all).
pub const DECLARED: &[(&str, &[Pair])] = &[
    (
        "Press specimen",
        &[
            // The size captions, on the page.
            text("text-muted", PAGE),
            // The plate at rest and busy; disabled keeps the fill.
            text("text-secondary", "bg-raised"),
            text("text-disabled", "bg-raised"),
            // Hover and pressed lay their state layer over the plate.
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            // Selected, on and mixed.
            text("text-primary", "bg-selected"),
            // The ring of keyboard focus.
            ui("focus-ring", PAGE),
            // The plate's edge at rest, and disabled.
            decor("border-edge", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Icon",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Icons are UI graphics (docs/04 §8.3): every colour drawn on the page, and the
            // two on solid fills (disabled is exempt).
            ui("text-primary", PAGE),
            ui("text-secondary", PAGE),
            ui("text-muted", PAGE),
            ui("accent-text", PAGE),
            ui("success-text", PAGE),
            ui("warning-text", PAGE),
            ui("danger-text", PAGE),
            ui("info-text", PAGE),
            ui("text-disabled", PAGE),
            ui("text-on-accent", "accent-solid"),
            ui("text-on-danger", "danger-solid"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Icon moment",
        &[
            // The icons at rest, the copied check, and the reduced tint toward accent-text.
            ui("text-secondary", PAGE),
            ui("success-text", PAGE),
            ui("accent-text", PAGE),
            // The plates that play them: press specimens at rest on the page.
            text("text-secondary", "bg-raised"),
            decor("border-edge", PAGE),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Button",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Primary and danger at rest, and under the pointer or pressed (their -hover fill).
            text("text-on-accent", "accent-solid"),
            text("text-on-accent", "accent-solid-hover"),
            text("text-on-danger", "danger-solid"),
            text("text-on-danger", "danger-solid-hover"),
            // Secondary at rest, hovered and pressed (joined buttons are secondary).
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            // Soft at rest, hovered (bg-pressed where its bg-control was) and pressed.
            text("text-primary", "bg-control@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            text("text-primary", "bg-hover@bg-pressed@bg-app"),
            // Ghost at rest and hovered (pressed is soft's hover stack).
            text("text-secondary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            // A toggle that is on.
            text("accent-text", "bg-selected"),
            // Disabled: primary and danger on bg-control, secondary on its own fill, the rest
            // on the page.
            text("text-disabled", "bg-control@bg-app"),
            text("text-disabled", "bg-raised"),
            text("text-disabled", PAGE),
            // The filled buttons' edges, at rest and under the pointer, and the focus ring's
            // edge on a bordered button.
            ui("accent-solid", PAGE),
            ui("danger-solid", PAGE),
            ui("focus-ring", PAGE),
            decor("accent-solid-hover", PAGE),
            decor("danger-solid-hover", PAGE),
            // Secondary's edge, and every disabled edge.
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Icon button",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // At rest, hovered and pressed (icons are held to the text minimum here).
            text("text-secondary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            // A toggle that is on, and the copied check.
            text("accent-text", "bg-selected"),
            text("success-text", PAGE),
            // The send button, and with nothing to send.
            text("text-on-accent", "accent-solid"),
            ui("accent-solid", PAGE),
            text("text-disabled", "bg-control@bg-app"),
            decor("border-subtle", PAGE),
            // Disabled on the page.
            text("text-disabled", PAGE),
        ],
    ),
    (
        "Link",
        &[
            // The captions, and the sentence a link sits in.
            text("text-muted", PAGE),
            text("text-primary", PAGE),
            // Accent links at rest and pressed (bg-pressed behind the text); a plain link in
            // secondary text.
            text("accent-text", PAGE),
            text("accent-text", "bg-pressed@bg-app"),
            text("text-secondary", PAGE),
            text("text-disabled", PAGE),
            // The ring in the focus gutter.
            ui("focus-ring", PAGE),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Toolbar",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Tools at rest, hovered, pressed and disabled on the toolbar's raised fill.
            text("text-muted", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            text("text-disabled", "bg-raised"),
            // The ring of the tool with keyboard focus.
            ui("focus-ring", "bg-raised"),
            // The toolbar's edge, and the preview's frame.
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Action bar",
        &[
            // The captions and the note, on the page.
            text("text-muted", PAGE),
            // Its buttons: secondary, primary and danger.
            text("text-primary", "bg-raised"),
            text("text-on-accent", "accent-solid"),
            text("text-on-danger", "danger-solid"),
            ui("accent-solid", PAGE),
            ui("danger-solid", PAGE),
            decor("border-strong", PAGE),
            // The rule above it.
            decor("border-subtle", PAGE),
        ],
    ),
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
            // A disabled field's edge, and a quote's bar on the field.
            decor("border-subtle", PAGE),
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
            // The wells' edges.
            decor("border-subtle", PAGE),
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
            // The chosen edge tells the choice apart.
            ui("accent-solid", PAGE),
            // The edge at rest (border-strong in high contrast), hovered, and disabled.
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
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
            // The panel's edge (border-strong in high contrast) and the well's.
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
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
            // The chip's edge (border-strong in high contrast).
            decor("border-edge", PAGE),
        ],
    ),
    (
        "Overlay stack",
        &[
            // The triggers: press specimens at rest on the page.
            text("text-secondary", "bg-raised"),
            decor("border-edge", PAGE),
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
        .chain(choices::PAIRS)
        .chain(text_entry::PAIRS)
        .chain(menus::PAIRS)
        .chain(lists::PAIRS)
        .chain(people::PAIRS)
        .chain(overlays::PAIRS)
}

/// The pairs `component` declares.
pub fn of(component: &str) -> Option<&'static [Pair]> {
    declared()
        .find(|(name, _)| *name == component)
        .map(|(_, pairs)| *pairs)
}
