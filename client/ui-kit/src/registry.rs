//! The component registry (CLIENT-WORK V1.K, K8): every kit component, with its scope, its
//! status, a line about it and a preview of every state. It drives the Gallery (a page per
//! component), and later `just shots` and the keyboard tests (T2).
//!
//! Kept by hand: a component joins by implementing [`Component`] and adding one
//! [`Entry::of`] line to [`COMPONENTS`]. `tests/registry.rs` reads the kit's source, so a
//! component that draws (`impl RenderOnce` or `impl Render`) without a [`Component`] impl, or
//! with one but no entry here, fails a test.

use gpui::{AnyElement, App, Window};

use crate::overlay::OverlayFixture;
use crate::press::Specimen;
use crate::scroll::Scrollbar;
use crate::text_editor::TextEditor;
use crate::virtual_list::VirtualList;

/// Where a component belongs: the families of docs/04 §9, plus the foundation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    /// What every component is built on: the press core (docs/04 §10).
    Foundation,
    /// Buttons, icon buttons, links, toolbars (§9.1).
    Actions,
    /// Checkboxes, switches, radios, tabs, segmented controls, selects (§9.2).
    Choices,
    /// Text fields, form fields, the editor, date pickers (§9.3).
    TextEntry,
    /// Rows, lists, tables (§9.4).
    Rows,
    /// The rail, sidebar, panes and splitters (§9.5).
    Shell,
    /// Message rows and their parts (§9.6).
    Messages,
    /// Avatars, presence, badges, chips (§9.7).
    People,
    /// Cards, banners, empty states, progress (§9.8).
    Surfaces,
    /// Menus, popovers, tooltips, dialogs, sheets, toasts (§9.9).
    Overlays,
    /// Text, headings and pages (§9.10).
    Text,
}

impl Scope {
    pub const ALL: [Self; 11] = [
        Self::Foundation,
        Self::Actions,
        Self::Choices,
        Self::TextEntry,
        Self::Rows,
        Self::Shell,
        Self::Messages,
        Self::People,
        Self::Surfaces,
        Self::Overlays,
        Self::Text,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Foundation => "Foundation",
            Self::Actions => "Actions",
            Self::Choices => "Choices",
            Self::TextEntry => "Text entry",
            Self::Rows => "Rows and lists",
            Self::Shell => "Shell",
            Self::Messages => "Messages",
            Self::People => "People, marks and labels",
            Self::Surfaces => "Surfaces and feedback",
            Self::Overlays => "Overlays",
            Self::Text => "Text, headings and pages",
        }
    }
}

/// How far a component has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Shows the foundation; no screen uses it.
    Fixture,
    /// Built, with its tests; its look-and-feel review (K7) is still to come.
    Draft,
    /// Reviewed against docs/04 and its identity pages: screens may use it.
    Ready,
}

impl Status {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fixture => "Fixture",
            Self::Draft => "Draft",
            Self::Ready => "Ready",
        }
    }
}

/// What every registered component tells the Gallery about itself.
pub trait Component {
    /// Its name, as the Gallery lists it.
    const NAME: &'static str;
    const SCOPE: Scope;
    const STATUS: Status;
    /// One or two sentences: what it is and where it is used.
    const DESCRIPTION: &'static str;

    /// Every state of the component, built from `cx.theme()`, so the Gallery's identity, theme,
    /// density and text-size switches show it in each. State a preview needs across frames
    /// (focus handles) is kept with `window.use_keyed_state`.
    fn preview(window: &mut Window, cx: &mut App) -> AnyElement;
}

/// One registered component.
#[derive(Clone, Copy)]
pub struct Entry {
    pub name: &'static str,
    pub scope: Scope,
    pub status: Status,
    pub description: &'static str,
    preview: fn(&mut Window, &mut App) -> AnyElement,
    type_name: fn() -> &'static str,
}

impl Entry {
    /// The entry for component `C`.
    #[must_use]
    pub const fn of<C: Component>() -> Self {
        Self {
            name: C::NAME,
            scope: C::SCOPE,
            status: C::STATUS,
            description: C::DESCRIPTION,
            preview: C::preview,
            type_name: std::any::type_name::<C>,
        }
    }

    /// The component's preview, every state.
    pub fn preview(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        (self.preview)(window, cx)
    }

    /// The component's type, by its last path segment (`Specimen`).
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        let full = (self.type_name)();
        full.rsplit("::").next().unwrap_or(full)
    }
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("name", &self.name)
            .field("scope", &self.scope)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Every kit component, by scope, then in the order the Gallery lists them.
