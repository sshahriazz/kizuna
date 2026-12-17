//! A code block in a message (docs/04 §9.6 *Code block*): `code-bg`, `border-subtle` at
//! `line-code` and a leading edge in `border-strong` at `line-code-lead` where the identity has
//! them, `radius-code`, padding `space-2-5` × `space-3`; the text in `code`, `code-text`, never
//! wrapped (the block scrolls sideways). At the top right, shown while the pointer is over the
//! block or the button has focus: the language in `caption`, `code-muted`, and a `copy` icon
//! button (`size-tool`) that copies the block and swaps to `check` (§8.6 `copy`); while the
//! check shows, a polite live region says "Copied" (as the copy field's).
//!
//! The copy button's icon is `code-muted`, `code-text` under the pointer. At rest the corner is
//! see-through, not hidden, so the button stays a Tab stop; it shows as it takes focus. The
//! block scrolls sideways only (a vertical wheel passes to the list).
//!
//! Not drawn yet (F-S4): the highlighter's colours (G1) and the block's own scrollbar (9.5).

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kizuna_rich_text::Clip;

use crate::button::{IconButtonSize, icon_button};
use crate::clipboard;
use crate::icon::{Icon, IconMoment};
use crate::motion::MomentPlayer;
use crate::press::{Politeness, live};
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TypographyExt as _};

/// The group a block's hover shows its language and copy button by.
const GROUP: &str = "message-code";

/// A code block. Build it with [`code_block`].
#[derive(IntoElement)]
pub struct CodeBlock {
    id: ElementId,
    lang: SharedString,
    text: SharedString,
}

/// A block of `text` in `lang` ("rust"; empty when none was given), with element `id`.
#[must_use]
pub fn code_block(
    id: impl Into<ElementId>,
    lang: impl Into<SharedString>,
    text: impl Into<SharedString>,
) -> CodeBlock {
    CodeBlock {
        id: id.into(),
        lang: lang.into(),
        text: text.into(),
    }
}

impl RenderOnce for CodeBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let c = &theme.colors;
        let moment = window.with_id(self.id.clone(), |window| {
            window.use_keyed_state("copy-moment", cx, |_, _| {
                IconMoment::new(Icon::Copy, MomentPlayer::new())
                    .icon_size(IconButtonSize::Tool.icon())
            })
        });
        let focus: FocusHandle = super::keyed_focus(
            std::slice::from_ref(&self.id),
            "copy-focus".into(),
            window,
            cx,
        );
        let shown = focus.is_focused(window);
        let copied = moment.read(cx).shown() == Icon::Check;
        let text = self.text.clone();
        let copy = {
            let moment = moment.clone();
            icon_button("copy", Icon::Copy, "Copy")
                .box_size(IconButtonSize::Tool)
                .on_code(true)
                .moment(moment.clone())
                .focusable(&focus)
                .on_click(move |_, _, cx| {
                    clipboard::write(&Clip::text(text.to_string()), cx);
                    moment.update(cx, |m, cx| m.copied(cx));
                })
        };
        let lang = (!self.lang.is_empty()).then(|| {
            div()
                .type_style(&theme.text.caption)
                .text_color(c.code_muted)
                .child(self.lang.clone())
        });
        let corner = div()
            .absolute()
            .top(theme.space.s1)
            .right(theme.space.s1)
            .flex()
            .items_center()
            .gap(theme.space.s1_5)
            // See-through, not hidden, at rest: still a Tab stop, shown as it takes focus.
            .when(!shown && !copied, |d| d.opacity(0.))
            .group_hover(GROUP, |s| s.opacity(1.))
            .children(lang)
            .child(copy);
        div()
            .id(self.id.clone())
            .group(GROUP)
            .relative()
            .my(theme.space.s1)
            .w_full()
            .min_w_0()
            .rounded(theme.radius.code)
            .overflow_hidden()
            .bg(c.code_bg)
            .border(theme.line.code)
            .border_color(c.border_subtle)
            .child(
                div()
                    .id("scroll")
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .py(theme.space.s2_5)
                    .px(theme.space.s3)
                    .type_style(&theme.text.code)
                    .text_color(c.code_text)
                    .whitespace_nowrap()
                    .child(self.text),
            )
            .child(
                // The leading edge, over the block's own (0 wide where the identity has none).
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(theme.line.code_lead)
                    .bg(c.border_strong),
            )
            .child(corner)
            .when(copied, |d| {
                // Out of the flow: heard, not seen; the check is the sight.
                let said = div()
                    .id("copied")
                    .absolute()
                    .role(Role::Status)
                    .aria_label("Copied");
                d.child(live(said, Politeness::Polite))
            })
    }
}
