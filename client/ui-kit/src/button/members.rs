//! The channel header's Members button (docs/04 §9.5 "Pane header (and the channel header)"): a
//! ghost button holding three faces (`size-avatar-20`, a stack, §9.7) and the count in `caption`
//! at its count weight (`text-secondary`, tabular), named "Members, 12". A toggle for the
//! member list: on, it is `bg-selected`. With no faces known yet, `users` stands in for them.

use std::sync::Arc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::{ButtonStyle, style_layers};
use crate::avatar::{Ground, Person, avatar_stack};
use crate::icon::{Icon, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{tip, tooltip};
use crate::press::{Press, follow};
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The Members button. Build it with [`members_button`].
#[derive(IntoElement)]
pub struct MembersButton {
    id: ElementId,
    faces: Vec<Person>,
    count: u32,
    label: SharedString,
    focus: Option<FocusHandle>,
    press: Press,
}

/// The Members button with element `id`: up to three of `faces`, then `count`, named `label`
/// ("Members, 12"). Give it a Tab stop with [`MembersButton::focusable`].
#[must_use]
pub fn members_button(
    id: impl Into<ElementId>,
    faces: &[Person],
    count: u32,
    label: impl Into<SharedString>,
) -> MembersButton {
    MembersButton {
        id: id.into(),
        faces: faces.iter().take(crate::avatar::FACES).cloned().collect(),
        count,
        label: label.into(),
        focus: None,
        press: Press::default(),
    }
}

impl MembersButton {
    /// A Tab stop through `focus`.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self.press = self.press.focusable(focus);
        self
    }
}

impl Toggleable for MembersButton {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

impl Clickable for MembersButton {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl RenderOnce for MembersButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let on = self.press.toggled() != ToggleState::Off;
        let layers = style_layers(ButtonStyle::Ghost, on, &theme);
        let looks = layers.resolve(self.press.status(window, cx), &theme);
        let height = super::IconButtonSize::Default.side(&theme);
        let faces = if self.faces.is_empty() {
            let inherited = looks.rest.content.unwrap_or(c.text_secondary);
            let size = super::IconButtonSize::Default.icon().of(&theme);
            let svg = glyph(Icon::Users, on, size, inherited, Pose::REST, &theme);
            follow(svg, &looks, inherited).into_any_element()
        } else {
            // Its surface under the rings: the toggle's fill when on, else the header's.
            let ground = if on { Ground::Selected } else { Ground::App };
            avatar_stack("faces", &self.faces, self.faces.len())
                .on(ground)
                .into_any_element()
        };
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .role(Role::Button)
            .aria_label(self.label.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(s.s1_5)
            .h(height)
            .px(s.s1_5)
            .rounded(theme.radius.icon_button)
            .child(faces)
            .child(
                div()
                    .type_style(&theme.text.caption_count.tabular())
                    .text_color(c.text_secondary)
                    .whitespace_nowrap()
                    .child(crate::text::grouped(self.count as usize)),
            );
        let el = self.press.wire(el, &layers, window, cx);
        tooltip(
            el,
            &self.id,
            self.focus.as_ref(),
            tip(self.label),
            window,
            cx,
        )
        .into_any_element()
    }
}

impl Component for MembersButton {
    const NAME: &'static str = "Members button";
    const SCOPE: Scope = Scope::Actions;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The channel header's toggle for the member list (docs/04 \
        §9.5): three faces and the count, named \"Members, 12\"; `users` until the faces are \
        known; `bg-selected` while the list is open.";

    fn preview(window: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let mut stops = super::preview::stops("members-button-preview-focus", 3, window, cx);
        let mut next = || stops.next().unwrap_or_else(|| cx.focus_handle());
        let (rest, on, none) = (next(), next(), next());
        let theme = Arc::clone(cx.theme());
        let people = crate::avatar::preview::people();
        let samples = [
            members_button("members-rest", &people, 12, "Members, 12").focusable(&rest),
            members_button("members-on", &people, 12, "Members, 12")
                .toggle_state(true)
                .focusable(&on),
            members_button("members-none", &[], 4, "Members, 4").focusable(&none),
        ];
        super::preview::row("At rest, open, faces not known yet", samples, &theme)
            .into_any_element()
    }
}
