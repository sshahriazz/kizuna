//! The audit log's Export (G119): a CSV file made on this device (the catalog has no export
//! command; the log's entries are already the viewer's). Export opens the save panel, named for
//! the workspace and the day; then the rest of the log for the filters chosen is fetched, page
//! by page, and every entry is written (`kizuna_client_view::admin::audit_csv`), first to a
//! file beside the one chosen, then moved into place, so a failure never leaves half a file.
//! While it runs, Export is busy and "Exporting…" is said; then "Exported N entries." (a live
//! line), or why not, with Try again.

use std::path::{Path, PathBuf};

use gpui::Context;
use kizuna_client_engine::ComplianceIntent;
use kizuna_client_view::admin::audit_csv::{audit_csv, file_name};
use kizuna_client_view::admin::words as w;
use kizuna_session::{CommandId, Intent, Outcome, SessionEvent};
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{inline_error, live_line};
use kizuna_ui_kit::theme::Tone;

use super::ask;
use super::audit::AuditPage;
use crate::clock::Clock;

/// Where an export is.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) enum Export {
    #[default]
    Idle,
    /// Fetching the rest of the log, to write into this file; the page asked for, if any.
    Fetching {
        into: PathBuf,
        asked: Option<CommandId>,
    },
    Writing,
    /// Written: how many entries.
    Done(usize),
    Failed,
}

/// Where the save panel opens: Downloads, else the home folder.
fn downloads() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

/// Writes `csv` to `into`: first beside it, then moved into place.
fn write(into: &Path, csv: &str) -> std::io::Result<()> {
    let mut part = into.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, csv)
        .and_then(|()| std::fs::rename(&part, into))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
}

impl AuditPage {
    /// Export: busy while it runs; disabled until the log has loaded.
    pub(super) fn export_button(&self, ready: bool, cx: &mut Context<Self>) -> Button {
        let busy = matches!(self.export, Export::Fetching { .. } | Export::Writing);
        button("audit-export", w::EXPORT)
            .icon(Icon::Download)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.export_focus)
            .loading(busy)
            .disabled(!ready || busy)
            .on_click(cx.listener(|p, _, _, cx| p.start_export(cx)))
    }

    /// What the export says: exporting, how many it wrote, or why not (with Try again).
    pub(super) fn export_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        match &self.export {
            Export::Idle => None,
            Export::Fetching { .. } | Export::Writing => {
                Some(live_line("audit-exporting", Tone::Neutral, w::EXPORTING).into_any_element())
            }
            Export::Done(n) => {
                Some(live_line("audit-exported", Tone::Success, w::exported(*n)).into_any_element())
            }
            Export::Failed => Some(
                inline_error("audit-export-failed", w::EXPORT_FAILED)
                    .focusable(&self.export_retry)
                    .on_retry(cx.listener(|p, _, _, cx| p.start_export(cx)))
                    .into_any_element(),
            ),
        }
    }

    /// The save panel, then the log fetched to its end and written.
    fn start_export(&mut self, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        let name = self
            .session
            .read(cx)
            .engine()
            .workspaces()
            .get(workspace)
            .map(|ws| ws.name.clone())
            .unwrap_or_default();
        let suggested = file_name(&name, Clock::current(cx).now_ms());
        let chosen = cx.prompt_for_new_path(&downloads(), Some(&suggested));
        cx.spawn(async move |page, cx| {
            let Ok(Ok(Some(into))) = chosen.await else {
                return;
            };
            let _ = page.update(cx, |page, cx| {
                page.export = Export::Fetching { into, asked: None };
                page.export_step(cx);
            });
        })
        .detach();
    }

    /// The session answered: the export's page failed, or it goes on.
    pub(super) fn export_heard(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if let Export::Fetching { asked, .. } = &self.export {
            if *asked == Some(*id) && result.is_err() {
                self.export = Export::Failed;
                cx.notify();
                return;
            }
            self.export_step(cx);
        }
    }

    /// The next page, while there is one; then the file.
    fn export_step(&mut self, cx: &mut Context<Self>) {
        let Export::Fetching { into, .. } = &self.export else {
            return;
        };
        let into = into.clone();
        let log = self.session.read(cx).engine().audit_log();
        if log.fetching() {
            return;
        }
        if log.more() {
            let intent = Intent::Compliance(ComplianceIntent::FetchMoreAudit);
            self.export = match ask(&self.session, intent, cx) {
                Outcome::Sent(id) => Export::Fetching {
                    into,
                    asked: Some(id),
                },
                _ => Export::Failed,
            };
            cx.notify();
            return;
        }
        let (csv, entries) = audit_csv(self.session.read(cx).engine(), self.workspace());
        self.export = Export::Writing;
        cx.notify();
        let written = cx
            .background_executor()
            .spawn(async move { write(&into, &csv) });
        cx.spawn(async move |page, cx| {
            let done = written.await;
            let _ = page.update(cx, |page, cx| {
                page.export = match done {
                    Ok(()) => Export::Done(entries),
                    Err(_) => Export::Failed,
                };
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_written_whole_and_nothing_is_left_beside_it() {
        let folder = std::env::temp_dir().join(format!("kizuna-audit-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let into = folder.join("log.csv");
        write(&into, "a,b\r\n").unwrap();
        assert_eq!(std::fs::read_to_string(&into).unwrap(), "a,b\r\n");
        assert!(!folder.join("log.csv.part").exists());
        assert!(write(&folder.join("missing").join("log.csv"), "x").is_err());
        assert!(!folder.join("missing").join("log.csv.part").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
