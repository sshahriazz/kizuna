//! Packs `licenses.json` (deflate: 485 KB of mostly repeated licence texts
//! becomes about 40 KB) into `OUT_DIR`; the licences screen unpacks it.

use std::io::Write as _;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=licenses.json");
    let json = std::fs::read("licenses.json").expect("licenses.json (cargo xtask licences)");
    let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    packed.write_all(&json).expect("deflate");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(
        Path::new(&out).join("licenses.json.z"),
        packed.finish().expect("deflate"),
    )
    .expect("writing to OUT_DIR");
}
