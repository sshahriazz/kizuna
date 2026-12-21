//! The permission matrix with more roles than fit (docs/04 §5.1, §9.4 *Permission matrix*):
//! each role keeps a `size-matrix-column` wide column instead of collapsing to "Mo…", the grid
//! scrolls sideways inside its container, and the arrows keep the keyboard's column in view.
//! An up-and-down wheel over it scrolls the page around it, not the grid; the permissions'
//! names stay put while the roles scroll; with nothing to scroll sideways, the bar's strip
//! along the bottom doesn't take the pointer from the last row.

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, ScrollDelta, ScrollEvent, ScrollHandle, SharedString, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::table::{MatrixRole, PermissionMatrix};
use kizuna_ui_kit::theme::Preferences;

const ROLES: usize = 12;

/// The matrix on a page that scrolls up and down: the kit's scroll area, as every page is.
struct Bench {
    matrix: Entity<PermissionMatrix>,
    page: ScrollHandle,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        scroll_area("page")
            .track(&self.page)
            .child(self.matrix.clone())
            .child(div().h(px(2000.)))
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<PermissionMatrix>, &mut VisualTestContext) {
    let (matrix, _, cx) = open_with(cx, ROLES);
    (matrix, cx)
}

fn open_with(
    cx: &mut TestAppContext,
    count: usize,
) -> (
    Entity<PermissionMatrix>,
    ScrollHandle,
    &mut VisualTestContext,
) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (bench, cx) = cx.add_window_view(|_, cx| {
        let permissions: Vec<SharedString> = vec![
            "See channels".into(),
            "Manage roles, channels and the people who hold them".into(),
        ];
        let roles = (0..count)
            .map(|r| MatrixRole::new(format!("Moderator {r}")))
            .collect();
        Bench {
            matrix: cx.new(|cx| PermissionMatrix::new("Who can do what", permissions, roles, cx)),
            page: ScrollHandle::new(),
        }
    });
    cx.simulate_resize(size(px(640.), px(480.)));
    cx.run_until_parked();
    let (matrix, page) = cx.update(|_, cx| {
        let b = bench.read(cx);
        (b.matrix.clone(), b.page.clone())
    });
    (matrix, page, cx)
}

#[gpui::test]
fn many_roles_keep_their_width_and_the_grid_scrolls_sideways(cx: &mut TestAppContext) {
    let (matrix, cx) = open(cx);
    let column = cx.update(|_, cx| cx.theme().size.matrix_column);
    let first = cx.debug_bounds("matrix-cell-0-0").expect("the first cell");
    assert!(first.size.width >= column, "{first:?}");
    let last = cx
        .debug_bounds("matrix-cell-0-11")
        .expect("the last cell is laid out");
    assert!(
        last.right() > px(640.),
        "past the window until scrolled: {last:?}"
    );

    let focus = cx.update(|_, cx| matrix.read(cx).focus_handle(cx));
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let last = cx.debug_bounds("matrix-cell-0-11").expect("the last cell");
    assert!(
        last.right() <= px(640.) && last.left() >= px(0.),
        "End brought the last column into view: {last:?}"
    );
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    let first = cx.debug_bounds("matrix-cell-0-0").expect("the first cell");
    assert!(
        first.left() >= px(0.),
        "Home brought the first back: {first:?}"
    );
}

#[gpui::test]
fn an_up_and_down_wheel_scrolls_the_page_not_the_grid(cx: &mut TestAppContext) {
    let (_, page, cx) = open_with(cx, ROLES);
    // A sideways wheel scrolls the grid.
    let before = cx.debug_bounds("matrix-cell-1-0").expect("a cell");
    cx.simulate_event(ScrollEvent {
        position: before.center(),
        delta: ScrollDelta::Pixels(point(px(-150.), px(0.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let moved = cx.debug_bounds("matrix-cell-1-0").expect("a cell");
    assert!(moved.left() < before.left(), "{moved:?}");
    let page_before = page.offset().y;
    assert_eq!(
        page_before,
        px(0.),
        "a sideways wheel never scrolls the page"
    );

    // An up-and-down one goes on to the page.
    cx.simulate_event(ScrollEvent {
        position: moved.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-40.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let after = cx.debug_bounds("matrix-cell-1-0").expect("a cell");
    assert_eq!(
        after.left(),
        moved.left(),
        "the grid didn't scroll sideways"
    );
    assert!(
        page.offset().y < page_before,
        "the page scrolled: {:?}",
        page.offset()
    );
}

#[gpui::test]
fn the_names_stay_put_while_the_roles_scroll(cx: &mut TestAppContext) {
    let (matrix, cx) = open(cx);
    let names = cx.debug_bounds("matrix-names").expect("the names' column");
    let label = cx.update(|_, cx| cx.theme().size.label_column);
    assert_eq!(names.left(), px(0.));
    assert_eq!(names.size.width, label);
    let focus = cx.update(|_, cx| matrix.read(cx).focus_handle(cx));
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let first = cx.debug_bounds("matrix-cell-0-0").expect("the first cell");
    assert!(
        first.left() < px(0.) + label,
        "scrolled under the names: {first:?}"
    );
    let still = cx.debug_bounds("matrix-names").expect("the names' column");
    assert_eq!(still, names, "the names didn't move");

    // A click on the names doesn't reach a cell scrolled under them.
    let under = point(label - px(4.), first.center().y);
    cx.simulate_click(under, Modifiers::none());
    cx.run_until_parked();
    let ticked = cx.update(|_, cx| (0..ROLES).any(|r| matrix.read(cx).is_granted(0, r)));
    assert!(!ticked, "nothing under the names was ticked");
}

#[gpui::test]
fn with_nothing_to_scroll_the_last_row_keeps_its_bottom_edge(cx: &mut TestAppContext) {
    let (matrix, _, cx) = open_with(cx, 2);
    let cell = cx
        .debug_bounds("matrix-cell-1-1")
        .expect("the last row's cell");
    let at = point(cell.center().x, cell.bottom() - px(3.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| matrix.read(cx).is_granted(1, 1)),
        "the click at its bottom edge ticked it"
    );
}
