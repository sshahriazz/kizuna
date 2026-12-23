//! Two drafts of one conversation, this device's and the server's: which
//! one goes on, as the server says what it has ([`later`]).
//!
//! **The one changed last wins**, unless what was typed here was typed
//! without seeing the other: over an old draft still in the field after a
//! sleep, or before the server had answered. Then both go on
//! ([`Later::Both`]): the server's, and after it what was typed here since
//! the words this device had in common with it ([`both`]). So one key
//! never puts old words over newer ones, and is never lost.

use kizuna_client_core::backend::DraftHead;
use kizuna_rich_text::{Block, Fragment, Inline, Line, Marks, Mention};

use super::draft::Draft;

/// Which of two drafts of one conversation to go on with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Later {
    /// This device's: it goes to the server.
    Here,
    /// The server's: changed (or sent) on another device since.
    Elsewhere,
    /// The server's with what was typed here after it ([`both`]).
    Both,
}

/// How this device's draft came to be what it is. Its times are this
/// computer's clock's (ms since the epoch).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Typed {
    /// The server's number it was written after (0: none).
    pub after_seq: u64,
    /// The server's draft was empty then.
    pub after_clear: bool,
    /// When the words it began from were written here, not on the server
    /// (typed in an earlier run; or a send, which emptied them). `None`:
    /// they are the server's.
    pub began_ms: Option<i64>,
    /// When it was first typed in after that (`None`: it wasn't).
    pub first_ms: Option<i64>,
    /// When it was last typed in.
    pub last_ms: i64,
    /// It was typed in while the server had yet to say what it has: when it
    /// had last been typed in before that (`i64::MIN`: it hadn't).
    pub unheard_ms: Option<i64>,
}

/// The one to go on with. `head`: the server's draft (`None`: never
/// drafted there). It counts only if it has a change this one wasn't
/// written after: a new number, except that emptying a draft leaves the
/// number it had.
///
/// Two clocks are compared: this computer's (when it was typed) and the
/// server's (when it took the change). The connection doesn't say how far
/// they are apart, so a computer whose clock is wrong is wrong here too
/// (docs/04 §9.3 *Drafts*); no clock is asked where the number says that
/// nothing changed, nor for what was typed before the server answered.
#[must_use]
pub fn later(typed: &Typed, head: Option<&DraftHead>) -> Later {
    let changed = |head: &&DraftHead| {
        head.last_seq > typed.after_seq
            || (head.last_seq == typed.after_seq && head.empty && !typed.after_clear)
    };
    let Some(theirs) = head.filter(changed).map(|h| h.updated_at_ms) else {
        return Later::Here;
    };
    if typed.began_ms.is_some_and(|began| began >= theirs) {
        return Later::Here;
    }
    let Some(first) = typed.first_ms else {
        return Later::Elsewhere;
    };
    let last = typed.unheard_ms.unwrap_or(typed.last_ms);
    if first > theirs && typed.unheard_ms.is_none() {
        Later::Both
    } else if last >= theirs {
        Later::Here
    } else if typed.unheard_ms.is_some() {
        Later::Both
    } else {
        Later::Elsewhere
    }
}

/// `theirs`, then what was typed in `mine` since `base`, on lines of its
/// own (nothing where `mine` only took words away). It replies to the
/// message chosen here, if one was, else to theirs.
#[must_use]
pub fn both(base: &Draft, mine: &Draft, theirs: &Draft) -> Draft {
    let added = added(&base.words, &mine.words);
    let words = if added.is_empty() {
        theirs.words.clone()
    } else if theirs.is_empty() {
        added
    } else {
        let mut words = theirs.words.clone().trimmed();
        words.lines.extend(added.lines);
        words
    };
    let chosen = |draft: &Draft| draft.reply_to.map(|r| r.message);
    let reply_to = if chosen(mine) == chosen(base) {
        theirs.reply_to
    } else {
        mine.reply_to
    };
    Draft { words, reply_to }
}

/// The smallest part of a draft that is typed at once.
#[derive(Clone, Copy, PartialEq)]
enum Unit<'a> {
    /// A line begins.
    Line(&'a Block),
    Char(char, &'a Marks),
    Mention(&'a Mention),
}

impl Unit<'_> {
    /// Part of a word.
    fn in_word(&self) -> bool {
        matches!(self, Unit::Char(c, _) if !c.is_whitespace())
    }

    fn is_blank(&self) -> bool {
        !self.in_word() && !matches!(self, Unit::Mention(_))
    }
}

fn units(words: &Fragment) -> Vec<Unit<'_>> {
    let mut units = Vec::new();
    for line in &words.lines {
        units.push(Unit::Line(&line.block));
        for inline in &line.inlines {
            match inline {
                Inline::Text { text, marks } => {
                    units.extend(text.chars().map(|c| Unit::Char(c, marks)));
                }
                Inline::Mention(mention) => units.push(Unit::Mention(mention)),
            }
        }
    }
    units
}

/// What `mine` has that `base` hasn't, with nothing blank around it: what
/// was typed at its end, or, changed inside, the words changed, whole.
fn added(base: &Fragment, mine: &Fragment) -> Fragment {
    let (base, mine) = (units(base), units(mine));
    let same = |(a, b): &(&Unit<'_>, &Unit<'_>)| a == b;
    let start = base.iter().zip(&mine).take_while(same).count();
    let (base_left, mine_left) = (base.get(start..), mine.get(start..));
    let (base_left, mine_left) = (base_left.unwrap_or(&[]), mine_left.unwrap_or(&[]));
    let kept_after = (base_left.iter().rev())
        .zip(mine_left.iter().rev())
        .take_while(same)
        .count();
    if mine_left.len() == kept_after {
        return Fragment::default();
    }
    let word = |unit: &&Unit<'_>| unit.in_word();
    let (mut from, mut to) = (start, mine.len() - kept_after);
    if !base_left.is_empty() {
        let (before, after) = (mine.get(..from), mine.get(to..));
        if mine.get(to - 1).is_some_and(Unit::in_word) {
            to += after.unwrap_or(&[]).iter().take_while(word).count();
        }
        if mine.get(from).is_some_and(Unit::in_word) {
            from -= before.unwrap_or(&[]).iter().rev().take_while(word).count();
        }
    }
    let blank = |unit: &&Unit<'_>| unit.is_blank();
    let changed = mine.get(from..to).unwrap_or(&[]);
    from += changed.iter().take_while(blank).count();
    let changed = mine.get(from..to).unwrap_or(&[]);
    to -= changed.iter().rev().take_while(blank).count();
    let changed = mine.get(from..to).unwrap_or(&[]);
    if changed.is_empty() {
        return Fragment::default();
    }
    let block = mine.get(..from).unwrap_or(&[]).iter().rev();
    let block = block.copied().find_map(|unit| match unit {
        Unit::Line(block) => Some(block.clone()),
        _ => None,
    });
    let mut line = Line::new(block.unwrap_or_default());
    let mut lines = Vec::new();
    for unit in changed {
        match *unit {
            Unit::Line(block) => {
                lines.push(std::mem::replace(&mut line, Line::new(block.clone())));
            }
            Unit::Char(c, marks) => line.push_text(c.encode_utf8(&mut [0; 4]), marks),
            Unit::Mention(mention) => line.push_mention(mention.clone()),
        }
    }
    lines.push(line);
    Fragment { lines }
}
