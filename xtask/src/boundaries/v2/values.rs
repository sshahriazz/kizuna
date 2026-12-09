//! Rule 1's raw values in syntax: which arguments spell a raw number, and
//! which of GPUI's preset `Styled` helpers carry a size (see `super::super`'s
//! rule 1 for what counts and why).

use syn::{BinOp, Block, Expr, Lit, Stmt, UnOp};

/// Calls that bound a value: `w.max(320.)` sets a raw floor.
const BOUNDS: [&str; 3] = ["max", "min", "clamp"];

/// A constant made of number literals and arithmetic, evaluated.
fn constant(e: &Expr) -> Option<f64> {
    match e {
        Expr::Lit(l) => match &l.lit {
            Lit::Int(i) => i.base10_parse::<f64>().ok(),
            Lit::Float(f) => f.base10_parse::<f64>().ok(),
            _ => None,
        },
        Expr::Unary(u) if matches!(u.op, UnOp::Neg(_)) => constant(&u.expr).map(|v| -v),
        Expr::Paren(p) => constant(&p.expr),
        Expr::Group(g) => constant(&g.expr),
        Expr::Cast(c) => constant(&c.expr),
        Expr::Binary(b) => {
            let (l, r) = (constant(&b.left)?, constant(&b.right)?);
            Some(match b.op {
                BinOp::Add(_) => l + r,
                BinOp::Sub(_) => l - r,
                BinOp::Mul(_) => l * r,
                BinOp::Div(_) => l / r,
                _ => return None,
            })
        }
        _ => None,
    }
}

fn nonzero(e: &Expr) -> bool {
    constant(e).is_some_and(|v| v != 0.0)
}

/// Whether an argument spells a raw value (see rule 1): a non-zero constant, a
/// non-zero constant added or subtracted, a bound (`max`, `min`, `clamp`) at a non-zero
/// constant, or a branch that yields one. A constant that multiplies or divides is a ratio.
pub fn raw(e: &Expr) -> bool {
    if let Some(v) = constant(e) {
        return v != 0.0;
    }
    match e {
        Expr::Paren(p) => raw(&p.expr),
        Expr::Group(g) => raw(&g.expr),
        Expr::Unary(u) => raw(&u.expr),
        Expr::Cast(c) => raw(&c.expr),
        Expr::Reference(r) => raw(&r.expr),
        Expr::Binary(b) => {
            let additive = matches!(b.op, BinOp::Add(_) | BinOp::Sub(_));
            [&*b.left, &*b.right]
                .into_iter()
                .any(|side| match constant(side) {
                    Some(v) => additive && v != 0.0,
                    None => raw(side),
                })
        }
        Expr::MethodCall(m) => {
            raw(&m.receiver)
                || (BOUNDS.contains(&m.method.to_string().as_str()) && m.args.iter().any(nonzero))
        }
        Expr::Call(c) => {
            let bound = matches!(&*c.func, Expr::Path(p)
                if p.path.segments.last().is_some_and(|s| BOUNDS.contains(&s.ident.to_string().as_str())));
            bound && c.args.iter().any(|a| nonzero(a) || raw(a))
        }
        Expr::If(i) => {
            block_raw(&i.then_branch) || i.else_branch.as_ref().is_some_and(|(_, e)| raw(e))
        }
        Expr::Block(b) => block_raw(&b.block),
        Expr::Match(m) => m.arms.iter().any(|a| raw(&a.body)),
        _ => false,
    }
}

fn block_raw(b: &Block) -> bool {
    matches!(b.stmts.last(), Some(Stmt::Expr(e, None)) if raw(e))
}

/// GPUI's preset sizes, called with no arguments: spacing and sizes on its 4 px scale
/// (`p_2`, `gap_x_1p5`, `w_64`, `m_neg_2`, `p_px`), radii (`rounded_md`), border widths
/// (`border_1`), text sizes (`text_sm`), shadows (`shadow_lg`) and opacities (`opacity_50`):
/// the families of GPUI's `styled` macros, by prefix and suffix. `_0`, `_auto`, `_full`,
/// fractions (`w_1_2`), `rounded_none`, `rounded_full`, `border_0` and `shadow_none` carry no
/// value, nor does any helper outside these families (`flex`, `flex_1`, `flex_col`,
/// `items_center`, `size_full`, `overflow_hidden`).
#[must_use]
pub fn preset_size(method: &str) -> bool {
    const BOX: [&str; 31] = [
        "m", "mt", "mb", "my", "mx", "ml", "mr", "p", "pt", "pb", "px", "py", "pl", "pr", "inset",
        "top", "bottom", "left", "right", "w", "h", "size", "min_size", "min_w", "min_h",
        "max_size", "max_w", "max_h", "gap", "gap_x", "gap_y",
    ];
    const BOX_SIZES: [&str; 30] = [
        "0p5", "1", "1p5", "2", "2p5", "3", "3p5", "4", "5", "6", "7", "8", "9", "10", "11", "12",
        "16", "20", "24", "32", "40", "48", "56", "64", "72", "80", "96", "112", "128", "px",
    ];
    const CORNERS: [&str; 9] = [
        "rounded",
        "rounded_t",
        "rounded_b",
        "rounded_r",
        "rounded_l",
        "rounded_tl",
        "rounded_tr",
        "rounded_bl",
        "rounded_br",
    ];
    const RADII: [&str; 7] = ["xs", "sm", "md", "lg", "xl", "2xl", "3xl"];
    const BORDERS: [&str; 7] = [
        "border", "border_t", "border_b", "border_r", "border_l", "border_x", "border_y",
    ];
    const WIDTHS: [&str; 13] = [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "16",
    ];
    const TEXT: [&str; 7] = ["xs", "sm", "base", "lg", "xl", "2xl", "3xl"];
    const SHADOWS: [&str; 7] = ["2xs", "xs", "sm", "md", "lg", "xl", "2xl"];
    let sized = |prefixes: &[&str], sizes: &[&str], negatable: bool| {
        prefixes.iter().any(|p| {
            method
                .strip_prefix(p)
                .and_then(|rest| rest.strip_prefix('_'))
                .map(|rest| match rest.strip_prefix("neg_") {
                    Some(neg) if negatable => neg,
                    _ => rest,
                })
                .is_some_and(|size| sizes.contains(&size))
        })
    };
    let percent = method
        .strip_prefix("opacity_")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && n != "0");
    percent
        || sized(&BOX, &BOX_SIZES, true)
        || sized(&CORNERS, &RADII, false)
        || sized(&BORDERS, &WIDTHS, false)
        || sized(&["text"], &TEXT, false)
        || sized(&["shadow"], &SHADOWS, false)
}
