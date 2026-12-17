//! A pane (the sidebar, the right panel) as its own small view, so its opening and closing ask
//! for frames for it alone (docs/04 §7.3 "Region (the pane only)", §7.4). The pane's region is
//! what animates: its content (a cached view, [`a11y::cached`], laid out at its full width so nothing reflows)
//! is drawn again while it moves, since GPUI keys a cached view on its bounds, clip and
//! opacity. The shell's other regions keep their bounds, so their cached views are reused: the
//! main pane lays out once.
//!
//! Beside the main pane it is a slot its full width (so the main pane lays out once) holding
//! the surface, which widens from 0 anchored to the window's edge; its content slides with the
//! surface's inner edge (the sidebar out from behind the rail). Over the main pane it is level
//! 3 (`bg-overlay`, `shadow-3`, its edge) over a scrim, drawn after everything else in the
//! window (`deferred`), so it is on top whatever order the shell draws its regions in: the
//! sidebar slides out from behind the rail, the right panel in from the window's right edge.
//! A click on the scrim calls [`Pane::on_dismiss`]. A closing pane takes no clicks and no focus:
//! if focus is in it, or Tab reaches it, while it leaves, focus goes to its fallback (the main
//! pane, say), never nowhere.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Div, EmptyView, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Window, deferred, div,
    prelude::FluentBuilder as _,
};

use super::{PaneFrame, PaneMotion, Placement};
use crate::registry::{self, Component, Scope};
use crate::theme::Elevation;
use crate::{ActiveTheme as _, Theme};
use crate::{a11y, focus};

/// Which window edge a pane belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The sidebar: beside the rail.
    Left,
    /// The right panel: at the window's right edge.
    Right,
}

/// A pane's fill while it sits beside the main pane (§9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFill {
    /// `bg-sidebar`.
    Sidebar,
    /// `bg-app` (the right panel).
    App,
}

type OnDismiss = Rc<dyn Fn(&mut Window, &mut App)>;

/// A pane around its content. Create it with `cx.new`, give it its [`Placement`] each time the
/// shell arranges ([`Pane::set_placement`]), and draw it in the shell's row where the pane goes
/// when docked (uncached: it is thin; its content is the cached part).
pub struct Pane {
    name: SharedString,
    scrim_name: SharedString,
    side: Side,
    fill: PaneFill,
    placement: Placement,
    motion: PaneMotion,
    content: AnyView,
    on_dismiss: Option<OnDismiss>,
    /// Tracked around the content, to tell whether focus is in the pane.
    inside: FocusHandle,
    /// Where focus goes when the pane leaves with focus in it.
    fallback: FocusHandle,
}

impl Pane {
    /// A pane called `name` (its debug selector: `"sidebar"`), on `side`, holding `content`.
    /// `fallback` gets focus if the pane closes while focus is in it (the main pane's region).
    #[must_use]
    pub fn new(
        name: impl Into<SharedString>,
        side: Side,
        fill: PaneFill,
        content: impl Into<AnyView>,
        fallback: &FocusHandle,
        cx: &App,
    ) -> Self {
        let name: SharedString = name.into();
        Self {
            scrim_name: format!("{name}-scrim").into(),
            name,
            side,
            fill,
            placement: Placement::Hidden,
            motion: PaneMotion::new(),
            content: content.into(),
            on_dismiss: None,
            inside: cx.focus_handle(),
            fallback: fallback.clone(),
        }
    }

