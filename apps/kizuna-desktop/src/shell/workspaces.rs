//! Workspaces on the rail and the open one (slice 4.1).
//!
//! On a live server the rail shows the person's **real workspaces first**
//! (from the session's list: [`kizuna_session::Session::workspaces`]), then
//! the made-up ones, marked **Sample** (and "sample" to screen readers),
//! working as before. In the simulation every workspace is made up and
//! none is marked. Each group keeps its own order; a workspace can't be
//! dragged between them.
//!
//! A real workspace opens on #general: nothing of the samples' (their
//! channels, people, roles) shows there. Until messaging lands (6.x) it
//! says "No messages yet" and the composer says sending arrives soon.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use kizuna_client_core::prefs::Prefs;
use kizuna_session::{SessionEvent, Workspace};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{Density, list_item, row_heading};
use kizuna_ui_kit::status::empty_state;
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{Theme, avatar, focus, text};

use super::{MESSAGES, RailOrder, ShellView, WorkspaceRow, rail};

/// Where a rail workspace comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// One of the person's on the server.
    Server,
    /// Made up, shown beside real ones on a live server.
    Sample,
    /// Made up, in the simulation (everything is).
    Simulation,
}

impl Source {
    /// Real workspaces sort before made-up ones.
    pub(super) fn group(self) -> u8 {
        u8::from(self != Self::Server)
    }
}

/// Talking to a real server, signed in.
fn live(cx: &gpui::App) -> bool {
    kizuna_session::session(cx).is_some_and(|s| {
        let s = s.read(cx);
        s.is_live() && s.account().is_some()
    })
}

fn server_row(w: &Workspace) -> WorkspaceRow {
    WorkspaceRow {
        id: w.id.clone().into(),
        name: w.name.clone().into(),
        initials: avatar::initials(&w.name, 2).into(),
        unread: false,
        mentions: 0,
        source: Source::Server,
    }
}

/// Real workspaces first, then made-up ones; within each, the saved order
/// (anything new after it).
fn arrange(rows: &mut [WorkspaceRow], order: Option<&RailOrder>) {
    rows.sort_by_key(|w| {
        let at = order
            .and_then(|o| o.ids.iter().position(|id| id == w.id.as_ref()))
            .unwrap_or(usize::MAX);
        (w.source.group(), at)
    });
}

/// The rail at start: the session's workspaces (once known) and the
/// made-up ones.
pub(super) fn initial_rows(prefs: Option<&Prefs>, cx: &gpui::App) -> Vec<WorkspaceRow> {
    let live = live(cx);
    let mut rows: Vec<WorkspaceRow> = Vec::new();
    if live && let Some(session) = kizuna_session::session(cx) {
        rows.extend(session.read(cx).workspaces().list().iter().map(server_row));
    }
    rows.extend(super::made_up_workspaces(if live {
        Source::Sample
    } else {
        Source::Simulation
    }));
    let order = prefs.and_then(super::rail_order);
    arrange(&mut rows, order.as_ref());
    rows
}

/// What the shell opens on: the first real workspace, else the top of
/// the rail.
pub(super) fn first_choice(rows: &[WorkspaceRow]) -> SharedString {
    rows.iter()
        .find(|w| w.source == Source::Server)
        .or_else(|| rows.first())
        .map(|w| w.id.clone())
        .unwrap_or_default()
}

/// Follows the session's workspace list (once, at start).
pub(super) fn follow(cx: &mut Context<ShellView>) -> Option<gpui::Subscription> {
    let session = kizuna_session::session(cx)?;
    Some(
        cx.subscribe(&session, |view, _, event: &SessionEvent, cx| match event {
            SessionEvent::Workspaces | SessionEvent::SignedOut(_) => view.sync_workspaces(cx),
            _ => {}
        }),
    )
}

impl ShellView {
    /// Takes the session's list: real rows replaced, made-up ones kept
    /// (marked samples on a live server).
    pub(super) fn sync_workspaces(&mut self, cx: &mut Context<Self>) {
        let live = live(cx);
        let mut rows: Vec<WorkspaceRow> = Vec::new();
        if live && let Some(session) = kizuna_session::session(cx) {
            rows.extend(session.read(cx).workspaces().list().iter().map(server_row));
        }
        let sample = if live {
            Source::Sample
        } else {
            Source::Simulation
        };
        rows.extend(
            self.workspaces
                .iter()
                .filter(|w| w.source != Source::Server)
                .cloned()
                .map(|mut w| {
                    w.source = sample;
                    w
                }),
        );
        let order = self.prefs.as_ref().and_then(super::rail_order);
        arrange(&mut rows, order.as_ref());
        if rows == self.workspaces {
            return;
        }
        self.workspaces = rows;
        let gone = !self.workspaces.iter().any(|w| w.id == self.workspace);
        if gone || !self.chose_workspace {
            self.workspace = first_choice(&self.workspaces);
        }
        self.rail = rail::list(&self.workspaces, &self.workspace, cx);
        cx.notify();
    }

