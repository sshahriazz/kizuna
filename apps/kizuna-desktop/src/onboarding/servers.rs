//! The server picker (ported from v1's slice 1.3 and 3.1; docs/04 §9.11: an onboarding page,
//! line rows with `server`, a text field). The servers are one list (one Tab stop, ↑ ↓ move,
//! Enter or a double click continues); each row says whether its server answers. "Add a
//! server" takes a full address ([`server_address`]: `https://`, or in a development build
//! `http://` for a server on this computer); one that can't be a server's says so beside the
//! field (C17's `Invalid`).
//! Addresses compare in lower case. This build connects to the one server it was made for, so
//! continuing with another says so (no Retry: picking it again can't work).

use std::time::Instant;

use gpui::{
    AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
};
use kizuna_client_engine::retry::Shown;
use kizuna_client_host_native::health::{ServerStatus, fetch_status};
use kizuna_client_host_native::sign_in::sign_in_config;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{Axis, RovingList, roving};
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::list_item::{RowKind, RowRole, list_item};
use kizuna_ui_kit::traits::{Clickable as _, Selectable as _};

use crate::failure::{self, Actions, Failure};
use crate::timing::SERVER_CHECK;
use crate::web::{WebAddress, is_local_server};

/// What the field says when the address can't be a server's.
pub const NOT_AN_ADDRESS: &str = "Enter the server's full address, starting with https://.";

/// The same, in a development build (its server is on this computer, so `http://` to this
/// computer works too).
pub const NOT_AN_ADDRESS_DEV: &str = "Enter the server's full address, starting with https:// \
                                      (or http:// for a server on this computer).";

/// Whether a server answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Health {
    Checking,
    Reachable { ms: u32 },
    Unreachable,
}

/// A server in the list.
#[derive(Debug, Clone)]
struct Server {
    /// Its host ("chat.example.org").
    name: SharedString,
    url: SharedString,
    health: Health,
    /// Where its people sign in, once it said.
    sign_in_host: Option<SharedString>,
}

/// The picker's answer: continue with the server this build connects to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEvent {
    Continue,
}

pub struct ServerPicker {
    /// The server this build connects to.
    base: String,
    servers: Vec<Server>,
    list: RovingList,
    chosen: usize,
    add: Entity<TextField>,
    add_button: FocusHandle,
    continue_button: FocusHandle,
    failure: Option<Failure>,
    failure_focus: FocusHandle,
    _checks: Vec<Task<()>>,
    _typed: Subscription,
}

impl EventEmitter<PickerEvent> for ServerPicker {}

impl ServerPicker {
    /// The picker listing `base`, checking it now.
    pub fn new(base: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let base =
            server_address(&base, &base).unwrap_or_else(|| base.trim_end_matches('/').to_owned());
        let servers = vec![server(&base)];
        let list = RovingList::new(vec![servers[0].name.clone()], false, cx);
        let add = cx.new(|cx| {
            let field = TextField::single_line("Add a server", cx);
            field.editor().update(cx, |e, cx| {
                e.set_placeholder("https://chat.example.org", cx);
            });
            field
        });
        let editor = add.read(cx).editor().clone();
        let typed = cx.subscribe_in(
            &editor,
            window,
            |view, _, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Submit => view.add_server(window, cx),
                TextEditorEvent::Changed => view.clear_field_error(cx),
            },
        );
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut view = Self {
            base,
            servers,
            list,
            chosen: 0,
            add,
            add_button: stop(cx),
            continue_button: stop(cx),
            failure: None,
            failure_focus: stop(cx),
            _checks: Vec::new(),
            _typed: typed,
        };
        view.check(0, cx);
        view
    }

    /// Where keys start: the list.
    #[must_use]
    pub fn first_focus(&self) -> FocusHandle {
        self.list.handle(self.chosen)
    }

    /// Where the chosen server's people sign in, once it said.
    #[must_use]
    pub fn sign_in_host(&self) -> Option<SharedString> {
        self.servers.get(self.chosen)?.sign_in_host.clone()
    }

    /// The failure showing, if any.
    #[must_use]
    pub const fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Whether server `i` answers, and where its people sign in (off the UI thread).
    fn check(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(row) = self.servers.get_mut(i) else {
            return;
        };
        row.health = Health::Checking;
        let base = row.url.to_string();
        self._checks.push(cx.spawn(async move |this, cx| {
            let (health, host) = cx
                .background_executor()
                .spawn(async move {
                    let started = Instant::now();
                    let health = match fetch_status(&base, SERVER_CHECK).0 {
                        ServerStatus::Reachable(_) => Health::Reachable {
                            ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
                        },
                        ServerStatus::Unknown | ServerStatus::Unreachable(_) => Health::Unreachable,
                    };
                    let host = sign_in_config(&base)
                        .ok()
                        .map(|c| kizuna_client_core::sign_in::host_of(&c.issuer));
                    (health, host)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some(row) = view.servers.get_mut(i) {
                    row.health = health;
                    row.sign_in_host = host.map(Into::into);
                }
                cx.notify();
            });
        }));
    }

    /// "Continue" (or Enter on a server): on, if the chosen server can be used.
    pub fn continue_with_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.servers.get(self.chosen) else {
            return;
        };
        self.failure = if row.url.as_ref() != self.base {
            Some(Failure::said(
                Shown::NotAllowed,
                format!(
                    "This version of Kizuna connects to {} only, for now. Pick it to continue.",
                    self.base
                ),
            ))
        } else if row.health == Health::Unreachable {
            Some(Failure::said(
                Shown::TryAgain,
                format!(
                    "Can't reach {}. Check your connection, then try again.",
                    row.url
                ),
            ))
        } else {
            None
        };
        match &self.failure {
            // Keys go to Retry; words without one are read out where focus is.
            Some(f) if f.offers_retry() => window.focus(&self.failure_focus, cx),
            Some(_) => {}
            None => cx.emit(PickerEvent::Continue),
        }
        cx.notify();
    }

    /// "Add server" (or Enter in the field): adds the address typed, or says why it can't be
    /// a server's beside it.
    fn add_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.add.read(cx).editor().clone();
        let typed = editor.read(cx).editor().plain_text().trim().to_owned();
        let Some(url) = server_address(&typed, &self.base) else {
            // C17's `Invalid`: the words beside what was typed, no Retry.
            let words = if is_local_server(Some(&self.base)) {
                NOT_AN_ADDRESS_DEV
            } else {
                NOT_AN_ADDRESS
            };
            editor.update(cx, |e, cx| e.set_error(Some(words.into()), cx));
            return;
        };
        if let Some(i) = self.servers.iter().position(|s| s.url.as_ref() == url) {
            self.chosen = i;
        } else {
            self.servers.push(server(&url));
            self.chosen = self.servers.len() - 1;
            self.check(self.chosen, cx);
        }
        let labels = self.servers.iter().map(|s| s.name.clone()).collect();
        self.list.set_labels(labels, cx);
        self.list.focus(self.chosen, window, cx);
        self.failure = None;
        editor.update(cx, |e, cx| e.clear(window, cx));
        cx.notify();
    }

    fn clear_field_error(&self, cx: &mut Context<Self>) {
        let editor = self.add.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(None, cx));
    }

    fn choose(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.chosen != i {
            self.chosen = i;
            self.failure = None;
            cx.notify();
        }
    }
}

