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
/// Shown before a search: what Enter does.
pub const SEARCH_HINT: &str = "Press Enter to search.";
/// The next page of results.
pub const MORE_RESULTS: &str = "More results";
/// The search overlay's filters (§9.9 "Search overlay").
pub const FROM: &str = "From";
pub const IN: &str = "In";
pub const HAS_FILE: &str = "Has a file";
pub const DATE: &str = "Date";
pub const MENTIONS_ME: &str = "Mentions me";
pub const MORE_FILTERS: &str = "More filters";
/// The chips' group.
pub const FILTERS: &str = "Filters";
/// "Mentions me" has no server filter yet (`messaging.search_messages`
/// takes from:, in:, has: and dates): coming soon, never hidden.
pub const MENTIONS_ME_SOON: &str = "Finding the messages that mention you is coming soon.";
/// The rest of the filters (has a link, an image or a pin; before a date)
/// have no menu yet; typing them in the field works.
pub const MORE_FILTERS_SOON: &str = "A menu of every filter is coming soon. You can type them \
    now: has:link, has:image, has:pin, before:2026-12-31.";
/// A channel whose name isn't loaded here.
pub const SOME_CHANNEL: &str = "A channel";

/// "No results for "rail spacing". Try fewer words." (docs/04 §9.9).
#[must_use]
pub fn no_results(query: &str) -> String {
    format!("No results for \u{201c}{query}\u{201d}. Try fewer words.")
}

/// "20 results", "1 result" (a page's count, said politely as it comes).
#[must_use]
pub fn results(n: usize, more: bool) -> String {
    let more = if more { " so far" } else { "" };
    if n == 1 {
        format!("1 result{more}")
    } else {
        format!("{n} results{more}")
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
