//! The members page's keys (v1's): ↓ in the search goes into the list; ↑ ↓ Home End and Page
//! Up Page Down choose a member, the action bar following; Enter on one goes to its Roles (in
//! `members_view`).

use gpui::{Context, Window};
use kizuna_ui_kit::focus::Step;
use kizuna_ui_kit::prelude::*;

use super::members::MembersPage;

/// Where the keys move the chosen member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Move {
    Step(Step),
    /// A screenful down (`true`) or up.
    Page(bool),
}

impl MembersPage {
    /// The keys moved in the list: the member there is focused and chosen.
    pub(super) fn choose(&mut self, to: Move, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.feed.model().rows.len();
        if len == 0 {
            return;
        }
        let at = match to {
            Move::Step(step) => self.rows.update(cx, |rows, cx| rows.go(step, window, cx)),
            Move::Page(down) => {
                let from = self.rows.read(cx).focused(window).unwrap_or(0);
                let page = self.page_rows(cx);
                let at = if down {
                    (from + page).min(len - 1)
                } else {
                    from.saturating_sub(page)
                };
                self.rows.update(cx, |rows, cx| rows.focus(at, window, cx));
                at
            }
        };
        if let Some(person) = self.feed.model().rows.get(at).map(|r| r.person) {
            self.select(person, cx);
        }
    }

    /// ↓ in the search: focus goes to the chosen member (else the first), who is chosen.
    pub(super) fn enter_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let Some(at) = model.selected.or((!model.rows.is_empty()).then_some(0)) else {
            return;
        };
        let person = model.rows.get(at).map(|r| r.person);
        self.rows.update(cx, |rows, cx| rows.focus(at, window, cx));
        if let Some(person) = person {
            self.select(person, cx);
        }
    }

    /// How many rows a screenful is: the list's height over a row's, at least one.
    fn page_rows(&self, cx: &Context<Self>) -> usize {
        let row = cx.theme().size.row_line;
        let height = self.scroll.bounds().size.height;
        let rows = (height / row).floor();
        if rows.is_finite() && rows >= 1.0 {
            // Whole rows of a list a few thousand long at most.
            rows as usize
        } else {
            1
        }
    }
}
