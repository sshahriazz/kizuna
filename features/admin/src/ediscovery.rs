//! eDiscovery export (§6.3 "Settings: workspace"): exports the messages
//! of some people in some channels over a date range, as JSON, EML or PDF.
//! "Start export" adds it to the list with its progress, until it's ready
//! to download; earlier exports stay listed with their size.
//!
//! Keys: From, To (selects), custodians and channels (chips, and their add
//! menus), the format (a radio group: ↑ ↓ ← →), "Start export", then each
//! ready export's Download.

use std::time::Duration;

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, SharedString, Styled, Task, Window, div, prelude::*,
    px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card;
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::choice::radio_group;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::heading;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::live_line;
use kizuna_ui_kit::status::progress;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, form};

use crate::model::{Admin, now_label};
use crate::ui::{self, Chips};

/// Where a range can start.
pub const FROM: [&str; 4] = ["1 Sep 2026", "1 Oct 2026", "1 Nov 2026", "1 Dec 2026"];
/// Where a range can end.
pub const TO: [&str; 4] = ["30 Sep 2026", "31 Oct 2026", "30 Nov 2026", "Today"];
pub const FORMATS: [&str; 3] = ["JSON", "EML", "PDF"];

/// How far an export gets per tick, and how often it ticks.
const STEP: f32 = 0.25;
const TICK: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub name: SharedString,
    pub range: SharedString,
    pub format: &'static str,
    /// 0.0 to 1.0; 1.0 is ready.
    pub progress: f32,
    pub size: SharedString,
    pub when: SharedString,
    pub downloaded: bool,
}

impl Export {
    #[must_use]
    pub fn ready(&self) -> bool {
        self.progress >= 1.0
    }
}

