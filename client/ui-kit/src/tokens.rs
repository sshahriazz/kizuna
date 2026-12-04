//! Design tokens: the values of docs/04-DESIGN-LANGUAGE.md in Rust.
//!
//! `docs/design/design-tokens.json` is the source of truth; the snapshot test in
//! `tests/tokens_match_design.rs` fails if anything here drifts from it. Views use
//! these names (through [`crate::Theme`]) and never raw colours, sizes or durations.

/// A colour as `0xRRGGBBAA` (sRGB).
pub type Hex = u32;

pub const WHITE: Hex = 0xffff_ffff;
pub const BLACK: Hex = 0x0000_00ff;

/// Replaces the alpha byte of `hex`.
#[must_use]
pub const fn with_alpha(hex: Hex, alpha: u32) -> Hex {
    (hex & 0xffff_ff00) | (alpha & 0xff)
}

/// How solid something on its way is drawn (a message sending or queued,
/// §7.3): as faint as every text colour allows while still passing AA (7:1
/// in high contrast) on `bg-app`, in every theme (`contrast.rs` checks it);
/// its note ("Sending…") says the rest in words.
pub const PENDING_OPACITY: f32 = 0.85;

/// The steps of every colour scale.
pub const SCALE_STEPS: [u16; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

/// One OKLCH-generated colour scale (§2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale {
    pub name: &'static str,
    pub steps: [Hex; 11],
}

impl Scale {
    /// The colour at `step` (50, 100, …, 950).
    ///
    /// # Panics
    /// At compile time (all uses are `const`) if `step` is not a scale step.
    #[must_use]
    pub const fn at(&self, step: u16) -> Hex {
        let mut i = 0;
        while i < SCALE_STEPS.len() {
            if SCALE_STEPS[i] == step {
                return self.steps[i];
            }
            i += 1;
        }
        panic!("not a scale step");
    }
}

pub const NEUTRAL: Scale = Scale {
    name: "neutral",
    steps: [
        0xf4f7fcff, 0xeceef4ff, 0xdbdee4ff, 0xc4c7ceff, 0xa7abb3ff, 0x878c96ff, 0x6e737eff,
        0x595e67ff, 0x44484fff, 0x303339ff, 0x212327ff,
    ],
};
pub const INDIGO: Scale = Scale {
    name: "indigo",
    steps: [
        0xedf4ffff, 0xe4ecffff, 0xd3dbffff, 0xb8c2ffff, 0x97a3faff, 0x757eefff, 0x5b5ee3ff,
        0x4a4db9ff, 0x383b8eff, 0x272a66ff, 0x1b1d47ff,
    ],
};
pub const GREEN: Scale = Scale {
    name: "green",
    steps: [
        0xe3ffe8ff, 0xdbf7dfff, 0xc8e8cdff, 0xa8d5b0ff, 0x7ebc8aff, 0x4ba162ff, 0x0e8a40ff,
        0x0f7034ff, 0x0e5628ff, 0x0b3e1cff, 0x082a13ff,
    ],
};
pub const AMBER: Scale = Scale {
    name: "amber",
    steps: [
        0xfff3d4ff, 0xffebccff, 0xf3dab8ff, 0xe4c192ff, 0xcfa261ff, 0xb97f1bff, 0xa46200ff,
        0x865000ff, 0x673d00ff, 0x4a2b00ff, 0x341d00ff,
    ],
};
pub const RED: Scale = Scale {
    name: "red",
    steps: [
        0xffeae5ff, 0xffe1dcff, 0xffcfcaff, 0xfbb2abff, 0xee8b84ff, 0xdc5e59ff, 0xca3235ff,
        0xa52a2bff, 0x7f2121ff, 0x5b1817ff, 0x40100fff,
    ],
};
pub const SCALES: [Scale; 5] = [NEUTRAL, INDIGO, GREEN, AMBER, RED];

/// Dark-theme surfaces and edges, darkest first (`ink-0` … `ink-7`): rail,
/// sunken, sidebar, app, raised, overlay, then the two border steps. Each
/// surface is one visible step from its neighbours, so a card never melts
/// into the pane under it and an edge never matches a fill.
pub const INK: [Hex; 8] = [
    0x0b0d11ff, 0x0e1014ff, 0x101217ff, 0x15171dff, 0x1c1f26ff, 0x242832ff, 0x2a2e38ff, 0x3a3f4bff,
];

