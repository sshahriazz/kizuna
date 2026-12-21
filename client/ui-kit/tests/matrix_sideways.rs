//! The permission matrix with more roles than fit (docs/04 §5.1, §9.4 *Permission matrix*):
//! each role keeps a `size-matrix-column` wide column instead of collapsing to "Mo…", the grid
//! scrolls sideways inside its container, and the arrows keep the keyboard's column in view.

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, TestAppContext, VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::table::{MatrixRole, PermissionMatrix};
use kizuna_ui_kit::theme::Preferences;

const ROLES: usize = 12;

struct Bench {
    matrix: Entity<PermissionMatrix>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.matrix.clone())
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<PermissionMatrix>, &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (bench, cx) = cx.add_window_view(|_, cx| {
        let permissions: Vec<SharedString> = vec![
            "See channels".into(),
            "Manage roles, channels and the people who hold them".into(),
        ];
        let roles = (0..ROLES)
            .map(|r| MatrixRole::new(format!("Moderator {r}")))
            .collect();
        Bench {
            matrix: cx.new(|cx| PermissionMatrix::new("Who can do what", permissions, roles, cx)),
        }
    });
    cx.simulate_resize(size(px(640.), px(480.)));
    cx.run_until_parked();
    let matrix = cx.update(|_, cx| bench.read(cx).matrix.clone());
    (matrix, cx)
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
