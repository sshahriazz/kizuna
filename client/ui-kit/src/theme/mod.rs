//! The theme: every token of one identity, theme and density, resolved once (colours as GPUI
//! colours, shadow lists built, the ramp scaled) and read by every screen through `cx.theme()`.
//! Screens only ever read tokens: the theme never says which identity it came from, so nothing
//! outside the token layer can branch on it. Structure that differs by identity is a token too
//! ([`Variants`], small enums).

mod color;
mod motion;
mod preference;
mod sample;
mod shadows;
mod state;
mod tone;

use gpui::{BoxShadow, Hsla, Pixels};

use crate::fonts::platform_fallbacks;
use crate::responsive::WindowClass;
use crate::tokens::{
    ColorSet, CornerSet, Density, IconStyle, Identity, Layout, LineSet, RadiusSet, ShadowSet,
    Sizes, Space, TypeSet, Variant, Variants,
};
use crate::typography::{FamilyWeight, RampSource, TypeStyle};

pub use color::{hsla, over, stored};
pub use motion::Motion;
pub use preference::{Contrast, Mode, OsAppearance, Preferences};
pub use sample::{IdentitySample, identity_sample};
pub use shadows::Elevation;
pub use state::{
    ActiveTheme, init, observe_system_appearance, preferences, set_increase_contrast,
    set_motion_zeroed, set_preferences, set_system_appearance, set_text_scale, text_scale,
};
pub use tone::{Tone, ToneColors};

/// One identity × theme × density, at one font-size setting.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub colors: ColorSet<Hsla>,
    pub space: Space,
    pub size: Sizes,
    pub layout: Layout,
    pub radius: RadiusSet<Pixels>,
    pub corner: CornerSet<crate::tokens::Corner>,
    pub line: LineSet<Pixels>,
    /// Every shadow token as GPUI shadows, built once per theme.
    pub shadow: ShadowSet<Vec<BoxShadow>>,
    pub motion: Motion,
    /// The type ramp, scaled by the font-size setting.
    pub text: TypeSet<TypeStyle>,
    pub icons: IconStyle,
    /// The structure this identity draws where identities differ (docs/04 §9.0).
    pub variants: Variants,
    /// Avatar initials' font, at `initials_size_factor` × the avatar.
    pub initials: FamilyWeight,
    pub initials_size_factor: f32,
    /// A rail tile's monogram font, at `tile_monogram_size_factor` × the tile.
    pub tile_monogram: FamilyWeight,
    pub tile_monogram_size_factor: f32,
    /// A title the title face can't draw is drawn whole in this (docs/04 §3.1).
    pub title_fallback: FamilyWeight,
    /// The people hues' names (`avatar-1` … `avatar-16`, then `avatar-self`): a colour choice's
    /// words ([`crate::avatar::Hue::colour_name`]).
    pub hue_names: [&'static str; 17],
    /// The people slots in hue order, as a colour choice lists them
    /// ([`crate::avatar::Hue::people_in_order`]).
    pub people_order: [u8; 16],
    tones: [ToneColors; 6],
    edges: [Option<Hsla>; 5],
    /// The pane header in a short window (compact density's).
    short_header: Pixels,
    variant: Variant,
    density: Density,
    text_scale: f32,
}

