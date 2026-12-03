//! The console's clock and the environment it is connected to, shared by
//! every screen of the page.

use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Task};

/// How often the live screens move.
pub const TICK: Duration = Duration::from_secs(1);

/// Which deployment the console is connected to (mock: picked on the page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Environment {
    Development,
    #[default]
    Staging,
    Production,
}

impl Environment {
    pub const ALL: [Self; 3] = [Self::Development, Self::Staging, Self::Production];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Development => "Development",
            Self::Staging => "Staging",
            Self::Production => "Production",
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Staging => "staging",
            Self::Production => "production",
        }
    }

    /// Chaos experiments may run here.
    #[must_use]
    pub fn allows_chaos(self) -> bool {
        self != Self::Production
    }
}

/// The page's clock (seconds since it opened) and environment. Screens
/// observe it.
#[derive(Debug, Default)]
pub struct Live {
    pub now: u64,
    pub environment: Environment,
}

/// The shared state, and the task that ticks it every [`TICK`] (hold it:
/// dropping it stops the clock).
pub(crate) fn start(cx: &mut App) -> (Entity<Live>, Task<()>) {
    let live = cx.new(|_| Live::default());
    let weak = live.downgrade();
    let ticker = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            let ticked = weak.update(cx, |l, cx| {
                l.now += 1;
                cx.notify();
            });
            if ticked.is_err() {
                break;
            }
        }
    });
    (live, ticker)
}

/// Sets the environment, if it changed.
pub(crate) fn set_environment<V>(live: &Entity<Live>, env: Environment, cx: &mut Context<V>) {
    live.update(cx, |l, cx| {
        if l.environment != env {
            l.environment = env;
            cx.notify();
        }
    });
}
