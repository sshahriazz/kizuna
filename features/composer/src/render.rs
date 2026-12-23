//! Drawing the composer from its model: the read-only strip, or the frame with its context
//! bar, tray, field and tool row; a refusal said over it; its height measured as it draws. All
//! of it sits in the message pane's reading column (the kit's `ReadingColumn`, owner decision
//! D1), so the frame's sides line up with the message plates' above it, in a channel, a DM and a
//! thread alike.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kizuna_client_view::composer::{
    ComposerModel, ContextBar, Mode, StatusKind, Tile, TileState, words,
};
use kizuna_session::rendered;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::{IconButton, IconButtonSize, Popup, icon_button};
use kizuna_ui_kit::composer::{
    self as kit, ContextKind, UploadTile, composer, composer_status, composer_tools, context_bar,
    read_only_strip, save_button, upload_tile,
};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::ReadingColumn as _;
use kizuna_ui_kit::media::MediaSource;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::shortcuts::actions::Dismiss;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::secondary;
use kizuna_ui_kit::text_editor::MoveUp;

use crate::names::COMPOSER_VIEW;
use crate::view::ComposerView;

impl ComposerView {
    /// The reply or edit bar.
    fn bar(&self, bar: &ContextBar, cx: &mut Context<Self>) -> kit::ContextBar {
        let kind = match bar {
            ContextBar::Reply { name, .. } => ContextKind::Reply {
                lead: SharedString::new_static(words::REPLYING_TO),
                name: SharedString::from(name.clone()),
            },
            ContextBar::Edit { label } => ContextKind::Edit {
                text: SharedString::from(label.clone()),
            },
        };
        context_bar("composer-context", kind, bar.cancel_label())
            .a11y_label(SharedString::from(bar.label().to_owned()))
            .on_cancel(cx.listener(|view, _, window, cx| {
                view.cancel_mode(cx);
                view.focus(window, cx);
            }))
    }

    /// A file in the tray.
    fn tile(&self, tile: &Tile, cx: &mut Context<Self>) -> UploadTile {
        let upload = tile.id;
        let shown = upload_tile(
            ("composer-tile", upload.get()),
            tile.name.clone(),
            tile.detail.clone(),
        )
        .image(tile.image)
        .picture(tile.picture.as_ref().map(|path| {
            MediaSource::file(std::sync::Arc::<std::path::Path>::from(
                std::path::Path::new(path),
            ))
        }))
        .a11y_label(tile.a11y_label.clone())
        .on_remove(
            tile.remove_label.clone(),
            cx.listener(move |view, _, _, cx| view.remove_file(upload, cx)),
        );
        match &tile.state {
            TileState::Uploading { permille } => {
                shown.uploading(f32::from(*permille) / 1000.0, tile.progress_label.clone())
            }
            TileState::Ready => shown,
            TileState::Failed { .. } => shown.failed(
                words::TRY_AGAIN,
                cx.listener(move |view, _, _, cx| view.retry_file(upload, cx)),
            ),
        }
    }

    /// A file picked whose preview is being made: its tile at once, "Preparing…".
    fn preparing_tile(&self, w: &crate::preparing::Waiting, cx: &mut Context<Self>) -> UploadTile {
        let n = w.n;
        upload_tile(("composer-preparing", n), w.name.clone(), words::PREPARING)
            .image(w.image)
            .a11y_label(words::tile_spoken(&w.name, words::PREPARING))
            .on_remove(
                words::remove(&w.name),
                cx.listener(move |view, _, _, cx| view.remove_preparing(n, cx)),
            )
            .uploading(0.0, words::uploading(&w.name))
    }

    /// A tool: its icon, name and Tab stop (the tool row sizes it).
    fn tool(id: &'static str, glyph: Icon, label: &'static str) -> IconButton {
        icon_button(id, glyph, label).box_size(IconButtonSize::Small)
    }

