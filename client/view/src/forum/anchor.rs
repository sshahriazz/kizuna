//! What stays put on screen when a forum's cards change under the person
//! reading them: a post pinned, moved up by a reply, filtered out, or a new
//! one above.

use std::collections::HashMap;
use std::ops::Range;

use kizuna_client_core::backend::ChannelId;

/// The first card on screen that is still there and didn't move: its place
/// before and now. `on_screen` are places in `before`. The cards that
/// didn't move are the most that kept their order (a card is one that moved
/// when the others kept theirs without it); `None` when none of them is on
/// screen.
#[must_use]
pub fn anchor(
    before: &[ChannelId],
    now: &[ChannelId],
    on_screen: &Range<usize>,
) -> Option<(usize, usize)> {
    let at: HashMap<ChannelId, usize> = now.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let places: Vec<(usize, usize)> = before
        .iter()
        .enumerate()
        .filter_map(|(old, id)| Some((old, *at.get(id)?)))
        .collect();
    // The longest run in order, from the end: `heads` holds the best start of
    // a run of each length. When two would do, the card that moved is the one
    // that went up, as a pin and a reply move it.
    let mut heads: Vec<usize> = Vec::new();
    let mut after: Vec<Option<usize>> = vec![None; places.len()];
    for (i, (_, new)) in places.iter().enumerate().rev() {
        let longer = heads.partition_point(|h| places.get(*h).is_some_and(|(_, n)| n > new));
        if let Some(after) = after.get_mut(i) {
            *after = longer.checked_sub(1).and_then(|l| heads.get(l)).copied();
        }
        match heads.get_mut(longer) {
            Some(head) => *head = i,
            None => heads.push(i),
        }
    }
    let run = std::iter::successors(heads.last().copied(), |i| after.get(*i).copied().flatten());
    run.filter_map(|i| places.get(i).copied())
        .find(|(old, _)| on_screen.contains(old))
}
