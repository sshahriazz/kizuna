//! The shapes the generated token data fills: one value of each kind the JSON has.

use std::time::Duration;

use gpui::{Pixels, SpringConfig};

use super::{
    ColorSet, CornerSet, DelaySet, DensitySet, DurationSet, EasingSet, Hex, IconMotion, LineSet,
    MoveSet, RadiusSet, ShadowSet, SpringSet, TypeSet, Variants,
};

/// Who an identity is (`meta` in the JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentityMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub kanji: &'static str,
    pub meaning: &'static str,
}

/// Everything one identity gives (docs/04 §0): its block of the JSON, plus the shared
/// motion values every identity carries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IdentityTokens {
    pub meta: IdentityMeta,
    /// Every colour token in the four themes, indexed by [`super::Variant::index`].
    pub colors: ColorSet<[Hex; 4]>,
    pub type_: TypeTokens,
    pub radius: RadiusSet<Pixels>,
    pub corner: CornerSet<Corner>,
    pub line: LineSet<Pixels>,
    /// Indexed by [`super::Density::index`].
    pub density: [DensitySet; 2],
    /// Layers in paint order (bottom first) in the four themes.
    pub shadows: ShadowSet<[&'static [ShadowLayer]; 4]>,
    pub motion: MotionTokens,
    /// The structure variants this identity draws (docs/04 §9.0).
    pub variants: Variants,
    /// The people hues' names (`avatar-1` … `avatar-16`, then `avatar-self`), as its part of
    /// docs/04 names them: what a colour choice is called ("Moss").
    pub hue_names: [&'static str; 17],
    /// The people slots (0-based) in hue order, going round from the accent: the order a colour
    /// choice lists them in (G39; its part's §2 table).
    pub people_order: [u8; 16],
    pub icons: IconStyle,
}

/// The corner of an avatar, a tile or a pill: `min(fraction × size, max)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub fraction: f32,
    /// No limit when `None`.
    pub max: Option<Pixels>,
}

impl Corner {
    /// The corner radius for something `size` tall (a pill's height, an avatar's side).
    #[must_use]
    pub fn radius(&self, size: Pixels) -> Pixels {
        let corner = size * self.fraction;
        self.max.map_or(corner, |max| corner.min(max))
    }
}

/// What a shadow layer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowRole {
    /// A drop shadow falling down from the surface.
    Drop,
    /// The rim light along a raised surface's top edge.
    // No identity's data draws a rim today, so a build without `test-support` (the Gallery's)
    // never constructs it; the generator still writes it when the tokens give one.
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    Rim,
    /// The high-contrast outline drawn instead of drops.
    Outline,
    /// The focus ring's halo (inside the control).
    Halo,
    /// The focus ring itself (inside the control).
    Ring,
}

/// One GPUI `BoxShadow` layer. `blur` is GPUI's blur radius, a Gaussian sigma (about half a
/// CSS blur); a zero blur is a crisp edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub role: ShadowRole,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub inset: bool,
    /// The colour token at the layer's opacity, already resolved.
    pub rgba: Hex,
}

impl ShadowLayer {
    #[must_use]
    pub const fn new(
        role: ShadowRole,
        [x, y, blur, spread]: [f32; 4],
        inset: bool,
        rgba: Hex,
    ) -> Self {
        Self {
            role,
            x,
            y,
            blur,
            spread,
            inset,
            rgba,
        }
    }
}

/// The three faces of an identity (docs/04 §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaceRole {
    /// Everything people read and type.
    Text,
    /// Names of places; may be the text face.
    Title,
    /// Code, and in some identities `caption`.
    Code,
}

/// A bundled style of a face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceStyle {
    pub weight: f32,
    pub italic: bool,
}

/// A face: its family and the bundled files that draw it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    /// The family GPUI asks for (name ID 16 where the file has one).
    pub family: &'static str,
    pub designer: &'static str,
    pub styles: &'static [FaceStyle],
    /// File names in `assets/fonts`.
    pub files: &'static [&'static str],
    /// The licence text's file name in `assets/fonts`.
    pub licence: &'static str,
    /// A Reserved Font Name: the files ship unmodified.
    pub reserved_name: Option<&'static str>,
}

