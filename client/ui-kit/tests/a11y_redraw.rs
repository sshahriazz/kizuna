//! Always show focus rings and Underline links (Settings → Accessibility, docs/04 §11.1) reach
//! what is already drawn: turning either on or off redraws every window at once, a cached view
//! (drawn again only for its own changes) included, with nothing else asking for a frame.

use gpui::{
    AnyView, AppContext as _, Context, Entity, FocusHandle, Hsla, IntoElement, Modifiers,
    ParentElement as _, Render, StyleRefinement, Styled as _, TestAppContext, VisualTestContext,
    Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::theme::{Mode, Preferences};

/// A focusable button and a link standing alone, in a view of their own.
struct Inner {
    focus: FocusHandle,
}

impl Render for Inner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(button("save", "Save").focusable(&self.focus))
            .child(link("profile", "View full profile").standalone(true))
    }
}

/// The window's root, drawing [`Inner`] as a cached view.
struct Outer {
    inner: Entity<Inner>,
}

impl Render for Outer {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut style = StyleRefinement::default();
        style.size.width = Some(gpui::relative(1.).into());
        style.size.height = Some(gpui::relative(1.).into());
        div().size_full().child(a11y::cached(
            AnyView::from(self.inner.clone()),
            style,
            window,
        ))
    }
}

/// The window, light, with the button focused by a click and the pointer moved away.
fn open(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let (_, cx) = cx.add_window_view(|_, cx| {
        let focus = cx.focus_handle().tab_stop(true);
        Outer {
            inner: cx.new(|_| Inner { focus }),
        }
    });
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.run_until_parked();
    let at = cx.debug_bounds("save").expect("drawn").center();
    cx.simulate_click(at, Modifiers::none());
    cx.simulate_mouse_move(point(px(390.), px(290.)), None, Modifiers::none());
    cx.run_until_parked();
    cx
}

/// The edge of the edged quad exactly over `name` in the last frame (no redraw asked here).
fn edge(cx: &mut VisualTestContext, name: &'static str) -> Option<Hsla> {
    let bounds = cx.debug_bounds(name)?;
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .find(|quad| {
                let b = &quad.bounds;
                quad.border_color.a > 0.0
                    && (b.origin.x.0 - f32::from(bounds.origin.x) * scale).abs() < 0.5
                    && (b.origin.y.0 - f32::from(bounds.origin.y) * scale).abs() < 0.5
                    && (b.size.width.0 - f32::from(bounds.size.width) * scale).abs() < 0.5
            })
            .map(|quad| quad.border_color)
    })
}

/// How many underlines the last frame painted inside `name` (no redraw asked here).
fn underlines(cx: &mut VisualTestContext, name: &'static str) -> usize {
    let bounds = cx.debug_bounds(name).expect("drawn");
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let inside = |y: f32, x: f32| {
            y >= f32::from(bounds.top()) * scale - 0.5
                && y <= f32::from(bounds.bottom()) * scale + 0.5
                && x >= f32::from(bounds.left()) * scale - 0.5
                && x <= f32::from(bounds.right()) * scale + 0.5
        };
        window
            .painted_underlines()
            .into_iter()
            .filter(|u| inside(u.bounds.origin.y.0, u.bounds.origin.x.0))
            .count()
    })
}

#[gpui::test]
fn always_show_focus_rings_redraws_a_cached_view_at_once(cx: &mut TestAppContext) {
    let cx = open(cx);
    let (ring, strong) = cx.update(|_, cx| {
        let c = &cx.theme().colors;
        (c.focus_ring, c.border_strong)
    });
    assert_eq!(edge(cx, "save"), Some(strong), "a click: no ring");
    cx.update(|_, cx| a11y::set_focus_rings(true, cx));
    cx.run_until_parked();
    assert_eq!(edge(cx, "save"), Some(ring), "on: the ring shows at once");
    cx.update(|_, cx| a11y::set_focus_rings(false, cx));
    cx.run_until_parked();
    assert_eq!(edge(cx, "save"), Some(strong), "off: gone at once");
}

#[gpui::test]
fn underline_links_redraws_a_cached_view_at_once(cx: &mut TestAppContext) {
    let cx = open(cx);
    assert_eq!(underlines(cx, "profile"), 0);
    cx.update(|_, cx| a11y::set_underline_links(true, cx));
    cx.run_until_parked();
    assert_eq!(underlines(cx, "profile"), 1, "on: underlined at once");
    cx.update(|_, cx| a11y::set_underline_links(false, cx));
    cx.run_until_parked();
    assert_eq!(underlines(cx, "profile"), 0, "off: at once");
}
