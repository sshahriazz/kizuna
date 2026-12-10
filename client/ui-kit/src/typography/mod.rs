//! The type ramp (docs/04 §3.2) resolved for one theme: each role's family, size, line height,
//! weight and figures, ready to apply. Sizes follow the font-size setting (90–130 %), with line
//! heights rounded to whole pixels after scaling. GPUI text has no letter-spacing, so tracking is
//! not applied (each identity's wish is kept in the tokens).

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{FontFallbacks, FontFeatures, FontStyle, FontWeight, Pixels, SharedString, Styled, px};

use crate::tokens::{FaceRole, FaceWeight, Faces, RoleTokens, TypeSet};

/// One role (or named variant) of the ramp, resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeStyle {
    pub family: SharedString,
    pub size: Pixels,
    pub line_height: Pixels,
    pub weight: FontWeight,
    /// `tnum` when the role sets tabular figures through the face's feature.
    pub features: FontFeatures,
    /// The script fallback put first (Linux CJK, docs/04 §3.4), if any.
    pub fallbacks: Option<FontFallbacks>,
    /// The bundled italic weight nearest this role's weight; `None` where the face is never
    /// italic (title, code).
    pub italic_weight: Option<FontWeight>,
    pub italic: bool,
}

impl TypeStyle {
    /// The role in italic (a style of a role, not a role), if its face has italics.
    #[must_use]
    pub fn italic(&self) -> Self {
        match self.italic_weight {
            Some(weight) => Self {
                weight,
                italic: true,
                ..self.clone()
            },
            None => self.clone(),
        }
    }
}

/// What every theme's ramp is built from.
pub(crate) struct RampSource<'a> {
    pub faces: &'a Faces,
    pub roles: &'a TypeSet<RoleTokens>,
    pub scale: f32,
    pub fallbacks: Option<FontFallbacks>,
}

impl RampSource<'_> {
    pub fn build(&self) -> TypeSet<TypeStyle> {
        let tnum = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        self.roles.map(|role| {
            let face = self.faces.get(role.face);
            let italic_weight = match role.face {
                FaceRole::Text => face.nearest_italic(role.weight).map(FontWeight),
                FaceRole::Title | FaceRole::Code => None,
            };
            TypeStyle {
                family: SharedString::new_static(face.family),
                size: px(role.size * self.scale),
                line_height: px((role.line_height * self.scale).round()),
                weight: FontWeight(role.weight),
                features: if role.tnum {
                    tnum.clone()
                } else {
                    FontFeatures::default()
                },
                fallbacks: self.fallbacks.clone(),
                italic_weight,
                italic: false,
            }
        })
    }

    /// A face and weight drawn at some other size (initials, monograms, the title fallback).
    pub fn font(&self, fw: FaceWeight) -> FamilyWeight {
        FamilyWeight {
            family: SharedString::new_static(self.faces.get(fw.face).family),
            weight: FontWeight(fw.weight),
        }
    }
}

/// A family and weight, for text whose size comes from elsewhere.
#[derive(Debug, Clone, PartialEq)]
pub struct FamilyWeight {
    pub family: SharedString,
    pub weight: FontWeight,
}

impl TypeStyle {
    /// This role drawn in another font at the same size and line height (the title fallback).
    #[must_use]
    pub fn in_font(&self, font: &FamilyWeight) -> Self {
        Self {
            family: font.family.clone(),
            weight: font.weight,
            italic_weight: None,
            italic: false,
            ..self.clone()
        }
    }

    /// This role for a title reading `text`: itself when its face draws `text` whole, otherwise
    /// the whole title in `fallback` (the theme's title fallback, docs/04 §3.1), so one name
    /// never mixes faces. A role already in the fallback's family stays as it is.
    #[must_use]
    pub fn for_title(&self, text: &SharedString, fallback: &FamilyWeight) -> Cow<'_, Self> {
        if self.family == fallback.family || crate::fonts::covers(&self.family, text) {
            Cow::Borrowed(self)
        } else {
            Cow::Owned(self.in_font(fallback))
        }
    }

    /// The same role with tabular figures through the face's `tnum` feature (§3.3): a count
    /// inside a label that is otherwise proportional (the jump pill's "12 new messages").
    #[must_use]
    pub fn tabular(&self) -> Self {
        Self {
            features: FontFeatures(Arc::new(vec![("tnum".into(), 1)])),
            ..self.clone()
        }
    }

    /// The same style at another size, with the line height as tall as the size rounded up
    /// (avatar initials and tile monograms: one line, centred).
    #[must_use]
    pub fn sized(&self, size: Pixels) -> Self {
        Self {
            size,
            line_height: px(f32::from(size).ceil()),
            ..self.clone()
        }
    }
}

