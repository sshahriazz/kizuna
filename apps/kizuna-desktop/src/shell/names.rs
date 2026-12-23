//! The shell's names: F6 regions, debug selectors, what screen readers hear, and each view's
//! name in the render counts.

pub const RAIL: &str = "rail";
pub const SIDEBAR: &str = "sidebar";
pub const MAIN: &str = "main";
pub const COMPOSER: &str = kizuna_feature_composer::names::COMPOSER;
pub const DETAILS: &str = "details";
pub const HEADER: &str = "header";
pub const MAIN_CONTENT: &str = "main-content";
pub const BANNER: &str = "banner";
pub const STATUS_BAR: &str = "status-bar";

pub const SIDEBAR_LABEL: &str = "Sidebar";
pub const MAIN_LABEL: &str = "Conversation";
pub const DETAILS_LABEL: &str = "Details";
/// The sidebar's one tree: shortcuts, channels and DMs (v1's name).
pub const SIDEBAR_TREE: &str = "Channels and direct messages";
pub const SIDEBAR_WIDTH: &str = "Sidebar width";
pub const DETAILS_WIDTH: &str = "Details width";

pub const RAIL_VIEW: &str = "rail";
pub const SIDEBAR_VIEW: &str = "sidebar";
/// Each sidebar row the list lays out (counted together: how many rows a frame lays out).
pub const SIDEBAR_ROW_VIEW: &str = "sidebar-row";
/// Each sidebar row drawn blank (not built yet): none should be on screen.
pub const SIDEBAR_BLANK_VIEW: &str = "sidebar-blank-row";
pub const HEADER_VIEW: &str = "header";
pub const MAIN_VIEW: &str = "main";
pub const DETAILS_VIEW: &str = "details";
pub const BANNER_VIEW: &str = "banner";
pub const STATUS_BAR_VIEW: &str = "status-bar";
pub const COMPOSER_VIEW: &str = kizuna_feature_composer::names::COMPOSER_VIEW;

pub const TOGGLE_RIGHT_PANEL: &str = "shell.toggle-right-panel";
