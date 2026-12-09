//! Packs the bundled fonts (deflate, about half their size) into `OUT_DIR` and writes
//! `fonts.rs` there: every `.ttf` and licence text in `assets/fonts`, by file name.
//! `fonts::register` unpacks an identity's files when it is first shown.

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
}
