//! What `bench-emoji` measured, printed and judged (see `main.rs`).

use std::process::ExitCode;
use std::time::Duration;

use crate::PLAYING;

/// R1's rule: the emoji's own share of a tick.
const SHARE_MAX_MS: f64 = 1.0;

/// One frame's work on the UI thread, and the new pictures it uploaded.
#[derive(Clone)]
pub struct Frame {
    /// Everything this thread did for the frame (timers, draws, frame callbacks, and art
    /// rasterised between frames, which the app does on the background executor).
    pub whole: Duration,
    pub sheets: u64,
    pub stills: u64,
    /// Every draw in the frame: headless GPUI draws as soon as an update leaves the window
    /// dirty (art landing tells its view), so a frame can hold several, where the app draws
    /// once. The upload caps are a draw's.
    pub draws: Vec<Draw>,
}

/// One draw: how long the emoji took to paint in it (where new art is uploaded to the atlas),
/// and the art it uploaded.
#[derive(Clone, Copy)]
pub struct Draw {
    pub paint: Duration,
    pub sheets: u64,
    pub stills: u64,
}

/// Ticks of one phase: the frames the clock ticked into, how many played at its end, and the
/// sheets uploaded meanwhile (none once warm, unless the cache let a playing one go).
#[derive(Default)]
pub struct Ticks {
    pub frames: Vec<Duration>,
    pub held: usize,
    pub sheets: u64,
}

/// The picker's preview: the frames its clock ticked into with nothing else changing, the
/// frames that rasterised its sheets, and the key presses that moved it on.
#[derive(Default)]
pub struct Preview {
    pub ticks: Vec<Duration>,
    pub warm: Vec<Frame>,
    pub presses: usize,
}

