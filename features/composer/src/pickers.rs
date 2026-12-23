//! The pickers the tools open: `smile`'s emoji picker, over it (G93), and `at`'s mention list.

use gpui::{Context, Window};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
use kizuna_ui_kit::overlay::{Kind, Side};

use crate::view::ComposerView;

impl ComposerView {
    /// `smile`: the emoji picker over it; a pick goes in at the caret (Shift-Enter picks and
    /// keeps it open), and focus goes to the field with it. Esc gives it back to `smile`
    /// (docs/04 §8.8.4).
    pub(crate) fn pick_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.smile.get();
        let picker = self.slot.open(
            Kind::Popover,
            |view: &mut Self| &mut view.slot,
            move |window, cx| EmojiPicker::new(Opener::Composer, at, Side::Above, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&picker, window, |view, _, event, window, cx| {
            let PickerEvent::Picked { emoji, stay } = event;
            let emoji = emoji.clone();
            if !stay {
                view.focus(window, cx);
            }
            view.editor.update(cx, |editor, cx| {
                editor.update_editor(cx, |e| e.insert_text(&emoji));
            });
        });
        self.slot.keep(picked);
        cx.notify();
    }

    /// `at`: an `@` at the caret, which opens the mention list; the field takes focus.
    pub(crate) fn mention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.update_editor(cx, |e| e.insert_text("@"));
        });
        self.focus(window, cx);
    }
}
