//! The audit log's Export (G119): a CSV file made on this device (the catalog has no export
//! command; the log's entries are already the viewer's). Export opens the save panel, named for
//! the workspace and the day. The export then asks for the log with the filters as they were
//! when it began (changing them meanwhile changes only what shows), a page of
//! `AUDIT_PAGE_MAX` at a time, by its own command: the log on the page is left alone. Each
//! page's names are looked up here; its rows are made and appended to a file beside the one
//! chosen on the background executor; at the end the file is synced and moved into place, so
//! a failure never leaves half a file.
//!
//! While it runs, Export is busy (presses ignored, focus kept) and "Exporting…" is said; then
//! "Exported N entries." (a live line), or why not, with Try again, which takes focus. Closing
//! the page mid-export stops it, removes the half-made file and says so.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use gpui::{Context, Task, Window};
use kizuna_client_core::backend::audit::{AuditPage as LogPage, AuditQuery};
use kizuna_client_core::backend::{AuditReply, Reply};
use kizuna_client_engine::ComplianceIntent;
use kizuna_client_view::admin::audit_csv::{CsvPage, file_name, header};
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

/// The file being written, page by page: each write waits for the one before.
type Writing = Task<std::io::Result<()>>;

/// An export under way.
pub(super) struct Running {
    into: PathBuf,
    part: PathBuf,
    /// The filters it began with; the cursor moves on with each page.
    query: AuditQuery,
    /// The page asked for.
    asked: Option<CommandId>,
    /// Entries written so far.
    written: usize,
    writer: Option<Writing>,
}

/// Where an export is.
#[derive(Default)]
pub(super) enum Export {
    #[default]
    Idle,
    Running(Box<Running>),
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

/// The file written beside `into` until it is whole.
fn part_of(into: &Path) -> PathBuf {
    let mut part = into.as_os_str().to_owned();
    part.push(".part");
    PathBuf::from(part)
}

/// Starts `part` with `text` (the header).
fn create(part: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(part, text)
}

/// Adds `text` (a page's rows) to the end of `part`.
fn append(part: &Path, text: &str) -> std::io::Result<()> {
    OpenOptions::new()
        .append(true)
        .open(part)?
        .write_all(text.as_bytes())
}

/// `part` is whole: synced to the disk, then moved to `into`.
fn finish(part: &Path, into: &Path) -> std::io::Result<()> {
    OpenOptions::new().append(true).open(part)?.sync_all()?;
    std::fs::rename(part, into)
}

impl AuditPage {
    /// Export: busy while it runs (presses ignored, focus kept); disabled until the log has
    /// loaded.
    pub(super) fn export_button(&self, ready: bool, cx: &mut Context<Self>) -> Button {
        let busy = matches!(self.export, Export::Running(_));
        button("audit-export", w::EXPORT)
            .icon(Icon::Download)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.export_focus)
            .loading(busy)
            .disabled(!ready)
            .on_click(cx.listener(|p, _, _, cx| p.start_export(cx)))
    }

