//! What the shell holds, for tests and the screens to come: the composer, where the window is,
//! the panes' sizes, the F6 region holding focus, the open channel's screen, the people
//! host and account strip, the channel dialogs and details, and the search host.

use gpui::{App, Entity, Window};
use kizuna_feature_channels::{ChannelDialogs, DetailsPanel};
use kizuna_feature_composer::ComposerView;
use kizuna_feature_forum::{ForumDialogs, ForumScreen};
use kizuna_feature_inbox::LevelButton;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_feature_people::{AccountStrip, PeopleHost};
use kizuna_feature_search::SearchHost;
use kizuna_ui_kit::icon::IconMoment;

use super::Shell;
use super::nav::Nav;

impl Shell {
    /// The composer (tests, and the message actions to come: reply, edit).
    #[must_use]
    pub const fn composer(&self) -> &Entity<ComposerView> {
        &self.composer
    }

    /// Where the window is (tests, and the screens to come).
    #[must_use]
    pub const fn nav(&self) -> &Entity<Nav> {
        &self.nav
    }

    /// The panes' sizes now.
    #[must_use]
    pub const fn sizes(&self) -> kizuna_ui_kit::shell::PaneSizes {
        self.panes.sizes
    }

    /// The F6 region holding focus, by name ([`names`]).
    #[must_use]
    pub fn region(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.regions.current(window, cx)
    }

    /// The open channel's screen, if a channel is open (tests).
    #[must_use]
    pub fn channel_screen(&self, cx: &App) -> Option<Entity<ChannelScreen>> {
        self.column.read(cx).main().read(cx).channel().cloned()
    }

    /// The open forum's grid, if a forum is open (tests).
    #[must_use]
    pub fn forum_screen(&self, cx: &App) -> Option<Entity<ForumScreen>> {
        self.column.read(cx).main().read(cx).forum_screen().cloned()
    }

    /// The Inbox shortcut's icon (tests).
    #[must_use]
    pub fn tray(&self, cx: &App) -> Entity<IconMoment> {
        self.sidebar_rows.read(cx).tray().clone()
    }

    /// The channel header's Notifications button (tests).
    #[must_use]
    pub fn bell(&self, cx: &App) -> Entity<LevelButton> {
        self.header.read(cx).notifications().clone()
    }

    /// The profile popover's and the status editor's host (tests).
    #[must_use]
    pub const fn people(&self) -> &Entity<PeopleHost> {
        &self.people
    }

    /// The account strip at the sidebar's foot (tests).
    #[must_use]
    pub fn account_strip(&self, cx: &App) -> Entity<AccountStrip> {
        self.sidebar_rows.read(cx).strip().clone()
    }

    /// The channel dialogs (tests).
    #[must_use]
    pub const fn channel_dialogs(&self) -> &Entity<ChannelDialogs> {
        &self.channels
    }

    /// The forum dialogs: a post edited, a forum's tags (tests).
    #[must_use]
    pub const fn forum_dialogs(&self) -> &Entity<ForumDialogs> {
        &self.forums
    }

    /// The open channel's details, under the right panel's header (tests).
    #[must_use]
    pub const fn channel_details(&self) -> &Entity<DetailsPanel> {
        &self.channel_details
    }

    /// The quick switcher's and the search overlay's host (tests).
    #[must_use]
    pub const fn search(&self) -> &Entity<SearchHost> {
        &self.search
    }
}

/// The kit's tone for a view model's.
pub(super) const fn tone(tone: kizuna_client_view::Tone) -> kizuna_ui_kit::theme::Tone {
    use kizuna_client_view::Tone as T;
    use kizuna_ui_kit::theme::Tone;
    match tone {
        T::Neutral => Tone::Neutral,
        T::Accent => Tone::Accent,
        T::Success => Tone::Success,
        T::Warning => Tone::Warning,
        T::Danger => Tone::Danger,
        T::Info => Tone::Info,
    }
}
