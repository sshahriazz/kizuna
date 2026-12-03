//! Screens (slice 1.10): what every screen of the inventory (software design
//! §6.3) has in common.
//!
//! - [`ScreenState`]: the seven states every screen shows (loading, empty,
//!   populated, error, offline, reconnecting, permission denied).
//! - [`frame`]: draws a screen's content in the current state, so each state
//!   looks and sounds the same everywhere: skeletons that say what is
//!   loading, the empty state's one action, an error with **Retry**, a banner
//!   over saved content while offline or reconnecting, and a lock with who to
//!   ask when access is denied.
//! - [`ScreenInfo`]: what the app needs to list, reach and check a screen.
//!
//! Until the backend drives them (slice 1.11), the state is chosen app-wide
//! with [`set_state`] (the desktop app's Developer menu).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Global, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::button::{ButtonStyle, button};
use crate::icon::Icon;
use crate::status::{Severity, banner, empty_state, error_state, loading, skeleton};
use crate::tokens::{radius, space};
use crate::{ActiveTheme, Theme};

/// The states every screen has (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScreenState {
    /// Skeletons where the content will be.
    Loading,
    /// Nothing here yet: why, and the one thing to do about it.
    Empty,
    /// The content.
    #[default]
    Populated,
    /// It couldn't load: what happened, and **Retry**.
    Error,
    /// What was saved, under a banner; changes are sent later.
    Offline,
    /// What was saved, under a banner, while the connection comes back.
    Reconnecting,
    /// Not allowed: who can give access.
    PermissionDenied,
}

impl ScreenState {
    pub const ALL: [Self; 7] = [
        Self::Loading,
        Self::Empty,
        Self::Populated,
        Self::Error,
        Self::Offline,
        Self::Reconnecting,
        Self::PermissionDenied,
    ];

    /// For menus and the checklist: `"Permission denied"`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading",
            Self::Empty => "Empty",
            Self::Populated => "Populated",
            Self::Error => "Error",
            Self::Offline => "Offline",
            Self::Reconnecting => "Reconnecting",
            Self::PermissionDenied => "Permission denied",
        }
    }

    /// For selectors and file names: `"permission-denied"`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Empty => "empty",
            Self::Populated => "populated",
            Self::Error => "error",
            Self::Offline => "offline",
            Self::Reconnecting => "reconnecting",
            Self::PermissionDenied => "permission-denied",
        }
    }

    /// Whether the content shows (offline and reconnecting show what was saved).
    #[must_use]
    pub fn shows_content(self) -> bool {
        matches!(self, Self::Populated | Self::Offline | Self::Reconnecting)
    }
}

/// What screens show: the connection's state, unless a developer forced
/// one (Developer → Screen state).
#[derive(Default, Clone, Copy)]
struct Shown {
    forced: Option<ScreenState>,
    connection: ScreenState,
}

impl Global for Shown {}

fn shown(cx: &App) -> Shown {
    cx.try_global::<Shown>().copied().unwrap_or_default()
}

/// The state screens show: what the developer forced, else what the
/// connection allows (populated, offline or reconnecting).
#[must_use]
pub fn state(cx: &App) -> ScreenState {
    let s = shown(cx);
    s.forced.unwrap_or(s.connection)
}

/// Shows every screen in `state`, whatever the connection does, and
/// redraws the windows (Developer → Screen state; tests).
pub fn set_state(state: ScreenState, cx: &mut App) {
    cx.set_global(Shown {
        forced: Some(state),
        ..shown(cx)
    });
    cx.refresh_windows();
}

/// Screens follow the connection again (Developer → Screen state →
/// Follow the connection).
pub fn follow_connection(cx: &mut App) {
    cx.set_global(Shown {
        forced: None,
        ..shown(cx)
    });
    cx.refresh_windows();
}

/// Whether a developer forced the state ([`set_state`]).
#[must_use]
pub fn forced(cx: &App) -> Option<ScreenState> {
    shown(cx).forced
}

/// What the connection allows screens to show (`kizuna-session` sets it):
/// populated when connected, else offline or reconnecting, with a banner.
pub fn set_connection_state(state: ScreenState, cx: &mut App) {
    let before = shown(cx);
    if before.connection != state {
        cx.set_global(Shown {
            connection: state,
            ..before
        });
        cx.refresh_windows();
    }
}

