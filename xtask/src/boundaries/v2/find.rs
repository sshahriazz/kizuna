//! What the v2 UI bans find in one file's (test-stripped) syntax: every
//! finding of every rule, wherever it is. Which rule applies to which
//! file is [`super::applies`]'s business.
//!
//! By syntax (`syn`), so comments and strings are not code. Macro bodies
//! are read as comma-separated expressions or as statements when they
//! parse as such (`vec![..]`, `format!(..)`, `assert!(..)`); one that does
//! not (a `macro_rules!`, a DSL) is skipped. Paths are read through the
//! crate's imports, aliases and globs ([`Aliases::resolved`]), so
//! `use gpui::px as size; size(8.)` is found.

use proc_macro2::Span;
use quote::ToTokens;
use syn::ext::IdentExt;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Block, Expr, ExprCall, ExprField, ExprMethodCall, ExprStruct, Field, File, ImplItemFn, ItemUse,
    Macro, Member, PatStruct, Path, Token, UseTree,
};

use super::values::{preset_size, raw};
use crate::boundaries::source_scan::Aliases;

/// The bans read from code (the file-length ban counts lines).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// A raw size, colour or duration.
    RawValue,
    /// A GPUI animation entry point.
    Animation,
    /// A name of the active identity.
    Identity,
    /// A struct (or enum variant) field holding a theme value.
    CachedTheme,
    /// GPUI's `a11y_synthetic_children`, the press core's one slot.
    A11ySlot,
    /// A kit state type (`Press`, `Paint`, `FocusRing`…): a feature never spells a state.
    KitState,
}

/// One banned spelling: its line, as written (tidied), and its rule.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub line: usize,
    pub rule: Rule,
    pub written: String,
}

/// GPUI's size constructors: `px(8.)`, `rems(1.5)`, `Pixels(8.)`, `Rems(1.5)`.
const SIZE_FNS: [&str; 4] = ["px", "rems", "Pixels", "Rems"];
/// Colour constructors, GPUI's and the kit's `theme::hsla(hex)`.
const COLOUR_FNS: [&str; 3] = ["rgb", "rgba", "hsla"];
/// GPUI's named colours (`gpui::red()`, `Hsla::white()`).
const NAMED_COLOURS: [&str; 9] = [
    "black",
    "white",
    "red",
    "green",
    "blue",
    "yellow",
    "opaque_grey",
    "transparent_black",
    "transparent_white",
];
/// GPUI's colour types, as struct literals or cached in fields.
const COLOUR_TYPES: [&str; 2] = ["Hsla", "Rgba"];
/// GPUI's resolved theme values besides colours, cached in fields.
const GPUI_VALUES: [&str; 3] = ["Hsla", "Rgba", "BoxShadow"];
/// The element slot only the kit's press core fills.
const A11Y_SLOT: &str = "a11y_synthetic_children";
/// The kit's state types, which only the kit names.
const KIT_STATES: [&str; 6] = ["Press", "Layers", "Paint", "Look", "Shadow", "FocusRing"];
/// `Duration`'s constructors.
const DURATION_FNS: [&str; 9] = [
    "new",
    "from_secs",
    "from_millis",
    "from_micros",
    "from_nanos",
    "from_secs_f32",
    "from_secs_f64",
    "from_mins",
    "from_hours",
];
/// GPUI's animation methods.
const ANIMATION_METHODS: [&str; 4] = [
    "with_animation",
    "with_animations",
    "with_spring",
    "request_animation_frame",
];
/// GPUI's animation types and traits, named through `gpui`.
const ANIMATION_TYPES: [&str; 5] = [
    "Animation",
    "AnimationExt",
    "AnimationElement",
    "SpringAnimation",
    "SpringConfig",
];
/// The kit's theme values: the theme, its resolved parts and the token sets.
const THEME_VALUES: [&str; 26] = [
    "Theme",
    "ToneColors",
    "Motion",
    "TypeStyle",
    "Layout",
    "Sizes",
    "Space",
    "ColorSet",
    "RadiusSet",
    "CornerSet",
    "LineSet",
    "ShadowSet",
    "TypeSet",
    "DurationSet",
    "DelaySet",
    "MoveSet",
    "EasingSet",
    "SpringSet",
    "DensitySet",
    "IconStyle",
    "Variants",
    // Motion values resolved from the theme (`kizuna_ui_kit::motion`): a view asks for its
    // row each render, so a reduce-motion, zeroed-motion or identity change reaches it.
    "Timing",
    "TransitionPolicy",
    "SpringPolicy",
    "PresencePolicy",
    "Entrance",
];

/// Every finding in `file`, sorted, once per line, rule and spelling. `in_kit`: the file is
/// the kit's, where `crate::`, `self::` and `super::` paths lead into the kit.
#[must_use]
pub fn findings(file: &File, aliases: &Aliases, in_kit: bool) -> Vec<Finding> {
    let mut scan = Scan {
        aliases,
        in_kit,
        out: Vec::new(),
    };
    scan.visit_file(file);
    let mut out = scan.out;
    out.sort();
    out.dedup();
    out
}

