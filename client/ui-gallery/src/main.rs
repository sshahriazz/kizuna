//! The Gallery's window: `just gallery` (`cargo run -p kizuna-ui-gallery`).

use gpui::App;

fn main() {
    gpui_platform::application()
        // The kit's embedded icons, served as `icons/<weight>/<name>.svg`.
        .with_assets(kizuna_ui_kit::icon::Assets)
        .run(|cx: &mut App| {
            // A GPUI build without a real text system draws every window without text: refuse.
            if cx.text_system().all_font_names().is_empty() {
                eprintln!("kizuna-ui-gallery: GPUI has no text system (font-kit missing); exiting");
                cx.quit();
                return;
            }
            kizuna_ui_gallery::init(cx);
            // The OS's accessibility settings, and the inspector may turn the tree on (macOS).
            kizuna_ui_kit::a11y::use_os_settings(cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let opening = kizuna_ui_gallery::open(cx);
            cx.spawn(async move |cx| match opening.await {
                Ok(_) => cx.update(|cx| cx.activate(true)),
                Err(error) => {
                    eprintln!("kizuna-ui-gallery: the window didn't open: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