fn exports() -> Vec<Export> {
    let export = |name: &str, range: &str, format, size: &str, when: &str| Export {
        name: name.to_owned().into(),
        range: range.to_owned().into(),
        format,
        progress: 1.0,
        size: size.to_owned().into(),
        when: when.to_owned().into(),
        downloaded: true,
    };
    vec![
        export(
            "Vendor dispute 2026",
            "1 Nov – 30 Nov 2026",
            "EML",
            "48.2 MB",
            "30 Nov",
        ),
        export(
            "Security review Q3",
            "1 Jul – 30 Sep 2026",
            "JSON",
            "6.7 MB",
            "2 Oct",
        ),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choosing {
    From,
    To,
}

pub struct Ediscovery {
    admin: Entity<Admin>,
    from: usize,
    to: usize,
    from_picker: Select,
    to_picker: Select,
    custodians: Chips,
    channels: Chips,
    format: usize,
    formats: RovingList,
    start: FocusHandle,
    exports: Vec<Export>,
    download: Vec<FocusHandle>,
    started: usize,
    ticking: Option<Task<()>>,
    menu: Slot<ContextMenu>,
    scroll: ScrollHandle,
}

impl Focusable for Ediscovery {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.from_picker.focus.clone()
    }
}

impl Ediscovery {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let exports = exports();
        let mut formats = RovingList::new(FORMATS.iter().map(|f| (*f).into()).collect(), true, cx);
        formats.select(0);
        Self {
            admin,
            from: 2,
            to: 3,
            from_picker: Select::new(cx),
            to_picker: Select::new(cx),
            custodians: Chips::new(&["mateo"], cx),
            channels: Chips::new(&["dev-ops"], cx),
            format: 0,
            formats,
            start: cx.focus_handle().tab_stop(true),
            download: exports
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            exports,
            started: 0,
            ticking: None,
            menu: Slot::default(),
            scroll: ScrollHandle::new(),
        }
    }

    #[must_use]
    pub fn exports(&self) -> &[Export] {
        &self.exports
    }

    #[must_use]
    pub fn format(&self) -> &'static str {
        FORMATS[self.format]
    }

    fn can_start(&self) -> bool {
        self.from <= self.to
            && (!self.custodians.items.is_empty() || !self.channels.items.is_empty())
    }

    /// Starts an export of what the form says; it's ready after a few ticks.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if !self.can_start() {
            return;
        }
        self.started += 1;
        let name = format!("Export {}", self.started);
        let range = format!(
            "{} – {}",
            FROM[self.from].trim_end_matches(" 2026"),
            TO[self.to]
        );
        // A size that depends on what was asked for (mock).
        let n = self.custodians.items.len().max(1) * self.channels.items.len().max(1);
        let size = format!("{}.{} MB", 3 * n + self.to - self.from + 1, (7 * n) % 10);
        self.exports.insert(
            0,
            Export {
                name: name.clone().into(),
                range: range.clone().into(),
                format: FORMATS[self.format],
                progress: 0.0,
                size: size.into(),
                when: now_label(),
                downloaded: false,
            },
        );
        self.download.insert(0, cx.focus_handle().tab_stop(true));
        let custodians = self
            .custodians
            .ids()
            .iter()
            .map(|p| ui::person_name(p))
            .collect::<Vec<_>>()
            .join(", ");
        let format = FORMATS[self.format];
        self.admin.update(cx, |a, cx| {
            a.record(
                "Exported messages",
                &name,
                vec![
                    ("Range", "—".to_owned(), range),
                    ("Custodians", "—".to_owned(), custodians),
                    ("Format", "—".to_owned(), format.to_owned()),
                ],
            );
            cx.notify();
        });
        if self.ticking.is_none() {
            self.ticking = Some(cx.spawn(async move |view, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let more = view
                        .update(cx, |v, cx| {
                            for e in &mut v.exports {
                                if !e.ready() {
                                    e.progress = (e.progress + STEP).min(1.0);
                                }
                            }
                            cx.notify();
                            v.exports.iter().any(|e| !e.ready())
                        })
                        .unwrap_or(false);
                    if !more {
                        break;
                    }
                }
                view.update(cx, |v, _| v.ticking = None).ok();
            }));
        }
        cx.notify();
    }

    fn open(&mut self, what: Choosing, window: &mut Window, cx: &mut Context<Self>) {
        let (options, current, at, label) = match what {
            Choosing::From => (&FROM, self.from, self.from_picker.at.get(), "From"),
            Choosing::To => (&TO, self.to, self.to_picker.at.get(), "To"),
        };
        let items = options
            .iter()
            .enumerate()
            .map(|(i, o)| MenuItem::new(i.to_string(), *o).checked(i == current))
            .collect();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            label,
            items,
            at,
            window,
            cx,
            move |v, id, _, _| {
                if let Ok(i) = id.parse::<usize>() {
                    match what {
                        Choosing::From => v.from = i.min(FROM.len() - 1),
                        Choosing::To => v.to = i.min(TO.len() - 1),
                    }
                }
            },
        );
    }

    fn open_custodians(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::PEOPLE
            .iter()
            .map(|p| MenuItem::new(p.id, p.name).checked(self.custodians.contains(p.id)))
            .collect();
        let at = self.custodians.add.at.get();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Custodians",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| v.custodians.toggle(mock::person_by_id(id).id, cx),
        );
    }

    fn open_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::channels()
            .map(|c| {
                MenuItem::new(c.id, format!("#{}", c.name)).checked(self.channels.contains(c.id))
            })
            .collect();
        let at = self.channels.add.at.get();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Channels",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| v.channels.toggle(mock::channel_by_id(id).id, cx),
        );
    }
}