/// The ink that light-theme state layers are made of (a cool near-black).
pub const STATE_INK: Hex = 0x1b2133ff;

/// Light, dark and high contrast: the same design with different values (§1.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
    Light,
    Dark,
    HighContrast,
}

impl Variant {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::HighContrast];

    /// The theme id used in `design-tokens.json`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrast => "high-contrast",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::HighContrast => "High contrast",
        }
    }

    #[must_use]
    pub const fn pick<T: Copy>(self, light: T, dark: T, high_contrast: T) -> T {
        match self {
            Self::Light => light,
            Self::Dark => dark,
            Self::HighContrast => high_contrast,
        }
    }
}

/// One semantic colour token (§2.2) with its value in each variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorToken {
    pub name: &'static str,
    pub light: Hex,
    pub dark: Hex,
    pub high_contrast: Hex,
    pub usage: &'static str,
}

impl ColorToken {
    #[must_use]
    pub const fn value(&self, variant: Variant) -> Hex {
        variant.pick(self.light, self.dark, self.high_contrast)
    }
}

macro_rules! semantic_colors {
    ($( $field:ident $name:literal [$light:expr, $dark:expr, $hc:expr] $usage:literal; )*) => {
        /// Semantic colours of one variant, ready for GPUI.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Colors {
            $( #[doc = $usage] pub $field: gpui::Hsla, )*
        }

        /// Every semantic colour token, in design-document order.
        pub const COLOR_TOKENS: &[ColorToken] = &[
            $( ColorToken { name: $name, light: $light, dark: $dark, high_contrast: $hc, usage: $usage }, )*
        ];

        impl Colors {
            #[must_use]
            pub fn of(variant: Variant) -> Self {
                Self { $( $field: hsla(variant.pick($light, $dark, $hc)), )* }
            }
        }
    };
}

/// `Hex` → GPUI colour.
#[must_use]
pub fn hsla(hex: Hex) -> gpui::Hsla {
    gpui::rgba(hex).into()
}

/// The semantic token named `name` (`bg-app`, `text-primary`, …).
#[must_use]
pub fn color_token(name: &str) -> Option<&'static ColorToken> {
    COLOR_TOKENS.iter().find(|t| t.name == name)
}

