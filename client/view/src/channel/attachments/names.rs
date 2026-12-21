//! A file's name as people see it and as the device keeps it.
//!
//! - **Plain** ([`plain`]): names come from other people, so the invisible characters that
//!   reorder or hide text (right-to-left overrides, isolates, zero-width marks: Unicode's
//!   format characters) and control characters are taken out, wherever the name is shown or
//!   saved. "invoice\u{202E}fdp.exe" shows, and saves, as "invoicefdp.exe".
//! - **Risky** ([`risky`]): kinds that run something when opened (apps, installers, disk
//!   images, archives that unpack apps, scripts, shortcuts to places). Opening one of those
//!   from a message shows it in its folder instead: the person opens it there, knowingly.

/// Unicode's format characters (general category Cf), as ranges.
const FORMAT: &[(u32, u32)] = &[
    (0x00AD, 0x00AD),
    (0x0600, 0x0605),
    (0x061C, 0x061C),
    (0x06DD, 0x06DD),
    (0x070F, 0x070F),
    (0x0890, 0x0891),
    (0x08E2, 0x08E2),
    (0x180E, 0x180E),
    (0x200B, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x2064),
    (0x2066, 0x206F),
    (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001),
    (0xE0020, 0xE007F),
    (0xFFFE, 0xFFFF),
];

/// The kinds Open shows in their folder instead (by extension, any case).
const RISKY: &[&str] = &[
    // Apps, installers, disk images.
    "app",
    "pkg",
    "mpkg",
    "dmg",
    "iso",
    "img",
    "exe",
    "msi",
    "msix",
    "appx",
    "com",
    "scr",
    "cpl",
    "appimage",
    "deb",
    "rpm",
    "run",
    "bin",
    "apk",
    "jar",
    // Archives (they unpack apps and scripts).
    "zip",
    "tar",
    "gz",
    "tgz",
    "bz2",
    "xz",
    "7z",
    "rar",
    "cpio",
    "xip",
    // Scripts and things that run commands.
    "command",
    "terminal",
    "tool",
    "sh",
    "bash",
    "zsh",
    "csh",
    "fish",
    "py",
    "pl",
    "rb",
    "js",
    "mjs",
    "vbs",
    "vbe",
    "wsf",
    "ps1",
    "bat",
    "cmd",
    "applescript",
    "scpt",
    "workflow",
    "action",
    "reg",
    "lnk",
    "desktop",
    // Shortcuts to places, plug-ins.
    "webloc",
    "fileloc",
    "inetloc",
    "url",
    "prefpane",
    "kext",
];

fn is_format(c: char) -> bool {
    let c = u32::from(c);
    FORMAT.iter().any(|&(from, to)| (from..=to).contains(&c))
}

/// `name` without format or control characters (shown and saved this way).
#[must_use]
pub fn plain(name: &str) -> String {
    name.chars()
        .filter(|&c| !is_format(c) && !c.is_control())
        .collect()
}

/// Whether opening a file named `name` could run something: a risky kind, or no kind at all
/// (a program without an extension).
#[must_use]
pub fn risky(name: &str) -> bool {
    let name = plain(name);
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    match last.trim_end_matches(['.', ' ']).rsplit_once('.') {
        Some((stem, ext)) if !stem.trim_start_matches('.').is_empty() => {
            RISKY.iter().any(|r| ext.eq_ignore_ascii_case(r))
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_reordering_characters_are_taken_out() {
        assert_eq!(plain("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        assert_eq!(plain("a\u{2066}b\u{2069}c\u{200E}\u{200F}.png"), "abc.png");
        assert_eq!(plain("zero\u{200B}width\u{FEFF}.txt"), "zerowidth.txt");
        assert_eq!(plain("tag\u{E0041}s\u{0007}.pdf"), "tags.pdf");
        assert_eq!(plain("レポート.pdf"), "レポート.pdf", "letters stay");
    }

    #[test]
    fn kinds_that_run_something_are_risky() {
        for name in [
            "Setup.app",
            "x.PKG",
            "disk.dmg",
            "a.zip",
            "run.command",
            "go.terminal",
            "site.webloc",
            "f.fileloc",
            "i.inetloc",
            "s.sh",
            "tool.exe",
            "noextension",
            "invoice\u{202E}gnp.exe",
            ".bashrc",
            "trailing.exe.",
        ] {
            assert!(risky(name), "{name}");
        }
        for name in [
            "report.pdf",
            "cat.png",
            "notes.txt",
            "clip.mp4",
            "song.mp3",
            "deck.key",
        ] {
            assert!(!risky(name), "{name}");
        }
    }
}
