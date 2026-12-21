//! The pairs status and feedback components draw (docs/04 §9.8, K19): banners and the
//! connection banner, toned panels, live lines, progress bars, skeletons, spinners, empty
//! states, errors and the screen-state frame. Kept apart from the other components' to keep
//! each file short.

use super::{PAGE, Pair, decor, text, ui};

/// A banner on each fill: the message (`text-primary`), the icon (the tone's `-text`; neutral
/// `text-secondary` on `bg-sunken`, accent `accent-text` on `accent-subtle`), the rule along its
/// foot on its own fill (the tone's `-border`, decorative), a Small soft action (`bg-control`
/// on the fill, `text-primary`) and its ring; the captions and the preview's frame.
const BANNER: [Pair; 29] = [
    text("text-muted", PAGE),
    text("text-primary", "bg-sunken"),
    ui("text-secondary", "bg-sunken"),
    decor("border-subtle", "bg-sunken"),
    decor("border-subtle", PAGE),
    text("text-primary", "accent-subtle"),
    ui("accent-text", "accent-subtle"),
    decor("accent-border", "accent-subtle"),
    text("text-primary", "bg-control@accent-subtle"),
    text("text-primary", "bg-pressed@accent-subtle"),
    ui("focus-ring", "accent-subtle"),
    text("text-primary", "info-bg"),
    ui("info-text", "info-bg"),
    decor("info-border", "info-bg"),
    text("text-primary", "success-bg"),
    ui("success-text", "success-bg"),
    decor("success-border", "success-bg"),
    text("text-primary", "warning-bg"),
    ui("warning-text", "warning-bg"),
    decor("warning-border", "warning-bg"),
    text("text-primary", "bg-control@warning-bg"),
    ui("focus-ring", "warning-bg"),
    text("text-primary", "danger-bg"),
    ui("danger-text", "danger-bg"),
    decor("danger-border", "danger-bg"),
    text("text-primary", "bg-control@danger-bg"),
    ui("focus-ring", "danger-bg"),
    // Hovered and pressed, the soft action keeps `bg-pressed` on the fill (on tone).
    text("text-primary", "bg-pressed@warning-bg"),
    text("text-primary", "bg-pressed@danger-bg"),
];

/// A toned panel: its `-solid` fill showing as the left bar (a UI part), its `-border` edge
/// (decorative) on the page and seen from inside, on its `-bg` and, at the bar, over the bar;
/// its body on the tone's `-bg` with the icon and text; Small soft actions and their ring.
/// Neutral: a `text-muted` bar, a `border-subtle` edge, `bg-sunken`, a `text-secondary` icon;
/// accent: `accent-solid`, `accent-border`, `accent-subtle`, `accent-text`.
const TONED_PANEL: [Pair; 43] = [
    text("text-muted", PAGE),
    ui("text-muted", PAGE),
    decor("border-subtle", PAGE),
    decor("border-subtle", "bg-sunken"),
    decor("border-subtle", "text-muted"),
    text("text-primary", "bg-sunken"),
    ui("text-secondary", "bg-sunken"),
    ui("accent-solid", PAGE),
    decor("accent-border", PAGE),
    decor("accent-border", "accent-subtle"),
    decor("accent-border", "accent-solid"),
    text("text-primary", "accent-subtle"),
    ui("accent-text", "accent-subtle"),
    ui("info-solid", PAGE),
    decor("info-border", PAGE),
    decor("info-border", "info-bg"),
    decor("info-border", "info-solid"),
    text("text-primary", "info-bg"),
    ui("info-text", "info-bg"),
    ui("success-solid", PAGE),
    decor("success-border", PAGE),
    decor("success-border", "success-bg"),
    decor("success-border", "success-solid"),
    text("text-primary", "success-bg"),
    ui("success-text", "success-bg"),
    ui("warning-solid", PAGE),
    decor("warning-border", PAGE),
    decor("warning-border", "warning-bg"),
    decor("warning-border", "warning-solid"),
    text("text-primary", "warning-bg"),
    ui("warning-text", "warning-bg"),
    text("text-primary", "bg-control@warning-bg"),
    text("text-primary", "bg-pressed@warning-bg"),
    ui("focus-ring", "warning-bg"),
    ui("danger-solid", PAGE),
    decor("danger-border", PAGE),
    decor("danger-border", "danger-bg"),
    decor("danger-border", "danger-solid"),
    text("text-primary", "danger-bg"),
    ui("danger-text", "danger-bg"),
    text("text-primary", "bg-control@danger-bg"),
    text("text-primary", "bg-pressed@danger-bg"),
    ui("focus-ring", "danger-bg"),
];

/// Live lines in their status's `-text` on the page, icons and words; the preview's frame.
const LIVE_LINE: [Pair; 4] = [
    text("success-text", PAGE),
    text("danger-text", PAGE),
    text("info-text", PAGE),
    decor("border-subtle", PAGE),
];

/// Progress bars: the `bg-control` track (decorative: the fill marks the value), the fill in
/// `accent-solid` or `danger-text` on it (UI parts), the value and the captions; the
/// preview's frame.
const PROGRESS_BAR: [Pair; 5] = [
    text("text-muted", PAGE),
    decor("bg-control", PAGE),
    ui("accent-solid", "bg-control@bg-app"),
    ui("danger-text", "bg-control@bg-app"),
    decor("border-subtle", PAGE),
];

/// A stat tile's label and value on its raised block, the block's edge (on the page and seen
/// from inside); the captions.
const STAT_TILE: [Pair; 8] = [
    text("text-muted", PAGE),
    text("text-muted", "bg-raised"),
    text("text-primary", "bg-raised"),
    decor("border-edge", PAGE),
    decor("border-strong", PAGE),
    decor("border-subtle", PAGE),
    decor("border-edge", "bg-raised"),
    decor("border-strong", "bg-raised"),
];

