//! An action on a status fill (docs/04 §9.8 *Banner*, *Toned panel*): a Small soft button
//! that keeps its hover fill while pressed. Laid over its hover on a status `-bg`, the soft
//! button's pressed layer falls under 7:1 in high-contrast dark (§10.3, K16), so on a status
//! fill it is drawn "on tone" ([`Button::on_tone`]).

use crate::button::{Button, ButtonStyle};
use crate::traits::{Sizable as _, Size};

/// `action` as a banner's or toned panel's button: Small, soft, on tone.
pub(super) fn toned(action: Button) -> Button {
    // K16: `Button::on_tone` (the soft button keeps `bg-pressed` while pressed on a status fill).
    action
        .variant(ButtonStyle::Soft)
        .size(Size::Small)
        .on_tone(true)
}