// ── what a screen is ────────────────────────────────────────────────────────

/// Where a screen appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The whole window (onboarding, before the shell).
    Window,
    /// Part of the shell itself (rail, sidebar, status bar).
    Shell,
    /// The main pane.
    Main,
    /// The right panel.
    Panel,
    /// Over the window: dialogs, popovers, pickers.
    Overlay,
    /// A full-window page over the shell (settings, workspace settings, agents); Esc returns.
    Page,
}

impl Place {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Window => "Window",
            Self::Shell => "Shell",
            Self::Main => "Main pane",
            Self::Panel => "Right panel",
            Self::Overlay => "Overlay",
            Self::Page => "Page",
        }
    }
}

/// A screen of the inventory: what the app lists, opens and checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenInfo {
    /// `"people.member-list"`: unique; the a11y snapshot's file name.
    pub id: &'static str,
    /// What people call it: `"Member list"`.
    pub name: &'static str,
    /// Its §6.3 area: `"People"`.
    pub area: &'static str,
    pub place: Place,
    /// The §6.3 items it shows, and their parts as `"Item › part"`
    /// (`"Message list › day dividers"`). The checklist test matches these
    /// against the design doc, so every item is shown somewhere.
    pub covers: &'static [&'static str],
    /// How to reach it by keyboard, for the checklist.
    pub path: &'static str,
}

/// Marks where screen `id` is drawn when it has no [`frame`] of its own
/// (shell chrome, a header, a composer): a zero-size element with the same
/// `"<id>:<state>"` debug selector a frame has, so tests find every screen
/// the same way. Add it as a child of the screen's root; it takes no space.
#[must_use]
pub fn marker(id: &'static str, cx: &App) -> Div {
    let selector = format!("{id}:{}", state(cx).id());
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_0()
        .debug_selector(move || selector)
}

// ── the frame ───────────────────────────────────────────────────────────────

type OnRetry = Rc<dyn Fn(&mut Window, &mut App)>;

/// A screen's content in the current state. Build it with [`frame`].
#[derive(IntoElement)]
pub struct Frame {
    base: Stateful<Div>,
    id: SharedString,
    what: SharedString,
    state: ScreenState,
    empty: (Icon, SharedString, SharedString),
    empty_action: Option<AnyElement>,
    denied: Option<SharedString>,
    skeleton: Option<AnyElement>,
    content: Vec<AnyElement>,
    on_retry: Option<OnRetry>,
}

/// `id`'s content in the app's current state ([`state`]). `what` names the
/// content in messages: `"members"` → "Loading members", "Couldn't load
/// members…". Add the populated content as children; `.empty(..)`,
/// `.denied(..)` and `.skeleton(..)` tailor the other states.
pub fn frame(id: impl Into<SharedString>, what: impl Into<SharedString>, cx: &App) -> Frame {
    let id = id.into();
    let what = what.into();
    Frame {
        base: div().id(ElementId::Name(format!("{id}-frame").into())),
        empty: (
            Icon::Inbox,
            "Nothing here yet".into(),
            format!("When there are {what}, they'll show here.").into(),
        ),
        id,
        what,
        state: state(cx),
        empty_action: None,
        denied: None,
        skeleton: None,
        content: Vec::new(),
        on_retry: None,
    }
}

impl Frame {
    /// Shows `state` whatever the app's state is (tests, the Gallery).
    #[must_use]
    pub fn state(mut self, state: ScreenState) -> Self {
        self.state = state;
        self
    }

    /// The empty state: an icon, a short title and one sentence.
    #[must_use]
    pub fn empty(
        mut self,
        icon: Icon,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        self.empty = (icon, title.into(), text.into());
        self
    }

    /// The empty state's one action (a primary button).
    #[must_use]
    pub fn empty_action(mut self, action: impl IntoElement) -> Self {
        self.empty_action = Some(action.into_any_element());
        self
    }

    /// Why access is denied and who can give it.
    #[must_use]
    pub fn denied(mut self, text: impl Into<SharedString>) -> Self {
        self.denied = Some(text.into());
        self
    }

