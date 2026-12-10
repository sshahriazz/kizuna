//! The shortcut sheet (docs/04 §9.9 *Shortcut sheet*, §11.2 *Shortcuts*; K23): ⌘/ (Ctrl+/
//! elsewhere) opens a [`Sheet`] listing every shortcut of the one registry
//! ([`crate::shortcuts`]), so nothing keeps a second list. A filter field at the top; the
//! shortcuts in their categories under `caption` `text-muted` group labels; each row the action
//! in `label` and its keys at the end as key caps `space-1` apart (a sequence's caps joined by
//! "then" in `caption`), written the way this OS writes them, and as rebound; the foot goes to
//! Settings → Keybindings. Elevation and motion are the sheet's: level 4, §7.3 row 5, and its
//! reduced fade under reduce motion.
//!
//! **Keyboard.** Focus starts in the filter, and typing filters: every word, in any case, in
//! the action, its category or its keys. ↓ or Enter moves into the list, one Tab stop, where
//! ↑ ↓ Home End Page Up Page Down and typed letters move between rows; ↑ on the first row goes
//! back to the filter. The row with focus scrolls into view. Esc clears the filter, then
//! closes the sheet and focus goes back to what opened it; ⌘/ again closes it too.
//!
//! **Screen readers.** A dialog named "Keyboard shortcuts"; the list a list box whose groups
//! are named by their category; each row an option heard with its keys in words ("Show
//! keyboard shortcuts, Command Slash"), so its caps are only drawn. While a filter is typed, a
//! polite live region says how many shortcuts match; when none do, the line that says so is
//! read out.
//!
//! A window keeps a [`Slot<Sheet>`] for it and answers [`ShowShortcuts`] with [`toggle`], or
//! puts [`on_show`] on its root.

mod entries;
mod list;
mod preview;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    InteractiveElement, IntoElement, ParentElement as _, Pixels, Render, Role, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, point,
};

pub use entries::{Group, NONE_YET, Row, Stroke, count, filter, found, groups, no_match};

use crate::button::{ButtonStyle, button};
use crate::focus::{self, RovingList};
use crate::form::TextField;
use crate::icon::Icon;
use crate::overlay::{Kind, Sheet, Slot, TriggerBounds};
use crate::press::{Politeness, live};
use crate::scroll::scroll_area;
use crate::shortcuts::ShortcutRegistry;
use crate::shortcuts::actions::ShowShortcuts;
use crate::text_editor::MoveDown;
use crate::toolbar::action_bar;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TextEditorEvent};

/// The sheet's title: what screen readers call it, and its list.
pub const TITLE: &str = "Keyboard shortcuts";

/// The filter field's name, and what it shows while empty.
const FILTER: &str = "Shortcut filter";
const PLACEHOLDER: &str = "Filter by action or key";

/// The foot's button: Settings → Keybindings.
const KEYBINDINGS: &str = "Change shortcuts in Settings";

/// Opens Settings → Keybindings: the app's, run by the foot's button after the sheet closes.
pub type OnKeybindings = Rc<dyn Fn(&mut Window, &mut App)>;

/// The sheet's content: its filter, the list and the foot. Open it with [`sheet`] (or
/// [`toggle`]); it emits [`DismissEvent`] when its foot takes the person to Settings.
pub struct ShortcutSheet {
    /// Every shortcut, as the registry has them now.
    all: Vec<Group>,
    /// What the filter leaves.
    shown: Vec<Group>,
    query: SharedString,
    filter: Entity<TextField>,
    /// One handle per shown row, in order: the list's one Tab stop and its arrows.
    list: RovingList,
    /// Where each shown row was drawn last frame, to scroll the focused one into view.
    rows: Vec<TriggerBounds>,
    scroll: ScrollHandle,
    /// The row last scrolled into view.
    revealed: Option<usize>,
    keybindings: FocusHandle,
    on_keybindings: OnKeybindings,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<DismissEvent> for ShortcutSheet {}

impl ShortcutSheet {
    /// The content, listing the registry's shortcuts as they are now (and again whenever they
    /// change: a rebinding shows at once). `on_keybindings` opens Settings → Keybindings.
    pub fn new(on_keybindings: OnKeybindings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| TextField::filter(FILTER, cx));
        let editor = filter.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_placeholder(PLACEHOLDER, cx));
        let typed = cx.subscribe_in(
            &editor,
            window,
            |this, editor, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Changed => {
                    let query = editor.read(cx).editor().plain_text();
                    this.apply(query.into(), cx);
                }
                TextEditorEvent::Submit => this.enter_list(window, cx),
            },
        );
        let rebound = cx.observe_global::<ShortcutRegistry>(|this, cx| {
            this.all = load(cx);
            this.refilter(cx);
        });
        let all = load(cx);
        let keybindings = cx.focus_handle().tab_stop(true);
        focus::name(&keybindings, "shortcut-sheet:keybindings", cx);
        let mut sheet = Self {
            shown: Vec::new(),
            all,
            query: SharedString::default(),
            filter,
            list: RovingList::new(Vec::new(), false, cx),
            rows: Vec::new(),
            scroll: ScrollHandle::new(),
            revealed: None,
            keybindings,
            on_keybindings,
            _subscriptions: [typed, rebound],
        };
        sheet.refilter(cx);
        sheet
    }

    /// The filter field's focus: where focus goes as the sheet opens.
    #[must_use]
    pub fn filter_focus(&self, cx: &App) -> FocusHandle {
        self.filter
            .read(cx)
            .editor()
            .read(cx)
            .focus_handle()
            .clone()
    }

    /// Types `query` into the filter (a preview's still, a host opening it filtered).
    pub fn filter_by(&mut self, query: &str, cx: &mut Context<Self>) {
        self.filter.update(cx, |field, cx| {
            field.editor().update(cx, |e, cx| {
                e.update_editor(cx, |model| {
                    model.clear();
                    model.insert_text(query);
                });
            });
        });
        self.apply(query.to_owned().into(), cx);
    }

    /// The filter now reads `query`.
    fn apply(&mut self, query: SharedString, cx: &mut Context<Self>) {
        if query != self.query {
            self.query = query;
            self.refilter(cx);
        }
    }

    /// Filters again: the list starts at its first row, scrolled to the top.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.shown = filter(&self.all, &self.query);
        let labels: Vec<SharedString> = self
            .shown
            .iter()
            .flat_map(|g| g.rows.iter().map(|r| r.label.clone()))
            .collect();
        self.rows = labels.iter().map(|_| TriggerBounds::new()).collect();
        self.list.set_labels(labels, cx);
        self.list.select(0);
        self.revealed = None;
        self.scroll
            .set_offset(point(self.scroll.offset().x, Pixels::ZERO));
        cx.notify();
    }

    /// ↓ or Enter in the filter: into the list, at its active row.
    fn enter_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.list.is_empty() {
            let active = self.list.active();
            self.list.focus(active, window, cx);
            cx.notify();
        }
    }

    /// The foot: the sheet closes, then the app opens Settings → Keybindings.
    fn open_keybindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
        (self.on_keybindings)(window, cx);
    }

    /// While a filter is typed and finds something: how many, heard and not seen.
    fn found_status(&self) -> Option<Stateful<Div>> {
        if self.query.trim().is_empty() || self.shown.is_empty() {
            return None;
        }
        let said = div()
            .id("shortcut-sheet-found")
            .absolute()
            .role(Role::Status)
            .aria_label(found(count(&self.shown)));
        Some(live(said, Politeness::Polite))
    }
}

