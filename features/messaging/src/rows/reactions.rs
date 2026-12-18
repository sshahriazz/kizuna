//! A message's reactions bar (docs/04 §9.6 "Reactions bar and reaction chip"): a chip per
//! emoji, pressed when yours is among them, then the add chip that opens the emoji picker, or
//! disabled at 20 different emoji saying why. The kit's bar is one Tab stop with roving focus
//! (§11.2). An emoji the build doesn't know is named by its characters (§8.8.5).
//!
//! With the row's motion, each chip moves on its own [`ReactionMotion`](kizuna_ui_kit::emoji::ReactionMotion)
//! (§7.3 rows 51–56 and 61): a chip gone from the message is still drawn at 0 while it fades
//! out, then the chips after it close up.

use std::rc::Rc;

use gpui::{ElementId, SharedString};
use kizuna_session::MessageId;
use kizuna_ui_kit::chip::{add_reaction_chip, reaction_chip};
use kizuna_ui_kit::message::{ReactionsBar, reactions_bar};
use kizuna_ui_kit::prelude::{Disableable as _, Toggleable as _};

use super::cache::{PreparedAdd, PreparedChip, PreparedReactions};
use super::motion::ChipMotion;
use super::{Act, Acts};

/// The bar of message `message`'s reactions (none while it has none, and none fade out), its
/// chips moving as `chips` say.
pub fn bar(
    message: MessageId,
    reactions: Option<&PreparedReactions>,
    chips: Option<&[ChipMotion]>,
    acts: &Acts,
) -> Option<ReactionsBar> {
    let fading = chips.is_some_and(|c| c.iter().any(|c| c.leaving()));
    let empty = PreparedReactions::default();
    let reactions = match reactions {
        Some(reactions) => reactions,
        // The last chips fading out: the bar stays until they have gone.
        None if fading => &empty,
        None => return None,
    };
    let mut bar = reactions_bar("reactions", reactions.label.clone());
    let drawn: Vec<(&PreparedChip, Option<&ChipMotion>)> = match chips {
        Some(chips) => chips.iter().map(|c| (&c.chip, Some(c))).collect(),
        None => reactions.chips.iter().map(|c| (c, None)).collect(),
    };
    for (chip, motion) in drawn {
        let acts = acts.clone();
        let picked = chip.emoji.clone();
        // Kept by emoji, so a chip keeps its focus and state as others come and go.
        let id = ElementId::Name(SharedString::from(format!("reaction-{}", chip.emoji)));
        let mut shown = reaction_chip(id, chip.emoji.clone(), chip.name.clone(), chip.count)
            .toggle_state(chip.mine)
            .disabled(!chip.toggles)
            .on_toggle(move |state, window, cx| {
                let act = Act::React {
                    message,
                    emoji: picked.clone(),
                    add: state.is_on(),
                };
                acts.run(act, window, cx);
            });
        if let Some(motion) = motion {
            shown = shown.motion(&motion.motion);
        }
        bar = bar.chip(chip.name.clone(), shown);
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
    Some(bar)
}
