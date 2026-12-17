//! GPUI's profiler (the crate's `profiler` feature, which `just bench-app` turns on): a phase's
//! frames split into GPUI's draw phases (layout: rendering views and requesting their layout;
//! prepaint; paint), and the views whose own work in a draw phase reached GPUI's floor (0.5 ms,
//! `VIEW_TIMING_FLOOR`: lighter views aren't recorded, so a phase of light frames names none).
//! Read from GPUI's foreground journal. Without the feature, nothing is printed.

#[cfg(feature = "profiler")]
pub use on::Profile;

#[cfg(not(feature = "profiler"))]
pub use off::Profile;

#[cfg(not(feature = "profiler"))]
mod off {
    use gpui::HeadlessAppContext;

    /// Nothing to read: built without the `profiler` feature.
    pub struct Profile;

    impl Profile {
        pub fn start(_: &mut HeadlessAppContext) -> Self {
            Self
        }

        pub fn report(self) -> Vec<String> {
            Vec::new()
        }
    }
}

#[cfg(feature = "profiler")]
mod on {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use gpui::HeadlessAppContext;
    use gpui::profiler::journal::{
        ForegroundEvent, ForegroundJournalCollector, ForegroundJournalEntry,
    };

    use crate::report::{ms, stats};

    /// How many of the heaviest views a phase lists.
    const VIEWS_LISTED: usize = 6;

    /// The journal from the phase's first frame on.
    pub struct Profile {
        collector: ForegroundJournalCollector,
    }

    /// One view in one draw phase: how often it reached the floor, its total and its most.
    #[derive(Default)]
    struct Heavy {
        count: u32,
        total: Duration,
        max: Duration,
    }

    /// A type's last path segment, generics kept short (`kizuna_desktop::shell::rail::Rail` is
    /// `Rail`).
    fn short(name: &str) -> &str {
        let plain = name.split('<').next().unwrap_or(name);
        plain.rsplit("::").next().unwrap_or(plain)
    }

    impl Profile {
        pub fn start(cx: &mut HeadlessAppContext) -> Self {
            Self {
                collector: cx.update(|cx| cx.foreground_journal().collector()),
            }
        }

        /// The phase's lines: its draws by GPUI's phase, then its heaviest views.
        pub fn report(mut self) -> Vec<String> {
            let drained = self.collector.collect_unseen();
            let (mut layout, mut prepaint, mut paint) = (Vec::new(), Vec::new(), Vec::new());
            let mut views: BTreeMap<(&str, &str), Heavy> = BTreeMap::new();
            for entry in drained.entries {
                let ForegroundJournalEntry::Event(event) = entry else {
                    continue;
                };
                match event {
                    ForegroundEvent::Draw(frame) => {
                        layout.push(frame.phases.request_layout);
                        prepaint.push(frame.phases.prepaint);
                        paint.push(frame.phases.paint);
                    }
                    ForegroundEvent::View(view) => {
                        let heavy = views
                            .entry((short(view.name), view.phase.as_str()))
                            .or_default();
                        heavy.count += 1;
                        heavy.total += view.self_duration;
                        heavy.max = heavy.max.max(view.self_duration);
                    }
                    _ => {}
                }
            }
            let draws = layout.len();
            let phase = |name: &str, values: Vec<Duration>| {
                stats(values).map_or_else(String::new, |[median, _, max]| {
                    format!("{name} {median:.2} / {max:.2}")
                })
            };
            let mut lines = vec![format!(
                "profiler: {draws} draws, median / max ms: {} · {} · {}",
                phase("layout", layout),
                phase("prepaint", prepaint),
                phase("paint", paint)
            )];
            let mut heavy: Vec<_> = views.into_iter().collect();
            heavy.sort_by_key(|(_, h)| std::cmp::Reverse(h.total));
            if heavy.is_empty() {
                lines.push("profiler: no view's own work reached 0.5 ms".to_owned());
            }
            for ((name, phase), h) in heavy.into_iter().take(VIEWS_LISTED) {
                lines.push(format!(
                    "profiler: {name} {phase} ×{} over 0.5 ms (max {:.2} ms)",
                    h.count,
                    ms(h.max)
                ));
            }
            if drained.lost > 0 {
                lines.push(format!(
                    "profiler: the journal lost {} entries",
                    drained.lost
                ));
            }
            lines
        }
    }
}