/// Applies a [`TypeStyle`] to any styled element: `div().type_style(&theme.text.body)`.
pub trait TypographyExt: Styled + Sized {
    #[must_use]
    fn type_style(mut self, style: &TypeStyle) -> Self {
        let text = self.text_style();
        text.font_family = Some(style.family.clone());
        text.font_size = Some(style.size.into());
        text.line_height = Some(style.line_height.into());
        text.font_weight = Some(style.weight);
        text.font_features = Some(style.features.clone());
        text.font_fallbacks = style.fallbacks.clone();
        text.font_style = Some(if style.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        });
        self
    }
}

impl<T: Styled> TypographyExt for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Identity;

    fn ramp(identity: Identity, scale: f32) -> TypeSet<TypeStyle> {
        let tokens = identity.tokens();
        RampSource {
            faces: &tokens.type_.faces,
            roles: &tokens.type_.roles,
            scale,
            fallbacks: None,
        }
        .build()
    }

    #[test]
    fn scaling_multiplies_sizes_and_rounds_line_heights() {
        for identity in Identity::ALL {
            let roles = &identity.tokens().type_.roles;
            for scale in [0.9, 1.0, 1.15, 1.3] {
                let ramp = ramp(identity, scale);
                for (role, style) in roles.fields().iter().zip(ramp.fields()) {
                    assert_eq!(style.size, px(role.size * scale));
                    let lh = f32::from(style.line_height);
                    assert_eq!(lh, lh.round(), "{identity:?} at {scale}");
                }
            }
        }
    }

    #[test]
    fn only_the_text_face_turns_italic() {
        for identity in Identity::ALL {
            let ramp = ramp(identity, 1.0);
            assert!(
                ramp.body.italic().italic,
                "{identity:?}: body has an italic"
            );
            assert!(
                !ramp.code.italic().italic,
                "{identity:?}: code is never italic"
            );
            assert!(
                !ramp.title.italic().italic,
                "{identity:?}: titles are never italic"
            );
        }
    }

    #[test]
    fn a_title_its_face_cant_draw_is_drawn_whole_in_the_fallback() {
        for identity in Identity::ALL {
            let tokens = identity.tokens();
            let source = RampSource {
                faces: &tokens.type_.faces,
                roles: &tokens.type_.roles,
                scale: 1.0,
                fallbacks: None,
            };
            let (ramp, fallback) = (source.build(), source.font(tokens.type_.title_fallback));
            let latin = ramp.title.for_title(&"launch-plan".into(), &fallback);
            assert_eq!(
                *latin, ramp.title,
                "{identity:?}: Latin stays in the title face"
            );
            let han = ramp.title.for_title(&"設計 plan".into(), &fallback);
            if ramp.title.family == fallback.family {
                assert_eq!(
                    *han, ramp.title,
                    "{identity:?}: already the fallback's face"
                );
            } else {
                assert_eq!(
                    han.family, fallback.family,
                    "{identity:?}: the whole title falls back"
                );
                assert_eq!(han.weight, fallback.weight);
                assert_eq!(
                    (han.size, han.line_height),
                    (ramp.title.size, ramp.title.line_height)
                );
            }
        }
    }

    #[test]
    fn tabular_roles_carry_tnum() {
        let ramp = ramp(Identity::Matsuri, 1.0);
        assert_eq!(
            ramp.caption.features.tag_value_list(),
            &[("tnum".into(), 1)]
        );
        assert!(ramp.body.features.tag_value_list().is_empty());
    }
}
