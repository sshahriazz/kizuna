//! How the list's rows changed between two refreshes, as K7's virtual
//! list takes it: rows spliced in or out where they changed, rows pushed
//! at the bottom when they arrived, a message deleted on screen faded
//! out, rows that show something new measured again. Worked out by
//! [`RowKey`], which every row keeps for as long as the view lives.

use std::collections::HashMap;

use super::RowKey;

/// One change to the loaded rows, for the host to make to its list in the
/// order given. Positions count the loaded rows (0 is the oldest loaded),
/// as each change finds them: the splices come first, left to right, then
/// the rows that changed and those deleted, at their places after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListEdit {
    /// Every row is new (the first page, another channel, a jump back to
    /// the present): K7's `reset`.
    Reset,
    /// `added` rows took the place of `removed` rows at `at`: older or
    /// newer history loaded, a far end dropped, a divider placed or gone,
    /// a row moved. Nothing fades: K7's `splice(at..at + removed, added)`.
    Splice {
        at: usize,
        removed: usize,
        added: usize,
    },
    /// `count` rows arrived at the bottom (yours sent, or someone's
    /// message, with the window at the newest): K7's `push`, which fades
    /// them in.
    Push(usize),
    /// The row at `at` shows something new (an edit, a reaction, its
    /// delivery, a name): K7's `remeasure`.
    Changed(usize),
    /// The message at `at` was deleted while its row was in view: K7's
    /// `remove`, which fades it out. Its row stays among the rows for the
    /// fade only: until the list says it took it out
    /// ([`super::ChannelView::removed`]), or else until the next build,
    /// which takes it out with a splice. One deleted out of view leaves
    /// with a splice at once.
    Remove(usize),
}

/// What [`diff`] compares: a row's key and its signature (what it shows).
pub(super) type Keyed = (RowKey, u64);

/// The edits that turn the rows `old` into `new`. Each key is in each list
/// at most once. `arrivals`: rows added after the last row kept are
/// arrivals (the window was at the newest), not history.
pub(super) fn diff(old: &[Keyed], new: &[Keyed], arrivals: bool) -> Vec<ListEdit> {
    if old.is_empty() {
        return if new.is_empty() {
            Vec::new()
        } else {
            vec![ListEdit::Reset]
        };
    }
    let kept = kept(old, new);
    if kept.is_empty() && !new.is_empty() {
        return vec![ListEdit::Reset];
    }
    let mut splices = Vec::new();
    let mut changed = Vec::new();
    let (mut i, mut j) = (0, 0);
    let end = (new.len(), old.len());
    for (k, &(nj, oi)) in kept.iter().chain(std::iter::once(&end)).enumerate() {
        let removed = oi.saturating_sub(i);
        let added = nj.saturating_sub(j);
        let last = k == kept.len();
        if last && removed == 0 && added > 0 && arrivals {
            splices.push(ListEdit::Push(added));
        } else if removed > 0 || added > 0 {
            splices.push(ListEdit::Splice {
                at: j,
                removed,
                added,
            });
        }
        if !last && sig(old, oi) != sig(new, nj) {
            changed.push(ListEdit::Changed(nj));
        }
        i = oi.saturating_add(1);
        j = nj.saturating_add(1);
    }
    splices.extend(changed);
    splices
}

/// The signature at `ix`.
fn sig(rows: &[Keyed], ix: usize) -> Option<u64> {
    rows.get(ix).map(|(_, sig)| *sig)
}

/// The rows both lists keep, in order, as (index in `new`, index in
/// `old`): the most rows whose order didn't change. Any other row in both
/// moved, and goes out and in again.
fn kept(old: &[Keyed], new: &[Keyed]) -> Vec<(usize, usize)> {
    let at: HashMap<RowKey, usize> = old
        .iter()
        .enumerate()
        .map(|(i, (key, _))| (*key, i))
        .collect();
    let both: Vec<(usize, usize)> = new
        .iter()
        .enumerate()
        .filter_map(|(j, (key, _))| at.get(key).map(|i| (j, *i)))
        .collect();
    if both.is_sorted_by_key(|(_, i)| *i) {
        return both;
    }
    let olds: Vec<usize> = both.iter().map(|(_, i)| *i).collect();
    increasing(&olds)
        .into_iter()
        .filter_map(|ix| both.get(ix).copied())
        .collect()
}

