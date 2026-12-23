//! Kizuna's desktop app, v2: the composition root. It starts the session (a real server when
//! one is configured, else the sample), sets the kit up in what this device last chose, and
//! opens the main window: the launch screen, then onboarding or the main view
//! ([`app_view::AppView`]). Screens come from `kizuna-ui-kit`; what they show and do comes from
//! the client crates (`kizuna-session` and below).
//!
//! Window, launch, sign-in, updates, logging and licences are this crate's (task S1); once the
//! app is ready the window shows the shell (S2): its regions as cached views, live workspaces and
//! channels, and the open channel's messages (S4, `kizuna-feature-messaging`); the inbox, the
//! OS notifications and the notification levels (S10, `kizuna-feature-inbox`); Settings, and
//! the appearance kept on this device and synced (S17, `kizuna-feature-settings`). Invite links
//! opened from outside the app reach the window through [`opened`] (G78).

pub mod app_view;
pub mod calendar;
pub mod clipboard;
pub mod failure;
pub mod launch;
pub mod licences;
pub mod logging;
pub mod main_view;
pub mod menus;
pub mod onboarding;
pub mod opened;
pub mod shell;
pub mod timing;
pub mod update;
pub mod web;
pub mod worker;

use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, DEFAULT_WINDOW_SIZE, Entity, Task, TitlebarOptions, WindowBounds,
    WindowHandle, WindowOptions,
};
use kizuna_client_host_native::health::configured_server_url;
use kizuna_feature_settings::appearance;
use kizuna_session::{Keychain, LocalStores, MemoryVault, Prefs, Session, Vault};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::responsive::window_min_size;

use crate::app_view::AppView;

/// What the app starts with: the server (none: the sample), where the session is kept, this
/// device's state folder, and each person's local database (O5; none: kept in memory only).
#[derive(Clone)]
pub struct Startup {
    pub server: Option<String>,
    pub vault: Arc<dyn Vault>,
    pub prefs: Option<Prefs>,
    pub local: Option<Arc<dyn LocalStores>>,
}

impl Startup {
    /// As configured: `KIZUNA_SERVER_URL` or the server this build was made for; the OS
    /// keychain (a memory vault with `KIZUNA_NO_KEYCHAIN` set, for runs that mustn't touch it);
    /// the app's state folder; the app's local databases (none with `KIZUNA_NO_KEYCHAIN`: their
    /// keys are in the keychain).
    #[must_use]
    pub fn from_env() -> Self {
        let no_keychain = std::env::var_os("KIZUNA_NO_KEYCHAIN").is_some_and(|v| !v.is_empty());
        let vault: Arc<dyn Vault> = if no_keychain {
            Arc::new(MemoryVault::default())
        } else {
            Arc::new(Keychain::for_this_build())
        };
        Self {
            server: configured_server_url(),
            vault,
            prefs: Prefs::app(),
            local: if no_keychain {
                None
            } else {
                kizuna_session::app_stores()
            },
        }
    }
}