    /// Called when the scrim behind the pane is clicked while it is over the main pane.
    #[must_use]
    pub fn on_dismiss(mut self, dismiss: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(dismiss));
        self
    }

    /// Where the pane goes now (from [`super::arrange`]). Call it while the shell renders,
    /// before drawing the pane, so the pane draws with it in the same frame; elsewhere, notify
    /// the pane after.
    pub fn set_placement(&mut self, placement: Placement) {
        self.placement = placement;
    }

    /// Where the pane goes now.
    #[must_use]
    pub const fn placement(&self) -> Placement {
        self.placement
    }

    /// Replaces the content (another conversation's thread in the right panel).
    pub fn set_content(&mut self, content: impl Into<AnyView>, cx: &mut Context<Self>) {
        self.content = content.into();
        cx.notify();
    }

    /// The content at its full width `w`, clipped by the surface. It tracks `inside` (not a
    /// tab stop: only there to tell whether focus is in the pane). Over the main pane, and
    /// open, it is a non-modal overlay (§11.2): Tab past either end, or F6, closes it (its
    /// [`Self::on_dismiss`]) and focus goes to the fallback as it leaves.
    fn content(&self, w: Pixels, frame: &PaneFrame, window: &Window) -> Div {
        let style = StyleRefinement::default().size_full();
        let over = matches!(frame.placement, Placement::Overlay(_)) && frame.interactive;
        let wrapper = match self.on_dismiss.as_ref().filter(|_| over) {
            Some(dismiss) => focus::leave_keys(div(), &self.inside, dismiss),
            None => div().track_focus(&self.inside),
        };
        wrapper
            .absolute()
            .top_0()
            .bottom_0()
            .w(w)
            .opacity(frame.content)
            .child(a11y::cached(self.content.clone(), style, window))
            // On its way out it takes no clicks (§7.1 rule 4).
            .when(!frame.interactive, |d| {
                d.child(div().absolute().top_0().bottom_0().w(w).occlude())
            })
    }

    fn docked(&self, w: Pixels, frame: &PaneFrame, theme: &Theme, window: &Window) -> AnyElement {
        let fill = match self.fill {
            PaneFill::Sidebar => theme.colors.bg_sidebar,
            PaneFill::App => theme.colors.bg_app,
        };
        let hidden = w * (1.0 - frame.open);
        let selector = self.name.clone();
        let surface = div()
            .id(self.name.clone())
            .debug_selector(move || selector.to_string())
            .relative()
            .h_full()
            .w(w * frame.open)
            .overflow_hidden()
            .bg(fill)
            // The content's inner edge follows the surface's.
            .child(
                self.content(w, frame, window)
                    .when(self.side == Side::Left, |d| d.left(-hidden)),
            );
        div()
            .flex_none()
            .flex()
            .h_full()
            .w(w)
            .when(self.side == Side::Right, |d| d.justify_end())
            .child(surface)
            .into_any_element()
    }

    fn over(&self, w: Pixels, frame: &PaneFrame, theme: &Theme, window: &Window) -> AnyElement {
        let c = &theme.colors;
        let rail = theme.layout.rail;
        let hidden = w * (1.0 - frame.open);
        let selector = self.name.clone();
        let mut surface = div()
            .id(self.name.clone())
            .debug_selector(move || selector.to_string())
            .absolute()
            .top_0()
            .bottom_0()
            .w(w)
            .overflow_hidden()
            .opacity(frame.opacity)
            .bg(c.bg_overlay)
            .shadow(theme.elevation(Elevation::Overlay).to_vec())
            .child(self.content(w, frame, window));
        if let Some(edge) = theme.edge(Elevation::Overlay) {
            surface = match self.side {
                Side::Left => surface.border_r(theme.line.edge),
                Side::Right => surface.border_l(theme.line.edge),
            }
            .border_color(edge);
        }
        let scrim_id = self.scrim_name.clone();
        let scrim = div()
            .id(scrim_id.clone())
            .debug_selector(move || scrim_id.to_string())
            .absolute()
            .top_0()
            .bottom_0()
            .left(rail)
            .right_0()
            .bg(c.scrim)
            .opacity(frame.scrim)
            // Open, it keeps the pointer off what it covers; leaving, it lets it through.
            .when(frame.interactive, |d| d.occlude())
            .when_some(
                self.on_dismiss.clone().filter(|_| frame.interactive),
                |d, dismiss| d.on_click(move |_, window, cx| dismiss(window, cx)),
            );
        let pane = match self.side {
            // Out from behind the rail: clipped at the rail's edge.
            Side::Left => div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(rail)
                .right_0()
                .overflow_hidden()
                .child(surface.left(-hidden)),
            // In from the window's right edge.
            Side::Right => div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .child(surface.right(-hidden)),
        };
        deferred(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .overflow_hidden()
                .child(scrim)
                .child(pane),
        )
        .into_any_element()
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.motion.frame(self.placement, window, cx);
        // Leaving (or gone), it keeps no focus: focus in it as it starts to close, or Tab
        // reaching its content while it fades, goes to the fallback. Its content's controls
        // aren't the pane's to take out of the Tab order, so focus is moved on instead (as an
        // overlay's `Shown::keep_focus_out` does). The last frame still has the pane drawn, so
        // `contains_focused` sees into it.
        let leaving = frame.as_ref().is_none_or(|f| !f.interactive);
        if leaving && self.inside.contains_focused(window, cx) {
            window.focus(&self.fallback, cx);
        }
        let Some(frame) = frame else {
            return div().into_any_element();
        };
        let theme = Arc::clone(cx.theme());
        match frame.placement {
            Placement::Docked(w) => self.docked(w, &frame, &theme, window),
            Placement::Overlay(w) => self.over(w, &frame, &theme, window),
            Placement::Hidden => div().into_any_element(),
        }
    }
}

impl Component for Pane {
    const NAME: &'static str = "Pane";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "The sidebar or the right panel around its content: beside \
        the main pane in its slot, or over it on a scrim, opening and closing on the pane \
        spring (docs/04 §7.3 rows 1–4).";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        // The preview's panes never close, so their fallback is never used.
        let fallback =
            window.use_keyed_state("preview-pane-fallback", cx, |_, cx| cx.focus_handle());
        let fallback = fallback.read(cx).clone();
        let pane = |key: &'static str, side, fill, window: &mut Window, cx: &mut App| {
            let fallback = fallback.clone();
            window.use_keyed_state(key, cx, move |_, cx| {
                let content = cx.new(|_| EmptyView);
                Pane::new(key, side, fill, content, &fallback, cx)
            })
        };
        let sidebar = pane("preview-sidebar", Side::Left, PaneFill::Sidebar, window, cx);
        let right = pane("preview-right", Side::Right, PaneFill::App, window, cx);
        let theme = Arc::clone(cx.theme());
        let l = &theme.layout;
        sidebar.update(cx, |p, _| p.set_placement(Placement::Docked(l.sidebar)));
        right.update(cx, |p, _| p.set_placement(Placement::Docked(l.panel)));
        div()
            .relative()
            .flex()
            .w_full()
            .h(theme.size.attachment_max)
            .border(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .bg(theme.colors.bg_app)
            .child(
                div()
                    .flex_none()
                    .h_full()
                    .w(l.rail)
                    .bg(theme.colors.bg_rail),
            )
            .child(sidebar)
            .child(div().flex_1())
            .child(right)
            .into_any_element()
    }
}
