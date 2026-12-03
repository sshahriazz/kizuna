//! The Gallery (§13): every token in the active theme, playable motion, and a
//! theme switch. It grows with every component and is the visual baseline.
//!
//! Responsive (§5.1): wide windows get a section index beside the content;
//! medium and compact windows stack everything in one column, and every grid
//! wraps, so nothing scrolls sideways down to the 360-px minimum width.

use gpui::{
    AnimationExt, AnyElement, App, Context, Div, FocusHandle, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString, SpringAnimation,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::*,
    px, relative,
};

use crate::contrast::{self, Kind};
use crate::motion::{self, DURATIONS, EASINGS, SPRINGS};
use crate::responsive::{SizeClass, is_short};
use crate::theme::{self, ActiveTheme, Theme, ThemePreference};
use crate::tokens::{
    COLOR_TOKENS, Elevation, INK, LAYOUT, RADII, SCALE_STEPS, SCALES, SPACING, hsla, radius,
    shadow_token, space,
};
use crate::typography::{self, TYPE_STYLES, TypographyExt};
use crate::{FocusNext, FocusPrev};

/// Gallery sections, in order (also the targets of the section index).
pub const SECTIONS: [&str; 6] = [
    "Colours",
    "Contrast",
    "Type",
    "Spacing and shape",
    "Depth",
    "Motion",
];

/// Elevations shown on the Depth page, with a short label.
const DEPTH: [(Elevation, &str); 8] = [
    (Elevation::Raised, "Level 1 · raised"),
    (Elevation::Lifted, "Level 2 · lifted"),
    (Elevation::Overlay, "Level 3 · overlay"),
    (Elevation::Modal, "Level 4 · modal"),
    (Elevation::Drag, "Level 5 · drag"),
    (Elevation::Button, "Button"),
    (Elevation::Pressed, "Pressed"),
    (Elevation::FocusGlow, "Focus glow"),
];

pub struct Gallery {
    root_focus: FocusHandle,
    theme_focus: [FocusHandle; 4],
    section_focus: [FocusHandle; SECTIONS.len()],
    press_focus: FocusHandle,
    play_focus: FocusHandle,
    spring_focus: FocusHandle,
    /// Bumped by "Play": a new animation id restarts every easing demo.
    play_generation: usize,
    springs_on: bool,
    scroll: ScrollHandle,
    /// Size class of the last render (read by tests).
    size_class: SizeClass,
    _appearance: Subscription,
}

impl Gallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>, index: isize| {
            cx.focus_handle().tab_index(index).tab_stop(true)
        };
        Self {
            root_focus: cx.focus_handle(),
            theme_focus: std::array::from_fn(|i| stop(cx, i as isize)),
            section_focus: std::array::from_fn(|i| stop(cx, 10 + i as isize)),
            press_focus: stop(cx, 20),
            play_focus: stop(cx, 21),
            spring_focus: stop(cx, 22),
            play_generation: 0,
            springs_on: false,
            scroll: ScrollHandle::new(),
            size_class: SizeClass::of(window),
            _appearance: theme::follow_system_appearance(window, cx),
        }
    }

    #[must_use]
    pub fn root_focus(&self) -> &FocusHandle {
        &self.root_focus
    }

    #[must_use]
    pub fn size_class(&self) -> SizeClass {
        self.size_class
    }

    #[must_use]
    pub fn theme_focus(&self, preference: ThemePreference) -> &FocusHandle {
        let index = ThemePreference::ALL
            .iter()
            .position(|p| *p == preference)
            .unwrap_or(0);
        &self.theme_focus[index]
    }

    fn page_padding(&self) -> f32 {
        if self.size_class == SizeClass::Compact {
            space::S4
        } else {
            space::S6
        }
    }
}

/// A focusable control with the theme's hover, keyboard focus glow and a role.
fn control(
    id: impl Into<gpui::ElementId>,
    focus: &FocusHandle,
    role: Role,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let glow = theme.shadow(Elevation::FocusGlow);
    div()
        .id(id)
        .track_focus(focus)
        .role(role)
        .cursor_pointer()
        .px(px(space::S3))
        .py(px(space::S1_5))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY_STRONG)
        .hover(move |s| s.bg(c.bg_hover))
        .focus_visible(move |s| s.shadow(glow.clone()))
}

fn heading(text: &'static str, id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(text)
        .type_style(&typography::TITLE_2)
        .child(text)
}

fn caption(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .type_style(&typography::CAPTION)
        .text_color(color)
        .child(text.into())
}