    /// Shows workspace `id` (a rail row).
    pub(super) fn choose_workspace(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.chose_workspace = true;
        self.workspace = id;
        cx.notify();
    }

    /// A workspace was made or joined (the **+** page): a real one (`id`)
    /// is on the rail already, from the session; a made-up one goes at the
    /// foot of its group. Either way it opens, with focus on its tile.
    pub fn add_workspace(
        &mut self,
        name: &str,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id: SharedString = match id {
            Some(id) => {
                self.sync_workspaces(cx);
                id.to_owned().into()
            }
            None => {
                let id: SharedString = format!("new-{}", self.workspaces.len()).into();
                self.workspaces.push(WorkspaceRow {
                    id: id.clone(),
                    name: name.to_owned().into(),
                    initials: avatar::initials(name, 2).into(),
                    unread: false,
                    mentions: 0,
                    source: if live(cx) {
                        Source::Sample
                    } else {
                        Source::Simulation
                    },
                });
                id
            }
        };
        self.chose_workspace = true;
        self.workspace = id;
        self.rail = rail::list(&self.workspaces, &self.workspace, cx);
        if let Some(at) = self.workspaces.iter().position(|w| w.id == self.workspace) {
            self.rail.focus(at, window, cx);
        }
        self.save_order(cx);
        cx.notify();
    }

    /// The open workspace when it is a real one.
    pub(super) fn server_workspace(&self, cx: &gpui::App) -> Option<Workspace> {
        let row = self.workspaces.iter().find(|w| w.id == self.workspace)?;
        if row.source != Source::Server {
            return None;
        }
        let session = kizuna_session::session(cx)?;
        session.read(cx).workspaces().get(row.id.as_ref()).cloned()
    }

