//! Setting rows measured in a headless window (docs/04 §5 *Label columns and forms*, §9.4
//! *Setting row*): a text field's row takes the label column without being asked, and neither
//! it nor a button runs past the panel or crushes the setting's name; the row lays itself out
//! from the width it has (the page's, not the window's), so a narrow page drops the control
//! under the name while a wide window keeps both side by side where they fit.

use gpui::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::form::{TextField, setting_row};
use kizuna_ui_kit::theme::Preferences;

const NAME: &str = "Workspace name";
const EXPORT: &str = "Export your data";

struct Page {
    field: Entity<TextField>,
    width: Pixels,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div().debug_selector(|| "panel".into()).w(self.width).child(
                panel()
                    .rows()
                    .child(
                        setting_row("name", NAME)
                            .about("Shown on the rail.")
                            .field(&self.field),
                    )
                    .child(
                        setting_row("export", EXPORT)
                            .about("A copy of your messages and files, by email.")
                            .control(button("export-data", "Request export")),
                    ),
            ),
        )
    }
}

/// A page `width` wide in a `window` wide window.
fn open(cx: &mut TestAppContext, window: f32, width: f32) -> &mut VisualTestContext {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (_, cx) = cx.add_window_view(move |_, cx| Page {
        field: cx.new(|cx| TextField::single_line(NAME, cx)),
        width: px(width),
    });
    cx.simulate_resize(size(px(window), px(700.)));
    cx.run_until_parked();
    cx
}

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    let selector: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

#[gpui::test]
fn a_fields_row_takes_the_label_column_and_stays_in_the_panel(cx: &mut TestAppContext) {
    // A wide window (the window's class says "wide"), a settings page of its widest.
    let cx = open(cx, 1400., 720.);
    let (label_column, field_max) =
        cx.update(|_, cx| (cx.theme().size.label_column, cx.theme().size.field_max));
    let panel = bounds(cx, "panel");
    let text = bounds(cx, &format!("setting-text:{NAME}"));
    let end = bounds(cx, &format!("setting-end:{NAME}"));
    assert_eq!(
        text.size.width, label_column,
        "the label column at its widest"
    );
    assert!(end.size.width <= field_max, "{end:?}");
    assert!(
        end.size.width > label_column,
        "the field takes the room it has: {end:?}"
    );
    assert_eq!(end.top(), text.top(), "beside the name, top-aligned");
    assert!(end.right() <= panel.right(), "{end:?} inside {panel:?}");
}

#[gpui::test]
fn a_narrow_page_in_a_wide_window_drops_the_field_under_its_name(cx: &mut TestAppContext) {
    // The nav beside a page in a wide window leaves the page narrow: the row reads the page.
    let cx = open(cx, 1000., 340.);
    let panel = bounds(cx, "panel");
    let text = bounds(cx, &format!("setting-text:{NAME}"));
    let end = bounds(cx, &format!("setting-end:{NAME}"));
    assert!(
        text.size.width > px(100.),
        "the name is never crushed: {text:?}"
    );
    assert!(end.top() >= text.bottom(), "the field drops under the name");
    assert!(end.right() <= panel.right(), "{end:?} inside {panel:?}");
    let button_text = bounds(cx, &format!("setting-text:{EXPORT}"));
    let button_end = bounds(cx, &format!("setting-end:{EXPORT}"));
    assert!(button_text.size.width > px(100.), "{button_text:?}");
    assert!(
        button_end.right() <= panel.right(),
        "{button_end:?} inside {panel:?}"
    );
}

#[gpui::test]
fn a_buttons_row_keeps_the_button_beside_its_name_while_it_fits(cx: &mut TestAppContext) {
    let cx = open(cx, 1400., 720.);
    let text = bounds(cx, &format!("setting-text:{EXPORT}"));
    let end = bounds(cx, &format!("setting-end:{EXPORT}"));
    assert_eq!(end.top(), text.top(), "{text:?} {end:?}");
    assert!(end.left() >= text.right(), "{text:?} {end:?}");
    assert!(text.size.width > end.size.width, "the name takes the line");
}

#[gpui::test]
fn a_compact_window_puts_the_label_above_its_field(cx: &mut TestAppContext) {
    // A compact window (the window's class says "compact"), the page as wide as it is.
    let cx = open(cx, 560., 560.);
    let panel = bounds(cx, "panel");
    let text = bounds(cx, &format!("setting-text:{NAME}"));
    let end = bounds(cx, &format!("setting-end:{NAME}"));
    assert!(
        end.top() >= text.bottom(),
        "the label above: {text:?} {end:?}"
    );
    assert_eq!(end.left(), text.left(), "both start at the row's edge");
    assert!(
        end.size.width > panel.size.width / 2.,
        "the field takes the line: {end:?} in {panel:?}"
    );
    assert!(end.right() <= panel.right(), "{end:?} inside {panel:?}");
}
