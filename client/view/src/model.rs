//! The rebuild-by-revision rule (rules 3 and 4 in the crate docs): a
//! [`ViewModel`] names the topics it reads; a [`Memo`] keeps it with the
//! [`Stamp`] it was built at and rebuilds it only when one of those
//! topics' revisions moved or its arguments changed.

use std::fmt::Debug;

use kizuna_client_engine::{Engine, Revision, Topic};

/// What a screen area shows, built from the engine's state.
///
/// The bounds are the rules: plain owned data (`'static`, `Send`, no
/// GPUI type can be named here at all), comparable (`PartialEq`, so a
/// rebuild that changed nothing visible redraws nothing) and printable.
pub trait ViewModel: Debug + Clone + PartialEq + Send + 'static {
    /// What the view asks for beyond the engine's state: which workspace
    /// or channel, which [`crate::Window`] of rows. Plain data too.
    type Args: Debug + Clone + PartialEq + Send + 'static;

    /// Every topic whose state [`ViewModel::build`] reads for `args`.
    ///
    /// Usually fixed by `args` alone. If which topics depends on state (the
    /// heads of the channels in view, say), the topic holding that state is
    /// named too: when it moves, the model is rebuilt and this is asked
    /// again.
    fn topics(engine: &Engine, args: &Self::Args) -> Vec<Topic>;

    /// The model for `args` from the engine as it is now. Reads only the
    /// topics [`ViewModel::topics`] names; pure (the same state and
    /// arguments give the same model); allocates for the window only.
    fn build(engine: &Engine, args: &Self::Args) -> Self;
}

/// The topics a model was built from, each at the revision it had then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stamp(Vec<(Topic, Revision)>);

impl Stamp {
    /// `topics`' revisions now (each once, in [`Topic`]'s order).
    #[must_use]
    pub fn read(engine: &Engine, topics: impl IntoIterator<Item = Topic>) -> Self {
        let mut topics: Vec<Topic> = topics.into_iter().collect();
        topics.sort_unstable();
        topics.dedup();
        Self(
            topics
                .into_iter()
                .map(|topic| (topic, engine.revision(topic)))
                .collect(),
        )
    }

    /// No topic named here has changed since: a model built at this stamp
    /// is up to date.
    #[must_use]
    pub fn is_current(&self, engine: &Engine) -> bool {
        self.0
            .iter()
            .all(|(topic, revision)| engine.revision(*topic) == *revision)
    }

    /// Whether `topic` is one of these: a host can skip a model when none
    /// of an update's topics is (the revisions decide either way).
    #[must_use]
    pub fn covers(&self, topic: Topic) -> bool {
        self.0.iter().any(|(t, _)| *t == topic)
    }

    /// The topics, in [`Topic`]'s order.
    pub fn topics(&self) -> impl Iterator<Item = Topic> + '_ {
        self.0.iter().map(|(topic, _)| *topic)
    }
}

/// What [`Memo::refresh`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// Nothing it reads changed: not rebuilt.
    Current,
    /// Rebuilt, and the model came out the same (the change was outside
    /// the window, or showed nothing new): no redraw.
    Same,
    /// Rebuilt, and the model differs: redraw.
    Changed,
}

impl Refresh {
    /// The view must redraw.
    #[must_use]
    pub fn redraw(self) -> bool {
        self == Self::Changed
    }
}

/// A view model kept with what it was built from; one per view.
#[derive(Debug, Clone)]
pub struct Memo<V: ViewModel> {
    model: V,
    args: V::Args,
    stamp: Stamp,
    /// Times built, this one included (render-count tests).
    builds: u64,
}

impl<V: ViewModel> Memo<V> {
    /// The model for `args`, built now.
    #[must_use]
    pub fn new(engine: &Engine, args: V::Args) -> Self {
        let stamp = Stamp::read(engine, V::topics(engine, &args));
        Self {
            model: V::build(engine, &args),
            args,
            stamp,
            builds: 1,
        }
    }

    /// The model as last built.
    #[must_use]
    pub fn model(&self) -> &V {
        &self.model
    }

    /// The arguments it was built for.
    #[must_use]
    pub fn args(&self) -> &V::Args {
        &self.args
    }

    /// The topics it was built from, at their revisions then.
    #[must_use]
    pub fn stamp(&self) -> &Stamp {
        &self.stamp
    }

    /// How many times it was built, the first included.
    #[must_use]
    pub fn builds(&self) -> u64 {
        self.builds
    }

    /// Built for `args`, and nothing it reads has changed since.
    #[must_use]
    pub fn is_current(&self, engine: &Engine, args: &V::Args) -> bool {
        self.args == *args && self.stamp.is_current(engine)
    }

    /// Rebuilds the model for `args` if it isn't current; whether the view
    /// must redraw. Call it after every engine poll that changed topics,
    /// and whenever the arguments change (scrolling moves the window).
    pub fn refresh(&mut self, engine: &Engine, args: &V::Args) -> Refresh {
        if self.is_current(engine, args) {
            return Refresh::Current;
        }
        self.stamp = Stamp::read(engine, V::topics(engine, args));
        let model = V::build(engine, args);
        self.builds = self.builds.saturating_add(1);
        if self.args != *args {
            self.args = args.clone();
        }
        if model == self.model {
            Refresh::Same
        } else {
            self.model = model;
            Refresh::Changed
        }
    }
}
