//! A view model fed to a GPUI view (ADR 038; `kizuna_client_view`'s
//! rules 3 and 4): the view observes the [`crate::Watch`] of every topic
//! its model reads, rebuilds the model when one changes, and redraws only
//! when the model came out different.

use gpui::{Context, Entity};
use kizuna_client_core::time::Moment;
use kizuna_client_engine::Topic;
use kizuna_client_view::{Memo, Refresh, ViewModel};

use crate::{Observed, Session, observe_topic};

/// Finds a view's feed in the view, so an observer can reach it: a plain
/// function, such as `fn feed(v: &mut Sidebar) -> &mut Feed<ChannelListModel>
/// { &mut v.channels }`.
pub type FeedOf<V, M> = fn(&mut V) -> &mut Feed<M>;

/// Puts the time into a model's arguments ([`Feed::new_timed`]).
pub type Retime<M> = fn(&mut <M as ViewModel>::Args, Moment);

/// A view's model, kept current from the topics it reads; one per view
/// (or per model a view shows).
///
/// ```text
/// struct Sidebar { channels: Feed<ChannelListModel> }
///
/// fn channels(v: &mut Sidebar) -> &mut Feed<ChannelListModel> { &mut v.channels }
///
/// // In the view's constructor (cx: &mut Context<Sidebar>):
/// let channels = Feed::new(&session, args, channels, cx);
/// // In render: map self.channels.model() onto the kit; read nothing else.
/// // When the arguments change (another workspace, the window scrolled):
/// self.channels.set_args(args, channels, cx);
/// ```
///
/// None of its methods may be called from inside an update of the session:
/// they read the session and ask it for watches (a double lease panics).
pub struct Feed<M: ViewModel> {
    session: Entity<Session>,
    memo: Memo<M>,
    /// For a model whose arguments carry the time: brings it up to date
    /// before each rebuild a topic causes.
    retime: Option<Retime<M>>,
    /// Each topic the model was last built from, observed (in [`Topic`]'s
    /// order).
    watched: Vec<Observed>,
}

impl<M: ViewModel> Feed<M> {
    /// The model for `args`, built now; the view `cx` belongs to observes
    /// the topics it reads from now on. `feed` finds this feed in the view.
    /// Not from inside an update of the session.
    pub fn new<V: 'static>(
        session: &Entity<Session>,
        args: M::Args,
        feed: FeedOf<V, M>,
        cx: &mut Context<V>,
    ) -> Self {
        Self::make(session, args, None, feed, cx)
    }

    /// [`Feed::new`], for a model whose arguments carry the time (a
    /// countdown: `ViewModel` rule 7, no clock reads in `build`). Before
    /// each rebuild a topic causes, `retime` puts the session's `now`
    /// ([`Session::now`]) into the arguments, so a tick with no new revision
    /// ([`Topic::SlowDown`]'s each shown second) still rebuilds, and the
    /// view redraws when the model changed.
    pub fn new_timed<V: 'static>(
        session: &Entity<Session>,
        args: M::Args,
        retime: Retime<M>,
        feed: FeedOf<V, M>,
        cx: &mut Context<V>,
    ) -> Self {
        Self::make(session, args, Some(retime), feed, cx)
    }

    fn make<V: 'static>(
        session: &Entity<Session>,
        mut args: M::Args,
        retime: Option<Retime<M>>,
        feed: FeedOf<V, M>,
        cx: &mut Context<V>,
    ) -> Self {
        let s = session.read(cx);
        if let Some(retime) = retime {
            retime(&mut args, s.now(cx));
        }
        let memo = Memo::new(s.engine(), args);
        let mut this = Self {
            session: session.clone(),
            memo,
            retime,
            watched: Vec::new(),
        };
        this.watch_topics(feed, cx);
        this
    }

    /// The model as last built: what the view draws.
    #[must_use]
    pub fn model(&self) -> &M {
        self.memo.model()
    }

    /// The memo: the arguments, the topics and revisions the model was
    /// built from, and how often it was built (tests).
    #[must_use]
    pub fn memo(&self) -> &Memo<M> {
        &self.memo
    }

    /// The topics the view observes now, in [`Topic`]'s order.
    pub fn topics(&self) -> impl Iterator<Item = Topic> + '_ {
        self.watched.iter().map(Observed::topic)
    }

    /// New arguments (another workspace or channel, the window scrolled):
    /// rebuilt if they differ, and the view redraws if the model changed.
    /// Not from inside an update of the session.
    pub fn set_args<V: 'static>(&mut self, args: M::Args, feed: FeedOf<V, M>, cx: &mut Context<V>) {
        self.refresh(&args, feed, cx);
    }

    /// A topic it reads changed (or ticked): the time brought up to date
    /// if the arguments carry it, then refreshed.
    fn changed<V: 'static>(&mut self, feed: FeedOf<V, M>, cx: &mut Context<V>) {
        let mut args = self.memo.args().clone();
        if let Some(retime) = self.retime {
            retime(&mut args, self.session.read(cx).now(cx));
        }
        self.refresh(&args, feed, cx);
    }

    /// Rebuilds the model if a topic it reads moved or `args` differ;
    /// notifies the view only when the model changed. Not from inside an
    /// update of the session (it reads it).
    fn refresh<V: 'static>(&mut self, args: &M::Args, feed: FeedOf<V, M>, cx: &mut Context<V>) {
        let refresh = self.memo.refresh(self.session.read(cx).engine(), args);
        if refresh == Refresh::Current {
            return;
        }
        // Which topics may depend on the state (ViewModel::topics).
        self.watch_topics(feed, cx);
        if refresh.redraw() {
            cx.notify();
        }
    }

    /// Observes exactly the topics the model was last built from.
    fn watch_topics<V: 'static>(&mut self, feed: FeedOf<V, M>, cx: &mut Context<V>) {
        let topics: Vec<Topic> = self.memo.stamp().topics().collect();
        self.watched.retain(|w| topics.contains(&w.topic()));
        for topic in topics {
            if self.watched.iter().any(|w| w.topic() == topic) {
                continue;
            }
            let observed = observe_topic(&self.session, topic, cx, move |view, _, cx| {
                feed(view).changed(feed, cx);
            });
            self.watched.push(observed);
        }
        self.watched.sort_by_key(Observed::topic);
    }
}
