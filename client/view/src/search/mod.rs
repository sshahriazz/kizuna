//! Search (work-list S15, CLIENT-WORK V4.8; catalog 12.1–12.3; docs/04
//! §9.9 "Quick switcher" and "Search overlay"), as plain data.
//!
//! - **The quick switcher** ([`SwitcherModel`], ⌘K): channels, DMs and
//!   people the field's words find, first from what is loaded (ranked as
//!   the server ranks), then with what the server found; the recently
//!   opened with nothing typed. Each row says where it goes
//!   ([`Destination`]).
//! - **The search overlay** ([`Search`], ⌘F): the field's words and
//!   filters, the search on its way (Enter searches), the results so far
//!   and their pages; [`SearchModel`] draws the results grouped by channel,
//!   the words that matched marked, each saying where opening it jumps
//!   ([`Jump`], 12.3: the message list loads the page around it).
//! - **Words**: `words`, one place each.

mod query;
mod results;
mod switcher;
pub mod words;

#[cfg(test)]
mod tests;

pub use query::{Filter, Hit, Search};
pub use results::{
    Jump, Place, ResultHeading, ResultRow, SearchArgs, SearchModel, SearchRow, byte_ranges,
};
pub use switcher::{
    Destination, Found, GROUP_MAX, Lead, SwitcherArgs, SwitcherGroup, SwitcherModel, SwitcherRow,
};
