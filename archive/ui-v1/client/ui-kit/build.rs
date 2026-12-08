//! Packs the bundled fonts (deflate, about half their size) into `OUT_DIR`;
//! `fonts::register` unpacks them at startup.

use std::io::Write as _;
use std::path::Path;

fn main() {
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let fonts = Path::new("assets/fonts");
    println!("cargo:rerun-if-changed={}", fonts.display());
    for entry in std::fs::read_dir(fonts).expect("assets/fonts") {
        let path = entry.expect("a font file").path();
        if path.extension().is_some_and(|e| e == "ttf") {
            let name = path.file_name().expect("a file name").to_string_lossy();
            let bytes = std::fs::read(&path).expect("readable font");
            let mut packed =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            packed.write_all(&bytes).expect("deflate");
            let packed = packed.finish().expect("deflate");
            std::fs::write(Path::new(&out).join(format!("{name}.z")), packed)
                .expect("writing to OUT_DIR");
        }
    }
}
