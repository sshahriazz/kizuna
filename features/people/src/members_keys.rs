//! The member list's keyboard: ↑ ↓ Page Up Page Down Home End move between members (headings
//! and the loading row are skipped), Enter opens the member's profile, ↓ in the field moves
//! into the list. The keyboard's row is kept as the member, not a position, so it stays on
//! them as presence moves people about.

use gpui::{Context, ScrollStrategy, Window};
use kizuna_client_core::backend::PersonId;
use kizuna_client_view::people::MemberRow;
use kizuna_ui_kit::text_editor::MoveDown;

use crate::OpenMember;
use crate::members::MembersPanel;

/// A screenful for Page Up and Page Down.
pub(crate) const PAGE_ROWS: isize = 10;

/// Where the keyboard goes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Step {
    First,
    Last,
    By(isize),
}

impl MembersPanel {
    /// The keyboard's member's row now, if they are in the rows the model carries.
    pub(crate) fn current_index(&self) -> Option<usize> {
        let current = self.current?;
        self.feed
            .model()
            .rows
            .iter()
            .find_map(|(i, row)| match row {
                MemberRow::Member(m) if m.person == current => Some(i),
                _ => None,
            })
    }

    /// The member at row `index`, if a member is there.
    pub(crate) fn member_at(&self, index: usize) -> Option<PersonId> {
        match self.feed.model().rows.get(index) {
            Some(MemberRow::Member(m)) => Some(m.person),
            _ => None,
        }
    }

    /// The keyboard moves to the member `step` rows on (or to the first or last).
    pub(crate) fn step(&mut self, to: Step, cx: &mut Context<Self>) {
        let current = self.current_index();
        let total = self.feed.model().rows.total;
        let from = current.unwrap_or(0);
        let (mut at, forward) = match to {
            Step::First => (0, true),
            Step::Last => (total.saturating_sub(1), false),
            Step::By(n) if n >= 0 => {
                let to = from.saturating_add(n.unsigned_abs());
                (to.min(total.saturating_sub(1)), true)
            }
            Step::By(n) => (from.saturating_sub(n.unsigned_abs()), false),
        };
        if current.is_none() && matches!(to, Step::By(_)) {
            at = 0;
        }
        // Further than the rows the model builds (Home and End of a long list): it builds those.
        self.build_around(&(at..at.saturating_add(1).min(total)), cx);
        let rows = &self.feed.model().rows;
        let is_member = |i: usize| matches!(rows.get(i), Some(MemberRow::Member(_)));
        // Past a heading (or the loading row) to the next member that way, else back.
        let ahead = || (at..total).find(|&i| is_member(i));
        let behind = || {
            (0..=at.min(total.saturating_sub(1)))
                .rev()
                .find(|&i| is_member(i))
        };
        let found = if forward {
            ahead().or_else(behind)
        } else {
            behind().or_else(ahead)
        };
        if let Some(i) = found {
            self.current = self.member_at(i);
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// Enter: the keyboard's member's profile, beside their row.
    pub(crate) fn open_current(
        &mut self,
        _: &OpenMember,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.current_index() {
            let at = self.current_at.get();
            self.open(index, at, window, cx);
        }
    }

    /// ↓ in the field: into the list.
    pub(crate) fn move_into_list(
        &mut self,
        _: &MoveDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.list, cx);
        if self.current_index().is_none() {
            self.step(Step::First, cx);
        }
    }
}
