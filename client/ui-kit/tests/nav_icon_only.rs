//! A nav row drawn with only its icon (docs/04 §9.4 *Side navigation (settings)* in a compact
//! window): the icon centred in the row, no label drawn beside it, and the row still named for
//! screen readers.

use gpui::{
    Context, FocusHandle, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::nav_item;
use kizuna_ui_kit::theme::Preferences;

struct Rail {
    focus: FocusHandle,
}

impl Render for Rail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = cx.theme().layout.rail;
        div()
            .size_full()
            .child(
                div().w(width).child(
                    nav_item("rail-members", "Members")
                        .icon(Icon::Users)
                        .icon_only(true)
                        .focusable(&self.focus),
                ),
            )
            .child(
                div()
                    .w(width)
                    .child(nav_item("rail-plain", "Overview").icon_only(true)),
            )
    }
}

fn open(cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (_, cx) = cx.add_window_view(|_, cx| Rail {
        focus: cx.focus_handle(),
    });
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.run_until_parked();
    cx
}

#[gpui::test]
fn the_icon_is_centred_and_the_label_isnt_drawn(cx: &mut TestAppContext) {
    let cx = open(cx);
    let rail = cx.update(|_, cx| cx.theme().layout.rail);
    let row = cx.debug_bounds("rail-members").expect("the row");
    assert_eq!(row.size.width, rail, "{row:?}");
    let icon = cx.debug_bounds("rail-members-icon").expect("its icon");
    let (row_mid, icon_mid) = (row.center(), icon.center());
    assert!(
        (row_mid.x - icon_mid.x).abs() < px(0.5) && (row_mid.y - icon_mid.y).abs() < px(0.5),
        "centred: {icon:?} in {row:?}"
    );
    let glyph = cx.update(|_, cx| cx.theme().size.icon_md);
    assert!(
        icon.size.width <= glyph + px(0.5),
        "only the icon: {icon:?}"
    );

    // A row without an icon keeps its label.
    assert!(cx.debug_bounds("rail-plain-icon").is_none());
}
