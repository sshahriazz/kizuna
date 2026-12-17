//! A message's reactions bar (docs/04 §9.6 "Reactions bar and reaction chip"): a chip per
//! emoji, pressed when yours is among them, then the add chip that opens the emoji picker, or
//! disabled at 20 different emoji saying why. The kit's bar is one Tab stop with roving focus
//! (§11.2). An emoji the build doesn't know is named by its characters (§8.8.5).

use std::rc::Rc;

use gpui::{ElementId, SharedString};
use kizuna_session::MessageId;
use kizuna_ui_kit::chip::{add_reaction_chip, reaction_chip};
use kizuna_ui_kit::message::{ReactionsBar, reactions_bar};
use kizuna_ui_kit::prelude::{Disableable as _, Toggleable as _};

use super::cache::{PreparedAdd, PreparedReactions};
use super::{Act, Acts};

/// The bar of message `message`'s reactions.
pub fn bar(message: MessageId, reactions: &PreparedReactions, acts: &Acts) -> ReactionsBar {
    let mut bar = reactions_bar("reactions", reactions.label.clone());
    for (i, chip) in reactions.chips.iter().enumerate() {
        let acts = acts.clone();
        let picked = chip.emoji.clone();
        let id = ElementId::NamedInteger(SharedString::new_static("reaction"), i as u64);
        bar = bar.chip(
            chip.name.clone(),
            reaction_chip(id, chip.emoji.clone(), chip.name.clone(), chip.count)
                .toggle_state(chip.mine)
                .disabled(!chip.toggles)
                .on_toggle(move |state, window, cx| {
                    let act = Act::React {
                        message,
                        emoji: picked.clone(),
                        add: state.is_on(),
                    };
                    acts.run(act, window, cx);
                }),
        );
    }
    match &reactions.add {
        PreparedAdd::Offered => {
            let acts = acts.clone();
            bar = bar.add(
                add_reaction_chip("add"),
                Some(Rc::new(move |at, window, cx| {
                    acts.run(Act::Pick(message, at), window, cx);
                })),
            );
        }
        PreparedAdd::Full(why) => {
            bar = bar.add(
                add_reaction_chip("add")
                    .disabled(true)
                    .description(why.clone()),
                None,
            );
        }
        PreparedAdd::None => {}
    }
    bar
}