/// The indices of a longest strictly increasing run in `seq` (not
/// necessarily contiguous), in order: patience sorting, O(n log n).
fn increasing(seq: &[usize]) -> Vec<usize> {
    // tails[l]: the index of the smallest end of a run of length l + 1.
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; seq.len()];
    for (ix, value) in seq.iter().enumerate() {
        let place = tails.partition_point(|t| seq.get(*t).is_some_and(|v| v < value));
        if let Some(slot) = before.get_mut(ix) {
            *slot = place.checked_sub(1).and_then(|p| tails.get(p).copied());
        }
        match tails.get_mut(place) {
            Some(tail) => *tail = ix,
            None => tails.push(ix),
        }
    }
    let mut out = Vec::with_capacity(tails.len());
    let mut at = tails.last().copied();
    while let Some(ix) = at {
        out.push(ix);
        at = before.get(ix).copied().flatten();
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(keys: &[i64]) -> Vec<Keyed> {
        keys.iter().map(|k| (RowKey::Day(*k), 0)).collect()
    }

    #[test]
    fn the_first_rows_are_a_reset_and_nothing_to_nothing_is_nothing() {
        assert_eq!(diff(&[], &rows(&[1, 2]), true), [ListEdit::Reset]);
        assert_eq!(diff(&[], &[], true), []);
        assert_eq!(
            diff(&rows(&[1, 2]), &rows(&[3, 4]), false),
            [ListEdit::Reset],
            "nothing in common: a jump"
        );
    }

    #[test]
    fn history_above_and_below_is_spliced_and_arrivals_pushed() {
        let old = rows(&[3, 4]);
        assert_eq!(
            diff(&old, &rows(&[1, 2, 3, 4]), false),
            [ListEdit::Splice {
                at: 0,
                removed: 0,
                added: 2
            }]
        );
        assert_eq!(
            diff(&old, &rows(&[3, 4, 5]), false),
            [ListEdit::Splice {
                at: 2,
                removed: 0,
                added: 1
            }],
            "a newer page"
        );
        assert_eq!(diff(&old, &rows(&[3, 4, 5, 6]), true), [ListEdit::Push(2)]);
        assert_eq!(
            diff(&old, &rows(&[3, 9, 4]), true),
            [ListEdit::Splice {
                at: 1,
                removed: 0,
                added: 1
            }],
            "not at the bottom: no fade"
        );
        assert_eq!(
            diff(&rows(&[1, 2, 3]), &rows(&[2, 3]), true),
            [ListEdit::Splice {
                at: 0,
                removed: 1,
                added: 0
            }],
            "a far end dropped"
        );
    }

    #[test]
    fn a_moved_row_goes_out_and_in_and_a_new_signature_is_a_change() {
        let old = rows(&[1, 2, 3, 4]);
        let new = rows(&[1, 3, 2, 4]);
        let edits = diff(&old, &new, true);
        // 3 goes in before 2, and out where it was.
        assert_eq!(
            edits,
            [
                ListEdit::Splice {
                    at: 1,
                    removed: 0,
                    added: 1
                },
                ListEdit::Splice {
                    at: 3,
                    removed: 1,
                    added: 0
                },
            ]
        );
        let mut changed = rows(&[1, 2, 3]);
        changed[1].1 = 7;
        assert_eq!(
            diff(&rows(&[1, 2, 3]), &changed, true),
            [ListEdit::Changed(1)]
        );
    }

    #[test]
    fn the_longest_kept_run_is_found() {
        assert_eq!(increasing(&[3, 1, 2, 5, 4]), [1, 2, 4]);
        assert_eq!(increasing(&[]), Vec::<usize>::new());
        assert_eq!(increasing(&[2, 2, 2]).len(), 1, "strictly");
    }
}