impl Render for Ediscovery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.formats.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let options: Vec<SharedString> = FORMATS.iter().map(|f| (*f).into()).collect();
        let this = cx.entity().downgrade();
        let formats = focus::roving(
            radio_group(
                "export-format",
                "Format",
                &options,
                self.format,
                &self.formats,
                move |i, _, cx| {
                    this.update(cx, |v, cx| {
                        v.format = i;
                        cx.notify();
                    })
                    .ok();
                },
                &theme,
                window,
                cx,
            ),
            Axis::Both,
            |v: &mut Self| &mut v.formats,
            |v, i, _, _| v.format = i,
            cx,
        );
        let can = self.can_start();
        let rows: Vec<_> = self
            .exports
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let state = if e.ready() {
                    if e.downloaded {
                        badge::status("Downloaded", Tone::Neutral, &theme)
                    } else {
                        badge::status("Ready", Tone::Good, &theme)
                    }
                } else {
                    badge::status(
                        format!("Preparing… {:.0} %", e.progress * 100.0),
                        Tone::Warning,
                        &theme,
                    )
                };
                card::panel_row(i == 0, &theme)
                    .id(("export", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, {}, {}, {}",
                        e.name,
                        e.range,
                        e.format,
                        if e.ready() {
                            e.size.to_string()
                        } else {
                            "preparing".to_owned()
                        }
                    ))
                    .child(icon::icon(Icon::File, c.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(space::S0_5))
                            .child(text::strong(e.name.clone(), &theme))
                            .child(text::meta(
                                [e.range.clone(), e.format.into(), e.when.clone()],
                                &theme,
                            ))
                            .when(!e.ready(), |d| {
                                d.child(progress(
                                    ("export-progress", i),
                                    format!("Preparing {}", e.name),
                                    Some(e.progress),
                                ))
                            }),
                    )
                    .when(e.ready(), |d| {
                        d.child(text::muted(e.size.clone(), &theme).w(px(72.0)).flex_none())
                    })
                    .child(state)
                    .when(e.ready(), |d| {
                        d.child(
                            button(
                                ("export-download", i),
                                "Download",
                                ButtonStyle::Secondary,
                                &self.download[i],
                                &theme,
                            )
                            .spoken(format!("Download {}", e.name))
                            .compact()
                            .on_click(cx.listener(
                                move |v, _: &ClickEvent, _, cx| {
                                    if let Some(e) = v.exports.get_mut(i) {
                                        e.downloaded = true;
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                    })
            })
            .collect();
        let form_card = card::panel(&theme)
            .id("export-form")
            .role(Role::Group)
            .aria_label("New export")
            .gap(px(space::S4))
            .child(heading::section_heading(
                "export-form-title",
                "New export",
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(space::S4))
                    .child(form::field(
                        "From",
                        self.from_picker.render(
                            "export-from",
                            "From",
                            FROM[self.from],
                            open,
                            &theme,
                            cx.listener(|v, _, w, cx| v.open(Choosing::From, w, cx)),
                        ),
                        &theme,
                    ))
                    .child(form::field(
                        "To",
                        self.to_picker.render(
                            "export-to",
                            "To",
                            TO[self.to],
                            open,
                            &theme,
                            cx.listener(|v, _, w, cx| v.open(Choosing::To, w, cx)),
                        ),
                        &theme,
                    )),
            )
            .when(self.from > self.to, |d| {
                d.child(live_line(
                    "export-range-error",
                    "The range ends before it starts.",
                    Tone::Danger,
                    &theme,
                ))
            })
            .child(ui::chips(
                "export-custodians",
                "Custodians",
                "Add custodian",
                &self.custodians,
                ui::person_name,
                &theme,
                cx,
                |v: &mut Self, id, _, cx| {
                    v.custodians.toggle(id, cx);
                    cx.notify();
                },
                |v: &mut Self, w, cx| v.open_custodians(w, cx),
            ))
            .child(ui::chips(
                "export-channels",
                "Channels",
                "Add channel",
                &self.channels,
                ui::channel_name,
                &theme,
                cx,
                |v: &mut Self, id, _, cx| {
                    v.channels.toggle(id, cx);
                    cx.notify();
                },
                |v: &mut Self, w, cx| v.open_channels(w, cx),
            ))
            .child(form::field("Format", formats, &theme))
            .child(
                div().flex().child(
                    button(
                        "start-export",
                        "Start export",
                        ButtonStyle::Primary,
                        &self.start,
                        &theme,
                    )
                    .disabled(!can)
                    .on_click(cx.listener(|v, _, _, cx| v.start(cx))),
                ),
            );
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(heading::page_title(
                "ediscovery",
                "eDiscovery export",
                Some("Export the messages of chosen people in chosen channels, for a legal or compliance review. Exports include deleted messages under a legal hold.".into()),
                &theme,
            ))
            .child(form_card)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(heading::section_heading("exports-title", "Exports", &theme))
                    .child(
                        card::table(&theme)
                            .id("exports")
                            .role(Role::List)
                            .aria_label(format!("Exports, {}", self.exports.len()))
                            .children(rows),
                    ),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.ediscovery", "exports", cx)
                    .empty(
                        Icon::Download,
                        "No exports yet",
                        "Choose people, channels and dates, then start an export.",
                    )
                    .denied("eDiscovery is for compliance admins. Ask the workspace owner.")
                    .child(page_body("ediscovery-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
    }
}
