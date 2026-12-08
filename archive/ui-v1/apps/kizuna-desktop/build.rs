//! Packs `licenses.json` (deflate: 485 KB of mostly repeated licence texts
//! becomes about 40 KB) into `OUT_DIR`; the licences screen unpacks it.
//! On Windows, also gives the .exe its icon (the channel's: amber for dev).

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

    #[cfg(windows)]
    windows_icon();
}

/// The taskbar and Explorer show the .exe's own icon.
#[cfg(windows)]
fn windows_icon() {
    println!("cargo:rerun-if-env-changed=KIZUNA_CHANNEL");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let channel = match std::env::var("KIZUNA_CHANNEL").as_deref() {
        Ok("dev") => "dev",
        _ => "prod",
    };
    let icon = format!("../../deploy/desktop/icons/{channel}/windows.ico");
    println!("cargo:rerun-if-changed={icon}");
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon);
    res.compile().expect("embedding the Windows icon");
}
