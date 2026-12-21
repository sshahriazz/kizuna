//! The sidebar's Threads shortcut (docs/04 §9.5 "Sidebar": Threads, its
//! count and weight while followed threads have new replies; G56): how
//! many followed threads have replies you haven't read.
//!
//! - **Topics:** [`Topic::Threads`] (the server's count and the threads
//!   listed), [`Topic::ReadStates`] (reads since) and the [`Topic::Head`]
//!   of each listed thread (replies since). Nothing else is read.

use kizuna_client_engine::{Engine, Topic};

use crate::ViewModel;

/// How many followed threads have new replies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ThreadsBadgeModel {
    /// The shortcut's count (the kit hears it with the row's name).
    pub unread: u32,
}

impl ViewModel for ThreadsBadgeModel {
    type Args = ();

    fn topics(engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![Topic::Threads, Topic::ReadStates];
        let rows = engine.threads().inbox();
        topics.extend(rows.iter().map(|r| Topic::Head(r.thread.id)));
        topics
    }

    fn build(engine: &Engine, _args: &Self::Args) -> Self {
        Self {
            unread: engine.followed_threads_unread_count(),
        }
    }
}