impl Face {
    /// The bundled italic weight nearest to `weight`, if the face has italics.
    #[must_use]
    pub fn nearest_italic(&self, weight: f32) -> Option<f32> {
        self.styles
            .iter()
            .filter(|style| style.italic)
            .map(|style| style.weight)
            .min_by(|a, b| (a - weight).abs().total_cmp(&(b - weight).abs()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Faces {
    pub text: Face,
    pub title: Face,
    pub code: Face,
}

impl Faces {
    #[must_use]
    pub const fn get(&self, role: FaceRole) -> &Face {
        match role {
            FaceRole::Text => &self.text,
            FaceRole::Title => &self.title,
            FaceRole::Code => &self.code,
        }
    }
}

/// One role (or named variant) of the type ramp, in px at 100 % and comfortable density.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoleTokens {
    pub face: FaceRole,
    pub size: f32,
    pub line_height: f32,
    pub weight: f32,
    /// Tabular figures through the face's `tnum` feature.
    pub tnum: bool,
    /// The letter-spacing the identity would set (GPUI has none), in 1/100 em.
    pub tracking_wish: f32,
}

impl RoleTokens {
    #[must_use]
    pub const fn new(
        face: FaceRole,
        [size, line_height, weight]: [f32; 3],
        tnum: bool,
        tracking_wish: f32,
    ) -> Self {
        Self {
            face,
            size,
            line_height,
            weight,
            tnum,
            tracking_wish,
        }
    }
}

/// A face and weight for something drawn in another role's place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceWeight {
    pub face: FaceRole,
    pub weight: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeTokens {
    pub faces: Faces,
    pub roles: TypeSet<RoleTokens>,
    /// Avatar initials: their face and weight, at `initials_size_factor` × the avatar.
    pub initials: FaceWeight,
    pub initials_size_factor: f32,
    /// A rail tile's monogram, at `tile_monogram_size_factor` × the tile.
    pub tile_monogram: FaceWeight,
    pub tile_monogram_size_factor: f32,
    /// A title the title face can't draw is drawn whole in this (docs/04 §3.1).
    pub title_fallback: FaceWeight,
}

/// A Phosphor weight (docs/04 §8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconWeight {
    Thin,
    Light,
    Regular,
    Bold,
    Fill,
    Duotone,
}

impl IconWeight {
    /// The folder name under `assets/icons`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Light => "light",
            Self::Regular => "regular",
            Self::Bold => "bold",
            Self::Fill => "fill",
            Self::Duotone => "duotone",
        }
    }
}

/// Which weights an identity draws icons in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconStyle {
    pub weight: IconWeight,
    /// For the marks (check, x, plus, minus, dots).
    pub mark_weight: IconWeight,
    /// For the active set (a pinned pin, a saved bookmark).
    pub active_weight: IconWeight,
}

/// A duration with its entrance and exit times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurationPair {
    pub enter: Duration,
    pub exit: Duration,
}

impl DurationPair {
    pub const ZERO: Self = Self {
        enter: Duration::ZERO,
        exit: Duration::ZERO,
    };

    #[must_use]
    pub const fn ms(enter: u64, exit: u64) -> Self {
        Self {
            enter: Duration::from_millis(enter),
            exit: Duration::from_millis(exit),
        }
    }
}

/// An easing curve: cubic-bézier control points for `with_animation` (`None` is linear),
/// and the nearest GPUI easing for SVG timed transformations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EasingToken {
    pub cubic_bezier: Option<[f32; 4]>,
    pub svg: gpui::Easing,
}

/// The reaction burst.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burst {
    pub dots: u32,
    /// From and to.
    pub radius: [Pixels; 2],
    pub scale: [f32; 2],
    pub alpha: [f32; 2],
    pub emoji_from_scale: f32,
    pub emoji_max: Pixels,
}

/// The motion an identity gives (durations, curves, springs, icon motion, the burst).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionTokens {
    pub durations: DurationSet<DurationPair>,
    pub delays: DelaySet<Duration>,
    pub moves: MoveSet<Pixels>,
    pub easings: EasingSet<EasingToken>,
    pub springs: SpringSet<SpringConfig>,
    pub icon: IconMotion,
    pub burst: Burst,
}

/// When a spring counts as settled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringEpsilon {
    pub size: Pixels,
    pub offset: Pixels,
    pub opacity: f32,
}

/// The presence badge on avatars up to `up_to` (docs/04 §4, Sizes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresenceSize {
    pub up_to: Pixels,
    pub badge: Pixels,
    pub ring: Pixels,
}