/// Sets the app up before its first window: the kit in what this device last chose, the
/// session, the appearance's sync, Settings and the menu. Returns the session.
pub fn init(startup: &Startup, cx: &mut App) -> Entity<Session> {
    kizuna_ui_kit::init(appearance::saved(startup.prefs.as_ref()), cx);
    kizuna_feature_messaging::set_clock(
        kizuna_feature_messaging::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_messaging::init(cx);
    kizuna_feature_inbox::set_clock(
        kizuna_feature_inbox::Clock::system(
            calendar::device(),
            calendar::device_zone_name(),
            Arc::new(calendar::local_in),
        ),
        cx,
    );
    kizuna_feature_inbox::device::install(startup.prefs.clone(), cx);
    kizuna_feature_inbox::init(cx);
    // The OS shows notifications as this app's (and the test platform keeps them only then).
    cx.set_app_identity(kizuna_build_info::app_id(), kizuna_build_info::app_name());
    kizuna_feature_people::init(cx);
    kizuna_feature_people::set_clock(
        kizuna_feature_people::Clock::system(calendar::device(), Arc::new(calendar::offset_in)),
        cx,
    );
    let session = start_session(startup, cx);
    appearance::install(startup.prefs.clone(), cx);
    kizuna_feature_settings::set_clock(
        kizuna_feature_settings::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_settings::init(cx);
    kizuna_feature_admin::init(cx);
    kizuna_feature_threads::set_clock(
        kizuna_feature_threads::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_threads::init(cx);
    kizuna_feature_channels::set_clock(
        kizuna_feature_channels::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_composer::set_calendar(calendar::device(), cx);
    kizuna_feature_search::set_clock(kizuna_feature_search::Clock::system(calendar::device()), cx);
    kizuna_feature_forum::set_clock(kizuna_feature_forum::Clock::system(calendar::device()), cx);
    kizuna_feature_onboarding::set_clock(kizuna_feature_onboarding::Clock::system(), cx);
    kizuna_feature_workspaces::set_clock(kizuna_feature_workspaces::Clock::system(), cx);
    kizuna_feature_admin::set_clock(kizuna_feature_admin::Clock::system(calendar::device()), cx);
    menus::install(cx);
    session
}

/// The session: live on the configured server (the session kept in the keychain restored),
/// else the sample. A live session that can't start (a bad address) falls back to the sample,
/// and the log says why. `startup.prefs` goes to the session, which wipes its part for the
/// person ([`Prefs::account`]) when the session ends; started with nobody signed in, that
/// part goes at once (F-C33). `startup.local` too: the signed-in person's database opens before
/// the first poll, so the window shows the last state whatever the network (O5).
pub fn start_session(startup: &Startup, cx: &mut App) -> Entity<Session> {
    let Some(server) = &startup.server else {
        return kizuna_session::init_mock(cx);
    };
    match kizuna_session::init_live(
        server,
        Arc::clone(&startup.vault),
        startup.prefs.clone(),
        startup.local.clone(),
        cx,
    ) {
        Ok(session) => {
            // F-C33: nobody is signed in (none kept, or the keychain can't be read), so what an
            // earlier person left on this device goes now, not at their next sign-out.
            if session.read(cx).account().is_none()
                && let Some(prefs) = &startup.prefs
                && let Err(err) = prefs.forget_account()
            {
                log::warn!("wiping the account's local state: {err}");
            }
            session
        }
        Err(err) => {
            log::warn!("can't talk to {server} ({err}); running on the sample instead");
            kizuna_session::init_mock(cx)
        }
    }
}

/// Opens the main window; the task fails if the platform can't open one.
pub fn open_main(
    session: Entity<Session>,
    prefs: Option<Prefs>,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<AppView>>> {
    let options = WindowOptions {
        window_bounds: Some(main_window_bounds(cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(kizuna_build_info::app_name().into()),
            ..TitlebarOptions::default()
        }),
        window_min_size: Some(window_min_size(&cx.theme().layout)),
        app_id: Some(kizuna_build_info::app_id().to_owned()),
        ..WindowOptions::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| AppView::new(session, prefs, window, cx))
    })
}

/// Where the main window opens: GPUI's default size (cut to the screen), never under the
/// window's minimum (`layout-window-min-width` × `layout-window-min-height`), centred. The
/// spec has no size of its own for it (F-S1).
fn main_window_bounds(cx: &App) -> WindowBounds {
    let screen = cx.primary_display().map(|d| d.bounds().size);
    let size = screen
        .map_or(DEFAULT_WINDOW_SIZE, |screen| {
            DEFAULT_WINDOW_SIZE.min(&screen)
        })
        .max(&window_min_size(&cx.theme().layout));
    WindowBounds::Windowed(Bounds::centered(None, size, cx))
}

/// The app: logging, the session, the kit and the menu, the OS's settings, then the main
/// window. Quits when the last window closes.
pub fn run() {
    launch::mark_process_start();
    logging::init();
    // Invite links handed to the app (G78): on the command line (Linux, Windows) or from the
    // OS (macOS), kept until the main window takes them.
    let links = opened::Opened::default();
    links.push(opened::from_args(
        std::env::args().skip(1),
        opened::scheme(),
    ));
    let app = gpui_platform::application()
        // The kit's embedded icons, served as `icons/<weight>/<name>.svg`.
        .with_assets(kizuna_ui_kit::icon::Assets);
    let handed = links.clone();
    app.on_open_urls(move |urls| handed.push(urls));
    app.run(move |cx: &mut App| {
        // A GPUI build without a real text system draws every window without text: refuse.
        if cx.text_system().all_font_names().is_empty() {
            log::error!("GPUI has no text system (font-kit missing); exiting");
            cx.quit();
            return;
        }
        let startup = Startup::from_env();
        let session = init(&startup, cx);
        kizuna_ui_kit::a11y::use_os_settings(cx);
        clipboard::install(cx);
        // Files previewed by the system (Quick Look) are kept in the app's cache folder.
        if let Some(folder) = kizuna_session::preview_files_folder() {
            let cache = kizuna_session::Cache::new(folder, kizuna_session::Budget::APP);
            session.update(cx, |s, cx| s.set_preview_cache(cache, cx));
        }
        // So are the files it makes to send: previews, and pictures pasted.
        if let Some(folder) = kizuna_session::previews_folder() {
            let files = kizuna_session::MadeFiles::new(folder);
            session.update(cx, |s, cx| s.set_made_files(files, cx));
        }
        // Sleep, wake and a new network reach the connection at once (O2).
        session.update(cx, |s, cx| s.follow_os(cx));
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let opening = open_main(session, startup.prefs, cx);
        cx.spawn(async move |cx| {
            let window = match opening.await {
                Ok(window) => window,
                Err(err) => {
                    log::error!("the main window didn't open: {err:#}");
                    cx.update(|cx| cx.quit());
                    return;
                }
            };
            cx.update(|cx| cx.activate(true));
            // The links handed to the app, for as long as its window is open.
            loop {
                let urls = links.next().await;
                let taken = window.update(cx, |app, window, cx| {
                    cx.activate(true);
                    app.open_urls(&urls, window, cx);
                });
                if taken.is_err() {
                    break;
                }
            }
        })
        .detach();
    });
}