/// A bar chart's labels and numbers, its bars (graphics: 3:1) and its baseline; the caption.
const BAR_CHART: [Pair; 4] = [
    text("text-muted", PAGE),
    text("text-secondary", PAGE),
    ui("accent-solid", PAGE),
    decor("border-subtle", PAGE),
];

/// Skeleton blocks (SVG, `bg-control`, decorative) in the preview's frame; the captions.
const SKELETON: [Pair; 3] = [
    text("text-muted", PAGE),
    decor("bg-control", PAGE),
    decor("border-subtle", PAGE),
];

/// Spinners and their labels in `text-muted`, or the text colour where they sit
/// (`text-secondary` in the preview); the preview's frame; the captions.
const SPINNER: [Pair; 5] = [
    text("text-muted", PAGE),
    ui("text-muted", PAGE),
    text("text-secondary", PAGE),
    ui("text-secondary", PAGE),
    decor("border-subtle", PAGE),
];

/// Empty states: the icon (`text-muted`), the headline, the sentence; the primary action and
/// the ghost one beside it (the primary's edge is its own fill), and the ring; the inline line;
/// the preview's frame; the captions.
const EMPTY_STATE: [Pair; 10] = [
    text("text-muted", PAGE),
    ui("text-muted", PAGE),
    text("text-primary", PAGE),
    text("text-secondary", PAGE),
    text("text-on-accent", "accent-solid"),
    text("text-on-accent", "accent-solid-hover"),
    decor("accent-solid", "accent-solid"),
    ui("focus-ring", PAGE),
    decor("border-subtle", PAGE),
    text("text-primary", "bg-hover@bg-app"),
];

/// Inline errors: the line (`danger-text`, icon and words) and the Small soft "Try again" on
/// the page, hovered and pressed, and its ring; the preview's frame; the captions.
const INLINE_ERROR: [Pair; 8] = [
    text("text-muted", PAGE),
    text("danger-text", PAGE),
    text("text-primary", "bg-control@bg-app"),
    text("text-primary", "bg-pressed@bg-app"),
    text("text-primary", "bg-hover@bg-pressed@bg-app"),
    ui("focus-ring", "bg-control@bg-app"),
    ui("focus-ring", PAGE),
    decor("border-subtle", PAGE),
];

/// Screen errors: the icon (`alert-circle` or `lock`, `text-muted`), the headline and the
/// sentence; "Try again" (primary, its edge its own fill) and its ring; the "Details" row
/// (`text-secondary`, its chevron, `text-primary` on its hover layer) and the well it opens
/// (the ID in `code` on `bg-sunken`); the preview's frame; the captions.
const SCREEN_ERROR: [Pair; 12] = [
    text("text-muted", PAGE),
    ui("text-muted", PAGE),
    text("text-primary", PAGE),
    text("text-secondary", PAGE),
    ui("text-secondary", PAGE),
    text("text-on-accent", "accent-solid"),
    decor("accent-solid", "accent-solid"),
    text("text-primary", "bg-hover@bg-app"),
    text("text-primary", "bg-pressed@bg-app"),
    ui("focus-ring", PAGE),
    text("text-primary", "bg-sunken"),
    decor("border-subtle", PAGE),
];

/// The screen-state frame: each state's content (text on the page), its empty state and
/// errors (icon, headline, sentence), the skeleton, and the connection banner over the cache
/// (offline and reconnecting, its rule on its fill); the frames; the captions.
const SCREEN_FRAME: [Pair; 9] = [
    text("text-muted", PAGE),
    ui("text-muted", PAGE),
    text("text-primary", PAGE),
    text("text-secondary", PAGE),
    decor("bg-control", PAGE),
    text("text-primary", "warning-bg"),
    ui("warning-text", "warning-bg"),
    decor("warning-border", "warning-bg"),
    decor("border-subtle", PAGE),
];

/// The connection banner: its warning fill, message and icon, its rule on that fill;
/// "Reconnect now" (Small soft, on tone) and its ring; the content under it; the frames; the
/// captions.
const CONNECTION_BANNER: [Pair; 15] = [
    text("text-muted", PAGE),
    text("text-primary", "warning-bg"),
    ui("warning-text", "warning-bg"),
    decor("warning-border", "warning-bg"),
    text("text-primary", "bg-control@warning-bg"),
    text("text-primary", "bg-pressed@warning-bg"),
    ui("focus-ring", "warning-bg"),
    // "Can't connect" (owner D13): the danger colours, with Retry.
    text("text-primary", "danger-bg"),
    ui("danger-text", "danger-bg"),
    decor("danger-border", "danger-bg"),
    text("text-primary", "bg-control@danger-bg"),
    text("text-primary", "bg-pressed@danger-bg"),
    ui("focus-ring", "danger-bg"),
    text("text-secondary", PAGE),
    decor("border-subtle", PAGE),
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Banner", &BANNER),
    ("Toned panel", &TONED_PANEL),
    ("Empty state", &EMPTY_STATE),
    ("Inline error", &INLINE_ERROR),
    ("Screen error", &SCREEN_ERROR),
    ("Skeleton", &SKELETON),
    ("Spinner", &SPINNER),
    ("Progress bar", &PROGRESS_BAR),
    ("Stat tile", &STAT_TILE),
    ("Bar chart", &BAR_CHART),
    ("Live line", &LIVE_LINE),
    ("Screen-state frame", &SCREEN_FRAME),
    ("Connection banner", &CONNECTION_BANNER),
];