/// Tokens as written, without the printer's spaces (`px (8.)` → `px(8.)`).
#[must_use]
pub fn tidy(tokens: &impl ToTokens) -> String {
    let mut s = tokens.to_token_stream().to_string();
    for (from, to) in [
        (" :: ", "::"),
        (":: ", "::"),
        (" ::", "::"),
        (" (", "("),
        ("( ", "("),
        (" )", ")"),
        (" .", "."),
        (" ,", ","),
        (" <", "<"),
        ("< ", "<"),
        (" >", ">"),
        ("& ", "&"),
        ("! [", "!["),
        ("! (", "!("),
    ] {
        s = s.replace(from, to);
    }
    s
}

fn segments(path: &Path) -> Vec<String> {
    path.segments
        .iter()
        .map(|s| s.ident.unraw().to_string())
        .collect()
}

struct Scan<'a> {
    aliases: &'a Aliases,
    in_kit: bool,
    out: Vec<Finding>,
}

impl Scan<'_> {
    fn push(&mut self, span: Span, rule: Rule, written: String) {
        self.out.push(Finding {
            line: span.start().line,
            rule,
            written,
        });
    }

    fn resolved(&self, path: &[String]) -> Vec<Vec<String>> {
        self.aliases.resolved(path)
    }

    /// A resolved path that may lead into the kit: from `kizuna_ui_kit`, from the crate root
    /// in the kit, or no import at all (a glob's, or the prelude's).
    fn kit(&self, e: &[String]) -> bool {
        e.len() == 1
            || e[0] == "kizuna_ui_kit"
            || (self.in_kit && matches!(e[0].as_str(), "crate" | "self" | "super"))
    }

    /// A resolved path that may lead into GPUI (or the kit, which re-exports it).
    fn gpui(&self, e: &[String]) -> bool {
        e[0] == "gpui" || self.kit(e)
    }

    /// The identity's names in a path (or `use`): `Identity`, the kit's.
    fn names_identity(&self, segs: &[String]) -> bool {
        self.resolved(segs).iter().any(|e| {
            e.iter().any(|s| s == "Identity")
                && (self.in_kit || e[0] == "kizuna_ui_kit" || e[0] == "Identity")
        })
    }

    /// `theme::preferences`, the kit's: as a callee, or imported.
    fn names_preferences(&self, segs: &[String]) -> bool {
        self.resolved(segs).iter().any(|e| {
            e.len() >= 2
                && e.last().is_some_and(|l| l == "preferences")
                && (e[0] == "kizuna_ui_kit" || self.in_kit)
        })
    }

    fn check_path(&mut self, segs: &[String], span: Span, written: &str, imported: bool) {
        if self.names_identity(segs)
            || (imported && self.names_preferences(segs))
            || segs.last().is_some_and(|l| l == "shown_identity")
        {
            self.push(span, Rule::Identity, written.to_owned());
        }
        let animation = self.resolved(segs).iter().any(|e| {
            e[0] == "gpui"
                && e.iter().any(|s| {
                    ANIMATION_TYPES.contains(&s.as_str()) || ANIMATION_METHODS.contains(&s.as_str())
                })
        });
        if animation {
            self.push(span, Rule::Animation, written.to_owned());
        }
        if segs.iter().any(|s| s == A11Y_SLOT) {
            self.push(span, Rule::A11ySlot, written.to_owned());
        }
        let state = self
            .resolved(segs)
            .iter()
            .any(|e| self.kit(e) && e.iter().any(|s| KIT_STATES.contains(&s.as_str())));
        if state {
            self.push(span, Rule::KitState, written.to_owned());
        }
    }

    fn check_use(&mut self, prefix: &mut Vec<String>, tree: &UseTree, span: Span) {
        match tree {
            UseTree::Path(p) => {
                prefix.push(p.ident.unraw().to_string());
                self.check_use(prefix, &p.tree, span);
                prefix.pop();
            }
            UseTree::Name(n) => {
                let mut full = prefix.clone();
                full.push(n.ident.unraw().to_string());
                self.check_path(&full, span, &full.join("::"), true);
            }
            UseTree::Rename(r) => {
                let mut full = prefix.clone();
                full.push(r.ident.unraw().to_string());
                self.check_path(&full, span, &full.join("::"), true);
            }
            UseTree::Glob(_) => {}
            UseTree::Group(g) => {
                for t in &g.items {
                    self.check_use(prefix, t, span);
                }
            }
        }
    }

    /// The kit's `Preferences` (a struct literal or pattern) with its `identity` field.
    fn preferences_identity<'f>(
        &self,
        path: &Path,
        mut fields: impl Iterator<Item = &'f Member>,
    ) -> bool {
        let segs = segments(path);
        let ours = self
            .resolved(&segs)
            .iter()
            .any(|e| self.kit(e) && e.last().is_some_and(|l| l == "Preferences"));
        ours && fields.any(|m| matches!(m, Member::Named(n) if n == "identity"))
    }
}

/// Every path in a type (generic arguments included).
#[derive(Default)]
struct TypePaths(Vec<Vec<String>>);