impl Theme {
    /// Builds a theme (Settings previews may build one for any identity). `text_scale` is the
    /// font-size setting (clamped to 90–130 %; not a number: 100 %).
    #[must_use]
    pub fn new(identity: Identity, variant: Variant, density: Density, text_scale: f32) -> Self {
        let tokens = identity.tokens();
        let text_scale = clamp_text_scale(text_scale);
        let colors = tokens.colors.map(|values| hsla(values[variant.index()]));
        let scales = &tokens.density[density.index()];
        let ramp = RampSource {
            faces: &tokens.type_.faces,
            roles: &tokens.type_.roles,
            scale: text_scale,
            fallbacks: platform_fallbacks(),
        };
        Self {
            space: Space::new(scales),
            size: Sizes::new(scales),
            layout: Layout::new(scales),
            radius: tokens.radius,
            corner: tokens.corner,
            line: tokens.line,
            shadow: shadows::build(&tokens.shadows, variant),
            motion: Motion::of(&tokens.motion),
            text: ramp.build(),
            icons: tokens.icons,
            variants: tokens.variants,
            initials: ramp.font(tokens.type_.initials),
            initials_size_factor: tokens.type_.initials_size_factor,
            tile_monogram: ramp.font(tokens.type_.tile_monogram),
            tile_monogram_size_factor: tokens.type_.tile_monogram_size_factor,
            title_fallback: ramp.font(tokens.type_.title_fallback),
            hue_names: tokens.hue_names,
            people_order: tokens.people_order,
            tones: tone::tones(&colors),
            edges: shadows::edges(&colors, variant),
            short_header: tokens.density[Density::Compact.index()].layout_header,
            colors,
            variant,
            density,
            text_scale,
        }
    }

    /// Light, dark, or one of the high-contrast themes.
    #[must_use]
    pub const fn variant(&self) -> Variant {
        self.variant
    }

    #[must_use]
    pub const fn density(&self) -> Density {
        self.density
    }

    /// The font-size setting this theme was built at.
    #[must_use]
    pub const fn text_scale(&self) -> f32 {
        self.text_scale
    }

    /// A status or accent triplet (docs/04 §2.2).
    #[must_use]
    pub const fn tone(&self, tone: Tone) -> &ToneColors {
        &self.tones[tone as usize]
    }

    /// The shadows of an elevation level.
    #[must_use]
    pub fn elevation(&self, elevation: Elevation) -> &[BoxShadow] {
        self.shadow.level(elevation)
    }

    /// The edge drawn around a level's surfaces, if it has one (docs/04 §4.1).
    #[must_use]
    pub const fn edge(&self, elevation: Elevation) -> Option<Hsla> {
        self.edges[elevation.level()]
    }

    /// Message text in this density (`body`, or `body-compact`).
    #[must_use]
    pub const fn message_text(&self) -> &TypeStyle {
        match self.density {
            Density::Comfortable => &self.text.body,
            Density::Compact => &self.text.body_compact,
        }
    }

    /// A mention inside message text in this density.
    #[must_use]
    pub const fn message_mention(&self) -> &TypeStyle {
        match self.density {
            Density::Comfortable => &self.text.body_mention,
            Density::Compact => &self.text.body_compact_mention,
        }
    }

    /// The pane header's height: compact density's in a short window.
    #[must_use]
    pub fn pane_header(&self, class: WindowClass) -> Pixels {
        if class.short {
            self.short_header
        } else {
            self.layout.header
        }
    }

    /// How much of the window the composer may grow to.
    #[must_use]
    pub const fn composer_max_fraction(&self, class: WindowClass) -> f32 {
        if class.short {
            self.layout.short_composer_max_fraction
        } else {
            self.layout.composer_max_fraction
        }
    }

    /// Avatar initials for an avatar `avatar` across.
    #[must_use]
    pub fn initials_style(&self, avatar: Pixels) -> TypeStyle {
        self.text
            .label
            .in_font(&self.initials)
            .sized(avatar * self.initials_size_factor)
    }

    /// A rail tile's monogram for a tile `tile` across.
    #[must_use]
    pub fn tile_monogram_style(&self, tile: Pixels) -> TypeStyle {
        self.text
            .label
            .in_font(&self.tile_monogram)
            .sized(tile * self.tile_monogram_size_factor)
    }
}

/// The font-size setting within 90–130 %; a value that isn't a number is 100 %.
pub(crate) fn clamp_text_scale(scale: f32) -> f32 {
    let [min, max] = crate::tokens::TEXT_SCALE;
    if scale.is_finite() {
        scale.clamp(min, max)
    } else {
        1.0
    }
}
