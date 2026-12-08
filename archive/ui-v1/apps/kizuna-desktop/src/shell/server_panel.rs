//! A real workspace's right panel, laid out and behaving as a sample's
//! (the sample is the spec: nothing it shows is left out). Channel details
//! come from the server: name, topic, member count and the links to
//! Members, Pinned messages and Files. A panel whose slice hasn't landed
//! yet opens in place and says it is coming, rather than being left out or
//! showing the sample's made-up people and messages.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    Styled, Window, div, prelude::*, px,
};
use kizuna_session::Channel;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::tooltip;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, screen, shortcuts as registry, status, text};

use super::{DETAILS, ShellView};

/// A right panel whose server slice hasn't landed yet: it opens where the
/// sample's does and says what is coming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Soon {
    /// The channel's members (slice 4.3).
    Members,
    /// Pinned messages (slice 7.5).
    Pins,
    /// Files shared in the channel (Phase 11, uploads).
    Files,
    /// A thread (slice 9.3).
    Thread,
}

impl Soon {
    /// The panel's title, as the sample's.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Members => "Members",
            Self::Pins => "Pinned messages",
            Self::Files => "Files",
            Self::Thread => "Thread",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Members => Icon::Users,
            Self::Pins => Icon::Pin,
            Self::Files => Icon::File,
            Self::Thread => Icon::MessageSquare,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Members => "The list of who is in this channel is coming soon.",
            Self::Pins => "Pinning messages is coming soon.",
            Self::Files => "Sharing files is coming soon.",
            Self::Thread => "Threads are coming soon.",
        }
    }

    /// A stable id fragment.
    fn key(self) -> &'static str {
        match self {
            Self::Members => "members",
            Self::Pins => "pins",
            Self::Files => "files",
            Self::Thread => "thread",
        }
    }
}

impl ShellView {
    /// The right panel in a real workspace: what `self.panel` asks for, for
    /// `channel` (the open one; `None` while there is none).
    pub(super) fn server_details(
        &self,
        channel: Option<&Channel>,
        theme: &Theme,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme.colors;
        let soon = match &self.panel {
            super::Panel::Soon(soon) => Some(*soon),
            _ => None,
        };
        let title: SharedString = soon.map_or("Channel details", Soon::title).into();
        let close = tooltip(
            "tip-close-details",
            format!("Close {}", title.to_lowercase()),
            registry::display(cx, "shell.toggle-right-panel").map(Into::into),
            &self.close_details,
            icon_button(
                "close-details",
                Icon::X,
                format!("Close {}", title.to_lowercase()),
                &self.close_details,
                theme,
            )
            .on_click(cx.listener(|view, _, window, cx| view.close_panel(window, cx))),
        );
        let panel = div()
            .id("details")
            .debug_selector(|| "details".into())
            .track_focus(self.regions.container(DETAILS))
            .role(Role::Complementary)
            .aria_label(title.clone())
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(c.bg_raised)
            .child(screen::marker("shell.right-panel", cx))
            .child(screen::header("details-title", title, 2, theme).child(close));
        if let Some(soon) = soon {
            let id = soon.key();
            return panel
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            status::empty_state(
                                SharedString::from(format!("server-soon-{id}")),
                                soon.icon(),
                                format!("{} are coming soon", soon.title()),
                                soon.words(),
                                theme,
                            )
                            .debug_selector(move || format!("server-soon-{id}")),
                        ),
                )
                .into_any_element();
        }
        let Some(channel) = channel else {
            return panel
                .child(div().p(px(space::S4)).child(text::readable(
                    "details-none",
                    "No channel is open.",
                    text::muted,
                    theme,
                )))
                .into_any_element();
        };
        let topic = if channel.topic.is_empty() {
            "No topic yet.".to_owned()
        } else {
            channel.topic.clone()
        };
        panel
            .child(
                div()
                    .p(px(space::S4))
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child({
                        let selector = format!("details-name:{}", channel.name);
                        text::readable(
                            "details-name",
                            format!("# {}", channel.name),
                            text::strong,
                            theme,
                        )
                        .debug_selector(move || selector.clone())
                    })
                    .child(text::readable(
                        "details-topic",
                        topic,
                        text::secondary,
                        theme,
                    ))
                    .child(text::readable(
                        "details-members",
                        super::server_channels::members(channel.member_count),
                        text::muted,
                        theme,
                    ))
                    .child(self.details_links(theme, cx)),
            )
            .into_any_element()
    }

    /// Opens `soon` in the right panel of a real workspace; focus goes in.
    pub(super) fn show_soon(&mut self, soon: Soon, window: &mut Window, cx: &mut Context<Self>) {
        self.set_panel(super::Panel::Soon(soon), Vec::new(), cx);
        self.enter_after_render(DETAILS, window, cx);
    }

    /// Whether the open workspace is a real one (its panels come from the
    /// server, or say they are coming).
    pub(super) fn in_server_workspace(&self, cx: &gpui::App) -> bool {
        self.server_workspace(cx).is_some()
    }
}