impl<'ast> Visit<'ast> for TypePaths {
    fn visit_path(&mut self, node: &'ast Path) {
        self.0.push(segments(node));
        visit::visit_path(self, node);
    }
}

impl<'ast> Visit<'ast> for Scan<'_> {
    fn visit_expr_call(&mut self, node: &'ast ExprCall) {
        if let Expr::Path(p) = &*node.func {
            let segs = segments(&p.path);
            let span = p.path.span();
            let resolved = self.resolved(&segs);
            let last2 = |e: &Vec<String>| -> (String, String) {
                let n = e.len();
                let prev = if n >= 2 {
                    e[n - 2].clone()
                } else {
                    String::new()
                };
                (prev, e[n - 1].clone())
            };
            let any_raw = node.args.iter().any(raw);
            let raw_value = resolved.iter().any(|e| {
                let (prev, last) = last2(e);
                let size = self.gpui(e)
                    && (SIZE_FNS.contains(&last.as_str())
                        || (last == "from" && matches!(prev.as_str(), "Pixels" | "Rems")));
                let duration = prev == "Duration" && DURATION_FNS.contains(&last.as_str());
                let colour = (self.gpui(e) && COLOUR_FNS.contains(&last.as_str()))
                    || (NAMED_COLOURS.contains(&last.as_str())
                        && (e[0] == "gpui" || COLOUR_TYPES.contains(&prev.as_str())));
                colour || ((size || duration) && any_raw)
            });
            if raw_value {
                self.push(span, Rule::RawValue, tidy(node));
            }
            if self.names_preferences(&segs) {
                self.push(span, Rule::Identity, tidy(&p.path));
            }
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.unraw().to_string();
        let span = node.method.span();
        let written = format!(".{method}()");
        if ANIMATION_METHODS.contains(&method.as_str()) {
            self.push(span, Rule::Animation, written.clone());
        }
        if method == "shown_identity" {
            self.push(span, Rule::Identity, written.clone());
        }
        if method == A11Y_SLOT {
            self.push(span, Rule::A11ySlot, written.clone());
        }
        if node.args.is_empty() && preset_size(&method) {
            self.push(span, Rule::RawValue, written);
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_field(&mut self, node: &'ast ExprField) {
        if matches!(&node.member, Member::Named(n) if n == "identity") {
            self.push(node.member.span(), Rule::Identity, ".identity".to_owned());
        }
        visit::visit_expr_field(self, node);
    }

    fn visit_expr_struct(&mut self, node: &'ast ExprStruct) {
        let segs = segments(&node.path);
        let colour = self
            .resolved(&segs)
            .iter()
            .any(|e| self.gpui(e) && e.last().is_some_and(|l| COLOUR_TYPES.contains(&l.as_str())));
        if colour {
            self.push(
                node.path.span(),
                Rule::RawValue,
                format!("{} {{ .. }}", tidy(&node.path)),
            );
        }
        if self.preferences_identity(&node.path, node.fields.iter().map(|f| &f.member)) {
            self.push(node.path.span(), Rule::Identity, "identity:".to_owned());
        }
        visit::visit_expr_struct(self, node);
    }

    fn visit_pat_struct(&mut self, node: &'ast PatStruct) {
        if self.preferences_identity(&node.path, node.fields.iter().map(|f| &f.member)) {
            self.push(node.path.span(), Rule::Identity, "identity:".to_owned());
        }
        visit::visit_pat_struct(self, node);
    }

    fn visit_path(&mut self, node: &'ast Path) {
        self.check_path(&segments(node), node.span(), &tidy(node), false);
        visit::visit_path(self, node);
    }

    fn visit_item_use(&mut self, node: &'ast ItemUse) {
        self.check_use(&mut Vec::new(), &node.tree, node.span());
        visit::visit_item_use(self, node);
    }

    fn visit_field(&mut self, node: &'ast Field) {
        let mut paths = TypePaths::default();
        paths.visit_type(&node.ty);
        let cached = paths.0.iter().any(|segs| {
            self.resolved(segs).iter().any(|e| {
                let last = e.last().map(String::as_str).unwrap_or_default();
                (THEME_VALUES.contains(&last) && self.kit(e))
                    || (GPUI_VALUES.contains(&last) && self.gpui(e))
            })
        });
        if cached {
            self.push(node.ty.span(), Rule::CachedTheme, tidy(&node.ty));
        }
        visit::visit_field(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        if node.sig.ident == A11Y_SLOT {
            self.push(
                node.sig.ident.span(),
                Rule::A11ySlot,
                format!("fn {A11Y_SLOT}"),
            );
        }
        visit::visit_impl_item_fn(self, node);
    }

    fn visit_macro(&mut self, node: &'ast Macro) {
        let exprs = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(node.tokens.clone());
        if let Ok(exprs) = exprs {
            for e in &exprs {
                self.visit_expr(e);
            }
        } else if let Ok(stmts) = Block::parse_within.parse2(node.tokens.clone()) {
            for s in &stmts {
                self.visit_stmt(s);
            }
        }
        visit::visit_macro(self, node);
    }
}
