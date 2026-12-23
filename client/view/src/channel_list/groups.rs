//! The sidebar list's rows in their groups (S14): the person's sections
//! (Starred first, then their own, slice 5.5), a "Channels" header over
//! the channels in none (only when there are sections), the uncategorised
//! channels, then each category. Hidden channels are left out; a
//! collapsed category is its header alone.
//!
//! Built lazily, as the crate docs ask: the sources are walked (twice: to
//! count, then to build the window), and only the rows in the window are
//! made. Membership of a section is looked up in the layout's own lists,
//! so nothing is allocated for the rows out of view.

use std::collections::HashSet;

use kizuna_client_core::backend::{
    Category, Channel, ChannelId, Id, LayoutState, SidebarSection, WorkspaceChannels,
};

use super::{CategoryRow, ChannelListRow, ChannelRow, Group, RowMarks, channel_a11y, count, glyph};
use crate::{Rows, Window};

/// The Starred section's name (not in docs/04 yet).
pub const STARRED: &str = "Starred";
/// The header over the channels in no section, when there are sections.
pub const CHANNELS: &str = "Channels";

/// The rows of `window`, `open` selected, with `layout`'s sections and
/// collapsed categories.
pub(super) fn rows_in(
    list: &WorkspaceChannels,
    layout: &LayoutState,
    window: Window,
    open: Option<ChannelId>,
    marks: &dyn Fn(&Channel) -> RowMarks,
) -> (Rows<ChannelListRow>, Option<usize>) {
    let ws = list.workspace_id.as_bytes();
    let sections = || {
        layout
            .sections
            .iter()
            .filter(move |s| s.workspace_id.as_slice() == ws)
    };
    let listed = |id: &[u8]| {
        list.channels
            .iter()
            .find(|c| c.id.as_bytes().as_slice() == id && !c.hidden)
    };
    // Every channel in one of the person's sections, looked up once.
    let sectioned: HashSet<&[u8]> = sections()
        .flat_map(|s| s.channel_ids.iter().map(Vec::as_slice))
        .collect();
    let sectioned = &sectioned;
    let in_section = move |c: &Channel| sectioned.contains(c.id.as_bytes().as_slice());
    // Starred shows while it holds a channel listed here; the person's own
    // sections always do.
    let shown =
        move |s: &&SidebarSection| !s.starred || s.channel_ids.iter().any(|b| listed(b).is_some());
    let any_section = sections().any(|s| shown(&s));
    let collapsed = |category: &Category| {
        layout
            .collapsed_category_ids
            .iter()
            .any(|b| b.as_slice() == category.id.as_bytes())
    };
    let free = move |c: &&Channel| !c.hidden && !in_section(c);
    let known = |c: &Channel| c.category_id.is_some_and(|id| list.category(id).is_some());
    let sources = move || {
        let personal = sections().filter(shown).flat_map(move |section| {
            let channels = move || section.channel_ids.iter().filter_map(move |b| listed(b));
            std::iter::once(Source::Header(Header::Section(section), channels().count())).chain(
                channels()
                    .enumerate()
                    .map(|(i, c)| Source::Channel(c, true, i == 0)),
            )
        });
        let loose = move || list.channels.iter().filter(free).filter(move |c| !known(c));
        let channels_header = any_section
            .then(|| Source::Header(Header::Channels, loose().count()))
            .into_iter();
        let loose_rows = loose()
            .enumerate()
            .map(move |(i, c)| Source::Channel(c, any_section, i == 0));
        let grouped = list.categories.iter().flat_map(move |category| {
            let inside = move || {
                list.channels
                    .iter()
                    .filter(free)
                    .filter(move |c| c.category_id == Some(category.id))
            };
            let folded = collapsed(category);
            let header = Source::Header(Header::Category(category, folded), inside().count());
            std::iter::once(header).chain(
                inside()
                    .take(if folded { 0 } else { usize::MAX })
                    .enumerate()
                    .map(|(i, c)| Source::Channel(c, true, i == 0)),
            )
        });
        personal
            .chain(channels_header)
            .chain(loose_rows)
            .chain(grouped)
    };
    let total = sources().count();
    // The open channel's place, built or not (its first, if it is in a section too).
    let open_row = open
        .and_then(|id| sources().position(|s| matches!(s, Source::Channel(c, ..) if c.id == id)));
    let rows = Rows::collect(window, total, sources(), |index, source| {
        source.row(index == 0, open, marks)
    });
    (rows, open_row)
}

/// What a header heads, borrowed from the store or the layout.
enum Header<'a> {
    Section(&'a SidebarSection),
    Channels,
    /// A category, and whether it is collapsed.
    Category(&'a Category, bool),
}

/// A row before it is built (borrowed; never leaves here).
enum Source<'a> {
    /// A header and how many channels it holds.
    Header(Header<'a>, usize),
    /// A channel, whether it is indented, and whether it is first in its
    /// group.
    Channel(&'a Channel, bool, bool),
}

impl Source<'_> {
    fn row(
        self,
        first: bool,
        open: Option<ChannelId>,
        marks: &dyn Fn(&Channel) -> RowMarks,
    ) -> ChannelListRow {
        match self {
            Self::Header(header, channels) => {
                let (group, label, collapsed, what) = match header {
                    Header::Category(c, folded) => {
                        (Group::Category(c.id), c.name.clone(), folded, "category")
                    }
                    Header::Section(s) if s.starred => {
                        (Group::Starred, STARRED.to_owned(), false, "section")
                    }
                    Header::Section(s) => {
                        let id = Id::from_wire(&s.id).map_or(Group::Channels, Group::Section);
                        (id, s.name.clone(), false, "section")
                    }
                    Header::Channels => (Group::Channels, CHANNELS.to_owned(), false, "section"),
                };
                let folded = if collapsed { ", collapsed" } else { "" };
                let a11y_label = format!(
                    "{label}, {what}, {}{folded}",
                    count(channels, "channel", "channels")
                );
                ChannelListRow::Category(CategoryRow {
                    group,
                    label,
                    channels,
                    first,
                    collapsed,
                    a11y_label,
                })
            }
            Self::Channel(channel, indented, first_in_group) => {
                let read_only = !channel.can_post;
                let shown = marks(channel);
                ChannelListRow::Channel(ChannelRow {
                    id: channel.id,
                    label: channel.name.clone(),
                    glyph: glyph(channel),
                    selected: open == Some(channel.id),
                    private: channel.is_private,
                    read_only,
                    indented,
                    first_in_group,
                    unread: shown.unread,
                    mentions: shown.mentions,
                    muted: shown.muted,
                    a11y_label: channel_a11y(channel, read_only, shown),
                })
            }
        }
    }
}