semantic_colors! {
    bg_app "bg-app" [WHITE, INK[3], BLACK] "Main pane and message list background (surface 0).";
    bg_sidebar "bg-sidebar" [0xf1f3f8ff, INK[2], BLACK] "Channel sidebar background: one step back from bg-app.";
    bg_rail "bg-rail" [0xe7eaf0ff, INK[0], BLACK] "Workspace rail background: the furthest back.";
    bg_raised "bg-raised" [WHITE, INK[4], 0x0f1115ff] "Cards, attachments, the composer (surface 1): one step up from bg-app; always with border-subtle.";
    bg_sunken "bg-sunken" [0xf6f7faff, INK[1], BLACK] "Text inputs and code blocks: set into the surface.";
    bg_hover "bg-hover" [with_alpha(STATE_INK, 0x0b), with_alpha(WHITE, 0x0e), with_alpha(WHITE, 0x24)] "State layer: hovered rows, items and ghost buttons. Translucent, so it reads on every surface and a chip inside a hovered row stays distinct.";
    bg_control "bg-control" [with_alpha(STATE_INK, 0x10), with_alpha(WHITE, 0x14), with_alpha(WHITE, 0x1a)] "Resting fill of secondary buttons, chips, tags and inline code (translucent, like bg-hover).";
    bg_pressed "bg-pressed" [with_alpha(STATE_INK, 0x1c), with_alpha(WHITE, 0x21), with_alpha(WHITE, 0x38)] "State layer: pressed, and hovered chips or secondary buttons.";
    bg_selected "bg-selected" [INDIGO.at(100), with_alpha(0x7c84f5ff, 0x3d), INDIGO.at(900)] "Selected channel or row; text-primary sits on it.";
    border_subtle "border-subtle" [0xdfe2e8ff, INK[6], NEUTRAL.at(600)] "Dividers and card edges (never the same as a fill).";
    border_strong "border-strong" [NEUTRAL.at(300), INK[7], NEUTRAL.at(400)] "Emphasised dividers; the edge of floating toolbars and menus.";
    border_control "border-control" [NEUTRAL.at(500), NEUTRAL.at(600), NEUTRAL.at(300)] "Input, checkbox and toggle outlines (≥3:1 on bg-app).";
    text_primary "text-primary" [NEUTRAL.at(950), NEUTRAL.at(100), WHITE] "Body text and names on every surface (≥4.5:1).";
    text_secondary "text-secondary" [NEUTRAL.at(800), NEUTRAL.at(300), NEUTRAL.at(100)] "Secondary labels.";
    text_muted "text-muted" [NEUTRAL.at(700), NEUTRAL.at(400), NEUTRAL.at(200)] "Timestamps, hints, muted channels (≥4.5:1 on bg-app and bg-sidebar).";
    text_disabled "text-disabled" [NEUTRAL.at(400), NEUTRAL.at(700), NEUTRAL.at(700)] "Disabled controls only (exempt from contrast; pair with a tooltip).";
    accent_solid "accent-solid" [INDIGO.at(600), INDIGO.at(600), INDIGO.at(400)] "Primary buttons, active toggles, unread pills.";
    accent_solid_hover "accent-solid-hover" [INDIGO.at(700), INDIGO.at(700), INDIGO.at(300)] "Primary hover/pressed: always deeper, never lighter.";
    accent_subtle "accent-subtle" [INDIGO.at(50), INDIGO.at(950), INDIGO.at(950)] "Accent-tinted backgrounds.";
    accent_text "accent-text" [INDIGO.at(700), INDIGO.at(300), INDIGO.at(200)] "Links and accent labels on bg-app (≥4.5:1).";
    text_on_accent "text-on-accent" [WHITE, WHITE, BLACK] "Text and icons on accent-solid (5.05:1 light and dark).";
    focus_ring "focus-ring" [INDIGO.at(500), INDIGO.at(400), INDIGO.at(300)] "2-px keyboard focus ring, 2-px offset (≥3:1).";
    mention_bg "mention-bg" [INDIGO.at(100), INDIGO.at(900), INDIGO.at(900)] "Background of a message that mentions you (plus a 2-px accent bar).";
    mention_text "mention-text" [INDIGO.at(800), INDIGO.at(200), INDIGO.at(100)] "@mention text on mention-bg.";
    success "success" [GREEN.at(600), GREEN.at(500), GREEN.at(500)] "Success icons and dots.";
    success_text "success-text" [GREEN.at(700), GREEN.at(400), GREEN.at(300)] "Success text on bg-app.";
    warning "warning" [AMBER.at(500), AMBER.at(400), AMBER.at(400)] "Warning icons and the offline/reconnecting banner.";
    warning_text "warning-text" [AMBER.at(700), AMBER.at(300), AMBER.at(200)] "Warning text on bg-app.";
    danger "danger" [RED.at(600), RED.at(500), RED.at(500)] "Destructive buttons and error icons.";
    danger_text "danger-text" [RED.at(700), RED.at(400), RED.at(300)] "Error text on bg-app.";
    danger_solid "danger-solid" [RED.at(600), RED.at(600), RED.at(300)] "Danger buttons (irreversible actions): a fill text-on-danger reads on.";
    danger_solid_hover "danger-solid-hover" [RED.at(700), RED.at(700), RED.at(200)] "Danger button hover/pressed.";
    text_on_danger "text-on-danger" [WHITE, WHITE, BLACK] "Text on danger-solid (5.23:1 light and dark).";
    presence_online "presence-online" [GREEN.at(600), GREEN.at(500), GREEN.at(500)] "Online: filled circle.";
    presence_idle "presence-idle" [AMBER.at(500), AMBER.at(400), AMBER.at(400)] "Idle: crescent.";
    presence_dnd "presence-dnd" [RED.at(600), RED.at(500), RED.at(500)] "Do not disturb: circle with a bar.";
    presence_offline "presence-offline" [NEUTRAL.at(500), NEUTRAL.at(600), NEUTRAL.at(500)] "Offline: hollow ring.";
    bg_overlay "bg-overlay" [WHITE, INK[5], 0x16181dff] "Menus, popovers, dialogs, floating toolbars (surface 2): one step up from bg-raised.";
    bg_sidebar_translucent "bg-sidebar-translucent" [with_alpha(0xf1f3f8ff, 0xcc), with_alpha(INK[2], 0xb3), BLACK] "Sidebar and rail over window vibrancy (macOS Blurred / Windows Mica); opaque fallback = bg-sidebar.";
    scrim "scrim" [with_alpha(0x090c12ff, 0x66), with_alpha(BLACK, 0x99), with_alpha(BLACK, 0xcc)] "Backdrop behind modals (level 4).";
    rim_light "rim-light" [with_alpha(WHITE, 0x00), with_alpha(WHITE, 0x0f), with_alpha(WHITE, 0x1a)] "Top-edge highlight on raised dark surfaces.";
    avatar_1 "avatar-1" [0xc03f3aff, 0xc03f3aff, 0x8f2a26ff] "Avatar fallback (red): initials in text-on-avatar, picked from the user ID.";
    avatar_2 "avatar-2" [0xb04f12ff, 0xb04f12ff, 0x7f3608ff] "Avatar fallback (orange): initials in text-on-avatar, picked from the user ID.";
    avatar_3 "avatar-3" [0x2e7d3bff, 0x2e7d3bff, 0x1d5a28ff] "Avatar fallback (green): initials in text-on-avatar, picked from the user ID.";
    avatar_4 "avatar-4" [0x08797fff, 0x08797fff, 0x00575cff] "Avatar fallback (teal): initials in text-on-avatar, picked from the user ID.";
    avatar_5 "avatar-5" [0x2f68b8ff, 0x2f68b8ff, 0x1f4c8cff] "Avatar fallback (blue): initials in text-on-avatar, picked from the user ID.";
    avatar_6 "avatar-6" [0x7a4cc0ff, 0x7a4cc0ff, 0x5a3494ff] "Avatar fallback (violet): initials in text-on-avatar, picked from the user ID.";
    avatar_7 "avatar-7" [0xb23a78ff, 0xb23a78ff, 0x86275aff] "Avatar fallback (pink): initials in text-on-avatar, picked from the user ID.";
    avatar_8 "avatar-8" [0x5052c8ff, 0x5052c8ff, 0x3a3c9cff] "Avatar fallback (indigo): initials in text-on-avatar, picked from the user ID.";
    text_on_avatar "text-on-avatar" [WHITE, WHITE, WHITE] "Initials on avatar-1 to avatar-8 (≥5:1; ≥8.2:1 in high contrast).";
    shimmer "shimmer" [with_alpha(WHITE, 0x99), with_alpha(WHITE, 0x0f), with_alpha(WHITE, 0x1a)] "The highlight that sweeps over skeleton blocks (bg-control) while loading.";
}