pub const COMPONENTS: &[Entry] = &[
    Entry::of::<Specimen>(),
    Entry::of::<crate::icon::IconElement>(),
    Entry::of::<crate::icon::IconMoment>(),
    Entry::of::<crate::button::Button>(),
    Entry::of::<crate::button::IconButton>(),
    Entry::of::<crate::button::MembersButton>(),
    Entry::of::<crate::link::Link>(),
    Entry::of::<crate::toolbar::Toolbar>(),
    Entry::of::<crate::toolbar::ActionBar>(),
    Entry::of::<crate::choice::Checkbox>(),
    Entry::of::<crate::choice::RadioGroup>(),
    Entry::of::<crate::choice::dot::RadioDot>(),
    Entry::of::<crate::choice::Switch>(),
    Entry::of::<crate::choice::SegmentedControl>(),
    Entry::of::<crate::choice::Tabs>(),
    Entry::of::<crate::menu::Select>(),
    Entry::of::<TextEditor>(),
    Entry::of::<crate::text_editor::menus::Suggestions>(),
    Entry::of::<crate::text_editor::menus::SelectionToolbar>(),
    Entry::of::<crate::composer::Composer>(),
    Entry::of::<crate::form::TextField>(),
    Entry::of::<crate::form::CopyField>(),
    Entry::of::<crate::form::FormField>(),
    Entry::of::<crate::form::Rules>(),
    Entry::of::<crate::form::FieldTrigger>(),
    Entry::of::<crate::calendar::Calendar>(),
    Entry::of::<crate::calendar::DatePicker>(),
    Entry::of::<crate::calendar::TimeField>(),
    Entry::of::<crate::form::SettingRow>(),
    Entry::of::<crate::list_item::ListItem>(),
    Entry::of::<crate::list_item::NavItem>(),
    Entry::of::<crate::list_item::SectionHeader>(),
    Entry::of::<crate::list_item::Reorder>(),
    Entry::of::<crate::expandable::ExpandableRow>(),
    Entry::of::<crate::table::DataTable>(),
    Entry::of::<crate::table::PermissionMatrix>(),
    Entry::of::<crate::shell::Pane>(),
    Entry::of::<crate::shell::Splitter>(),
    Entry::of::<crate::shell::PaneHeader>(),
    Entry::of::<crate::shell::WorkspaceHead>(),
    Entry::of::<crate::status::ConnectionBanner>(),
    Entry::of::<Scrollbar>(),
    Entry::of::<crate::scroll::ScrollArea>(),
    Entry::of::<crate::mark::Mark>(),
    Entry::of::<VirtualList>(),
    Entry::of::<crate::list_item::JumpPill>(),
    Entry::of::<crate::message::MessageRow>(),
    Entry::of::<crate::message::TypingLine>(),
    Entry::of::<crate::media::Picture>(),
    Entry::of::<crate::media::ImageGrid>(),
    Entry::of::<crate::media::FileCard>(),
    Entry::of::<crate::media::Attachments>(),
    Entry::of::<crate::list_item::UnreadDot>(),
    Entry::of::<crate::list_item::CountBadge>(),
    Entry::of::<crate::list_item::RailPill>(),
    Entry::of::<crate::avatar::Avatar>(),
    Entry::of::<crate::avatar::PresenceMark>(),
    Entry::of::<crate::avatar::AvatarStack>(),
    Entry::of::<crate::avatar::AvatarButton>(),
    Entry::of::<crate::avatar::RailTile>(),
    Entry::of::<crate::badge::Tag>(),
    Entry::of::<crate::badge::StatusLabel>(),
    Entry::of::<crate::badge::IconTile>(),
    Entry::of::<crate::chip::Chip>(),
    Entry::of::<crate::chip::ReactionChip>(),
    Entry::of::<crate::people_picker::PeoplePicker>(),
    Entry::of::<crate::emoji::AnimatedEmoji>(),
    Entry::of::<crate::emoji::Burst>(),
    Entry::of::<crate::shortcuts::KeyCap>(),
    Entry::of::<crate::card::Card>(),
    Entry::of::<crate::card::Surface>(),
    Entry::of::<crate::theme::IdentitySample>(),
    Entry::of::<crate::chart::StatTile>(),
    Entry::of::<crate::chart::BarChart>(),
    Entry::of::<crate::layout::Divider>(),
    Entry::of::<crate::status::Banner>(),
    Entry::of::<crate::status::Callout>(),
    Entry::of::<crate::status::EmptyState>(),
    Entry::of::<crate::status::InlineError>(),
    Entry::of::<crate::status::ScreenError>(),
    Entry::of::<crate::status::Skeleton>(),
    Entry::of::<crate::status::Spinner>(),
    Entry::of::<crate::status::ProgressBar>(),
    Entry::of::<crate::status::LiveLine>(),
    Entry::of::<crate::status::ScreenFrame>(),
    Entry::of::<OverlayFixture>(),
    Entry::of::<crate::menu::Menu>(),
    Entry::of::<crate::menu::ListBox>(),
    Entry::of::<crate::overlay::Popover>(),
    Entry::of::<crate::overlay::Tooltip>(),
    Entry::of::<crate::overlay::Dialog>(),
    Entry::of::<crate::overlay::QuickSwitcher>(),
    Entry::of::<crate::overlay::Sheet>(),
    Entry::of::<crate::shortcut_sheet::ShortcutSheet>(),
    Entry::of::<crate::overlay::Toaster>(),
    Entry::of::<crate::emoji::EmojiPicker>(),
    Entry::of::<crate::text::Text>(),
    Entry::of::<crate::heading::Heading>(),
    Entry::of::<crate::heading::Section>(),
    Entry::of::<crate::layout::PageBody>(),
];

/// The entry called `name`.
#[must_use]
pub fn find(name: &str) -> Option<&'static Entry> {
    COMPONENTS.iter().find(|entry| entry.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_named_once_described_and_in_scope_order() {
        for (i, entry) in COMPONENTS.iter().enumerate() {
            assert!(!entry.name.is_empty(), "entry {i} has a name");
            assert!(
                entry.description.ends_with('.'),
                "{}: a sentence describes it",
                entry.name
            );
            assert!(
                COMPONENTS[..i].iter().all(|e| e.name != entry.name),
                "{} is registered once",
                entry.name
            );
            assert!(
                COMPONENTS[..i].iter().all(|e| e.scope <= entry.scope),
                "{} is listed with its scope",
                entry.name
            );
        }
        assert_eq!(find(Specimen::NAME).map(Entry::type_name), Some("Specimen"));
    }
}
