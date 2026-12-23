//! The visible window of a list (rule 2 in the crate docs): a model
//! carries the rows in view and the list's total, never the whole list.

/// Which rows of a list are in view: `len` rows from `start`, at most
/// [`Window::MAX_ROWS`]. The host gets it from its list's visible range
/// (`uniform_list` hands one to its render callback), with a few rows of
/// overscan if it wants them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Window {
    start: usize,
    len: usize,
}

impl Window {
    /// The most rows one model carries. Far more than any screen shows,
    /// overscan included; a bigger ask is cut to it, so no model ever holds
    /// a whole store.
    pub const MAX_ROWS: usize = 200;

    /// Rows built beyond those drawn, either side ([`Window::around`]).
    pub const MARGIN: usize = 50;
    /// The ends of [`Window::around`] are multiples of this.
    pub const STEP: usize = 25;

    /// `len` rows from `start` (`len` cut to [`Window::MAX_ROWS`]).
    #[must_use]
    pub fn new(start: usize, len: usize) -> Self {
        Self {
            start,
            len: len.min(Self::MAX_ROWS),
        }
    }

    /// The first `len` rows (a list just opened, before its first layout).
    #[must_use]
    pub fn top(len: usize) -> Self {
        Self::new(0, len)
    }

    /// The window over the half-open range `range` (a list's visible
    /// range), cut to [`Window::MAX_ROWS`].
    #[must_use]
    pub fn of(range: std::ops::Range<usize>) -> Self {
        Self::new(range.start, range.end.saturating_sub(range.start))
    }

    /// The rows to build of a list of `total` whose rows `seen` are drawn:
    /// [`Window::MARGIN`] more either side, the ends on [`Window::STEP`]s,
    /// so the window moves now and then and not with every row scrolled.
    #[must_use]
    pub fn around(seen: &std::ops::Range<usize>, total: usize) -> Self {
        let first = seen.start.min(total);
        let last = seen.end.min(total);
        let from = first.saturating_sub(Self::MARGIN) / Self::STEP * Self::STEP;
        let to = last.saturating_add(Self::MARGIN).div_ceil(Self::STEP) * Self::STEP;
        Self::new(from, to.saturating_sub(from))
    }

    /// The first row in view.
    #[must_use]
    pub fn start(self) -> usize {
        self.start
    }

    /// How many rows are asked for.
    #[must_use]
    pub fn len(self) -> usize {
        self.len
    }

    /// No rows are asked for.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len == 0
    }

    /// One past the last row asked for.
    #[must_use]
    pub fn end(self) -> usize {
        self.start.saturating_add(self.len)
    }
}

/// The rows of a list in a [`Window`], with the list's total.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rows<R> {
    /// Where `rows` start in the whole list (the window's start, or the
    /// total when the window begins past the end).
    pub start: usize,
    /// How many rows the whole list has (the view's item count).
    pub total: usize,
    /// The rows in the window, in order; fewer than asked at the end of
    /// the list.
    pub rows: Vec<R>,
}

/// An empty list (nothing loaded yet). By hand: a derive would ask
/// `R: Default`.
impl<R> Default for Rows<R> {
    fn default() -> Self {
        Self {
            start: 0,
            total: 0,
            rows: Vec::new(),
        }
    }
}

impl<R> Rows<R> {
    /// The rows of `window` in a list of `total` rows: `sources` walks the
    /// whole list cheaply (borrowed references, no allocation) and `build`
    /// makes a row from a source and its index, only for the rows in the
    /// window.
    ///
    /// Not a `map` before the window: skipping past a `map` still calls it
    /// for every row skipped.
    #[must_use]
    pub fn collect<S>(
        window: Window,
        total: usize,
        sources: impl Iterator<Item = S>,
        mut build: impl FnMut(usize, S) -> R,
    ) -> Self {
        let start = window.start().min(total);
        let len = window.end().min(total).saturating_sub(start);
        let mut rows = Vec::with_capacity(len);
        rows.extend(
            sources
                .enumerate()
                .skip(start)
                .take(len)
                .map(|(index, source)| build(index, source)),
        );
        Self { start, total, rows }
    }

    /// The rows in the window.
    #[must_use]
    pub fn as_slice(&self) -> &[R] {
        &self.rows
    }

    /// Row `index` of the whole list, if it is in the window.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&R> {
        self.rows.get(index.checked_sub(self.start)?)
    }

    /// The rows in the window, with their index in the whole list.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &R)> {
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| (self.start.saturating_add(i), r))
    }
}
