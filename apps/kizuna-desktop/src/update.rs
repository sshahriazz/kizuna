//! "Update required" (ported from v1, slice 2.2, ADR 035): what the main window shows when the
//! server says this build is too old (`Control.UpdateRequired` in answer to `Hello`; the
//! session's [`kizuna_session::SessionEvent::UpdateRequired`]). The connection stops trying
//! then, so the screen always shows.
//!
//! It replaces everything in the window (the launch screen, onboarding, the main view): an app
//! the server no longer accepts can't do anything useful, and saying so plainly beats a
//! connection that fails for no visible reason. Two ways on: get the update (the release page,
//! in the browser, when the server sent a link that is safe to open: [`crate::web`]) or quit.
//! What this device saved stays for the new version. The version the server names shows only
//! when it is newer than this build ([`UpdateNotice::required`]): the server also asks when the
//! protocol is too old, whatever the version, and an older version must never look like an
//! update.
//!
//! docs/04 §9.11: an onboarding page, the empty-state frame, a primary button (`download`) and
//! a ghost one.

use gpui::{
    App, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::focus::window_root;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::status::{Placement, empty_state};
use kizuna_ui_kit::traits::Clickable as _;

use crate::menus::Quit;
use crate::web::{self, WebAddress};

/// What the screen says. Pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    /// This build's version.
    pub current: String,
    /// The oldest version the server accepts, when it is newer than this build (else the
    /// screen names no version).
    pub required: Option<String>,
    /// Where the update is: only a link that is safe to open ([`WebAddress::parse`]), else
    /// none and the screen offers no button for it.
    pub release_url: Option<WebAddress>,
}

impl UpdateNotice {
    /// The server (at `server`) needs `min_client_version` or later, found at `release_url`.
    /// The version is named only when it is newer than this build (compared by
    /// `major.minor.patch`, as the server does).
    #[must_use]
    pub fn required(min_client_version: &str, release_url: &str, server: Option<&str>) -> Self {
        let newer = release_of(min_client_version)
            .zip(release_of(kizuna_build_info::VERSION))
            .is_some_and(|(required, this)| required > this);
        if !newer {
            log::warn!(
                "the server asked for version {min_client_version:?}, which isn't newer than \
                 this build ({}): a newer protocol, without a version to name",
                kizuna_build_info::RELEASE
            );
        }
        Self {
            current: kizuna_build_info::RELEASE.to_owned(),
            required: newer.then(|| min_client_version.to_owned()),
            release_url: WebAddress::parse(release_url, server),
        }
    }

    #[must_use]
    pub fn title(&self) -> String {
        self.required.as_ref().map_or_else(
            || "Update Kizuna".to_owned(),
            |required| format!("Update to {required}"),
        )
    }

    #[must_use]
    pub fn body(&self) -> String {
        let why = match self.required {
            Some(_) => format!(
                "This version of Kizuna ({}) is older than the server accepts.",
                self.current
            ),
            None => format!(
                "This server needs a newer version of Kizuna than this one ({}).",
                self.current
            ),
        };
        format!("{why} Update to keep going; what's saved on this device stays.")
    }
}

/// `1.2.3` (with or without `-pre` or `+build` after it) as numbers to compare.
fn release_of(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|n| {
        (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .then(|| n.parse::<u64>().ok())
            .flatten()
    });
    let release = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(release)
}

/// The update screen.
pub struct UpdateScreen {
    notice: UpdateNotice,
    get: FocusHandle,
    quit: FocusHandle,
}

impl UpdateScreen {
    #[must_use]
    pub fn new(notice: UpdateNotice, cx: &mut Context<Self>) -> Self {
        Self {
            notice,
            get: cx.focus_handle().tab_stop(true),
            quit: cx.focus_handle().tab_stop(true),
        }
    }

    #[must_use]
    pub const fn notice(&self) -> &UpdateNotice {
        &self.notice
    }
}

/// Where keys start: "Get the update" (else "Quit").
impl Focusable for UpdateScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.notice.release_url.is_some() {
            self.get.clone()
        } else {
            self.quit.clone()
        }
    }
}

impl Render for UpdateScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let get = self.notice.release_url.clone().map(|address| {
            button("update-get", "Get the update")
                .icon(Icon::Download)
                .focusable(&self.get)
                .on_click(move |_, _, cx| web::open(&address, cx))
        });
        // The app's own Quit (the menu's), so whatever it does before quitting happens here too.
        let quit = button("update-quit", "Quit")
            .focusable(&self.quit)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(Quit), cx));
        let mut required = empty_state("update-required", Icon::Download, self.notice.title())
            .placement(Placement::Window)
            .sentence(self.notice.body());
        required = match get {
            Some(get) => required.action(get).secondary(quit),
            None => required.action(quit),
        };
        let bg = cx.theme().colors.bg_app;
        window_root(div().id("update").size_full().bg(bg), cx).child(
            page_body("update-page")
                .kind(PageKind::Onboarding)
                .child(required),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{UpdateNotice, release_of};

    const DEV: Option<&str> = Some("http://127.0.0.1:7400");
    const RELEASED: Option<&str> = Some("https://kizuna.example.org");

    #[test]
    fn the_notice_names_both_versions() {
        let notice = UpdateNotice::required("9.4.0", "https://example.com/r", RELEASED);
        assert_eq!(notice.required.as_deref(), Some("9.4.0"));
        assert_eq!(notice.current, kizuna_build_info::RELEASE);
        assert_eq!(notice.title(), "Update to 9.4.0");
        assert!(notice.body().contains(kizuna_build_info::RELEASE));
        let link = notice.release_url.map(|a| a.to_string());
        assert_eq!(link.as_deref(), Some("https://example.com/r"));
    }

    #[test]
    fn a_version_not_newer_than_this_build_names_none() {
        let pre = format!("{}-dev.99", kizuna_build_info::VERSION);
        for not_newer in [
            kizuna_build_info::VERSION,
            "0.0.1",
            "not a version",
            "",
            pre.as_str(),
        ] {
            let notice = UpdateNotice::required(not_newer, "https://e.org", RELEASED);
            assert_eq!(notice.required, None, "{not_newer:?}");
            assert_eq!(notice.title(), "Update Kizuna");
            assert!(
                notice
                    .body()
                    .starts_with("This server needs a newer version of Kizuna"),
                "{not_newer:?}"
            );
        }
    }

    #[test]
    fn only_a_safe_link_gets_a_button() {
        for unsafe_link in [
            "",
            "http://example.com/r",
            "file:///x.exe",
            "\\\\host\\x.exe",
        ] {
            let notice = UpdateNotice::required("9.0.0", unsafe_link, DEV);
            assert_eq!(notice.release_url, None, "{unsafe_link:?}");
        }
        let local = "http://localhost:8080/r";
        assert!(
            UpdateNotice::required("9.0.0", local, DEV)
                .release_url
                .is_some(),
            "a dev server's own page, in a dev build"
        );
        assert_eq!(
            UpdateNotice::required("9.0.0", local, RELEASED).release_url,
            None
        );
    }

    #[test]
    fn versions_compare_by_their_release() {
        assert_eq!(release_of("1.2.3"), Some((1, 2, 3)));
        assert_eq!(release_of("0.4.0-dev.12+abc"), Some((0, 4, 0)));
        assert!(release_of("0.10.0") > release_of("0.9.9"));
        for bad in ["1.2", "1.2.3.4", "1..3", "v1.2.3", "1.2.x", "-1.2.3", ""] {
            assert_eq!(release_of(bad), None, "{bad:?}");
        }
    }
}
