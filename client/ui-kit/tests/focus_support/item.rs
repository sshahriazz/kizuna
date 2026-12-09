//! A fixture control: a pressable item built the way every kit component is (design rule 4),
//! naming its focus for the tests (`"button:Play"`).

use kizuna_ui_kit::focus;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Layers, Paint, Press, Shadow};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Item {
    /// The focus name, `kind:label`, which is also the element id.
    name: SharedString,
    label: SharedString,
    role: Role,
    focus: FocusHandle,
    disabled: bool,
    selected: Option<bool>,
    on_click: Option<OnClick>,
}

impl Item {
    pub fn new(kind: &str, label: impl Into<SharedString>, role: Role, focus: FocusHandle) -> Self {
        let label = label.into();
        Self {
            name: format!("{kind}:{label}").into(),
            label,
            role,
            focus,
            disabled: false,
            selected: None,
            on_click: None,
        }
    }
}

impl Disableable for Item {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Selectable for Item {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
}

impl Clickable for Item {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

fn layers(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .content(c.text_primary)
            .shadow(Shadow::Button),
        value: Paint::CLEAR,
        hover: Paint::CLEAR.fill(c.bg_hover),
        pressed: Paint::CLEAR.fill(c.bg_pressed),
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

impl RenderOnce for Item {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        focus::name(&self.focus, self.name.clone(), cx);
        let theme = std::sync::Arc::clone(cx.theme());
        let mut press = Press::default()
            .focusable(&self.focus)
            .disabled(self.disabled);
        if let Some(selected) = self.selected {
            press = press.selected(selected);
        }
        if let Some(handler) = self.on_click {
            press = press.on_click(handler);
        }
        let el = div()
            .id(ElementId::Name(self.name))
            .role(self.role)
            .aria_label(self.label.clone())
            .h(theme.size.control)
            .child(self.label);
        press.wire(el, &layers(&theme), window, cx)
    }
}
