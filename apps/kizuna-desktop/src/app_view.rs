//! The main window's root (slice 1.10): onboarding until someone is signed
//! in, then the shell; signing out goes back to onboarding.
//!
//! Adding a workspace from the rail shows onboarding's "create or join"
//! screen in place of the shell (a page): done adds it, Esc goes back.
//!
//! Mock: the app starts signed in (as the made-up Ada Okafor) so the shell
//! is one keystroke away; `--onboarding` starts signed out.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render,
    Subscription, Window,
};
use kizuna_client_core::prefs::Prefs;
use kizuna_feature_onboarding::{Onboarding, OnboardingEvent, Step};
use kizuna_ui_kit::focus::FocusReturn;

#[cfg(feature = "dev-tools")]
use crate::dev::{GoToScreen, ScreenPicker, ScreenPickerEvent};
use crate::shell::{ShellEvent, ShellView};
#[cfg(feature = "dev-tools")]
use gpui::InteractiveElement as _;
use gpui::{ParentElement as _, Styled as _, div};
use kizuna_ui_kit::overlay::{Dialog, Slot};
#[cfg(feature = "dev-tools")]
use kizuna_ui_kit::overlay::{Kind, Shape};

enum Stage {
    Onboarding(Entity<Onboarding>),
    Shell(Entity<ShellView>),
}

/// A page over the shell, and what to focus when it closes.
struct Page {
    view: Entity<Onboarding>,
    back: FocusReturn,
    _events: Subscription,
}

pub struct AppView {
    stage: Stage,
    page: Option<Page>,
    /// The Developer menu's "Go to a screen".
    picker: Slot<Dialog>,
    prefs: Option<Prefs>,
    _stage_events: Subscription,
}

impl AppView {
    /// Signed in (the shell), or at the start of onboarding.
    pub fn new(
        prefs: Option<Prefs>,
        signed_in: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if signed_in {
            let (stage, events) = Self::shell(prefs.clone(), window, cx);
            Self {
                stage,
                page: None,
                picker: Slot::default(),
                prefs,
                _stage_events: events,
            }
        } else {
            let (stage, events) = Self::onboarding(Step::ServerPicker, window, cx);
            Self {
                stage,
                page: None,
                picker: Slot::default(),
                prefs,
                _stage_events: events,
            }
        }
    }

    fn shell(
        prefs: Option<Prefs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stage, Subscription) {
        let shell = cx.new(|cx| ShellView::new(prefs, window, cx));
        let events =
            cx.subscribe_in(
                &shell,
                window,
                |view, _, event: &ShellEvent, window, cx| match event {
                    ShellEvent::SignOut => view.show_onboarding(Step::ServerPicker, window, cx),
                    ShellEvent::AddWorkspace => view.add_workspace(window, cx),
                    ShellEvent::GoToScreen => {
                        #[cfg(feature = "dev-tools")]
                        view.open_screen_picker(window, cx);
                    }
                },
            );
        let root = shell.read(cx).root_focus().clone();
        window.focus(&root, cx);
        (Stage::Shell(shell), events)
    }

    fn onboarding(
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stage, Subscription) {
        let onboarding = cx.new(|cx| Onboarding::at(step, window, cx));
        let events = cx.subscribe_in(
            &onboarding,
            window,
            |view, _, event: &OnboardingEvent, window, cx| match event {
                OnboardingEvent::Done { .. } | OnboardingEvent::Cancel => {
                    view.show_shell(window, cx);
                }
            },
        );
        (Stage::Onboarding(onboarding), events)
    }