/// One shadow layer: offset, blur, spread, colour (RGB) with its alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    /// `0xRRGGBB`.
    pub rgb: u32,
    pub alpha: f32,
    pub inset: bool,
}

const fn drop(y: f32, blur: f32, rgb: u32, alpha: f32) -> ShadowLayer {
    ShadowLayer {
        x: 0.0,
        y,
        blur,
        spread: 0.0,
        rgb,
        alpha,
        inset: false,
    }
}
const fn outline(spread: f32, rgb: u32, alpha: f32) -> ShadowLayer {
    ShadowLayer {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread,
        rgb,
        alpha,
        inset: false,
    }
}
const fn inset(y: f32, blur: f32, spread: f32, rgb: u32, alpha: f32) -> ShadowLayer {
    ShadowLayer {
        x: 0.0,
        y,
        blur,
        spread,
        rgb,
        alpha,
        inset: true,
    }
}

/// Shadow ink in light themes (`ink-1`, the dark-theme app background).
const LIGHT_INK: u32 = 0x101319;
const WHITE_RGB: u32 = 0xffffff;
/// The rim light: a 1-px white top edge on raised dark surfaces.
const RIM: ShadowLayer = inset(1.0, 0.0, 0.0, WHITE_RGB, 0.06);
const HC_RIM: ShadowLayer = inset(1.0, 0.0, 0.0, WHITE_RGB, 0.10);

