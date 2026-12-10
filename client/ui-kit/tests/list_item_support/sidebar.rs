//! The Gallery's "Nav item" page (its sidebar preview) in a headless window, so its focus can be
//! checked as a person meets it.

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::list_item::NavItem;
use kizuna_ui_kit::registry::Component as _;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// The Gallery's sidebar preview (the "Nav item" page) on its own, behind a root that takes
/// Tab.
pub struct SidebarPreview {
    root: FocusHandle,
}

impl Render for SidebarPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .track_focus(&self.root)
            .size_full()
            .child(NavItem::preview(window, cx));
        focus::window_keys(page)
    }
}

/// The sidebar preview in a headless window, light, with motion zeroed.
pub fn open_sidebar_preview(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        SidebarPreview { root }
    });
    cx.simulate_resize(size(px(1000.), px(1000.)));
    cx.run_until_parked();
    cx
}