    /// The loading state's placeholders (rows of skeletons by default).
    #[must_use]
    pub fn skeleton(mut self, skeleton: impl IntoElement) -> Self {
        self.skeleton = Some(skeleton.into_any_element());
        self
    }

    /// What **Retry** does (by default: shows the content again).
    #[must_use]
    pub fn on_retry(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }
}

impl Styled for Frame {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Frame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

/// Rows of skeletons: an avatar and two lines each.
#[must_use]
pub fn skeleton_rows(rows: usize) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::S4))
        .p(px(space::S4))
        .children((0..rows).map(|i| {
            // Lines of a few lengths, so it reads as text.
            let width = [220.0, 320.0, 180.0, 280.0][i % 4];
            div()
                .flex()
                .gap(px(space::S3))
                .child(skeleton().size(px(32.0)).rounded_full())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::S2))
                        .child(skeleton().w(px(120.0)))
                        .child(skeleton().w(px(width))),
                )
        }))
}

impl RenderOnce for Frame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Self {
            base,
            id,
            what,
            state,
            empty: (empty_icon, empty_title, empty_text),
            empty_action,
            denied,
            skeleton,
            content,
            on_retry,
        } = self;
        let selector: SharedString = format!("{id}:{}", state.id()).into();
        let base = base
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_col()
            .size_full()
            .min_h_0();
        match state {
            ScreenState::Populated => base.children(content),
            ScreenState::Offline | ScreenState::Reconnecting => {
                let message = if state == ScreenState::Offline {
                    "You're offline. Showing what was saved; changes are sent when you're back."
                } else {
                    "Reconnecting… Showing what was saved."
                };
                base.child(banner(
                    ElementId::Name(format!("{id}-{}", state.id()).into()),
                    Severity::Warning,
                    message,
                    &theme,
                ))
                .child(div().flex().flex_col().flex_1().min_h_0().children(content))
            }
            ScreenState::Loading => base.child(
                loading(
                    ElementId::Name(format!("{id}-loading").into()),
                    format!("Loading {what}"),
                )
                .size_full()
                .overflow_hidden()
                .child(skeleton.unwrap_or_else(|| skeleton_rows(6).into_any_element())),
            ),
            ScreenState::Empty => base.items_center().justify_center().child(
                empty_state(
                    ElementId::Name(format!("{id}-empty").into()),
                    empty_icon,
                    empty_title,
                    empty_text,
                    &theme,
                )
                .children(empty_action),
            ),
            ScreenState::Error => {
                let retry = window
                    .use_keyed_state(
                        ElementId::Name(format!("{id}-retry-focus").into()),
                        cx,
                        |_, cx| cx.focus_handle().tab_stop(true),
                    )
                    .read(cx)
                    .clone();
                let on_retry = on_retry
                    .unwrap_or_else(|| Rc::new(|_, cx| set_state(ScreenState::Populated, cx)));
                base.items_center().justify_center().child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(space::S3))
                        .max_w(px(420.0))
                        .p(px(space::S4))
                        .rounded(px(radius::LG))
                        .child(error_state(
                            ElementId::Name(format!("{id}-error").into()),
                            format!("Couldn't load {what}. Check your connection, then try again."),
                            &theme,
                        ))
                        .child(
                            button(
                                ElementId::Name(format!("{id}-retry").into()),
                                "Retry",
                                ButtonStyle::Secondary,
                                &retry,
                                &theme,
                            )
                            .on_click(move |_, window, cx| on_retry(window, cx)),
                        ),
                )
            }
            ScreenState::PermissionDenied => {
                base.items_center().justify_center().child(empty_state(
                    ElementId::Name(format!("{id}-denied").into()),
                    Icon::Lock,
                    "You don't have access",
                    denied.unwrap_or_else(|| {
                        format!(
                        "Seeing {what} needs a permission you don't have. Ask a workspace admin."
                    )
                    .into()
                    }),
                    &theme,
                ))
            }
        }
    }
}

/// A screen's heading row. Build it with [`header`].
#[derive(IntoElement)]
pub struct Header {
    base: Div,
    id: ElementId,
    title: SharedString,
    level: usize,
    count: Option<usize>,
    subtitle: Option<(ElementId, SharedString)>,
    leading: Vec<gpui::AnyElement>,
    trailing: Vec<gpui::AnyElement>,
}

