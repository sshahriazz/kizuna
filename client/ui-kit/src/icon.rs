//! Icons (§8): Lucide (ISC, `assets/icons/LICENSE.txt`), outline, 1.5-px
//! stroke, embedded as SVG. An icon takes the colour it is given (usually its
//! text's colour): 16 px inline, in the sidebar and in menus; 20 px in
//! toolbars and header actions; 24 px only in empty states.
//!
//! Icons are decoration: the control they sit in carries the name screen
//! readers hear (an icon-only button names itself and has a tooltip).

use gpui::{Hsla, Styled, Svg, px, svg};

/// Inline, sidebar and menu icons.
pub const SMALL: f32 = 16.0;
/// Toolbar and header-action icons.
pub const MEDIUM: f32 = 20.0;
/// Empty-state icons only.
pub const LARGE: f32 = 24.0;

macro_rules! icons {
    ($($variant:ident $file:literal,)*) => {
        /// A bundled Lucide icon.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon { $($variant,)* }

        impl Icon {
            /// Every bundled icon.
            pub const ALL: &[Icon] = &[$(Icon::$variant,)*];

            /// Lucide's name for it (`"circle-alert"`).
            #[must_use]
            pub fn name(self) -> &'static str {
                match self { $(Icon::$variant => $file,)* }
            }

            /// The SVG source.
            #[must_use]
            pub fn svg(self) -> &'static [u8] {
                match self {
                    $(Icon::$variant => include_bytes!(concat!("../assets/icons/", $file, ".svg")),)*
                }
            }
        }
    };
}

icons! {
    ArrowDown "arrow-down",
    ArrowUp "arrow-up",
    AtSign "at-sign",
    Bell "bell",
    BellOff "bell-off",
    Bookmark "bookmark",
    Check "check",
    ChevronDown "chevron-down",
    ChevronLeft "chevron-left",
    ChevronRight "chevron-right",
    ChevronUp "chevron-up",
    CircleAlert "circle-alert",
    CircleCheck "circle-check",
    CircleQuestionMark "circle-question-mark",
    Clock "clock",
    CloudOff "cloud-off",
    Copy "copy",
    Download "download",
    Ellipsis "ellipsis",
    ExternalLink "external-link",
    Eye "eye",
    EyeOff "eye-off",
    File "file",
    Hash "hash",
    Image "image",
    Inbox "inbox",
    Info "info",
    Keyboard "keyboard",
    Lock "lock",
    LogOut "log-out",
    MessageSquare "message-square",
    MessagesSquare "messages-square",
    Minus "minus",
    Monitor "monitor",
    Moon "moon",
    Paperclip "paperclip",
    Pencil "pencil",
    Phone "phone",
    Pin "pin",
    Plus "plus",
    RefreshCw "refresh-cw",
    Reply "reply",
    Search "search",
    SendHorizontal "send-horizontal",
    Settings "settings",
    Smile "smile",
    SmilePlus "smile-plus",
    Star "star",
    Sun "sun",
    Trash2 "trash-2",
    TriangleAlert "triangle-alert",
    User "user",
    Users "users",
    WifiOff "wifi-off",
    X "x",
}

/// `icon` at 16 px in `color`. Size it with `.size(px(icon::MEDIUM))`.
#[must_use]
pub fn icon(icon: Icon, color: Hsla) -> Svg {
    svg()
        .data(icon.svg())
        .size(px(SMALL))
        .flex_none()
        .text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_lucide_outline_with_the_design_stroke() {
        let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons"))
            .expect("icons directory")
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "svg"))
            .count();
        assert_eq!(files, Icon::ALL.len(), "every bundled file is an Icon");
        for icon in Icon::ALL {
            let svg = std::str::from_utf8(icon.svg()).expect("utf-8");
            assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{}", icon.name());
            assert!(svg.contains(r#"stroke="currentColor""#), "{}", icon.name());
            assert!(svg.contains(r#"stroke-width="1.5""#), "{}", icon.name());
        }
    }
}
