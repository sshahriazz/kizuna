//! The rules checklist, setting row and field trigger pages.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{captioned, page};
use crate::ActiveTheme as _;
use crate::TextEditor;
use crate::avatar::{AvatarSize, Person};
use crate::badge::{TileSize, monogram};
use crate::button::button;
use crate::button::preview::{row, stops};
use crate::card::panel;
use crate::form::{
    FieldTrigger, Rules, SettingRow, TextField, Trailing, TriggerPlace, field_trigger, rules,
    setting_row,
};
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Disableable as _, Sizable as _, Size};

impl Component for Rules {
    const NAME: &'static str = "Rules checklist";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The rules a value must meet (docs/04 §9.3), ticking \
        as people type: a check in success-text when met, a minus in text-muted until then, \
        and the state in words for screen readers.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let some = rules("rules-some", "Username rules")
            .rule("3 to 20 characters", true)
            .rule("Letters, digits and dots", true)
            .rule("Starts with a letter", false);
        let all = rules("rules-all", "Code rules")
            .rule("6 to 8 digits", true)
            .rule("Digits only", true);
        page(
            [
                captioned("Some met", some, &theme),
                captioned("All met", all, &theme),
            ],
            &theme,
        )
    }
}

impl Component for SettingRow {
    const NAME: &'static str = "Setting row";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A setting (docs/04 §9.4): its name, a line about it \
        and its control at the row's end, split by rules in a panel; the control drops under \
        the text in compact windows; locked rows say who decides.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let mut focus = stops("setting-row-stops", 2, window, cx);
        let mut next = || focus.next().unwrap_or_else(|| cx.focus_handle());
        let (sign_out, export) = (next(), next());
        let name = window.use_keyed_state("setting-row-name", cx, |_, cx| {
            TextField::new(Trailing::None, cx, |cx| {
                let mut field = TextEditor::single_line("Display name", cx);
                field.update_editor(cx, |m| m.insert_text("Aiko Tanaka"));
                field
            })
        });
        let rows = panel()
            .rows()
            .named("settings-account", "Account")
            .child(
                setting_row("devices", "Signed-in devices")
                    .about("3 devices are signed in.")
                    .control(
                        button("sign-out", "Sign out others")
                            .size(Size::Small)
                            .focusable(&sign_out),
                    ),
            )
            .child(
                setting_row("export", "Export your data")
                    .about("A copy of your messages and files, by email.")
                    .control(
                        button("export-data", "Request export")
                            .size(Size::Small)
                            .focusable(&export),
                    ),
            )
            .child(
                setting_row("retention", "Message retention")
                    .about("Messages are kept for 1 year.")
                    .locked(true)
                    .control(button("retention-change", "Change").size(Size::Small)),
            );
        let link = window.use_keyed_state("setting-row-link", cx, |_, cx| {
            TextField::new(Trailing::None, cx, |cx| {
                let mut field = TextEditor::single_line("Invite link", cx);
                field.update_editor(cx, |m| m.insert_text("kizuna core"));
                field.set_error(Some("Use letters, numbers and dashes.".into()), cx);
                field
            })
        });
        let face = Person::workspace("ws-kizuna", "Kizuna Core", Some(4));
        let icon = div()
            .flex()
            .items_center()
            .gap(theme.space.s3)
            .child(
                monogram(&face)
                    .tile_size(TileSize::Avatar(AvatarSize::S64))
                    .label("setting-row-icon-face", "Kizuna Core"),
            )
            .child(button("setting-row-upload", "Upload picture").size(Size::Small))
            .child(
                button("setting-row-remove", "Remove")
                    .size(Size::Small)
                    .disabled(true),
            );
        let column = panel()
            .rows()
            .child(
                setting_row("display-name", "Display name")
                    .about("Shown next to your messages.")
                    .columns()
                    .field(&name),
            )
            .child(
                setting_row("invite-link", "Invite link")
                    .about("Its last part, after kizuna.app/join/.")
                    .columns()
                    .field(&link),
            )
            .child(
                setting_row("icon", "Icon")
                    .about("Its initials on its colour, or a picture.")
                    .group(icon),
            );
        page(
            [
                captioned("Rows in a panel", rows.into_any_element(), &theme),
                captioned(
                    "In the label column (the control under the text in compact windows): a field, one \
                     with its error under it, and a group of controls",
                    column.into_any_element(),
                    &theme,
                ),
            ],
            &theme,
        )
    }
}

impl Component for FieldTrigger {
    const NAME: &'static str = "Field trigger";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A button drawn as a field (docs/04 §9.3), which opens \
        the real one: the search overlay or the quick switcher, in a page, the sidebar or the \
        title bar.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let mut focus = stops("field-trigger-stops", 3, window, cx);
        let mut next = || focus.next().unwrap_or_else(|| cx.focus_handle());
        let places = [
            (TriggerPlace::Page, "trigger-page", "Search"),
            (
                TriggerPlace::Sidebar,
                "trigger-sidebar",
                "Search Kizuna Core",
            ),
            (TriggerPlace::TitleBar, "trigger-title", "Jump to…"),
        ];
        let live: Vec<FieldTrigger> = places
            .into_iter()
            .map(|(place, id, label)| field_trigger(id, label).place(place).focusable(&next()))
            .collect();
        let mut held: Vec<FieldTrigger> = Held::ALL
            .into_iter()
            .map(|state| field_trigger(state.name(), "Search").held(state))
            .collect();
        held.push(field_trigger("trigger-disabled", "Search").disabled(true));
        let held: Vec<AnyElement> = held.into_iter().map(|t| t.into_any_element()).collect();
        page(
            [
                row("Page, sidebar and title bar", live, &theme),
                row("Hover, pressed and focus held; disabled", held, &theme),
            ],
            &theme,
        )
    }
}