    /// The tool row: `plus`, `at`, `smile`, `paperclip`, the status, Send or Save.
    fn tools(&self, model: &ComposerModel, cx: &mut Context<Self>) -> kit::ComposerTools {
        let editing = matches!(self.mode(), Mode::Edit(_));
        let has_text = !self.editor.read(cx).editor().is_empty();
        let may_send = if editing {
            has_text || model.edit_has_files
        } else {
            model.may_send() && (has_text || model.has_files)
        };
        let submit = cx.listener(|view, _, _, cx| view.submit(cx));
        let send = if editing {
            save_button("composer-save", model.send_label)
                .focusable(&self.stops.send)
                .disabled(!may_send)
                .on_click(submit)
                .into_any_element()
        } else {
            IconButton::send("composer-send", model.send_label)
                .moment(self.send_icon.clone())
                .focusable(&self.stops.send)
                .disabled(!may_send)
                .on_click(submit)
                .into_any_element()
        };
        let mut tools = composer_tools("composer-tools")
            .leading_at(
                Self::tool("composer-add", Icon::Plus, words::ADD)
                    .focusable(&self.stops.add)
                    .popup(Popup::Menu)
                    .expanded(self.menu.is_open())
                    .on_click(cx.listener(|view, _, window, cx| view.open_add(window, cx))),
                &self.plus,
            )
            .tool(
                Self::tool("composer-mention", Icon::At, words::MENTION)
                    .focusable(&self.stops.mention)
                    .on_click(cx.listener(|view, _, window, cx| view.mention(window, cx))),
            )
            .tool_at(
                Self::tool("composer-emoji", Icon::Smile, words::EMOJI)
                    .focusable(&self.stops.emoji)
                    .popup(Popup::Dialog)
                    .expanded(self.slot.is_open())
                    .on_click(cx.listener(|view, _, window, cx| view.pick_emoji(window, cx))),
                &self.smile,
            )
            .tool(
                Self::tool("composer-attach", Icon::Paperclip, words::ATTACH)
                    .focusable(&self.stops.attach)
                    .on_click(cx.listener(|view, _, _, cx| view.pick_files(cx))),
            )
            .send(send);
        if let Some(status) = &model.status {
            let kind = match status.kind {
                StatusKind::Slow => kit::StatusKind::Slow,
                StatusKind::Offline => kit::StatusKind::Offline,
            };
            tools = tools.status(composer_status(kind, status.text.clone()));
        }
        tools
    }

    /// The frame, or the read-only strip.
    fn body(&self, model: &ComposerModel, cx: &mut Context<Self>) -> AnyElement {
        if let Some(words) = &model.read_only {
            return read_only_strip("composer-read-only", words.clone())
                .region(&self.container)
                .into_any_element();
        }
        let focus = self.editor.read(cx).focus_handle().clone();
        let mut tiles: Vec<UploadTile> = model.tiles.iter().map(|t| self.tile(t, cx)).collect();
        if let Some(channel) = self.channel() {
            let waiting: Vec<_> = self.preparing.in_channel(channel).cloned().collect();
            tiles.extend(waiting.iter().map(|w| self.preparing_tile(w, cx)));
        }
        let mut frame = composer("composer-frame", &focus)
            .pane(self.pane.get())
            .tray(tiles)
            .field(self.editor.clone())
            .tools(self.tools(model, cx));
        if let Some(bar) = &model.context {
            frame = frame.context(self.bar(bar, cx));
        }
        frame.into_any_element()
    }
}

impl Render for ComposerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(COMPOSER_VIEW, cx);
        let Some(model) = self.model().cloned() else {
            return div().id(self.landmark.1).into_any_element();
        };
        if model.mode_gone {
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = view.update(cx, |view, cx| view.mode_gone(cx));
            });
        }
        self.tick(cx);
        let theme = std::sync::Arc::clone(cx.theme());
        // In the column, as the frame is, over it.
        let refused = self.refused.clone().map(|why| {
            div()
                .pb(theme.space.s2)
                .child(inline_error("composer-refused", why))
        });
        let scheduled = self.scheduled.clone().map(|when| {
            div()
                .id("composer-scheduled")
                .role(Role::Label)
                .aria_label(when.clone())
                .pb(theme.space.s2)
                .child(secondary(when))
        });
        // Slow mode, said once as it starts (the countdown itself isn't read out each second).
        let slow = self.slow_said.clone().map(|said| {
            live(
                div()
                    .id("composer-slow-mode")
                    .role(Role::Status)
                    .aria_label(said)
                    .absolute()
                    .size(px(0.)),
                Politeness::Polite,
            )
        });
        // Taller or shorter: the host lays it out at the new height next frame.
        let measure = a11y::measure(&self.height);
        // The reading column: the frame's sides meet the plates' above it.
        let content = div()
            .relative()
            .reading_column(&theme)
            .min_w_0()
            .flex()
            .flex_col()
            .children(refused)
            .children(scheduled)
            .child(self.body(&model, cx))
            .children(slow)
            .child(measure);
        let overlays = [self.slot.render(), self.menu.render(), self.dialog.render()];
        let (landmark, id) = self.landmark;
        div()
            .id(id)
            .debug_selector(move || id.into())
            .track_focus(&self.container)
            // The F6 region's container is focusable, so it has a role and a name: a form
            // landmark beside the conversation's main one.
            .role(Role::Form)
            .aria_label(landmark)
            // F6 lands on it where you may only read: what it says, with its name.
            .when_some(model.read_only.clone(), |region, words| {
                region.aria_description(SharedString::from(words))
            })
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .capture_action(cx.listener(|view, _: &MoveUp, window, cx| {
                if view.edit_last(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|view, _: &Dismiss, _, cx| {
                // Composing, Esc is the input method's: the mode stays.
                if !view.editor.read(cx).is_composing() && !view.cancel_mode(cx) {
                    cx.propagate();
                }
            }))
            .child(content)
            .children(overlays.into_iter().flatten())
            .into_any_element()
    }
}