/// Elevation and tactile shadows (§4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Elevation {
    /// Level 0, base: panes and list rows (border only).
    Base,
    /// Level 1: cards, attachments, composer, hover toolbar.
    Raised,
    /// Level 2: hovered card, focused composer, selected attachment.
    Lifted,
    /// Level 3: menus, popovers, tooltips, emoji picker.
    Overlay,
    /// Level 4: dialogs and the quick switcher (over `scrim`).
    Modal,
    /// Level 5: an item being dragged.
    Drag,
    /// A primary button at rest (pressable).
    Button,
    /// A pressed button (the surface sinks).
    Pressed,
    /// A focused field: 2-px ring plus a soft accent glow, outside.
    FocusGlow,
    /// Keyboard focus on a control: a 2-px ring with a 2-px halo inside
    /// it, drawn inside the control's bounds so neighbours can't cover it
    /// and containers can't clip it.
    FocusRing,
}

/// A shadow token: its layers in each variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowToken {
    pub name: &'static str,
    pub elevation: Elevation,
    pub light: &'static [ShadowLayer],
    pub dark: &'static [ShadowLayer],
    pub high_contrast: &'static [ShadowLayer],
}

impl ShadowToken {
    #[must_use]
    pub const fn layers(&self, variant: Variant) -> &'static [ShadowLayer] {
        variant.pick(self.light, self.dark, self.high_contrast)
    }
}

pub const SHADOWS: &[ShadowToken] = &[
    ShadowToken {
        name: "shadow-0",
        elevation: Elevation::Base,
        light: &[],
        dark: &[],
        high_contrast: &[],
    },
    ShadowToken {
        name: "shadow-1",
        elevation: Elevation::Raised,
        light: &[
            drop(1.0, 1.0, LIGHT_INK, 0.04),
            drop(1.0, 3.0, LIGHT_INK, 0.08),
        ],
        dark: &[drop(1.0, 2.0, 0, 0.40), RIM],
        high_contrast: &[outline(1.0, WHITE_RGB, 0.18), HC_RIM],
    },
    ShadowToken {
        name: "shadow-2",
        elevation: Elevation::Lifted,
        light: &[
            drop(2.0, 4.0, LIGHT_INK, 0.05),
            drop(6.0, 16.0, LIGHT_INK, 0.10),
        ],
        dark: &[drop(2.0, 6.0, 0, 0.45), drop(8.0, 20.0, 0, 0.35), RIM],
        high_contrast: &[outline(1.0, WHITE_RGB, 0.24), HC_RIM],
    },
    ShadowToken {
        name: "shadow-3",
        elevation: Elevation::Overlay,
        light: &[
            drop(4.0, 8.0, LIGHT_INK, 0.06),
            drop(14.0, 32.0, LIGHT_INK, 0.14),
        ],
        dark: &[drop(6.0, 14.0, 0, 0.50), drop(18.0, 40.0, 0, 0.45), RIM],
        high_contrast: &[outline(1.0, WHITE_RGB, 0.30), HC_RIM],
    },
    ShadowToken {
        name: "shadow-4",
        elevation: Elevation::Modal,
        light: &[
            drop(8.0, 16.0, LIGHT_INK, 0.08),
            drop(28.0, 64.0, LIGHT_INK, 0.20),
        ],
        dark: &[drop(10.0, 24.0, 0, 0.55), drop(32.0, 72.0, 0, 0.60), RIM],
        high_contrast: &[outline(1.0, WHITE_RGB, 0.36), HC_RIM],
    },
    ShadowToken {
        name: "shadow-5",
        elevation: Elevation::Drag,
        light: &[
            drop(12.0, 24.0, LIGHT_INK, 0.12),
            drop(40.0, 80.0, LIGHT_INK, 0.26),
        ],
        dark: &[drop(14.0, 32.0, 0, 0.60), drop(44.0, 96.0, 0, 0.70), RIM],
        high_contrast: &[outline(2.0, WHITE_RGB, 0.45), HC_RIM],
    },
    ShadowToken {
        name: "shadow-button",
        elevation: Elevation::Button,
        light: &[
            drop(1.0, 2.0, LIGHT_INK, 0.12),
            inset(1.0, 0.0, 0.0, WHITE_RGB, 0.16),
        ],
        dark: &[
            drop(1.0, 2.0, 0, 0.50),
            inset(1.0, 0.0, 0.0, WHITE_RGB, 0.14),
        ],
        high_contrast: &[inset(0.0, 0.0, 1.0, WHITE_RGB, 0.35)],
    },
    ShadowToken {
        name: "shadow-pressed",
        elevation: Elevation::Pressed,
        light: &[inset(1.0, 2.0, 0.0, LIGHT_INK, 0.16)],
        dark: &[inset(1.0, 2.0, 0.0, 0, 0.50)],
        high_contrast: &[inset(0.0, 0.0, 2.0, WHITE_RGB, 0.35)],
    },
    ShadowToken {
        name: "glow-focus",
        elevation: Elevation::FocusGlow,
        light: &[outline(2.0, 0x5b5ee3, 0.95), outline(5.0, 0x5b5ee3, 0.22)],
        dark: &[outline(2.0, 0x97a3fa, 0.95), outline(5.0, 0x757eef, 0.28)],
        high_contrast: &[outline(2.0, WHITE_RGB, 1.0), outline(5.0, 0xb8c2ff, 0.45)],
    },
    ShadowToken {
        name: "ring-focus",
        elevation: Elevation::FocusRing,
        // The halo is listed first: inset layers paint in order, so the ring
        // lands on top of it and the halo shows as the 2 px inside the ring.
        light: &[
            inset(0.0, 0.0, 4.0, WHITE_RGB, 1.0),
            inset(0.0, 0.0, 2.0, 0x5b5ee3, 1.0),
        ],
        dark: &[
            inset(0.0, 0.0, 4.0, LIGHT_INK, 1.0),
            inset(0.0, 0.0, 2.0, 0x97a3fa, 1.0),
        ],
        high_contrast: &[
            inset(0.0, 0.0, 4.0, 0, 1.0),
            inset(0.0, 0.0, 2.0, WHITE_RGB, 1.0),
        ],
    },
];