/// A server's row for `url` (as [`server_address`] gives it), not checked yet.
fn server(url: &str) -> Server {
    Server {
        name: WebAddress::parse_any(url)
            .map_or_else(|| url.to_owned(), |a| a.host().to_owned())
            .into(),
        url: url.to_owned().into(),
        health: Health::Checking,
        sign_in_host: None,
    }
}

/// `typed` as a server's address, the way the list keeps it, for a build talking to `server`:
/// `https://`, or `http://` for a server on this computer when `server` is on it too
/// ([`WebAddress::parse`]); a named host with a dot in it (or `localhost`) or an IP address;
/// no query or fragment. The scheme and host in lower case, no `/` at the end:
/// `HTTPS://Chat.Example.org/` → `https://chat.example.org`. `None` if it can't be one.
#[must_use]
pub fn server_address(typed: &str, server: &str) -> Option<String> {
    let address = WebAddress::parse(typed, Some(server))?;
    let host = address.host();
    let named = host.contains('.') || host == "localhost" || address.ip().is_some();
    let plain = !address.rest().contains(['?', '#']);
    (named && plain).then(|| address.to_string().trim_end_matches('/').to_owned())
}

impl Health {
    fn label(self) -> String {
        match self {
            Self::Checking => "Checking…".to_owned(),
            Self::Reachable { ms } => format!("Reachable · {ms} ms"),
            Self::Unreachable => "Not reachable".to_owned(),
        }
    }
}

impl Render for ServerPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let rows = self.servers.iter().enumerate().map(|(i, row)| {
            list_item(("server", i), row.name.clone())
                .kind(RowKind::Line)
                .role(RowRole::Option)
                .icon(Icon::Server)
                .detail(format!("{} · {}", row.url, row.health.label()))
                .focusable(&self.list.handle(i))
                .selected(i == self.chosen)
                .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                    view.choose(i, cx);
                    let go = match event {
                        ClickEvent::Keyboard(_) => true,
                        ClickEvent::Mouse(m) => m.up.click_count > 1,
                        ClickEvent::Touch(_) => false,
                    };
                    if go {
                        view.continue_with_server(window, cx);
                    }
                }))
        });
        let list = div()
            .id("servers")
            .role(Role::ListBox)
            .aria_label("Servers")
            .flex()
            .flex_col()
            .children(rows);
        let list = roving(
            list,
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |view, i, _, cx| view.choose(i, cx),
            cx,
        );
        let retry = cx.listener(|view, _: &ClickEvent, window, cx| {
            let chosen = view.chosen;
            view.failure = None;
            view.check(chosen, cx);
            view.list.focus(chosen, window, cx);
            cx.notify();
        });
        let failure = self.failure.as_ref().map(|f| {
            let actions = Actions {
                retry: Some(std::rc::Rc::new(retry)),
                sign_in: None,
            };
            failure::inline("servers-failure", f, &self.failure_focus, actions, cx)
        });
        let gap = cx.theme().space.s3;
        let add = div()
            .flex()
            .flex_col()
            .gap(gap)
            .child(FormField::text("servers-add", &self.add))
            .child(
                button("servers-add-button", "Add server")
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.add_button)
                    .on_click(cx.listener(|view, _, window, cx| view.add_server(window, cx))),
            );
        let go = button("servers-continue", "Continue")
            .variant(ButtonStyle::Primary)
            .focusable(&self.continue_button)
            .on_click(cx.listener(|view, _, window, cx| view.continue_with_server(window, cx)));
        page_body("servers-page")
            .kind(PageKind::Onboarding)
            .child(
                headline("servers-title", "Choose a server")
                    .intro("Kizuna runs on your team's own server."),
            )
            .child(list)
            .children(failure)
            .child(go)
            .child(add)
    }
}
