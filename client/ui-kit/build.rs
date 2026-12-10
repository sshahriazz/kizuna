//! Packs the bundled fonts (deflate, about half their size) into `OUT_DIR` and writes
//! `fonts.rs` there: every `.ttf` and licence text in `assets/fonts`, by file name.
//! `fonts::register` unpacks an identity's files when it is first shown.
//!
//! With the `noto` feature it also writes `emoji_art.rs`: Noto's emoji font, deflated, and
//! every Lottie file in `assets/emoji/lottie` as fetched (gzipped), by file key. Without the
//! feature, or before `docs/design/kit_emoji.py --art` fetched the art, both are empty and the
//! kit draws emoji as text.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

fn main() {
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let out = Path::new(&out);
    let fonts = Path::new("assets/fonts");
    println!("cargo:rerun-if-changed={}", fonts.display());
    let mut names: Vec<String> = std::fs::read_dir(fonts)
        .expect("assets/fonts")
        .map(|entry| entry.expect("a directory entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut table = String::from("/// `(file name, deflated bytes)` of every bundled font.\n");
    table.push_str("pub const PACKED: &[(&str, &[u8])] = &[\n");
    let mut licences = String::from("/// `(file name, text)` of every bundled font licence.\n");
    licences.push_str("pub const LICENCES: &[(&str, &str)] = &[\n");
    for name in &names {
        let path = fonts.join(name);
        if name.ends_with(".ttf") {
            let bytes = std::fs::read(&path).expect("a readable font");
            let mut packed =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            packed.write_all(&bytes).expect("deflate");
            let packed = packed.finish().expect("deflate");
            let target = out.join(format!("{name}.z"));
            std::fs::write(&target, packed).expect("writing to OUT_DIR");
            writeln!(
                table,
                "    ({name:?}, include_bytes!({:?})),",
                target.display()
            )
            .expect("a string");
        } else if name.ends_with("-OFL.txt") {
            let source = std::fs::canonicalize(&path).expect("a licence file");
            writeln!(
                licences,
                "    ({name:?}, include_str!({:?})),",
                source.display()
            )
            .expect("a string");
        }
    }
    table.push_str("];\n");
    licences.push_str("];\n");
    std::fs::write(out.join("fonts.rs"), table + &licences).expect("writing to OUT_DIR");
    emoji_art(out);
}

/// `emoji_art.rs`: `FONT` (the deflated font, empty when absent) and `LOTTIE` (`(file key,
/// gzipped Lottie)`, sorted).
fn emoji_art(out: &Path) {
    let art = Path::new("assets/emoji");
    println!("cargo:rerun-if-changed={}", art.display());
    println!("cargo:rerun-if-changed={}", art.join("lottie").display());
    let bundle = std::env::var_os("CARGO_FEATURE_NOTO").is_some();
    let font = art.join("Noto-COLRv1.ttf");
    let mut code = String::from("/// The emoji font, deflated (empty: not bundled).\n");
    if bundle && font.exists() {
        let bytes = std::fs::read(&font).expect("a readable emoji font");
        let mut packed =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        packed.write_all(&bytes).expect("deflate");
        let target = out.join("Noto-COLRv1.ttf.z");
        std::fs::write(&target, packed.finish().expect("deflate")).expect("writing to OUT_DIR");
        writeln!(
            code,
            "pub const FONT: &[u8] = include_bytes!({:?});",
            target.display()
        )
        .expect("a string");
    } else {
        code.push_str("pub const FONT: &[u8] = &[];\n");
    }
    code.push_str("/// `(file key, gzipped Lottie)` of every bundled animation.\n");
    code.push_str("pub const LOTTIE: &[(&str, &[u8])] = &[\n");
    let lottie = art.join("lottie");
    if bundle && lottie.is_dir() {
        let mut files: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&lottie)
            .expect("assets/emoji/lottie")
            .map(|entry| entry.expect("a directory entry").path())
            .filter_map(|path| {
                let name = path.file_name()?.to_string_lossy().into_owned();
                let key = name.strip_suffix(".json.gz")?.to_owned();
                Some((key, std::fs::canonicalize(&path).ok()?))
            })
            .collect();
        files.sort();
        for (key, path) in files {
            writeln!(code, "    ({key:?}, include_bytes!({:?})),", path.display())
                .expect("a string");
        }
    }
    code.push_str("];\n");
    std::fs::write(out.join("emoji_art.rs"), code).expect("writing to OUT_DIR");
}