    /// "Add a workspace" (from the rail): create or join, over the shell.
    pub fn add_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| Onboarding::adding_workspace(window, cx));
        let mut back = FocusReturn::default();
        back.capture(window, cx);
        let events = cx.subscribe_in(
            &view,
            window,
            |app, _, event: &OnboardingEvent, window, cx| {
                let Some(mut page) = app.page.take() else {
                    return;
                };
                if let (OnboardingEvent::Done { workspace }, Some(shell)) =
                    (event, app.shell_view())
                {
                    shell.update(cx, |s, cx| s.add_workspace(workspace, window, cx));
                } else {
                    page.back.restore(window, cx);
                }
                cx.notify();
            },
        );
        self.page = Some(Page {
            view,
            back,
            _events: events,
        });
        cx.notify();
    }

    /// The page over the shell, if one is open.
    #[must_use]
    pub fn page_view(&self) -> Option<Entity<Onboarding>> {
        self.page.as_ref().map(|p| p.view.clone())
    }

    /// Onboarding at `step` (signing out, or the screen list).
    pub fn show_onboarding(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if let Stage::Onboarding(view) = &self.stage {
            view.update(cx, |v, cx| v.go(step, window, cx));
            return;
        }
        let (stage, events) = Self::onboarding(step, window, cx);
        self.page = None;
        self.stage = stage;
        self._stage_events = events;
        cx.notify();
    }

    /// The shell (signed in).
    pub fn show_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<ShellView> {
        if let Stage::Shell(shell) = &self.stage {
            return shell.clone();
        }
        let (stage, events) = Self::shell(self.prefs.clone(), window, cx);
        self.stage = stage;
        self._stage_events = events;
        cx.notify();
        self.shell_view().expect("just opened")
    }

    /// Shows screen `id` of the inventory: an onboarding step, or (signed
    /// in) a screen of the shell. False if there is no such screen.
    pub fn show_screen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(step) = Step::ALL.iter().find(|s| s.screen().id == id) {
            self.show_onboarding(*step, window, cx);
            return true;
        }
        self.page = None;
        let shell = self.show_shell(window, cx);
        shell.update(cx, |s, cx| s.show_screen(id, window, cx))
    }

    /// The Developer menu's "Go to a screen": the picker in a dialog;
    /// Enter goes there.
    #[cfg(feature = "dev-tools")]
    pub fn open_screen_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.new(|cx| ScreenPicker::new(window, cx));
        let content = picker.clone();
        self.picker.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.picker,
            move |window, cx| {
                let d = Dialog::new("Go to a screen", Shape::Centre, cx).content(content.clone());
                let field = content.read(cx).focus_handle(cx);
                window.focus(&field, cx);
                d
            },
            window,
            cx,
        );
        let went = cx.subscribe_in(
            &picker,
            window,
            |view, _, e: &ScreenPickerEvent, window, cx| {
                let ScreenPickerEvent::Go(id) = *e;
                view.picker.close(window, cx);
                view.show_screen(id, window, cx);
            },
        );
        self.picker.keep(went);
    }

    /// Whether "Go to a screen" is open.
    #[must_use]
    pub fn screen_picker_open(&self) -> bool {
        self.picker.is_open()
    }

    /// The shell, while signed in.
    #[must_use]
    pub fn shell_view(&self) -> Option<Entity<ShellView>> {
        match &self.stage {
            Stage::Shell(shell) => Some(shell.clone()),
            Stage::Onboarding(_) => None,
        }
    }

    /// Onboarding, while signed out.
    #[must_use]
    pub fn onboarding_view(&self) -> Option<Entity<Onboarding>> {
        match &self.stage {
            Stage::Onboarding(view) => Some(view.clone()),
            Stage::Shell(_) => None,
        }
    }
}

impl Focusable for AppView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.stage {
            Stage::Shell(shell) => shell.read(cx).root_focus().clone(),
            Stage::Onboarding(view) => view.focus_handle(cx),
        }
    }
}

impl Render for AppView {
    #[cfg_attr(not(feature = "dev-tools"), allow(unused_variables))]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if let Some(page) = &self.page {
            page.view.clone().into_any_element()
        } else {
            match &self.stage {
                Stage::Shell(shell) => shell.clone().into_any_element(),
                Stage::Onboarding(view) => view.clone().into_any_element(),
            }
        };
        let root = div().size_full();
        #[cfg(feature = "dev-tools")]
        let root = root.on_action(cx.listener(|view, _: &GoToScreen, window, cx| {
            view.open_screen_picker(window, cx);
        }));
        root.child(content).children(self.picker.render())
    }
}