/// The shadow token for `elevation`.
#[must_use]
pub fn shadow_token(elevation: Elevation) -> &'static ShadowToken {
    SHADOWS
        .iter()
        .find(|t| t.elevation == elevation)
        .unwrap_or(&SHADOWS[0])
}

/// A named length in pixels (spacing, radius, layout).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeToken {
    pub name: &'static str,
    pub px: f32,
    pub usage: &'static str,
}

/// Spacing scale on the 4-px grid (§4).
pub mod space {
    pub const S0: f32 = 0.0;
    pub const S0_5: f32 = 2.0;
    pub const S1: f32 = 4.0;
    pub const S1_5: f32 = 6.0;
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S5: f32 = 20.0;
    pub const S6: f32 = 24.0;
    pub const S8: f32 = 32.0;
    pub const S10: f32 = 40.0;
    pub const S12: f32 = 48.0;
    pub const S16: f32 = 64.0;
}

pub const SPACING: &[SizeToken] = &[
    SizeToken {
        name: "space-0",
        px: space::S0,
        usage: "No gap.",
    },
    SizeToken {
        name: "space-0-5",
        px: space::S0_5,
        usage: "Hairline nudges, icon optical alignment.",
    },
    SizeToken {
        name: "space-1",
        px: space::S1,
        usage: "Tight inline gaps (icon to label).",
    },
    SizeToken {
        name: "space-1-5",
        px: space::S1_5,
        usage: "Button vertical padding.",
    },
    SizeToken {
        name: "space-2",
        px: space::S2,
        usage: "Default inline gap; compact group gap.",
    },
    SizeToken {
        name: "space-3",
        px: space::S3,
        usage: "Button horizontal padding; avatar-to-text gap; code block padding.",
    },
    SizeToken {
        name: "space-4",
        px: space::S4,
        usage: "Card padding; message group gap (comfortable).",
    },
    SizeToken {
        name: "space-5",
        px: space::S5,
        usage: "Section spacing inside panels.",
    },
    SizeToken {
        name: "space-6",
        px: space::S6,
        usage: "Panel padding.",
    },
    SizeToken {
        name: "space-8",
        px: space::S8,
        usage: "Layout gaps between regions.",
    },
    SizeToken {
        name: "space-10",
        px: space::S10,
        usage: "Large layout gaps.",
    },
    SizeToken {
        name: "space-12",
        px: space::S12,
        usage: "Empty-state spacing.",
    },
    SizeToken {
        name: "space-16",
        px: space::S16,
        usage: "Onboarding hero spacing.",
    },
];

