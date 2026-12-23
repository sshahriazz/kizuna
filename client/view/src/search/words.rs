//! What the quick switcher and the search overlay say, one place each.
//! docs/04 §9.9 has the groups' headings, the footer's hints and the empty
//! line; the rest is **not in docs/04 yet** (S15's wording, for the next
//! copy pass): the field's names and placeholders, the overlay's title,
//! the filters' reasons and the status lines.

/// The quick switcher's name (what screen readers call the dialog).
pub const SWITCHER: &str = "Quick switcher";
/// Its field's name.
pub const SWITCHER_FIELD: &str = "Go to";
/// Its field's placeholder.
pub const SWITCHER_PLACEHOLDER: &str = "Find a channel, a conversation or a person";
/// Its list box's name.
pub const SWITCHER_RESULTS: &str = "Places";
/// The groups' headings (docs/04 §9.9 "Quick switcher").
pub const RECENT: &str = "Recent";
pub const CHANNELS: &str = "Channels";
pub const PEOPLE: &str = "People";
/// The footer's hints (§9.9), each its key cap and its words.
pub const HINT_MOVE: &str = "to move";
pub const HINT_OPEN: &str = "to open";
pub const HINT_CLOSE: &str = "to close";
/// Nothing matched what is loaded, and the server found nothing either.
pub const NOTHING_MATCHES: &str = "Nothing matches. Try another name.";
/// A channel the person can see but hasn't joined (a team's): opening it
/// joins it.
pub const NOT_JOINED: &str = "Not joined";
/// Someone without a conversation yet: opening starts one.
pub const NEW_MESSAGE: &str = "New message";

/// The search overlay's title (a dialog's).
pub const SEARCH: &str = "Search";
/// Its field's name.
pub const SEARCH_FIELD: &str = "Search messages";
/// Its field's placeholder: the syntax in a few words.
pub const SEARCH_PLACEHOLDER: &str = "Search messages, from:@someone in:#channel has:file";
/// Its results' name.
pub const RESULTS: &str = "Results";
/// The field waited on the server longer than `delay-pending` (§9.3).
pub const SEARCHING: &str = "Searching…";
/// The searches made lately, offered while the field is empty.
pub const RECENT_SEARCHES: &str = "Recent searches";
/// Under them (or alone): how searching works.
pub const SEARCH_TIP: &str = "Every word must appear. Use the filters to look in one channel, at \
    one person's messages, or for links, files and images.";
/// The next page of results.
pub const MORE_RESULTS: &str = "More results";
/// As many results as are kept show ([`super::RESULTS_MAX`]).
pub const RESULTS_LIMIT: &str =
    "These are the best 200 results. Add words or filters to narrow them.";
/// Filters alone found nothing.
pub const NONE_MATCH_FILTERS: &str = "No messages match these filters. Try fewer of them.";
/// Takes every filter out of the field.
pub const CLEAR_FILTERS: &str = "Clear filters";
/// The chips' group.
pub const FILTERS: &str = "Filters";
/// The search overlay's filters (§9.9 "Search overlay"): the pickers, and
/// what each says while nothing is picked.
pub const FROM: &str = "From";
pub const ANYONE: &str = "Anyone";
pub const IN: &str = "In";
pub const ANY_CHANNEL: &str = "Any channel";
pub const DATE: &str = "Date";
pub const ANY_TIME: &str = "Any time";
/// The Date menu.
pub const TODAY: &str = "Today";
pub const THIS_WEEK: &str = "This week";
pub const THIS_MONTH: &str = "This month";
pub const AFTER: &str = "After";
pub const BEFORE: &str = "Before";
pub const AFTER_A_DAY: &str = "After a day\u{2026}";
pub const BEFORE_A_DAY: &str = "Before a day\u{2026}";
/// The toggles.
pub const HAS_LINK: &str = "Has a link";
pub const HAS_FILE: &str = "Has a file";
pub const HAS_IMAGE: &str = "Has an image";
pub const HAS_PIN: &str = "Is pinned";
pub const MENTIONS_ME: &str = "Mentions me";
/// "Mentions me" has no server filter yet (`messaging.search_messages`
/// takes from:, in:, has: and dates): coming soon, never hidden.
pub const MENTIONS_ME_SOON: &str = "Finding the messages that mention you is coming soon.";
/// The menu of the rest.
pub const MORE_FILTERS: &str = "More filters";
/// In it, and first in the From picker: your own messages.
pub const FROM_ME: &str = "From me";
pub const ME: &str = "Me";
/// The From picker: its name, its field's, its placeholder and its list's.
pub const PICK_PERSON: &str = "From whom";
pub const FIND_PERSON: &str = "Find a person";
pub const PICK_PEOPLE: &str = "People";
/// The In picker's.
pub const PICK_PLACE: &str = "In which channel";
pub const FIND_PLACE: &str = "Find a channel or a person";
pub const PICK_PLACES: &str = "Channels and conversations";
/// The pickers' line while the server looks, and when nothing matches.
pub const NO_PERSON: &str = "No one found";
pub const NO_PLACE: &str = "No channel found";
/// A channel whose name isn't loaded here.
pub const SOME_CHANNEL: &str = "A channel";

/// "No results for "rail spacing". Try fewer words." (docs/04 §9.9).
#[must_use]
pub fn no_results(query: &str) -> String {
    format!("No results for \u{201c}{query}\u{201d}. Try fewer words.")
}

/// "1 result", "20 results".
#[must_use]
pub fn count(n: usize) -> String {
    if n == 1 {
        "1 result".to_owned()
    } else {
        format!("{n} results")
    }
}

/// "1 result", "20 results in 3 channels"; `more`: "so far".
#[must_use]
pub fn results(n: usize, channels: usize, more: bool) -> String {
    let more = if more { " so far" } else { "" };
    match (n, channels) {
        (1, _) => format!("1 result{more}"),
        (n, 1) => format!("{n} results in 1 channel{more}"),
        (n, k) => format!("{n} results in {k} channels{more}"),
    }
}

/// "2 people", "3 channels": a picker chip's value when the field names
/// more than one.
#[must_use]
pub fn several(filter: super::Filter, n: usize) -> String {
    match filter {
        super::Filter::From => format!("{n} people"),
        _ => format!("{n} channels"),
    }
}

/// "1 mention", "3 mentions" (the kit's row words).
#[must_use]
pub fn mentions(n: u32) -> String {
    if n == 1 {
        "1 mention".to_owned()
    } else {
        format!("{n} mentions")
    }
}
