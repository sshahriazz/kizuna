//! The licences window: the title with a summary under it, the components as a list box (one
//! Tab stop; ↑ ↓ Home End and typed letters move through it, Enter or a click shows one), and
//! the chosen component's licence texts in a well, in `code`. There is no designed screen for it
//! yet (docs/04 names none); it is built only from kit parts, on a settings page.

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::card::well;
use kizuna_ui_kit::focus::{on_open, window_root};
use kizuna_ui_kit::heading::{page_title, section_heading};
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::menu::{ListBoxState, list_box, option};
use kizuna_ui_kit::text::mono;
use kizuna_ui_kit::theme;

use super::LicencesModel;

/// The licences window's root view.
pub struct LicencesView {
    model: LicencesModel,
    list: Entity<ListBoxState>,
    _appearance: gpui::Subscription,
    _a11y: gpui::Subscription,
}

impl LicencesView {
    /// The window for `model`, the list holding focus.
    pub fn new(model: LicencesModel, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = model
            .notices()
            .crates
            .iter()
            .map(|c| option(c.name.clone()).detail(format!("{} · {}", c.version, c.license)))
            .collect();
        let list = cx.new(|cx| ListBoxState::new(options, Some(0), cx));
        let first = list.read(cx).focus_handle().clone();
        on_open(&first, window, cx);
        Self {
            model,
            list,
            _appearance: theme::observe_system_appearance(window),
            _a11y: kizuna_ui_kit::a11y::follow(window, cx),
        }
    }
}

impl Focusable for LicencesView {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.list.read(cx).focus_handle().clone()
    }
}

impl Render for LicencesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (heading, body) = self.model.detail();
        let view = cx.entity().downgrade();
        let list =
            list_box("licences-list", "Components", &self.list).on_pick(move |index, _, cx| {
                let _ = view.update(cx, |v, cx| {
                    v.model.select(index);
                    cx.notify();
                });
            });
        let bg = cx.theme().colors.bg_app;
        window_root(div().id("licences").size_full().bg(bg), cx).child(
            page_body("licences-page")
                .kind(PageKind::Settings)
                .child(page_title("licences-title", super::TITLE).intro(self.model.summary()))
                .child(list)
                .child(section_heading("licences-component", heading))
                .child(
                    well()
                        .named("licences-texts", "Licence texts")
                        .child(mono(body)),
                ),
        )
    }
}