/// Corner radii (§4): soft, not bubbly.
pub mod radius {
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 6.0;
    pub const LG: f32 = 8.0;
    pub const XL: f32 = 12.0;
    pub const FULL: f32 = 9999.0;
}

pub const RADII: &[SizeToken] = &[
    SizeToken {
        name: "radius-sm",
        px: radius::SM,
        usage: "Badges, inline code, small chips, tooltips.",
    },
    SizeToken {
        name: "radius-md",
        px: radius::MD,
        usage: "Buttons, inputs, menu items, sidebar rows.",
    },
    SizeToken {
        name: "radius-lg",
        px: radius::LG,
        usage: "Cards, popovers, attachments, composer, code blocks.",
    },
    SizeToken {
        name: "radius-xl",
        px: radius::XL,
        usage: "Modals and the quick switcher.",
    },
    SizeToken {
        name: "radius-full",
        px: radius::FULL,
        usage: "Avatars, presence dots, pills.",
    },
];

/// Fixed layout sizes (§5).
pub mod layout {
    pub const RAIL: f32 = 64.0;
    pub const SIDEBAR: f32 = 264.0;
    pub const MAIN_MIN: f32 = 480.0;
    pub const PANEL: f32 = 360.0;
    pub const TITLEBAR: f32 = 40.0;
    pub const HEADER: f32 = 48.0;
    pub const READING_MAX: f32 = 860.0;
    pub const WINDOW_MIN_WIDTH: f32 = 360.0;
    pub const WINDOW_MIN_HEIGHT: f32 = 480.0;
    /// Width from which the window is [`crate::SizeClass::Medium`].
    pub const BREAKPOINT_MEDIUM: f32 = 700.0;
    /// Width from which the window is [`crate::SizeClass::Wide`].
    pub const BREAKPOINT_WIDE: f32 = 900.0;
    /// Height below which the window is short (compact vertical rhythm).
    pub const BREAKPOINT_SHORT: f32 = 560.0;
}

pub const LAYOUT: &[SizeToken] = &[
    SizeToken {
        name: "layout-rail",
        px: layout::RAIL,
        usage: "Workspace rail width (fixed).",
    },
    SizeToken {
        name: "layout-sidebar",
        px: layout::SIDEBAR,
        usage: "Sidebar default (220–360, collapsible).",
    },
    SizeToken {
        name: "layout-main-min",
        px: layout::MAIN_MIN,
        usage: "Main pane minimum width.",
    },
    SizeToken {
        name: "layout-panel",
        px: layout::PANEL,
        usage: "Right panel default (320–520, closable).",
    },
    SizeToken {
        name: "layout-titlebar",
        px: layout::TITLEBAR,
        usage: "Title bar height.",
    },
    SizeToken {
        name: "layout-header",
        px: layout::HEADER,
        usage: "Channel header height.",
    },
    SizeToken {
        name: "layout-reading-max",
        px: layout::READING_MAX,
        usage: "Max reading width of the message list.",
    },
    SizeToken {
        name: "layout-window-min-width",
        px: layout::WINDOW_MIN_WIDTH,
        usage: "Smallest window width: every screen must stay usable here (one column).",
    },
    SizeToken {
        name: "layout-window-min-height",
        px: layout::WINDOW_MIN_HEIGHT,
        usage: "Smallest window height.",
    },
    SizeToken {
        name: "layout-breakpoint-medium",
        px: layout::BREAKPOINT_MEDIUM,
        usage: "From here: sidebar shown beside the main pane (below: compact, sidebar collapses to the rail).",
    },
    SizeToken {
        name: "layout-breakpoint-wide",
        px: layout::BREAKPOINT_WIDE,
        usage: "From here: right panel pushes the main pane (below: it overlays).",
    },
    SizeToken {
        name: "layout-breakpoint-short",
        px: layout::BREAKPOINT_SHORT,
        usage: "Below this window height: compact vertical rhythm (tighter headers, composer max 30 %).",
    },
];
