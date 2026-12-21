//! A pane (the sidebar, the right panel) as its own small view, so its opening and closing ask
//! for frames for it alone (docs/04 §7.3 "Pane", §7.4). Its content is a cached view
//! ([`a11y::cached`]) laid out at its full width, so nothing reflows.
//!
//! **Beside the main pane** it is a slot its full width (so the main pane lays out once). The
//! content is pinned in the slot, so its bounds and clip never change and GPUI reuses it from
//! its cache: it is drawn once per open or close, not each frame. What moves is drawn over it:
//! the surface (the pane's fill) widens from 0 anchored to the window's edge, a curtain in the
//! shell's fill (`bg-app`) covers what isn't open yet (and takes its clicks), the moving edge
//! (`line-divider` in `border-subtle`) rides on the surface's inner side, and while the content
//! fades a cover of the pane's fill over it does the fading. At rest the splitter beside it
//! draws that line instead: a shell draws the splitter's line only while [`Pane::settled`]. A
//! closing right panel keeps its splitter's slot (`arrange` shows that splitter only beside a
//! docked panel), so the main pane re-wraps once, as the pane goes.
//!
//! A change of the window's size class puts the pane at its end state at once (§7.3 row 16).
//!
//! **Over the main pane** it is level 3 (`bg-overlay`, `shadow-3`, its edge) over a scrim,
//! drawn after everything else in the window (`deferred`), so it is on top whatever order the
//! shell draws its regions in: the sidebar slides out from behind the rail, the right panel in
//! from the window's right edge, and a compact window's sheet up from the bottom. Its content
//! moves with it, so it is drawn each frame it moves (GPUI has no transform on boxes). A click
//! on the scrim calls [`Pane::on_dismiss`]. A closing pane takes no clicks and no focus: if
//! focus is in it, or Tab reaches it, while it leaves, focus goes to its fallback (the main
//! pane, say), never nowhere. Once it has closed, [`Pane::on_closed`] is called.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Div, EmptyView, FocusHandle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Window, deferred, div,
    prelude::FluentBuilder as _, relative,
};

use super::{PaneFrame, PaneMotion, Placement};
use crate::registry::{self, Component, Scope};
use crate::responsive::SizeClass;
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

type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

/// A pane around its content. Create it with `cx.new`, give it its [`Placement`] each time the
/// shell arranges ([`Pane::set_placement`]), and draw it in the shell's row where the pane goes
/// when docked (uncached: it is thin; its content is the cached part).
pub struct Pane {
    name: SharedString,
    scrim_name: SharedString,
    /// The moving edge's debug selector (`"sidebar-edge"`).
    edge_name: SharedString,
    side: Side,
    fill: PaneFill,
    placement: Placement,
    motion: PaneMotion,
    /// What it drew last frame (`None`: nothing).
    last: Option<PaneFrame>,
    /// The window's size class when it last drew.
    class: Option<SizeClass>,
    content: AnyView,
    /// At rest, the content is drawn uncached (see [`Self::set_thin`]).
    thin: bool,
    on_dismiss: Option<Callback>,
    on_closed: Option<Callback>,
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
            edge_name: format!("{name}-edge").into(),
            name,
            side,
            fill,
            placement: Placement::Hidden,
            motion: PaneMotion::new(),
            last: None,
            class: None,
            content: content.into(),
            on_dismiss: None,
            thin: false,
            on_closed: None,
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