/// A screen's heading row, `layout-header` tall: what is added with
/// [`Header::leading`], the title (`Heading`, level `level`), then whatever
/// is added as children (buttons go on the right).
pub fn header(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    level: usize,
    theme: &Theme,
) -> Header {
    let c = theme.colors;
    Header {
        base: div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .h(px(crate::tokens::layout::HEADER))
            .px(px(space::S4))
            .border_b_1()
            .border_color(c.border_subtle),
        id: id.into(),
        title: title.into(),
        level,
        count: None,
        subtitle: None,
        leading: Vec::new(),
        trailing: Vec::new(),
    }
}

impl Header {
    /// How many things the screen lists, shown muted after the title and
    /// heard with it ("Members, 14").
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// A line after the title, on its baseline (a channel's topic): muted,
    /// truncating first, a screen reader `Label` with `id`.
    #[must_use]
    pub fn subtitle(mut self, id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.subtitle = (!text.is_empty()).then(|| (id.into(), text));
        self
    }

    /// Something before the title (the button that shows a hidden sidebar).
    #[must_use]
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading.push(element.into_any_element());
        self
    }
}

/// `n` with thousands grouped ("1,284").
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

impl Styled for Header {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        Styled::style(&mut self.base)
    }
}

impl InteractiveElement for Header {
    fn interactivity(&mut self) -> &mut gpui::Interactivity {
        self.base.interactivity()
    }
}

impl ParentElement for Header {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.trailing.extend(elements);
    }
}

impl RenderOnce for Header {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let spoken: SharedString = match self.count {
            Some(n) => format!("{}, {}", self.title, grouped(n)).into(),
            None => self.title.clone(),
        };
        let heading = div()
            .id(self.id)
            .role(gpui::Role::Heading)
            .aria_level(self.level)
            .aria_label(spoken)
            .flex_none()
            .max_w_full()
            .min_w_0()
            .flex()
            .items_baseline()
            .gap(px(space::S2))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .type_style(&crate::typography::TITLE_3)
                    .text_color(c.text_primary)
                    .child(self.title),
            )
            .children(self.count.map(|n| {
                div()
                    .flex_none()
                    .type_style(&crate::typography::SMALL)
                    .text_color(c.text_muted)
                    .child(grouped(n))
            }));
        self.base
            .children(self.leading)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap(px(space::S3))
                    .child(heading)
                    .children(self.subtitle.map(|(id, t)| {
                        crate::text::spoken(crate::text::muted(t.clone(), &theme), id, t)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                    })),
            )
            .children(self.trailing)
    }
}

use crate::TypographyExt as _;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext};

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            frame("demo", "members", cx)
                .empty(Icon::Users, "No members yet", "Invite people to start.")
                .child(div().debug_selector(|| "demo-content".into()).child("Ada"))
        }
    }

    #[gpui::test]
    fn every_state_draws_its_own_frame(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Host);
        for state in ScreenState::ALL {
            cx.update(|_, cx| set_state(state, cx));
            cx.run_until_parked();
            let selector: &'static str = Box::leak(format!("demo:{}", state.id()).into_boxed_str());
            assert!(cx.debug_bounds(selector).is_some(), "{state:?} drawn");
            assert_eq!(
                cx.debug_bounds("demo-content").is_some(),
                state.shows_content(),
                "{state:?}: content shown only with something to show"
            );
        }
    }

    #[gpui::test]
    fn retry_shows_the_content_again(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.update(|_, cx| set_state(ScreenState::Error, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.focus_next(cx));
        let focused = cx.update(|window, cx| crate::focus::focused_name(window, cx));
        assert_eq!(focused.as_deref(), Some("button:Retry"));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| state(cx)), ScreenState::Populated);
        assert!(cx.debug_bounds("demo-content").is_some());
    }

    #[test]
    fn labels_and_ids_are_distinct() {
        let mut ids: Vec<_> = ScreenState::ALL.iter().map(|s| s.id()).collect();
        ids.dedup();
        assert_eq!(ids.len(), 7);
        assert_eq!(ScreenState::default(), ScreenState::Populated);
        assert_eq!(
            ScreenState::ALL
                .iter()
                .filter(|s| s.shows_content())
                .count(),
            3
        );
    }
}
