//! The open DM's header (docs/04 §9.5 "Pane header (and the channel header)"): the person's
//! avatar with their presence, their name and the presence in words; or a group's faces, its
//! title and how many are in it. Then its actions: Call (coming soon, §9.8), Add people
//! (a group's: more people; a DM's: a new group with the person), Rename group and Leave group
//! (a group's), and the host's own last (Details).
//!
//! The buttons send the feature's actions ([`crate::AddPeople`] and the others), which the
//! host's root answers ([`crate::on_actions`]).

use gpui::{AnyElement, App, FocusHandle, IntoElement as _};
use kizuna_client_view::dms::HeaderDm;
use kizuna_ui_kit::avatar::{AvatarSize, Ground, avatar, avatar_stack};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::pane_header;

use crate::rows::{person, presence};
use crate::words::{CALL, CALL_SOON, LEAVE, RENAME};
use crate::{AddPeople, LeaveGroup, RenameGroup};

/// The header's Tab stops, kept by the host across draws.
pub struct DmHeaderKeys {
    add: FocusHandle,
    rename: FocusHandle,
    leave: FocusHandle,
}

impl DmHeaderKeys {
    pub fn new(cx: &mut App) -> Self {
        Self {
            add: cx.focus_handle().tab_stop(true),
            rename: cx.focus_handle().tab_stop(true),
            leave: cx.focus_handle().tab_stop(true),
        }
    }
}

/// `dm`'s header, titled at level 1, with `details` (the host's Details button) last.
#[must_use]
pub fn dm_header(dm: &HeaderDm, keys: &DmHeaderKeys, details: AnyElement) -> AnyElement {
    let leading = if dm.group {
        let people: Vec<_> = dm.faces.iter().map(person).collect();
        avatar_stack("dm-header-faces", people.iter(), dm.people.len())
            .avatar_size(AvatarSize::Row)
            .on(Ground::App)
            .into_any_element()
    } else {
        match dm.faces.first() {
            Some(face) => {
                let mut face = avatar("dm-header-face", &person(face))
                    .avatar_size(AvatarSize::Row)
                    .on(Ground::App)
                    .decorative();
                if let Some(with) = dm.presence {
                    face = face.presence(presence(with));
                }
                face.into_any_element()
            }
            None => div().into_any_element(),
        }
    };
    let action = |id: &'static str, glyph: Icon, label: &'static str, focus: &FocusHandle| {
        icon_button(id, glyph, label).focusable(focus)
    };
    let mut actions = vec![
        icon_button("dm-call", Icon::Phone, CALL)
            .disabled(true)
            .reason(CALL_SOON)
            .into_any_element(),
        action(
            "dm-add-people",
            Icon::UserPlus,
            kizuna_client_view::dms::ADD_PEOPLE,
            &keys.add,
        )
        .on_click(|_, window, cx| window.dispatch_action(Box::new(AddPeople), cx))
        .into_any_element(),
    ];
    if dm.group {
        actions.push(
            action("dm-rename", Icon::Pencil, RENAME, &keys.rename)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(RenameGroup), cx))
                .into_any_element(),
        );
        actions.push(
            action("dm-leave", Icon::Logout, LEAVE, &keys.leave)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(LeaveGroup), cx))
                .into_any_element(),
        );
    }
    actions.push(details);
    pane_header("dm-title", dm.title.clone(), 1)
        .leading(leading)
        .subtitle("dm-subtitle", dm.subtitle.clone())
        .spoken(dm.a11y_label.clone())
        .children(actions)
        .into_any_element()
}