    /// What the export says: exporting, how many it wrote, or why not (with Try again).
    pub(super) fn export_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        match &self.export {
            Export::Idle => None,
            Export::Running(_) => {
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

    /// The save panel, then the first page.
    fn start_export(&mut self, cx: &mut Context<Self>) {
        if matches!(self.export, Export::Running(_)) {
            return;
        }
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
        let query = AuditQuery::workspace(self.filter());
        let chosen = cx.prompt_for_new_path(&downloads(), Some(&suggested));
        cx.spawn(async move |page, cx| {
            let Ok(Ok(Some(into))) = chosen.await else {
                return;
            };
            let _ = page.update(cx, |page, cx| page.begin_export(into, query, cx));
        })
        .detach();
    }

    fn begin_export(&mut self, into: PathBuf, query: AuditQuery, cx: &mut Context<Self>) {
        let part = part_of(&into);
        let head = header();
        let writer = {
            let part = part.clone();
            cx.background_executor()
                .spawn(async move { create(&part, &head) })
        };
        self.export = Export::Running(Box::new(Running {
            into,
            part,
            query,
            asked: None,
            written: 0,
            writer: Some(writer),
        }));
        self.ask_page(cx);
    }

    /// Asks for the export's next page.
    fn ask_page(&mut self, cx: &mut Context<Self>) {
        let Export::Running(run) = &self.export else {
            return;
        };
        let query = run.query.clone();
        let intent = Intent::Compliance(ComplianceIntent::FetchAuditExport { query });
        let outcome = ask(&self.session, intent, cx);
        match (outcome, &mut self.export) {
            (Outcome::Sent(id), Export::Running(run)) => run.asked = Some(id),
            _ => self.fail_export(None, cx),
        }
        cx.notify();
    }

    /// The session answered: the export's page, written, then the next one or the end.
    pub(super) fn export_heard(
        &mut self,
        event: &SessionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        let Export::Running(run) = &mut self.export else {
            return;
        };
        if run.asked != Some(*id) {
            return;
        }
        run.asked = None;
        let Ok(Reply::Audit(AuditReply::Events(page))) = result else {
            self.fail_export(Some(window), cx);
            return;
        };
        self.write_page(page, window, cx);
    }

    fn write_page(&mut self, page: &LogPage, window: &mut Window, cx: &mut Context<Self>) {
        let csv = CsvPage::of(self.session.read(cx).engine(), page.entries.clone());
        let Export::Running(run) = &mut self.export else {
            return;
        };
        run.written += csv.len();
        let (part, before) = (run.part.clone(), run.writer.take());
        run.writer = Some(cx.background_executor().spawn(async move {
            if let Some(before) = before {
                before.await?;
            }
            append(&part, &csv.rows())
        }));
        match page.entries.last().filter(|_| page.more) {
            Some(last) => {
                run.query = run.query.next(last);
                self.ask_page(cx);
            }
            None => self.end_export(window, cx),
        }
    }

    /// Every page is in: the file made whole, then said.
    fn end_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Export::Running(run) = &mut self.export else {
            return;
        };
        let (part, into, written) = (run.part.clone(), run.into.clone(), run.written);
        let before = run.writer.take();
        let done = cx.background_executor().spawn(async move {
            if let Some(before) = before {
                before.await?;
            }
            finish(&part, &into).inspect_err(|_| {
                let _ = std::fs::remove_file(&part);
            })
        });
        cx.spawn_in(window, async move |page, cx| {
            let ok = done.await.is_ok();
            let _ = page.update_in(cx, |page, window, cx| {
                if ok {
                    page.export = Export::Done(written);
                    cx.notify();
                } else {
                    page.fail_export(Some(window), cx);
                }
            });
        })
        .detach();
    }

    /// It failed: the half-made file goes, and Try again takes focus (when there's a window).
    fn fail_export(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if let Export::Running(run) = std::mem::take(&mut self.export) {
            remove_part(*run, cx);
        }
        self.export = Export::Failed;
        if let Some(window) = window {
            self.export_retry.focus(window, cx);
        }
        cx.notify();
    }

    /// The page closes: an export under way stops, and says so.
    pub(super) fn export_left(&mut self, cx: &mut gpui::App) {
        if let Export::Running(run) = std::mem::take(&mut self.export) {
            remove_part(*run, cx);
            self.session
                .update(cx, |s, cx| s.announce(w::EXPORT_STOPPED, false, cx));
        }
    }
}

/// Removes an export's half-made file once its writes are done or dropped.
fn remove_part(run: Running, cx: &gpui::App) {
    let Running { part, writer, .. } = run;
    cx.background_executor()
        .spawn(async move {
            if let Some(writer) = writer {
                let _ = writer.await;
            }
            let _ = std::fs::remove_file(&part);
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_written_whole_and_nothing_is_left_beside_it() {
        let folder = std::env::temp_dir().join(format!("kizuna-audit-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let into = folder.join("log.csv");
        let part = part_of(&into);
        create(&part, "a,b\r\n").unwrap();
        append(&part, "c,d\r\n").unwrap();
        finish(&part, &into).unwrap();
        assert_eq!(std::fs::read_to_string(&into).unwrap(), "a,b\r\nc,d\r\n");
        assert!(!part.exists());
        let missing = folder.join("missing").join("log.csv");
        assert!(create(&part_of(&missing), "x").is_err());
        assert!(finish(&part_of(&missing), &missing).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
