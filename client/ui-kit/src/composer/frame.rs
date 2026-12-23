//! The composer's frame (docs/04 §9.3 "Composer"): `bg-raised`, `border-control` at
//! `line-control`, `radius-composer`, `shadow-composer` (level 2), `space-composer-edge` from
//! the pane's bottom. It fills the width it is given: its owner sets it in the reading column
//! ([`crate::layout::ReadingColumn`]), so its sides line up with the message plates' (owner
//! decision D1). With keyboard focus in its field the frame shows `ring-focus`
//! and its edge turns `focus-ring`; the shadow stays (no glow in any identity). A pointer
//! click shows no ring (§11.2).
//!
//! It stacks, top to bottom: the context bar (reply and edit modes, a `line-divider` rule in
//! `border-subtle` under it), the attachment tray (upload tiles in a wrapping row, `space-2`
//! apart, padded `space-2` × `space-3`), the field (padded `space-composer-field`) and the
//! tool row. The field grows with its text to the composer's share of its pane, then scrolls
//! inside (the rich editor's own rule); the tray grows to two thirds of that share, then scrolls
//! too, the tile the keyboard is on kept in sight, so many files never push the field out.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Styled as _, Window, div,
};

use super::{ComposerTools, ContextBar, UploadTile, part_id};
use crate::ActiveTheme as _;
use crate::badge::TileSize;
use crate::press::{Look, Shadow, ring_shown, still};
use crate::responsive::WindowClass;
use crate::scroll::{IntoView, scroll_area};

/// How much of the field's share of the pane the tray takes, before it scrolls.
const TRAY_SHARE: f32 = 2.0 / 3.0;

/// The composer's frame. Build it with [`composer`].
#[derive(IntoElement)]
pub struct Composer {
    id: ElementId,
    focus: FocusHandle,
    context: Option<ContextBar>,
    tray: Vec<UploadTile>,
    field: Option<AnyElement>,
    tools: Option<ComposerTools>,
    pane: Option<Pixels>,
}

/// A composer frame whose field takes focus through `field_focus` (the frame shows the ring
/// while it has keyboard focus), with element `id`.
#[must_use]
pub fn composer(id: impl Into<ElementId>, field_focus: &FocusHandle) -> Composer {
    Composer {
        id: id.into(),
        focus: field_focus.clone(),
        context: None,
        tray: Vec::new(),
        field: None,
        tools: None,
        pane: None,
    }
}

impl Composer {
    /// The reply or edit bar at the top.
    #[must_use]
    pub fn context(mut self, bar: ContextBar) -> Self {
        self.context = Some(bar);
        self
    }

    /// The attachment tray's tiles, in the order attached (none: no tray).
    #[must_use]
    pub fn tray(mut self, tiles: impl IntoIterator<Item = UploadTile>) -> Self {
        self.tray = tiles.into_iter().collect();
        self
    }

    /// The height of the pane it is in, once measured: the tray's share is of it (the window's
    /// until then).
    #[must_use]
    pub fn pane(mut self, height: Pixels) -> Self {
        self.pane = (height > Pixels::ZERO).then_some(height);
        self
    }

    /// The field: the frameless rich editor.
    #[must_use]
    pub fn field(mut self, field: impl IntoElement) -> Self {
        self.field = Some(field.into_any_element());
        self
    }

    /// The tool row under the field.
    #[must_use]
    pub fn tools(mut self, tools: ComposerTools) -> Self {
        self.tools = Some(tools);
        self
    }
}

impl RenderOnce for Composer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let rest = Look {
            fill: Some(c.bg_raised),
            edge: Some(c.border_control),
            shadow: Shadow::Composer,
            ..Look::default()
        };
        let look = if ring_shown(Some(&self.focus), window, cx) {
            rest.focused(&theme)
        } else {
            rest
        };
        let field_pad = s.composer_field;
        let tray = (!self.tray.is_empty()).then(|| {
            let id = part_id(&self.id, "tray");
            let view = window
                .use_keyed_state(part_id(&id, "scroll"), cx, |_, _| IntoView::default())
                .read(cx)
                .clone();
            let pane = self.pane.unwrap_or(window.viewport_size().height);
            let share = theme.composer_max_fraction(WindowClass::of(window, cx)) * TRAY_SHARE;
            // A whole tile shows, however short the pane.
            let least = TileSize::Small.of(&theme) + s.s2 * 2.0;
            let tiles = self.tray.into_iter().map(|tile| tile.in_tray(&view));
            // The room round what scrolls keeps the bar off the frame's rounded corner; the
            // room inside, at the end, keeps the tiles off the bar.
            div()
                .debug_selector(|| "composer-tray".into())
                .py(s.s2)
                .pl(s.s3)
                .pr(s.s1)
                .child(
                    scroll_area(id)
                        .track(view.handle())
                        .max_height((pane * share - s.s2 * 2.0).max(least))
                        .contain()
                        .child(div().flex().flex_wrap().gap(s.s2).pr(s.s3).children(tiles)),
                )
        });
        let field = self.field.map(|field| {
            div()
                .min_w_0()
                .pt(field_pad.top)
                .pb(field_pad.bottom)
                .px(field_pad.x)
                .child(field)
        });
        let frame = div()
            .id(part_id(&self.id, "frame"))
            .flex()
            .flex_col()
            .min_w_0()
            .rounded(theme.radius.composer)
            .border(theme.line.control);
        let frame = still(frame, &look, &theme)
            .when_some(self.context, |el, bar| el.child(bar))
            .children(tray)
            .children(field)
            .children(self.tools);
        // Set in from the pane's bottom (its owner's reading column sets its sides); it grows
        // upward from there.
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .justify_end()
            .w_full()
            .min_w_0()
            .pb(s.composer_edge)
            .child(frame)
    }
}