fn hex_label(value: u32) -> String {
    if value & 0xff == 0xff {
        format!("#{:06x}", value >> 8)
    } else {
        format!("#{value:08x}")
    }
}

/// A wrapping row of equal-width cards (one column on the narrowest windows).
fn grid(min_width: f32) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(px(space::S3))
        .w_full()
        .min_w(px(min_width.min(280.0)))
}

fn card(theme: &Theme, basis: f32) -> Div {
    div()
        .flex_basis(px(basis))
        .flex_grow(1.0)
        .min_w(px(basis.min(140.0)))
        .flex()
        .flex_col()
        .gap(px(space::S1))
        .p(px(space::S3))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.colors.border_subtle)
        .bg(theme.colors.bg_raised)
}

impl Gallery {
    fn render_header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let current = theme::preference(cx);
        let viewport = window.viewport_size();
        let status = format!(
            "{} theme · {} window ({:.0} × {:.0})",
            theme.variant.label(),
            self.size_class.label(),
            f32::from(viewport.width),
            f32::from(viewport.height)
        );
        let switch = div()
            .id("theme-switch")
            .role(Role::RadioGroup)
            .aria_label("Theme")
            .flex()
            .flex_wrap()
            .gap(px(space::S1))
            .p(px(space::S0_5))
            .rounded(px(radius::LG))
            .bg(c.bg_sunken)
            .border_1()
            .border_color(c.border_subtle)
            .children(
                ThemePreference::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, &preference)| {
                        let selected = preference == current;
                        control(
                            ("theme", i),
                            &self.theme_focus[i],
                            Role::RadioButton,
                            &theme,
                        )
                        .aria_label(preference.label())
                        .aria_toggled(if selected {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .aria_position_in_set(i + 1)
                        .aria_size_of_set(ThemePreference::ALL.len())
                        .type_style(&typography::SMALL)
                        .when(selected, |d| {
                            d.bg(c.bg_selected)
                                .text_color(c.text_primary)
                                .font_weight(gpui::FontWeight(600.0))
                        })
                        .when(!selected, |d| d.text_color(c.text_secondary))
                        .on_click(move |_, _, cx| theme::set_preference(preference, cx))
                        .child(preference.label())
                    }),
            );

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(space::S3))
            .px(px(self.page_padding()))
            .py(px(if is_short(window) {
                space::S2
            } else {
                space::S4
            }))
            .border_b_1()
            .border_color(c.border_subtle)
            .bg(c.bg_sidebar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("gallery-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label("Gallery")
                            .type_style(&typography::TITLE_1)
                            .child("Gallery"),
                    )
                    .child(
                        div()
                            .id("gallery-status")
                            .role(Role::Status)
                            .aria_label(status.clone())
                            .type_style(&typography::SMALL)
                            .text_color(c.text_muted)
                            .child(status),
                    ),
            )
            .child(switch)
    }

    fn render_index(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        div()
            .id("section-index")
            .role(Role::Navigation)
            .aria_label("Sections")
            .flex_none()
            .w(px(200.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .p(px(space::S3))
            .border_r_1()
            .border_color(c.border_subtle)
            .bg(c.bg_sidebar)
            .children(SECTIONS.iter().enumerate().map(|(i, &title)| {
                control(("section", i), &self.section_focus[i], Role::Link, &theme)
                    .aria_label(format!("Go to {title}"))
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.scroll.scroll_to_item(i);
                        cx.notify();
                    }))
                    .child(title)
            }))
    }

    fn section(&self, index: usize, theme: &Theme, body: impl IntoElement) -> AnyElement {
        let ids = [
            "h-colours",
            "h-contrast",
            "h-type",
            "h-spacing",
            "h-depth",
            "h-motion",
        ];
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .p(px(self.page_padding()))
            .border_b_1()
            .border_color(theme.colors.border_subtle)
            .child(heading(SECTIONS[index], ids[index]))
            .child(body)
            .into_any_element()
    }

    fn colours(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let semantic = grid(160.0).children(COLOR_TOKENS.iter().map(|token| {
            let value = token.value(theme.variant);
            card(theme, 160.0)
                .child(
                    div()
                        .h(px(40.0))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(c.border_strong)
                        .bg(hsla(value)),
                )
                .child(div().type_style(&typography::SMALL).child(token.name))
                .child(caption(hex_label(value), c.text_muted))
        }));
        let scales = div().flex().flex_col().gap(px(space::S3)).children(
            SCALES
                .iter()
                .map(|scale| {
                    (
                        scale.name,
                        scale.steps.to_vec(),
                        SCALE_STEPS.map(|s| s.to_string()).to_vec(),
                    )
                })
                .chain(std::iter::once((
                    "ink",
                    INK.to_vec(),
                    (0..INK.len()).map(|i| i.to_string()).collect(),
                )))
                .map(|(name, steps, labels)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::S1))
                        .child(div().type_style(&typography::BODY_STRONG).child(name))
                        .child(div().flex().flex_wrap().gap(px(space::S1)).children(
                            steps.into_iter().zip(labels).map(move |(value, label)| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(space::S0_5))
                                    .child(
                                        div()
                                            .w(px(44.0))
                                            .h(px(28.0))
                                            .rounded(px(radius::SM))
                                            .border_1()
                                            .border_color(c.border_subtle)
                                            .bg(hsla(value)),
                                    )
                                    .child(caption(label, c.text_muted))
                            }),
                        ))
                }),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(caption(
                "Semantic tokens: what views use. Values change with the theme.",
                c.text_muted,
            ))
            .child(semantic)
            .child(div().type_style(&typography::TITLE_3).child("Scales"))
            .child(scales)
    }

    fn contrast(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let outcomes = contrast::audit(theme.variant);
        let failures = outcomes.iter().filter(|o| !o.passes()).count();
        let summary = format!(
            "{} pairs checked against WCAG 2.2 {} · {failures} failing",
            outcomes.len(),
            if theme.variant == crate::Variant::HighContrast {
                "(7:1 text, 4.5:1 UI)"
            } else {
                "AA (4.5:1 text, 3:1 UI)"
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .child(caption(summary, c.text_muted))
            .child(grid(220.0).children(outcomes.into_iter().map(|o| {
                let fg =
                    crate::tokens::color_token(o.check.fg).map_or(0, |t| t.value(theme.variant));
                let bg =
                    crate::tokens::color_token(o.check.bg).map_or(0, |t| t.value(theme.variant));
                let verdict = if o.passes() { "✓ Pass" } else { "✗ Fail" };
                card(theme, 220.0)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(36.0))
                            .rounded(px(radius::MD))
                            .bg(hsla(bg))
                            .text_color(hsla(fg))
                            .type_style(&typography::BODY_STRONG)
                            .child(if o.check.kind == Kind::Text {
                                "Aa text"
                            } else {
                                "■ ● ◆"
                            }),
                    )
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .child(format!("{} on {}", o.check.fg, o.check.bg)),
                    )
                    .child(caption(
                        format!("{:.2}:1 (min {}) {verdict}", o.ratio, o.minimum),
                        if o.passes() {
                            c.success_text
                        } else {
                            c.danger_text
                        },
                    ))
            })))
    }

    fn type_ramp(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .children(TYPE_STYLES.iter().map(|style| {
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .flex_basis(px(220.0))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .child(div().type_style(&typography::SMALL).child(style.name))
                            .child(caption(
                                format!(
                                    "{} {}/{} · {}{}",
                                    style.family.name(),
                                    style.size,
                                    style.line_height,
                                    style.weight,
                                    if style.tabular { " · tabular" } else { "" }
                                ),
                                c.text_muted,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.0))
                            .type_style(style)
                            .child(style.sample),
                    )
            }))
    }

    fn spacing_and_shape(theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let row = |name: &'static str, value: f32, visual: AnyElement| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(space::S3))
                .child(
                    div()
                        .w(px(200.0))
                        .flex()
                        .flex_col()
                        .child(div().type_style(&typography::SMALL).child(name))
                        .child(caption(format!("{value} px"), c.text_muted)),
                )
                .child(visual)
        };
        let spacing = SPACING.iter().map(move |t| {
            row(
                t.name,
                t.px,
                div()
                    .w(px(t.px.max(1.0)))
                    .h(px(12.0))
                    .rounded(px(radius::SM))
                    .bg(c.accent_solid)
                    .into_any_element(),
            )
        });
        let radii = grid(120.0).children(RADII.iter().map(move |t| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(space::S1))
                .child(
                    div()
                        .w(px(96.0))
                        .h(px(64.0))
                        .rounded(px(t.px))
                        .border_2()
                        .border_color(c.accent_solid)
                        .bg(c.accent_subtle),
                )
                .child(div().type_style(&typography::SMALL).child(t.name))
                .child(caption(format!("{} px", t.px), c.text_muted))
        }));
        let layout = div()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .children(LAYOUT.iter().map(move |t| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .w(px(220.0))
                            .type_style(&typography::SMALL)
                            .child(t.name),
                    )
                    .child(caption(format!("{} px · {}", t.px, t.usage), c.text_muted))
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(div().flex().flex_col().gap(px(space::S2)).children(spacing))
            .child(
                div()
                    .type_style(&typography::TITLE_3)
                    .child("Corner radius"),
            )
            .child(radii)
            .child(
                div()
                    .type_style(&typography::TITLE_3)
                    .child("Layout and size classes"),
            )
            .child(layout)
    }

    fn depth(&self, theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let pressed = theme.shadow(Elevation::Pressed);
        let glow = theme.shadow(Elevation::FocusGlow);
        let cards = DEPTH.iter().map(|&(elevation, label)| {
            let surface = match elevation {
                Elevation::Overlay | Elevation::Modal | Elevation::Drag => c.bg_overlay,
                Elevation::Button | Elevation::Pressed => c.accent_solid,
                _ => c.bg_raised,
            };
            let on_accent = matches!(elevation, Elevation::Button | Elevation::Pressed);
            div()
                .flex_basis(px(168.0))
                .flex_grow(1.0)
                .max_w(px(240.0))
                .h(px(96.0))
                .flex()
                .flex_col()
                .justify_end()
                .p(px(space::S3))
                .rounded(px(radius::LG))
                .when(elevation != Elevation::FocusGlow && !on_accent, |d| {
                    d.border_1().border_color(c.border_subtle)
                })
                .bg(surface)
                .shadow(theme.shadow(elevation))
                .child(
                    div()
                        .type_style(&typography::SMALL)
                        .text_color(if on_accent {
                            c.text_on_accent
                        } else {
                            c.text_primary
                        })
                        .child(label),
                )
                .child(caption(
                    shadow_token(elevation).name,
                    if on_accent {
                        c.text_on_accent
                    } else {
                        c.text_muted
                    },
                ))
        });
        let button = div()
            .id("press-demo")
            .track_focus(&self.press_focus)
            .role(Role::Button)
            .aria_label("Press me: primary button demo")
            .cursor_pointer()
            .relative()
            .px(px(space::S3))
            .py(px(space::S1_5))
            .rounded(px(radius::MD))
            .bg(c.accent_solid)
            .text_color(c.text_on_accent)
            .type_style(&typography::BODY_STRONG)
            .shadow(theme.shadow(Elevation::Button))
            .hover(move |s| s.bg(c.accent_solid_hover))
            .active(move |s| s.shadow(pressed.clone()).top(px(1.0)))
            .focus_visible(move |s| s.shadow(glow.clone()))
            .child("Press me");
        div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(caption(
                "One light source above: two shadow layers per level, a hairline edge, rim light in dark, outlines in high contrast.",
                c.text_muted,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S8))
                    .p(px(space::S6))
                    .rounded(px(radius::LG))
                    .bg(c.bg_app)
                    .children(cards),
            )
            .child(div().flex().child(button))
    }

    fn motion(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let reduce = cx.reduce_motion();
        let generation = self.play_generation;
        let target = if self.springs_on { 1.0_f32 } else { 0.0 };
        let track = |label: String, usage: &'static str, dot: AnyElement| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(space::S3))
                .child(
                    div()
                        .flex_basis(px(220.0))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .child(div().type_style(&typography::SMALL).child(label))
                        .child(caption(usage, c.text_muted)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.0))
                        .h(px(24.0))
                        .relative()
                        .rounded(px(radius::FULL))
                        .bg(c.bg_sunken)
                        .border_1()
                        .border_color(c.border_subtle)
                        .child(dot),
                )
        };
        let dot = || {
            div()
                .absolute()
                .top(px(3.0))
                .size(px(16.0))
                .rounded(px(radius::FULL))
                .bg(c.accent_solid)
        };
        let easings = EASINGS.iter().enumerate().map(|(i, token)| {
            let curve = token.curve;
            track(
                format!("{} (shown over 1.2 s)", token.name),
                token.usage,
                dot()
                    .with_animation(
                        ("ease", generation * 100 + i),
                        gpui::Animation::new(motion::LOOP).with_easing(curve.easing()),
                        |d, t| d.left(relative(t * 0.9)),
                    )
                    .into_any_element(),
            )
        });
        let durations = DURATIONS.iter().take(6).enumerate().map(|(i, token)| {
            track(
                format!("{} · {} ms", token.name, token.duration.as_millis()),
                token.usage,
                dot()
                    .with_animation(
                        ("duration", generation * 100 + i),
                        gpui::Animation::new(token.duration)
                            .with_easing(motion::EASE_STANDARD.easing()),
                        |d, t| d.left(relative(t * 0.9)),
                    )
                    .into_any_element(),
            )
        });
        let springs = SPRINGS.iter().enumerate().map(|(i, token)| {
            track(
                token.name.to_owned(),
                token.usage,
                dot()
                    .with_spring(
                        ("spring", i),
                        SpringAnimation::new(token.config)
                            .to(target)
                            .with_epsilon(0.001),
                        |d, v: f32| d.left(relative(v * 0.9)),
                    )
                    .into_any_element(),
            )
        });
        let button = |id: &'static str, focus: &FocusHandle, label: &'static str| {
            control(id, focus, Role::Button, &theme)
                .aria_label(label)
                .bg(c.bg_hover)
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .when(reduce, |d| {
                d.child(caption(
                    "Reduce motion is on: animations show their end state.",
                    c.warning_text,
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S2))
                    .child(
                        button(
                            "play-motion",
                            &self.play_focus,
                            "Play easing and duration demos",
                        )
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.play_generation += 1;
                            cx.notify();
                        })),
                    )
                    .child(
                        button("toggle-springs", &self.spring_focus, "Toggle springs").on_click(
                            cx.listener(|view, _, _, cx| {
                                view.springs_on = !view.springs_on;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(div().type_style(&typography::TITLE_3).child("Easing"))
            .children(easings)
            .child(div().type_style(&typography::TITLE_3).child("Durations"))
            .children(durations)
            .child(div().type_style(&typography::TITLE_3).child("Springs"))
            .children(springs)
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.size_class = SizeClass::of(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let header = self.render_header(window, cx);
        let sections = vec![
            self.section(0, &theme, Self::colours(&theme)),
            self.section(1, &theme, Self::contrast(&theme)),
            self.section(2, &theme, Self::type_ramp(&theme)),
            self.section(3, &theme, Self::spacing_and_shape(&theme)),
            self.section(4, &theme, self.depth(&theme)),
            self.section(5, &theme, self.motion(cx)),
        ];
        let content = div()
            .id("gallery-content")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(sections);

        div()
            .id("gallery")
            .track_focus(&self.root_focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.size_class == SizeClass::Wide, |d| {
                        d.child(self.render_index(cx))
                    })
                    .child(content),
            )
    }
}

/// Opens the Gallery in its own window.
pub fn open(cx: &mut App) -> anyhow::Result<()> {
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(1100.0), px(820.0)),
            cx,
        ))),
        window_min_size: Some(crate::responsive::window_min_size()),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Kizuna Gallery".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| Gallery::new(window, cx));
        let root = view.read(cx).root_focus().clone();
        window.focus(&root, cx);
        view
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Variant;
    use gpui::{KeyUpEvent, Keystroke, TestAppContext, size};

    fn press(cx: &mut gpui::VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_theme_switch_works_from_the_keyboard(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (view, cx) = cx.add_window_view(Gallery::new);
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();

        // Follow system → Light → Dark: two tabs, then Enter.
        cx.simulate_keystrokes("tab tab tab");
        cx.update(|window, cx| {
            assert!(
                view.read(cx)
                    .theme_focus(ThemePreference::Dark)
                    .is_focused(window)
            );
        });
        press(cx, "enter");
        cx.update(|_, cx| {
            assert_eq!(theme::preference(cx), ThemePreference::Dark);
            assert_eq!(cx.theme().variant, Variant::Dark);
        });

        cx.simulate_keystrokes("tab");
        press(cx, "space");
        cx.update(|_, cx| assert_eq!(cx.theme().variant, Variant::HighContrast));
    }

    #[gpui::test]
    fn the_layout_adapts_to_the_window_size(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (view, cx) = cx.add_window_view(Gallery::new);
        for (width, class) in [
            (1200.0, SizeClass::Wide),
            (800.0, SizeClass::Medium),
            (360.0, SizeClass::Compact),
        ] {
            cx.simulate_resize(size(px(width), px(700.0)));
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(view.read(cx).size_class(), class, "{width} px"));
        }
        // Every theme renders at the minimum size without panicking.
        for preference in ThemePreference::ALL {
            cx.update(|_, cx| theme::set_preference(preference, cx));
            cx.run_until_parked();
        }
    }
}
