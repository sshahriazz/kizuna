//! What a `just shots` run found against the baselines (ported from v1's `tests/shots.rs`).

use std::path::{Path, PathBuf};

use crate::pixel_diff;

/// Where the pictures go, and what this run found.
#[derive(Default)]
pub struct Report {
    /// `ACCEPT=1` (`just shots-accept`): this run becomes the baseline.
    pub accept: bool,
    pub shots: PathBuf,
    pub baseline: PathBuf,
    pub diffs: PathBuf,
    pub same: usize,
    pub new: usize,
    pub changed: Vec<String>,
    pub failed: usize,
}

impl Report {
    /// `picture`, saved at `path` (under `shots`): against its baseline, or kept as it.
    pub fn compare(&mut self, picture: &image::RgbaImage, path: &Path) {
        let Ok(rel) = path.strip_prefix(&self.shots) else {
            return;
        };
        let (base, diff_path) = (self.baseline.join(rel), self.diffs.join(rel));
        let _ = std::fs::remove_file(&diff_path);
        if self.accept {
            if let Some(dir) = base.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(err) = picture.save(&base) {
                eprintln!("FAIL keeping {}: {err}", base.display());
                self.failed += 1;
            }
            return;
        }
        let Ok(old) = image::open(&base).map(|i| i.to_rgba8()) else {
            self.new += 1;
            return;
        };
        let d = pixel_diff::diff(&old, picture);
        if d.changed == 0 {
            self.same += 1;
            return;
        }
        if let Some(dir) = diff_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = d.picture.save(&diff_path);
        #[allow(clippy::cast_precision_loss)]
        let share = d.changed as f64 * 100.0 / d.total as f64;
        let at = d
            .bounds
            .map(|(x, y, w, h)| format!(" in {w}×{h} at {x},{y}"))
            .unwrap_or_default();
        println!(
            "CHANGED {}: {} px ({share:.2} %){at}; see {}",
            rel.display(),
            d.changed,
            diff_path.display()
        );
        self.changed.push(rel.display().to_string());
    }

    /// Prints the summary; whether nothing changed.
    pub fn finish(&self) -> bool {
        if self.accept {
            println!("baseline kept in {}", self.baseline.display());
            return self.failed == 0;
        }
        println!(
            "{} unchanged, {} changed, {} without a baseline{}",
            self.same,
            self.changed.len(),
            self.new,
            if self.new > 0 {
                " (`just shots-accept` keeps this run)"
            } else {
                ""
            }
        );
        self.changed.is_empty() && self.failed == 0
    }
}
