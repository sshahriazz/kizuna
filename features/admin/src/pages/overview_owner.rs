//! Overview's owner's parts. A community's **Discover** listing (slice 4.8; its owner's): who
//! can join (public, listed; or private, by invite), its category and its language, saved
//! with the details; others see them disabled, the section saying only the owner can. The
//! **owner** (the sample's: a person, not a role) with **Transfer ownership**: a dialog to
//! find a member who can manage the workspace (only they are offered; further pages are asked
//! for while none of those found can), no one picked at first. Once someone is, it asks the
//! sample's question ("Make Ada the owner?") and says what it means; the danger button waits
//! until then. It takes effect once the server has it; the page says who owns the workspace
//! now, and focus goes to the owner's row.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{Context, Window};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::admin::overview::OverviewModel;
use kizuna_client_view::admin::overview_draft::OverviewDraft;
use kizuna_client_view::admin::words as w;
use kizuna_session::Intent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::live_line;
use kizuna_ui_kit::theme::Tone;

use super::form::{self, Filled, FormSpec, Opening};
use super::overview::OverviewPage;

impl OverviewPage {
    /// A community's Discover listing; `None` for a team.
    pub(super) fn listing(
        &self,
        model: &OverviewModel,
        draft: &OverviewDraft,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let listing = model.listing.as_ref()?;
        let me = cx.weak_entity();
        let visibility = select(
            "overview-visibility",
            w::VISIBILITY,
            [option(w::JOIN_PUBLIC), option(w::JOIN_PRIVATE)],
        )
        .value(Some(usize::from(!draft.public)))
        .focusable(&self.focus.visibility)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| {
                p.chosen.public = Some(i == 0);
                p.edited(cx);
            });
        })
        .disabled(!listing.may.yes);
        let me = cx.weak_entity();
        let categories = Arc::clone(&listing.categories);
        let category = select(
            "overview-category",
            w::CATEGORY,
            categories.iter().map(|(_, label)| option(*label)),
        )
        .value(categories.iter().position(|(c, _)| *c == draft.category))
        .focusable(&self.focus.category)
        .on_change(move |i, _, cx| {
            let picked = categories.get(i).map(|(c, _)| *c);
            let _ = me.update(cx, |p, cx| {
                p.chosen.category = picked;
                p.edited(cx);
            });
        })
        .disabled(!listing.may_list.yes);
        let me = cx.weak_entity();
        let languages = Arc::clone(&listing.languages);
        let language = select(
            "overview-language",
            w::LANGUAGE,
            languages.iter().map(|(_, name)| option(name.clone())),
        )
        .value(languages.iter().position(|(tag, _)| *tag == draft.language))
        .focusable(&self.focus.language)
        .on_change(move |i, _, cx| {
            let picked = languages.get(i).map(|(tag, _)| tag.clone());
            let _ = me.update(cx, |p, cx| {
                p.chosen.language = picked;
                p.edited(cx);
            });
        })
        .disabled(!listing.may_list.yes);
        Some(
            section("overview-listing", w::LISTING)
                .about(w::LISTING_ABOUT)
                .child(
                    panel()
                        .rows()
                        .child(
                            setting_row("overview-visibility-row", w::VISIBILITY)
                                .about(w::VISIBILITY_ABOUT)
                                .control(visibility),
                        )
                        .child(
                            setting_row("overview-category-row", w::CATEGORY)
                                .about(w::LISTING_CATEGORY_ABOUT)
                                .control(category),
                        )
                        .child(
                            setting_row("overview-language-row", w::LANGUAGE)
                                .about(w::LISTING_LANGUAGE_ABOUT)
                                .control(language),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The owner, Transfer ownership, and what the transfer said (a live line).
    pub(super) fn owner(&self, model: &OverviewModel, cx: &mut Context<Self>) -> AnyElement {
        let transfer = button("overview-transfer", w::TRANSFER)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.focus.transfer)
            .disabled(!model.may_transfer.yes)
            .on_click(cx.listener(|p, _, window, cx| p.open_transfer(window, cx)));
        let transfer = match model.may_transfer.why {
            Some(why) if !model.may_transfer.yes => transfer.reason(why),
            _ => transfer,
        };
        let handed = self
            .handed
            .clone()
            .map(|words| live_line("overview-owner-said", Tone::Success, words));
        let about = format!("{} · {}", model.owner, model.kind_line);
        // Focus lands here once the workspace is handed on (Transfer ownership turns disabled).
        let row = div()
            .id("overview-owner-row")
            .track_focus(&self.focus.owner)
            .role(Role::Group)
            .aria_label(SharedString::from(format!("{}: {about}", w::OWNER)))
            .child(
                setting_row("overview-owner", w::OWNER)
                    .about(about)
                    .control(transfer),
            );
        section("overview-owner-section", w::OWNER)
            .about(w::OWNER_ABOUT)
            .child(panel().rows().child(row))
            .children(handed)
            .into_any_element()
    }

    /// Transfer ownership: find someone who can manage the workspace, then confirm.
    fn open_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let workspace = model.workspace;
        let managers = model.managers.clone();
        let opening = Opening {
            slot: |p: &mut Self| &mut p.dialog,
            asking: |p: &mut Self| &mut p.asking,
            title: w::TRANSFER.into(),
            confirm: (
                "overview-transfer-confirm",
                w::TRANSFER,
                ButtonStyle::Danger,
            ),
            spec: FormSpec {
                about: Some(w::TRANSFER_ABOUT.into()),
                find: Some((workspace, w::FIND_MANAGER)),
                only: Some(Rc::new(move |m| managers.includes(m.person, &m.roles))),
                nobody: Some(w::NO_MANAGER_FOUND),
                choose: Some(w::CHOOSE_OWNER),
                named: Some(Rc::new(|name: &str| {
                    (w::make_owner(name), w::owner_means(name))
                })),
                ..FormSpec::default()
            },
        };
        let send: form::Send<Self> = Rc::new(move |page, filled: Filled, cx| {
            let Some(to) = filled.person else {
                return Err(w::CHOOSE_OWNER.into());
            };
            let intent = Intent::Directory(DirectoryIntent::TransferOwnership { workspace, to });
            let id = page
                .changes
                .send_from_dialog(&page.session.clone(), intent, cx)?;
            page.handed = None;
            page.handing = Some((id, w::transferred(&filled.name).into()));
            Ok(id)
        });
        form::open(self, opening, send, window, cx);
    }
}