    /// A real workspace in place of the sidebar, main pane and right panel
    /// (the Messages region, so F6 reaches it): its channels (#general)
    /// and the open channel.
    pub(super) fn render_server_workspace(
        &mut self,
        workspace: &Workspace,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.regions.set_entry(MESSAGES, &self.general_row);
        let c = theme.colors;
        let channel: SharedString = workspace
            .default_channel
            .as_ref()
            .map_or_else(|| "general".into(), |ch| ch.name.clone().into());
        focus::name_with(&self.general_row, || format!("channel:{channel}"), cx);
        let channels = div()
            .id("server-channels")
            .role(Role::List)
            .aria_label("Channels")
            .flex()
            .flex_col()
            .px(px(space::S2))
            .child(
                list_item(
                    "server-channel-0",
                    Role::ListItem,
                    format!("{channel}, channel, open"),
                )
                .density(Density::Nav)
                .selected(true)
                .track_focus(&self.general_row)
                .child(format!("# {channel}")),
            );
        let sidebar = div()
            .id("server-sidebar")
            .role(Role::Navigation)
            .aria_label(format!("{}: channels", workspace.name))
            .flex_none()
            .w(px(layout::SIDEBAR))
            .h_full()
            .flex()
            .flex_col()
            .bg(c.bg_sidebar)
            .border_r_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .h(px(layout::HEADER))
                    .px(px(space::S4))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .id("server-workspace-name")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(workspace.name.clone())
                            .child(text::strong(workspace.name.clone(), theme)),
                    )
                    .child(text::readable(
                        "server-workspace-kind",
                        workspace.kind.label(),
                        text::muted,
                        theme,
                    )),
            )
            .child(row_heading(
                "server-channels-heading",
                "Channels",
                2,
                Density::Nav,
                theme,
            ))
            .child(channels);
        let main = div()
            .id("server-channel")
            .role(Role::Main)
            .aria_label(format!("#{channel}"))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(layout::HEADER))
                    .px(px(space::S4))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .id("server-channel-title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(format!("#{channel}"))
                            .child(text::strong(format!("# {channel}"), theme)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(empty_state(
                        "server-channel-empty",
                        Icon::Hash,
                        "No messages yet",
                        format!("This is the start of #{channel}."),
                        theme,
                    )),
            )
            .child(
                div().flex_none().p(px(space::S4)).child(
                    div()
                        .px(px(space::S3))
                        .py(px(space::S2))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(c.border_subtle)
                        .bg(c.bg_sunken)
                        .child(text::readable(
                            "server-composer-soon",
                            "Sending messages arrives soon.",
                            text::muted,
                            theme,
                        )),
                ),
            );
        div()
            .id("server-workspace")
            .debug_selector(|| "server-workspace".into())
            .track_focus(self.regions.container(MESSAGES))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(sidebar)
            .child(main)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Entity, TestAppContext, VisualTestContext, size};
    use kizuna_session::{MockBackend, Session, WorkspaceKind, WorkspacePolicy};

    use super::*;

    /// The shell signed in to a server (the mock standing in) where this
    /// person may create workspaces.
    fn on_a_server(
        cx: &mut TestAppContext,
    ) -> (Entity<ShellView>, Entity<Session>, &mut VisualTestContext) {
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let session = cx.update(|cx| {
            let mut backend = MockBackend::connected();
            backend.set_workspace_policy(WorkspacePolicy {
                admins_only: true,
                may_create: true,
            });
            kizuna_session::init_as_server(Box::new(backend), cx)
        });
        let (view, cx) = cx.add_window_view(|window, cx| ShellView::new(None, window, cx));
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        cx.run_until_parked();
        (view, session, cx)
    }

    fn make(session: &Entity<Session>, cx: &mut VisualTestContext, name: &str) {
        session.update(cx, |s, cx| {
            s.create_workspace(name, WorkspaceKind::Team, cx);
        });
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    fn rail(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> Vec<String> {
        view.read_with(cx, |v, _| {
            v.workspaces.iter().map(WorkspaceRow::label).collect()
        })
    }

    fn open_name(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |v, _| {
            v.workspaces
                .iter()
                .find(|w| w.id == v.workspace)
                .map(|w| w.name.to_string())
                .unwrap_or_default()
        })
    }

    #[gpui::test]
    fn real_workspaces_lead_the_rail_and_open_on_general(cx: &mut TestAppContext) {
        let (view, session, cx) = on_a_server(cx);
        // Before the server has said: only samples, each saying so.
        let before = rail(&view, cx);
        assert!(!before.is_empty());
        assert!(before.iter().all(|l| l.contains(", sample")), "{before:?}");
        assert!(cx.debug_bounds("server-workspace").is_none());

        make(&session, cx, "Book club");
        let after = rail(&view, cx);
        assert_eq!(after[0], "Book club", "real first, not marked");
        assert_eq!(after.len(), before.len() + 1, "samples kept");
        assert_eq!(
            open_name(&view, cx),
            "Book club",
            "nothing chosen yet: it opens"
        );
        assert!(
            cx.debug_bounds("server-workspace").is_some(),
            "#general, not the samples' channels"
        );

        // The person picks a sample: a workspace arriving doesn't move them.
        let sample = view.read_with(cx, |v, _| v.workspaces[1].id.clone());
        view.update(cx, |v, cx| v.choose_workspace(sample, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("server-workspace").is_none());
        make(&session, cx, "Garden");
        assert_eq!(&rail(&view, cx)[..2], ["Book club", "Garden"]);
        assert_ne!(open_name(&view, cx), "Garden");

        // Real ones stay above the samples.
        view.update_in(cx, |v, window, cx| v.move_workspace(0, 3, window, cx));
        assert_eq!(&rail(&view, cx)[..2], ["Book club", "Garden"]);
        view.update_in(cx, |v, window, cx| v.move_workspace(1, 0, window, cx));
        assert_eq!(&rail(&view, cx)[..2], ["Garden", "Book club"]);

        // Signed out: the real ones go.
        session.update(cx, |s, cx| s.sign_out(cx));
        cx.run_until_parked();
        assert!(
            !rail(&view, cx)
                .iter()
                .any(|l| l == "Garden" || l == "Book club")
        );
    }

    fn row(id: &str, source: Source) -> WorkspaceRow {
        WorkspaceRow {
            id: id.to_owned().into(),
            name: id.to_owned().into(),
            initials: "X".into(),
            unread: false,
            mentions: 0,
            source,
        }
    }

    #[test]
    fn real_workspaces_come_first_each_group_in_its_saved_order() {
        let mut rows = vec![
            row("kizuna", Source::Sample),
            row("design-guild", Source::Sample),
            row("real-a", Source::Server),
            row("real-b", Source::Server),
        ];
        let order = RailOrder {
            ids: vec!["design-guild".into(), "real-b".into(), "kizuna".into()],
        };
        arrange(&mut rows, Some(&order));
        let ids: Vec<&str> = rows.iter().map(|w| w.id.as_ref()).collect();
        assert_eq!(ids, ["real-b", "real-a", "design-guild", "kizuna"]);
        assert_eq!(first_choice(&rows).as_ref(), "real-b");
        arrange(&mut rows, None);
        assert_eq!(rows[0].source, Source::Server);
        assert_eq!(first_choice(&rows[2..]).as_ref(), "design-guild");
    }

    #[test]
    fn samples_say_so() {
        let mut sample = row("Kizuna", Source::Sample);
        sample.mentions = 3;
        assert_eq!(sample.label(), "Kizuna, sample, 3 mentions");
        assert_eq!(row("Kizuna", Source::Simulation).label(), "Kizuna");
        assert_eq!(row("Book club", Source::Server).label(), "Book club");
    }
}