#[derive(Default)]
pub struct Report {
    pub budget: Duration,
    /// The first frames: every reaction-size rest frame and sheet rasterised and uploaded.
    pub warm_up: Vec<Frame>,
    pub control: Vec<Duration>,
    pub playing: Ticks,
    /// A picker's worth of new stills arriving, then the same grid redrawn.
    pub stills: Vec<Frame>,
    pub redrawn: Vec<Frame>,
    /// The jumbo rows' first frames, then their ticks.
    pub jumbo_warm_up: Vec<Frame>,
    pub jumbo: Ticks,
    pub preview: Preview,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The value at `q` (0 to 1) of `sorted`.
fn at(sorted: &[f64], q: f64) -> f64 {
    let i = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[i]
}

fn sorted(frames: impl IntoIterator<Item = Duration>) -> Vec<f64> {
    let mut v: Vec<f64> = frames.into_iter().map(ms).collect();
    v.sort_by(f64::total_cmp);
    v
}

fn line(name: &str, v: &[f64]) {
    line_of(name, v, "frames");
}

fn line_of(name: &str, v: &[f64], what: &str) {
    println!(
        "{name:<9} {:>4} {what:<6}  median {:.2} ms  p99 {:.2} ms  max {:.2} ms",
        v.len(),
        at(v, 0.5),
        at(v, 0.99),
        at(v, 1.0)
    );
}

/// A warm-up's frames: their times, and the art that landed in them.
fn warm_line(name: &str, frames: &[Frame]) {
    if frames.is_empty() {
        return;
    }
    line(name, &sorted(frames.iter().map(|f| f.whole)));
    let sheets: u64 = frames.iter().map(|f| f.sheets).sum();
    let stills: u64 = frames.iter().map(|f| f.stills).sum();
    // A draw's counts if the draws saw all of it; the picker's overlay paints after the marks
    // (it is deferred), so its art counts by the frame.
    let draws = || frames.iter().flat_map(|f| &f.draws);
    let seen: u64 = draws().map(|d| d.sheets + d.stills).sum();
    let (most, unit) = if seen == sheets + stills {
        let most = |n: fn(&Draw) -> u64| draws().map(n).max().unwrap_or(0);
        ((most(|d| d.sheets), most(|d| d.stills)), "draw")
    } else {
        let most = |n: fn(&Frame) -> u64| frames.iter().map(n).max().unwrap_or(0);
        ((most(|f| f.sheets), most(|f| f.stills)), "frame")
    };
    let last = frames.iter().rposition(|f| f.sheets + f.stills > 0);
    let last = last.map_or_else(|| "none".to_owned(), |i| format!("frame {}", i + 1));
    println!(
        "          {sheets} sheets and {stills} stills landed, at most {} and {} a {unit}; \
         the last in {last}",
        most.0, most.1
    );
}

impl Report {
    /// Prints every phase and judges the ticks: each phase's p99 within the Row budget, and
    /// the reaction and jumbo emoji's own share within R1's 1 ms.
    pub fn print(&self) -> ExitCode {
        let ticks = [
            &self.playing.frames,
            &self.jumbo.frames,
            &self.preview.ticks,
        ];
        if self.control.is_empty() || ticks.iter().any(|t| t.is_empty()) || self.redrawn.is_empty()
        {
            eprintln!("bench-emoji: a phase has no measured frames (did the clock run?)");
            return ExitCode::FAILURE;
        }
        let row = ms(self.budget);
        let mut ok = true;
        let mut judge = |name: &str, v: &[f64], share: Option<f64>| {
            if at(v, 0.99) > row {
                println!(
                    "OVER  {name} p99 {:.2} ms > the Row budget {row:.2} ms",
                    at(v, 0.99)
                );
                ok = false;
            }
            if let Some(share) = share.filter(|s| *s > SHARE_MAX_MS) {
                println!("OVER  the {name} emoji's share {share:.2} ms > {SHARE_MAX_MS} ms");
                ok = false;
            }
        };

        warm_line("warm-up", &self.warm_up);
        let c = sorted(self.control.clone());
        line("control", &c);
        let p = sorted(self.playing.frames.clone());
        line("playing", &p);
        let share = at(&p, 0.5) - at(&c, 0.5);
        println!(
            "          emoji share {share:.2} ms a tick (≤ {SHARE_MAX_MS} ms); {} playing at \
             the end; {} sheets uploaded",
            self.playing.held, self.playing.sheets
        );
        judge("playing", &p, Some(share));
        self.print_stills();

        warm_line("jumbo up", &self.jumbo_warm_up);
        let j = sorted(self.jumbo.frames.clone());
        line("jumbo", &j);
        let jumbo_share = at(&j, 0.5) - at(&c, 0.5);
        println!(
            "          emoji share {jumbo_share:.2} ms a tick; {} playing at the end; {} \
             sheets uploaded",
            self.jumbo.held, self.jumbo.sheets
        );
        judge("jumbo", &j, Some(jumbo_share));

        warm_line("prev. up", &self.preview.warm);
        let v = sorted(self.preview.ticks.clone());
        line("preview", &v);
        println!(
            "          the picker open, its preview playing; {} key presses moved it on",
            self.preview.presses
        );
        judge("preview", &v, None);

        for (name, held) in [("reaction", self.playing.held), ("jumbo", self.jumbo.held)] {
            if held < PLAYING {
                println!(
                    "NOTE  {held} of {PLAYING} {name} emoji were playing at the end (a sheet \
                     still on its way?)"
                );
            }
        }
        if ok {
            println!("ok    within the Row budget and R1's share");
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    /// The draws that uploaded stills against the same grid redrawn, each by the emoji's paint
    /// (reported, not judged).
    fn print_stills(&self) {
        let draws = |frames: &[Frame]| -> Vec<Draw> {
            frames
                .iter()
                .flat_map(|f| f.draws.iter().copied())
                .collect()
        };
        let uploading: Vec<Draw> = draws(&self.stills)
            .into_iter()
            .filter(|d| d.stills > 0)
            .collect();
        let redrawn: Vec<Draw> = draws(&self.redrawn)
            .into_iter()
            .filter(|d| d.stills + d.sheets == 0)
            .collect();
        let r = sorted(redrawn.iter().map(|d| d.paint));
        line_of("grid", &r, "draws");
        if uploading.is_empty() {
            println!("stills    none uploaded in {} frames", self.stills.len());
            return;
        }
        let landed: u64 = uploading.iter().map(|d| d.stills).sum();
        let most = uploading.iter().map(|d| d.stills).max().unwrap_or(0);
        let u = sorted(uploading.iter().map(|d| d.paint));
        line_of("uploads", &u, "draws");
        let extra = at(&u, 0.5) - at(&r, 0.5);
        let each = extra * uploading.len() as f64 / landed as f64;
        println!(
            "          {landed} stills uploaded in {} draws, at most {most} a draw; a draw \
             uploading paints {extra:.3} ms longer than the grid redrawn ({each:.4} ms a still)",
            uploading.len()
        );
    }
}
