//! The open-source licences (ported from v1, slice 0.5): every third-party crate, font and icon
//! set in this binary with its licence, from the notices `cargo xtask licences` generates and CI
//! keeps current (`apps/kizuna-desktop/licenses.json`, deflated into the binary by build.rs).
//! The app menu's "Open-source licences" opens them in a window of their own ([`open`]): one
//! at a time, brought to the front if it is already open (or opening).
//!
//! This module is the plain model, testable without a window; [`view`] draws it.

mod view;

use gpui::{App, AppContext as _, Global, TitlebarOptions, WindowHandle, WindowOptions};
use kizuna_notices::{CrateNotice, Notices};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::responsive::window_min_size;

pub use view::LicencesView;

/// The notices, deflated by build.rs (−90 %); unpacked when the window opens.
const LICENSES_PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/licenses.json.z"));

/// The embedded `licenses.json`, unpacked.
///
/// # Errors
/// The embedded bytes aren't deflated UTF-8 (never in a built binary: a test reads them).
pub fn licenses_json() -> Result<String, String> {
    use std::io::Read as _;
    let mut json = String::new();
    flate2::read::DeflateDecoder::new(LICENSES_PACKED)
        .read_to_string(&mut json)
        .map_err(|e| format!("unpacking licenses.json: {e}"))?;
    Ok(json)
}

/// The licences window's state. Pure data, so it is testable without a window.
#[derive(Debug, Clone)]
pub struct LicencesModel {
    notices: Notices,
    selected: usize,
}

impl LicencesModel {
    /// The notices embedded in this binary.
    ///
    /// # Errors
    /// They can't be unpacked or read (never in a built binary: a test reads them).
    pub fn embedded() -> Result<Self, String> {
        let notices =
            Notices::parse(&licenses_json()?).map_err(|e| format!("reading licenses.json: {e}"))?;
        Ok(Self::new(notices))
    }

    #[must_use]
    pub const fn new(notices: Notices) -> Self {
        Self {
            notices,
            selected: 0,
        }
    }

    #[must_use]
    pub fn notices(&self) -> &Notices {
        &self.notices
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.notices.crates.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.notices.crates.is_empty()
    }

    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    #[must_use]
    pub fn crate_at(&self, index: usize) -> Option<&CrateNotice> {
        self.notices.crates.get(index)
    }

    /// Selects `index`, clamped to the list.
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.len().saturating_sub(1));
    }

    /// "312 components · MIT OR Apache-2.0 (123), MIT (60), …": the intro under the title.
    #[must_use]
    pub fn summary(&self) -> String {
        let top: Vec<String> = self
            .notices
            .licence_summary()
            .into_iter()
            .take(3)
            .map(|(licence, n)| format!("{licence} ({n})"))
            .collect();
        format!("{} components · {}, …", self.len(), top.join(", "))
    }

    /// The selected component's heading ("serde 1.0.228 · MIT OR Apache-2.0 · its repository")
    /// and its licence texts in full.
    #[must_use]
    pub fn detail(&self) -> (String, String) {
        let Some(krate) = self.crate_at(self.selected) else {
            return (String::new(), String::new());
        };
        let mut heading = format!("{} {} · {}", krate.name, krate.version, krate.license);
        if let Some(repo) = &krate.repository {
            heading.push_str(" · ");
            heading.push_str(repo);
        }
        let texts = self.notices.texts_of(krate);
        let body = if texts.is_empty() {
            "No licence text was found for this component.".to_owned()
        } else {
            texts
                .iter()
                .map(|t| format!("{} ({})\n\n{}", t.name, t.id, t.text))
                .collect::<Vec<_>>()
                .join("\n\n────────\n\n")
        };
        (heading, body)
    }
}

/// The window's title, and its page's.
pub const TITLE: &str = "Open-source licences";

/// The licences window: none, on its way, or open.
#[derive(Default)]
enum Open {
    #[default]
    Closed,
    /// Asked for; the platform hasn't opened it yet (asking again does nothing).
    Opening,
    Shown(WindowHandle<LicencesView>),
}

impl Global for Open {}

/// Opens the licences window, or brings it to the front if it is open (or does nothing while
/// it opens).
pub fn open(cx: &mut App) {
    match cx.default_global::<Open>() {
        Open::Opening => return,
        Open::Shown(handle) => {
            let handle = *handle;
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
        Open::Closed => {}
    }
    let model = match LicencesModel::embedded() {
        Ok(model) => model,
        Err(err) => {
            log::error!("the open-source licences can't be shown: {err}");
            return;
        }
    };
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..TitlebarOptions::default()
        }),
        window_min_size: Some(window_min_size(&cx.theme().layout)),
        ..WindowOptions::default()
    };
    // Marked before the platform answers, so a second ask while it opens is no second window.
    cx.set_global(Open::Opening);
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| LicencesView::new(model, window, cx))
    });
    cx.spawn(async move |cx| {
        let open = match opening.await {
            Ok(handle) => Open::Shown(handle),
            Err(err) => {
                log::error!("the licences window didn't open: {err:#}");
                Open::Closed
            }
        };
        cx.update(|cx| cx.set_global(open));
    })
    .detach();
}

#[cfg(test)]
mod tests;
