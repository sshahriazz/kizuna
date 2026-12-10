//! The picker's Gallery page: a message's reactions bar whose add chip opens the picker. A
//! pick adds your reaction (a new chip fades in, or an existing one turns yours) with the pop,
//! the burst and one play of its emoji (docs/04 §8.8.5 "Adding a reaction").

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div,
};

use super::{EmojiPicker, Opener, PickerEvent};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::chip::{add_reaction_chip, reaction_chip};
use crate::emoji::ReactionMotion;
use crate::emoji::catalog::catalog;
use crate::overlay::{Kind, Side, Slot, TriggerBounds};
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Toggleable as _};

/// One reaction on the page's message.
struct Reaction {
    emoji: SharedString,
    count: u32,
    yours: bool,
    motion: ReactionMotion,
}

/// The page's state: the slot, the add chip and the reactions.
struct Host {
    slot: Slot<EmojiPicker>,
    root: FocusHandle,
    add: (FocusHandle, TriggerBounds),
    reactions: Vec<Reaction>,
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        let reaction = |emoji: &str, count| Reaction {
            emoji: SharedString::from(emoji.to_owned()),
            count,
            yours: false,
            motion: ReactionMotion::settled(),
        };
        Self {
            slot: Slot::new(&root),
            root,
            add: (cx.focus_handle().tab_stop(true), TriggerBounds::new()),
            reactions: vec![reaction("🎉", 4), reaction("👀", 1)],
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.add.1.get();
        let picker = self.slot.open(
            Kind::Popover,
            |host: &mut Self| &mut host.slot,
            move |window, cx| EmojiPicker::new(Opener::Reaction, trigger, Side::Below, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe(&picker, |host, _, event: &PickerEvent, cx| {
            let PickerEvent::Picked { emoji, .. } = event;
            host.react(emoji, cx);
        });
        self.slot.keep(picked);
    }

    /// Your reaction with `emoji`: a new chip, or an existing one turning yours. Picking one
    /// you already reacted with changes nothing (§8.8.5 step 5).
    fn react(&mut self, emoji: &SharedString, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        match self.reactions.iter_mut().find(|r| &r.emoji == emoji) {
            Some(r) if r.yours => return,
            Some(r) => {
                r.yours = true;
                r.count += 1;
                r.motion.you_added(now);
            }
            None => {
                let motion = ReactionMotion::arriving();
                motion.you_added(now);
                self.reactions.push(Reaction {
                    emoji: emoji.clone(),
                    count: 1,
                    yours: true,
                    motion,
                });
            }
        }
        cx.notify();
    }
}

impl Component for EmojiPicker {
    const NAME: &'static str = "Emoji picker";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Every emoji in one scrolling grid under its category's \
        heading, with search, Frequently used, skin tones and each emoji's variants (docs/04 \
        §8.8.4). The search field has focus as it opens; the grid is one Tab stop moved with \
        the arrows. Picking adds your reaction here, which pops, bursts and plays.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("emoji-picker-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let overlay = host.update(cx, |h, _| h.slot.render());
        let (root, (add, bounds), open) = {
            let h = host.read(cx);
            (h.root.clone(), h.add.clone(), h.slot.is_open())
        };
        let catalog = catalog();
        let chips: Vec<AnyElement> = host
            .read(cx)
            .reactions
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let name = catalog
                    .lookup(&r.emoji)
                    .map_or_else(|| r.emoji.to_string(), |e| e.name.to_string());
                reaction_chip(
                    format!("picker-reaction-{i}"),
                    r.emoji.clone(),
                    name,
                    r.count,
                )
                .toggle_state(r.yours)
                .motion(&r.motion)
                .into_any_element()
            })
            .collect();
        let opens = host.clone();
        let add_chip = div()
            .relative()
            .child(
                add_reaction_chip("picker-add")
                    .focusable(&add)
                    .expanded(open)
                    .on_click(move |_, window, cx| {
                        opens.update(cx, |h, cx| h.open(window, cx));
                    }),
            )
            .child(bounds.track());
        let bar = div()
            .flex()
            .items_center()
            .gap(theme.space.s1)
            .children(chips)
            .child(add_chip);
        div()
            .track_focus(&root)
            .child(row(
                "Live: the add chip opens the picker; a pick adds your reaction",
                [bar],
                &theme,
            ))
            .children(overlay)
            .into_any_element()
    }
}