    /// Called once the pane has finished closing and is no longer drawn (after the frame it
    /// went in): what it showed may go now.
    #[must_use]
    pub fn on_closed(mut self, closed: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_closed = Some(Rc::new(closed));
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

    /// Whether the pane is at rest where it goes now (open there, or shut): the splitter beside
    /// it draws its line then. While it moves, the pane draws its own moving edge in that
    /// place, and the splitter draws none. Read it after [`Self::set_placement`].
    #[must_use]
    pub fn settled(&self) -> bool {
        match self.last {
            None => !self.placement.is_shown(),
            Some(f) => f.at_rest() && f.placement.same_kind(self.placement),
        }
    }

    /// Whether the content is drawn thin (uncached) while the pane is at rest: for content
    /// whose own rows move (a thread's replies), so a row's motion redraws that row alone and
    /// not every view inside the pane (docs/04 §7.3 "Row"). While the pane moves the content
    /// is cached all the same, so it draws once, not each frame.
    pub fn set_thin(&mut self, thin: bool, cx: &mut Context<Self>) {
        if self.thin != thin {
            self.thin = thin;
            cx.notify();
        }
    }

    /// Replaces the content (another conversation's thread in the right panel).
    pub fn set_content(&mut self, content: impl Into<AnyView>, cx: &mut Context<Self>) {
        self.content = content.into();
        cx.notify();
    }

    /// The content at its full width `w` (pinned: its bounds don't move while a docked pane
    /// opens or closes). It tracks `inside` (not a tab stop: only there to tell whether focus
    /// is in the pane). Over the main pane, and open, it is a non-modal overlay (§11.2): Tab
    /// past either end, or F6, closes it (its [`Self::on_dismiss`]) and focus goes to the
    /// fallback as it leaves.
    fn content(&self, w: Pixels, frame: &PaneFrame, window: &Window) -> Div {
        let style = StyleRefinement::default().size_full();
        let over = frame.placement.is_over() && frame.interactive;
        let wrapper = match self.on_dismiss.as_ref().filter(|_| over) {
            Some(dismiss) => focus::leave_keys(div(), &self.inside, dismiss),
            None => div().track_focus(&self.inside),
        };
        wrapper
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(w)
            .child(if self.thin && frame.at_rest() {
                div()
                    .size_full()
                    .child(self.content.clone())
                    .into_any_element()
            } else {
                a11y::cached(self.content.clone(), style, window)
            })
            // On its way out it takes no clicks (§7.1 rule 4).
            .when(!frame.interactive, |d| {
                d.child(div().absolute().top_0().bottom_0().w(w).occlude())
            })
    }

    /// Beside the main pane: the pinned content, under the surface's moving parts. `edge`:
    /// the pane draws its moving edge (the splitter isn't drawing that line).
    fn docked(
        &self,
        w: Pixels,
        frame: &PaneFrame,
        edge: bool,
        theme: &Theme,
        window: &Window,
    ) -> AnyElement {
        let c = &theme.colors;
        let fill = match self.fill {
            PaneFill::Sidebar => c.bg_sidebar,
            PaneFill::App => c.bg_app,
        };
        let line = theme.line.divider;
        let open = w * frame.open;
        let shut = w - open;
        // A right panel closing keeps its splitter's slot (the shell has stopped drawing the
        // splitter), on its inner side.
        let inset = if self.side == Side::Right && !matches!(self.placement, Placement::Docked(_)) {
            line
        } else {
            Pixels::ZERO
        };
        // In the slot: where the open part starts, where the shut part (the curtain) starts,
        // and where the moving edge is (just outside the open part, where the splitter's line
        // is once it is fully open).
        let (surface_x, curtain_x, edge_x) = match self.side {
            Side::Right => (inset + shut, inset, inset + shut - line),
            Side::Left => (Pixels::ZERO, open, open),
        };
        let band = |x: Pixels, width: Pixels, colour: Hsla| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(x)
                .w(width)
                .bg(colour)
        };
        let selector = self.name.clone();
        let surface = band(surface_x, open, fill)
            .id(self.name.clone())
            .debug_selector(move || selector.to_string());
        // The content fading in or out: a cover of the pane's fill over it, so the cached
        // content itself keeps its opacity.
        let cover =
            (frame.content < 1.0).then(|| band(surface_x, open, fill).opacity(1.0 - frame.content));
        let curtain = (shut > Pixels::ZERO).then(|| band(curtain_x, shut, c.bg_app).occlude());
        let edge = edge.then(|| {
            let selector = self.edge_name.clone();
            band(edge_x, line, c.border_subtle)
                .id(self.edge_name.clone())
                .debug_selector(move || selector.to_string())
        });
        div()
            .flex_none()
            .relative()
            .h_full()
            .w(w + inset)
            .child(surface)
            .child(self.content(w, frame, window).left(inset))
            .children(cover)
            .children(curtain)
            .children(edge)
            .into_any_element()
    }