/// The registry's shortcuts as this OS writes them.
fn load(cx: &App) -> Vec<Group> {
    let os = cx.platform_info().os;
    cx.try_global::<ShortcutRegistry>()
        .map(|registry| groups(registry, os))
        .unwrap_or_default()
}

impl Render for ShortcutSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        self.list.sync(window);
        self.follow_focus(window);
        let field = div()
            .flex_none()
            .px(s.s6)
            .pt(s.s6)
            .pb(s.s4)
            // The filter passes ↓ on: into the list.
            .on_action(cx.listener(|this, _: &MoveDown, window, cx| this.enter_list(window, cx)))
            .child(self.filter.clone());
        let body = self.body(&theme, cx);
        let list = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .debug_selector(|| "shortcut-sheet-scroll".to_owned())
            .child(
                scroll_area("shortcut-sheet-list")
                    .track(&self.scroll)
                    .contain()
                    .child(div().px(s.s6).pb(s.s6).child(body)),
            );
        let foot = action_bar("shortcut-sheet-foot").child(
            button("shortcut-sheet-keybindings", KEYBINDINGS)
                .variant(ButtonStyle::Ghost)
                .icon(Icon::Keyboard)
                .focusable(&self.keybindings)
                .on_click(cx.listener(|this, _, window, cx| this.open_keybindings(window, cx))),
        );
        div()
            .id("shortcut-sheet")
            .relative()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(field)
            .child(list)
            .children(self.found_status())
            .child(foot)
    }
}

/// The shortcut sheet as a [`Sheet`] to open in a slot with [`Kind::Sheet`]: focus starts in
/// its filter. `on_keybindings` opens Settings → Keybindings.
pub fn sheet(on_keybindings: OnKeybindings, window: &mut Window, cx: &mut Context<Sheet>) -> Sheet {
    let content = cx.new(|cx| ShortcutSheet::new(on_keybindings, window, cx));
    let first = content.read(cx).filter_focus(cx);
    // Its foot closes the sheet on the way to Settings.
    cx.subscribe(&content, |_, _, _: &DismissEvent, cx| cx.emit(DismissEvent))
        .detach();
    Sheet::new(TITLE, move |_, _| content.clone().into_any_element(), cx)
        .own_scroll()
        .focus_first(&first)
}

/// ⌘/ in view `V`: opens the shortcut sheet in `slot`, or closes it if it is open. Focus goes
/// back to what had it when it closes.
pub fn toggle<V: 'static>(
    owner: &mut V,
    slot: fn(&mut V) -> &mut Slot<Sheet>,
    on_keybindings: &OnKeybindings,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let held = slot(owner);
    if held.is_open() {
        held.close(window, cx);
    } else {
        let on_keybindings = Rc::clone(on_keybindings);
        held.open(
            Kind::Sheet,
            slot,
            move |window, cx| sheet(on_keybindings, window, cx),
            window,
            cx,
        );
    }
    cx.notify();
}

/// `element` (a window's root, drawn by view `V`) answers ⌘/ ([`ShowShortcuts`]) with
/// [`toggle`]: the sheet opens inside the window that asked (§11.2 *Windows*).
pub fn on_show<E: InteractiveElement, V: 'static>(
    element: E,
    slot: fn(&mut V) -> &mut Slot<Sheet>,
    on_keybindings: OnKeybindings,
    cx: &mut Context<V>,
) -> E {
    element.on_action(cx.listener(move |view, _: &ShowShortcuts, window, cx| {
        toggle(view, slot, &on_keybindings, window, cx);
    }))
}