    fn over(&self, w: Pixels, frame: &PaneFrame, theme: &Theme, window: &Window) -> AnyElement {
        let c = &theme.colors;
        let rail = theme.layout.rail;
        let hidden = w * (1.0 - frame.open);
        let sheet = matches!(frame.placement, Placement::Sheet(_));
        // A sheet (the compact right panel) is level 4 with `radius-xl` on its inner corners
        // (docs/04 §4.1, the Sheet row of §10); a pane over the main pane, level 3.
        let level = if sheet {
            Elevation::Modal
        } else {
            Elevation::Overlay
        };
        let selector = self.name.clone();
        let mut surface = div()
            .id(self.name.clone())
            .debug_selector(move || selector.to_string())
            .absolute()
            .w(w)
            .overflow_hidden()
            .opacity(frame.opacity)
            .bg(c.bg_overlay)
            .shadow(theme.elevation(level).to_vec())
            .child(self.content(w, frame, window));
        surface = if sheet {
            // `compact-sheet-height-fraction` (85 %) of the window's height, up from the bottom,
            // as every compact sheet (docs/04 §5.1, §10): open, its top is 15 % down; closed,
            // it sits below the window's edge.
            let (radius, tall) = (theme.radius.xl, theme.layout.compact_sheet_height_fraction);
            surface
                .h(relative(tall))
                .top(relative(1.0 - tall * frame.open))
                .rounded_tl(radius)
                .rounded_tr(radius)
        } else {
            surface.top_0().bottom_0()
        };
        if let Some(edge) = theme.edge(level) {
            surface = match (sheet, self.side) {
                (true, _) => surface.border_t(theme.line.edge),
                (false, Side::Left) => surface.border_r(theme.line.edge),
                (false, Side::Right) => surface.border_l(theme.line.edge),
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
        let pane = match (sheet, self.side) {
            // Up from the bottom, across the whole window.
            (true, _) => div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .child(surface.left_0()),
            // Out from behind the rail: clipped at the rail's edge.
            (false, Side::Left) => div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(rail)
                .right_0()
                .overflow_hidden()
                .child(surface.left(-hidden)),
            // In from the window's right edge.
            (false, Side::Right) => div()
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
        // Read before this frame moves it on: the shell decided its splitter's line on it.
        let splitter_line = self.settled();
        // Another size class: at its end state at once, whatever was running (row 16).
        let class = SizeClass::from_width(window.viewport_size().width, &cx.theme().layout);
        if self.class.replace(class).is_some_and(|was| was != class) {
            let now = cx.background_executor().now();
            self.motion.settle(self.placement, now);
        }
        let frame = self.motion.frame(self.placement, window, cx);
        let before = std::mem::replace(&mut self.last, frame);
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
            if before.is_some()
                && let Some(closed) = self.on_closed.clone()
            {
                // Deferred to after this frame, with the pane free again (what it calls may
                // change the pane).
                window.defer(cx, move |window, cx| closed(window, cx));
            }
            return div().into_any_element();
        };
        let theme = Arc::clone(cx.theme());
        match frame.placement {
            Placement::Docked(w) => {
                // Just come to rest with its own edge drawn: one more frame, in which the
                // splitter takes the line over (in the same place).
                if frame.at_rest() && !splitter_line {
                    window.request_animation_frame();
                }
                self.docked(w, &frame, !splitter_line, &theme, window)
            }
            Placement::Overlay(w) | Placement::Sheet(w) => self.over(w, &frame, &theme, window),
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
