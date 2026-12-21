# Desktop v2 gap audit (2026-12-18)

The owner tried the desktop app after the work list was marked done and found core features missing and parts that look broken. This document is the single list of what is still missing or wrong, merged from four audits and the owner's own report. It is written for the owner and for the agents who will fix it.

**The rule now.** The v1 sample (git tag `ui-v1`) is the spec. A screen is not done while a feature the sample shows is left out, unless the server truly lacks what it needs. Where the server lacks it, the place says "coming soon" and the gap is listed here under "needs the server".

**Sources.** Main at `8307e535`. Every row keeps the ids of the audits it came from:
- `A#`: messages, composer, threads, DMs, reactions, attachments (62 rows).
- `B#`: workspace settings and admin, personal settings, onboarding, workspaces, Discover (46 rows).
- `C#`: shell, right panel, channels, search, forum, inbox, people, motion (52 rows).
- `F-Sx (n)`, `F-Ox (n)` and so on: the 242 open items of the 39 follow-up rows in `docs/CLIENT-WORK.md`.
- `OWNER1`–`OWNER7`: what the owner reported. Every one of them is P0.

**How it was merged.** The same gap often showed up in an area audit and in a follow-up row; each real gap is one row here, with the best evidence kept. When sources gave different priorities, the higher one won. An owner report raises every gap it covers to P0: for example, the owner's "workspace settings pages glitch" raises every layout glitch found on those pages.

**Words used.**
- Priority: **P0** is broken or missing for daily use, or reported by the owner. **P1** is do soon. **P2** is later or polish.
- Size: **S** is under a day, **M** is 1–3 days, **L** is more.
- Needs: **client** means the engine and server are ready and only client work is left. **server** means a contract or server change is needed. **OWNER** means the owner has to decide something first (see "Owner decisions needed").
- Evidence paths are from the repo root. "v1:" paths are at the `ui-v1` tag.

## Summary

198 gaps after merging (from 160 area rows and 242 follow-up items).

| | Messages (A) | Settings and admin (B) | Shell and panels (C) | Engine, platform, server (X) | Total |
|---|---|---|---|---|---|
| P0 | 15 | 13 | 7 | 0 | **35** |
| P1 | 17 | 14 | 14 | 6 | **51** |
| P2 | 31 | 25 | 26 | 30 | **112** |
| Total | 63 | 52 | 47 | 36 | **198** |

What stands out:
1. **No task owns the message actions.** F-S4 (1), F-S5 (5), F-S6 (2), F-S9 (2) and F-S14 (1) all hand the hover toolbar, Reply, Edit, Delete, Pin, Save, Reply in thread and the first reaction to "the message actions task". `docs/CLIENT-WORKLIST.md` has no such row, and S4, S5, S6 and S9 are marked done. The engine already has every intent these need.
2. **Attachments are dropped on the client.** The server sends `Message.attachments` on every read (`contracts/messaging/.../messages.proto:118`). The client's wire mapping skips it (`client/protocol/src/wire/messaging/messages.rs:177`) and `ChatMessage` has no field for it (`client/core/src/backend/message.rs:65-96`). Files people send reach the server, and nobody sees them, the sender included.
3. **The right panel's motion has five separate causes**, all in client code; see G16–G20.
4. **The "workspace settings glitch" is most likely a text-field measuring bug** that crushes the labels on Overview, the page that opens first (G23). The other admin layout glitches are G24 and G28–G35.
5. **Several "coming soon" places are stale**: the server built them already (transfer ownership, icon colour, workspace picture, community settings, Discover card, audit export, notification settings in the workspace menu).

## P0

| ID | Gap | Area | Evidence | Sources | Size | Needs |
|---|---|---|---|---|---|---|
| G01 | **No hover toolbar on messages.** No Add a reaction, Reply, Reply in thread, Edit (your own) or More. It should appear at once on hover and at the keyboard's place. | A | `features/messaging/src/rows/mod.rs:44-65` (`Act` has no reply, edit, delete, pin, thread or more); `features/messaging/src/lib.rs:43-45` "Not built here yet". Kit `client/ui-kit/src/toolbar/mod.rs` `Toolbar::hover` is ready. v1: `row.rs` `toolbar()` 798-858 | A2, F-S4 (1), F-S6 (2), OWNER1, OWNER3 | M | client |
| G02 | **Reply to a message is missing.** Nothing calls the composer's `reply_to` outside a test. The reply quote is already drawn. | A | `features/composer/src/send.rs:136` (used only in `apps/kizuna-desktop/tests/composer.rs:216`); `apps/kizuna-desktop/src/shell/parts.rs:17`. v1: `lib.rs` `reply()` 715, R key | A3, F-S5 (5), OWNER3 | S | client |
| G03 | **You can't add the first reaction to a message.** The add chip is drawn only once a message has reactions; there is no toolbar button, no + key and no menu item. The sample's quick-reaction row (8 emoji, then "More emoji…") is missing too. | A | `client/view/src/channel/parts.rs:107-109`; `features/messaging/src/rows/reactions.rs:36`. v1: `lib.rs` 259-266, 854-892 | A4, A48, OWNER1 | S | client |
| G04 | **Only the last message can be edited** (↑ in an empty composer). No Edit in a toolbar or menu, and no E key. | A | `features/composer/src/send.rs:147`; `features/composer/src/render.rs:212-216`. v1: `lib.rs` `edit()` 730 | A5 | S | client |
| G05 | **Messages can't be deleted** (yours, or anyone's as a moderator), with the "Delete message" confirm. Only failed sends can be discarded today. | A | `features/messaging/src/actions.rs:27` (only `Act::Discard`); no use of `MessagingIntent::Delete` in `features/`. v1: `lib.rs` `delete()` 788-825 | A6 | S | client |
| G06 | **A thread can't be started from a message** (Reply in thread, T). Threads open only from an existing summary, the inbox or a notification. | A | `features/messaging/src/rows/mod.rs:63-64`; `features/threads/src/lib.rs:19-20`; engine `ConversationIntent::CreateThread` at `client/engine/src/conversation.rs:76`. v1: `lib.rs` `open_thread()` 751 | A7, F-S9 (2), OWNER2 | M | client |
| G07 | **No message actions menu** (More, right-click, Enter on the focused message, Shift+F10): Add a reaction, Reply, Reply in thread, Edit, Pin or Unpin, Save, Copy text, View profile, Delete, Retry sending. | A | No menu or context menu in `features/messaging/src`. v1: `lib.rs` `open_actions()` 894-971 | A8 | M | client |
| G08 | **No keys on the focused message**: Enter (menu), R, T, E, +, P, Delete, → into the row's controls, Esc back to the composer. | A | No `on_action` or `key_context` in `features/messaging/src`. v1: `lib.rs` `shortcuts()` 196-240, `messages()` 1576-1606 | A9, F-S4 (1) | M | client |
| G09 | **Attachments aren't shown in messages**: no image grid, no file cards. The client drops `Message.attachments`. Needs protocol, core, store and view work before any UI. | A | `client/protocol/src/wire/messaging/messages.rs:177`; `client/core/src/backend/message.rs:65-96`; `client/view/src/channel/build.rs:125,173` (`attachments: Vec::new()`). Kit media cache and decoder are ready (`client/ui-kit/src/media/`). v1: `row.rs` `attachments()` 580-675 | A10, F-S4 (2), OWNER4 | L | client |
| G10 | **Files can't be downloaded or opened**, and an image's bytes are never loaded to show it. | A | Nothing in `features/`; engine `MediaIntent::ShowFiles` and `DownloadFailed` at `client/engine/src/media.rs:72-78`; server `media.authorize_downloads` and `/v1/media/files/{id}` | A11, OWNER4 | M | client |
| G11 | **No image previews made on the sender's device** (the 11.2 decision). The upload tile shows no image, and recipients get no preview or blurhash, so every image means a full download. | A | `features/composer/src/files.rs:63` (`preview: None`); engine `MadePreview`, `begin_preview` ready | A17, F-S5 (3), OWNER4 | M | client |
| G12 | **The composer stretches full width while the message list stays in a centred column.** The typing line also starts at the pane's edge. docs/04 contradicts itself here (§5.1 and §9.6 cap the list, §9.3 Composer says "from the pane's sides"). Fix: one kit helper for the reading column, used by the list row, the thread root, the typing line and the composer slot; drop the frame's side padding there. | A | `apps/kizuna-desktop/src/shell/row.rs:54-86`; `client/ui-kit/src/composer/frame.rs:127-136`; `client/ui-kit/src/virtual_list/row.rs:56-60,70-78`; `client/ui-kit/src/message/typing.rs:67`. The kit's own gallery specimen already caps it (`client/ui-kit/src/composer/preview.rs:209-210`) | A1, OWNER7 | S | client; OWNER signs the docs/04 §9.3 wording |
| G13 | **A thread's root is missing** when the thread was found only by the notification lookup (`thread_of` reads `threads().get`, not `engine.thread()`), and there is no fetch of one message. | A | `apps/kizuna-desktop/src/shell/main_pane.rs:468-488`; `client/engine/src/reads.rs:175` `thread()` | A25, C16, F-S9 (4), F-S9 (11), OWNER2 | S | client |
| G14 | **A thread's subtitle says "0 replies"** when it was opened from neither the channel nor the inbox. | A | `features/threads/src`; thread head has the count | A26, C47, F-S9 (7), OWNER2 | S | client |
| G15 | **A thread's root is pinned above the replies**; the sample scrolls it with them. | A | `features/messaging/src/thread.rs:115-140`. v1: `threads.rs` | A54, C47, F-S9 (4), OWNER2 | S | client |
| G16 | **Closing the right panel swaps its content to "Details" at once**, then fades that out. A thread, member list, profile, pins or new post all flash Details, and the thread's composer is closed while still on screen. | C | `apps/kizuna-desktop/src/shell/actions.rs:74-78` → `people.rs:221-231` → `right_panel.rs:53-57`. v1 kept the content (`toggle_right_panel`) | C1, OWNER6 | S | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G17 | **The right panel's open and close read as a jump plus a blank gap.** The divider appears and vanishes at the first frame (two re-wraps on close); the surface has the shell's own fill, so its width change can't be seen; on close the content fades, an empty column waits about 0.3 s, then the main pane snaps wide. | C | `apps/kizuna-desktop/src/shell/row.rs:87-102`; `client/ui-kit/src/shell/pane.rs:149-177`; `client/ui-kit/src/shell/motion.rs:148-161`; `apps/kizuna-desktop/src/shell/mod.rs:419` | C2, OWNER6 | M | client; OWNER for the docs/04 §7.3 row 2 wording Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G18 | **Pane motion redraws all the pane's content every frame.** The content's origin and clip move each frame and GPUI keys its view cache on them, so the thread list, its composer and the member list re-render about 25 times per open. The sidebar's collapse does the same to the channel list. Likely stutter. | C | `client/ui-kit/src/shell/pane.rs:129-147,161-167`; GPUI `view.rs:545-548` | C3, OWNER6 | M | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G19 | **Pane motion sometimes snaps with no animation.** Only one Region animation may run at once, shared with the sidebar, the connection banner and first-load fades; when the slot is taken the spring jumps to its end. | C | `client/ui-kit/src/tokens/generated/budget.rs:51-54`; `vendored/motion/spring.rs:143-150`; `status/frame.rs:197` | C6, OWNER6 | S | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G20 | **Resizing across the 900-px breakpoint with the panel open replays the fade** (content when docked, scrim when overlaid). §7.3 row 16 says a size-class change happens at once. | C | `client/ui-kit/src/shell/motion.rs:144-147` | C27, OWNER6 | S | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G21 | **Channel and DM rows show no unread weight, mention badge or muted mark** in the sidebar (§9.5 "Channel row states"). The read state is already in the store; the switcher and DM list use it. | C | `apps/kizuna-desktop/src/shell/sidebar.rs:16`; `client/view/src/channel_list/mod.rs:20-21`; `client/store/src/read_state_store.rs:260,270` | C4, F-S2 (1) | M | client Fixed in batch4 (5f916d15) |
| G22 | **Workspace tiles in the rail show no unread pill or mention badge**; only the DM tile counts. The tile's edge is also drawn over the badge. | C | `apps/kizuna-desktop/src/shell/rail.rs:13,186-192`; v1 a11y baseline `tests/a11y/screens/shell.rail.txt` | C5, F-S2 (1), F-K25 (1) | M | client Fixed in batch4 (5f916d15) |
| G23 | **Text fields in setting rows overflow and crush their label** (most likely the reported settings glitch). Overview's Name and Description and the role editor's Role name use `setting_row(..).field(..)` without `.columns()`; the editor reports the viewport width as its max-content width, so the field becomes window-wide and the label shrinks to nothing. Needs one look in the running app to confirm. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/overview.rs:239-247`; `features/admin/src/pages/roles_editor.rs:181-183`; `client/ui-kit/src/form/setting_row.rs:177-194`; `client/ui-kit/src/text_editor/element.rs:98-108` | B1, OWNER5 | S | client |
| G24 | **Members: choosing someone seems to do nothing.** Roles, Time out, Kick and Ban are drawn under the whole list, which grows with every Load more; the title and search scroll away. The sample had a sticky title and search, a list filling the height and an action bar pinned at the bottom naming the chosen member. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/members.rs:372-388`. v1: `features/admin/src/members.rs:447-591` | B3, OWNER5 | M | client |
| G25 | **Profile is "Coming soon", and Settings opens on it.** Display name, picture, pronouns, title and time zone can't be changed anywhere. The DND schedule falls back to the profile's time zone, which can't be set. | B | `features/settings/src/pages/plain.rs:82-88`; `apps/kizuna-desktop/src/shell/settings.rs:77`; engine `IdentityIntent::UpdateProfile` (`client/engine/src/identity.rs:20`). v1: `features/settings/src/profile.rs` | B2, F-S17 (1a) | M | client |
| G26 | **Rules screening has no newcomer step.** Once an admin turns screening on, new members can't post (the server answers `AGREE_FIRST`) and nothing ever sends `AgreeToRules`. S18 handed it to S19, and S19 didn't carry it. | B | `features/admin/src/pages/screening.rs` (admin side only); `client/engine/src/access/mod.rs:130` has no UI caller | B4, F-S18 (3a) | M | client |
| G27 | **Personal invites never reach the invitee.** The sender's side works; the invitee gets `invite_received` but no Inbox row, list, Accept or Decline exists, and `AlertKind` has no invite kind. | B | `features/workspaces/src/invite_people.rs` (send only); `contracts/catalog.toml:883-899` (`fetch_my_invites`, `decline_invite`, `accept_invite`). v1: `features/onboarding/src/mock_invites.rs` | B5 | M | client |
| G28 | **Members and Discover search flicker.** Every keystroke restarts the pages, so the list becomes a skeleton and back. No debounce; old results aren't kept. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/members.rs:160-180,258-259`; `client/view/src/admin/members.rs:277-281`; `client/view/src/admin/discover.rs:235` | B6, F-S18 (5), OWNER5 | S | client |
| G29 | **The admin side navigation doesn't scroll.** 13 pages, 4 group labels, Back and the title in a column with no scroll: in a short window Compliance and Apps are cut off. Settings' navigation has the same build. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/nav.rs:155-171`; `features/settings/src/nav.rs:125-139` | B7, OWNER5 | S | client |
| G30 | **Narrow windows break both settings screens.** The navigation stays at full sidebar width at every size, leaving the page a sliver under 700 px; setting rows choose their layout from the window's size class, not the pane's. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/screen.rs:150-155`; `features/settings/src/nav.rs:131`; `client/ui-kit/src/form/setting_row.rs:128` | B17, F-S17 (3), OWNER5 | M | client |
| G31 | **Errors from admin actions show only at the page's top**, out of view for a failed role tick, slow mode or Unmute lower on the page. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/mod.rs:157-162`; used at `members.rs:383` and others | B19, OWNER5 | S | client |
| G32 | **Invites page:** the table sits in a fixed-height box (1–2 invites leave a large empty frame, many scroll inside it); no "Create invite" (expiry, max uses), no "Copy link", and the empty state offers no action. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/invites.rs:263-271`. v1: `features/admin/src/invites.rs` | B23, OWNER5 | M | client |
| G33 | **The permission matrix and data tables don't scroll sideways.** With many roles the column names collapse to "Mo…"; permission names are cut at the label column. The kit has no horizontal scrollbar for tables. **Fixed in batch5a (the "Batch 5a" commit).** | B | `client/ui-kit/src/table/matrix/render.rs:43-50,111-113`. v1: `features/admin/src/roles.rs:471-560` | B24, F-K21 (1), OWNER5 | M | client |
| G34 | **"Coming soon" lines don't wrap** and run past the panel in a narrow pane. **Fixed in batch5a (the "Batch 5a" commit) for every page but Overview, which is writer 5b's.** | B | `features/admin/src/pages/soon.rs:35-40`; `overview.rs:280-287`; `features/settings/src/pages/plain.rs:82-88` | B26, OWNER5 | S | client |
| G35 | **Admin pages jump between loading and loaded**: Overview tiles show "—" then numbers, the chart skeleton changes height, the member skeleton (6 rows) becomes N rows. **Fixed in batch5a (the "Batch 5a" commit) for every page but Overview, which is writer 5b's.** | B | `features/admin/src/pages/overview.rs:168-189`; `members.rs:258-259` | B46, OWNER5 | S | client |

## P1

| ID | Gap | Area | Evidence | Sources | Size | Needs |
|---|---|---|---|---|---|---|
| G36 | Pin or unpin from the message (menu, P key) and the "Pinned" mark on continuations. Only the pins panel can unpin today. | A | `features/channels/src/pins.rs:90`; v1 `lib.rs` 777, 929 | A12, F-S14 (1) | S | client |
| G37 | Save a message for later, and its saved mark after the time. | A | `client/ui-kit/src/message/name_line.rs:46,188` (pin mark only) | A13, F-S3 (2), F-S14 (1) | S | client |
| G38 | Who reacted: chip tooltip and accessible description. Nothing sends `FetchReactors`. | A | no `FetchReactors` in `features/` | A14, F-K16 | S | client |
| G39 | Message avatars show initials only, not profile pictures or chosen colours (the view already carries them). | A | `features/messaging/src/rows/cache.rs:290-293`; `client/view/src/channel/rows.rs:121-138` | A15, F-S4 (3) | S | client |
| G40 | Spoilers can never be revealed. | A | `client/ui-kit/src/message/body.rs:294-297` | A16, F-S4 (4) | S | client |
| G41 | Drop files onto the composer or list; paste images and files. | A | `features/composer/src/files.rs` (picker only) | A18, F-S5 (3) | M | client |
| G42 | @ mentions list only people the client knows: not the workspace's members, nor the DM's or thread's people; no @here, @channel or roles. | A | `client/view/src/composer/mentions.rs:49` | A19, F-S5 (2), F-S5 (6) | M | client |
| G43 | No `:` emoji autocomplete in the composer. | A | `features/composer/src/lib.rs:28-31` | A20, F-S5 (1) | M | client |
| G44 | Animated GIF and WebP show their first frame only. | A | `client/ui-kit/src/media/decode.rs:5` | A21, F-K22 (1) | M | client (after G09) |
| G45 | Pins panel rows don't jump to the message. | A | `features/channels/src/pins.rs:112-139` | A22 | S | client |
| G46 | A channel's Files panel is "coming soon" (details "Files" disabled). Store and engine are ready. | A | `client/view/src/channels/words.rs:62`; `features/channels/src/details.rs:340-341`; `client/store/src/channel_files.rs` | A23, C7, F-S14 (1) | M | client |
| G47 | An empty DM shows the channel's empty state (hash glyph, channel words). | A | `features/messaging/src/screen.rs:351-352` | A24, F-S8 (3) | S | client |
| G48 | "Jump to first unread" pages older one page at a time instead of loading around the divider. The engine sends no `AroundSeq`. | A | `features/messaging/src/frame.rs:10-11` | A27, F-S3 (1), F-S4 (5) | M | client (engine); **Engine part fixed in batch10 (commit "Batch 10: engine, data safety and platform"): `Intent::JumpToFirstUnread` loads the page around the first unread (`Page::AroundSeq`). The pill's call in `features/messaging/src/frame.rs` lands with the batch 1 merge.** |
| G49 | A continuation shows no "(edited)" or pin mark. | A | `features/messaging/src/rows/message.rs:140` | A28, F-S4 (8) | S | client |
| G50 | Opening a notification: Reply doesn't focus a composer, and nothing jumps to the message. | A | `apps/kizuna-desktop/src/shell/actions.rs:328-340`; `features/inbox/src/lib.rs:26` | A29, C21, F-S10 (3) | M | client |
| G51 | Row motion (arrivals, sent tint, reactions, pills) redraws the whole main column and every visible row each frame (about 11 rows a frame). | A | `apps/kizuna-desktop/tests/channel_motion.rs:7,77,148` | A36, C25, F-S6 (1) | L | OWNER Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G52 | The bench has no composer typing or 100k-history phase, and the list bench has no replies, reactions or code. The main screen has no performance guard. | A | `apps/kizuna-desktop/benches/app_frames/floor.rs:12`; `client/ui-gallery/benches/virtual_list/main.rs:30-33` | A53, F-T5 (1), F-S4 (12) | M | client; **Partly fixed in batch10 (commit "Batch 10: engine, data safety and platform"): typing (200 keys into the composer) and history (100,000 messages, 600 wheel steps) phases with their floors; the list bench rows carry replies, code and reactions; review fixes (commit "Batch 10: review fixes"): typing bounds per region (rail, sidebar, right panel 0; header, banner 1), the stale check split into "settles a frame late" and "stale cache"; re-check fixes (commit "Batch 10: re-check fixes"): cached draws until two in a row match (at most 5, the count reported), then one full redraw compared. Open: the history phase failed its stale check (one run, 2026-12-21); not yet rerun or explained** |
| G53 | Muted channels aren't drawn muted, and the channel row menu's "Notifications" is disabled though the header's level menu works. | C | `features/channels/src/row_menu.rs:95-96` | C8, F-S10 (6), F-S14 (1) | S | client Fixed in batch4 (5f916d15) |
| G54 | Channel header Members button is icon only: no three faces and no count. | C | `apps/kizuna-desktop/src/shell/header.rs:166-171` | C9, F-S2 (13) | S | client Fixed in batch4 (5f916d15, review fixes): the faces are the workspace's first three members, so they show only on a Community's public channels; private channels and Team channels keep the icon and count until G160's per-channel members exist |
| G55 | No account avatar at the foot of the rail when the sidebar is collapsed, so presence and status can't be reached. | C | `apps/kizuna-desktop/src/shell/rail.rs` | C10, F-S11 (4) | S | client Fixed in batch4 (5f916d15) |
| G56 | The Threads shortcut shows no unread count or weight. | C | `apps/kizuna-desktop/src/shell/sidebar_rows.rs:32-47`; `client/store/src/thread_store.rs:60` | C11, F-S9 (8) | S | client Fixed in batch4 (5f916d15) |
| G57 | Search filters: From, In and Date chips only insert words (no pickers); no Has link or Has image; "Mentions me" and "More filters" disabled. | C | `features/search/src/search_view.rs:317-348` | C12, F-S15 (1) | M | client; server for "Mentions me" |
| G58 | No recent searches in the overlay; the switcher's recents aren't kept across runs. | C | `features/search/src/search_view.rs`; `features/search/src/lib.rs:30` | C13, F-S15 (2) | M | client |
| G59 | ↑/↓ in the quick switcher and search results don't scroll the current row into view. | C | `features/search/src/switcher_view.rs` | C14, F-S15 (4) | S | client |
| G60 | Member list "Find a member" restarts the list on every keystroke (no debounce). | C | `features/people/src/members.rs:342` | C15, F-S11 (10) | S | client |
| G61 | Forum: editing a post (title, tags) and pinning aren't built. | C | `features/forum/src/lib.rs:18-20`; engine `UpdateForumPost` at `client/engine/src/conversation.rs:108` | C17, F-S16 (2) | M | client |
| G62 | Forum grid: ↑/↓ step one card, not one row. | C | `features/forum/src/grid.rs:194` | C18, F-S16 (6) | M | client |
| G63 | The inbox shows only its first 200 rows; older pages never load. | C | `features/inbox/src/screen.rs:77`; `sync.rs:52-60` | C19, F-S10 (4) | M | client |
| G64 | Timed mutes don't redraw the bell when they end; unmuting from the level menu leaves a timed mute. | C | `features/inbox/src/level.rs` | C20, F-S10 (8), F-S10 (9) | S | client |
| G65 | Your presence choice isn't sent again when a connection opens; after 24 h away the picker shows DND or Away while the server dropped it. | C | `client/store/src/presences.rs:168-171`; `client/engine/src/events.rs:256` | C22, F-S11 (3) | S | client (engine); **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): the presence choice is kept and sent again on each new connection; review fixes (commit "Batch 10: review fixes"): a choice made on another device (heard as your own presence) is the one sent again; re-check fixes (commit "Batch 10: re-check fixes"): the Welcome says whether the server still holds your presence (`presence_kept`, kept a day with nothing open, online included), and the choice goes again only when it doesn't, so a phone's choice made while this device slept stands** |
| G66 | People can't be added to a private channel ("Add people" disabled); a private channel starts with only its maker. | C | `features/channels/src/details.rs:232-233` | C23, F-S14 (1), F-S14 (7) | M | client; OWNER (shared people picker) |
| G67 | Announcements ("You're @ada.", "Joined …", join failures) go to `Session::announce`, which no live region reads. | B | only tests read `Session::announcement()` (`tests/onboarding.rs:75`) | B20, C24, F-S2 (6), F-S19 (2) | M | client |
| G68 | Transfer ownership is "Coming soon" though the server built it; owners can't leave any workspace they own. | B | `features/admin/src/pages/overview.rs:229-232`; engine `DirectoryIntent::TransferOwnership` | B8, F-S18 (3a) | M | client |
| G69 | Icon colour is a disabled select labelled "coming soon"; the wire carries it since 4.6. | B | `features/admin/src/pages/overview.rs:222-228,255-258` | B9, F-S18 (3a) | M | client |
| G70 | No workspace picture upload (`WorkspaceChange.icon` is ready). | B | `features/admin/src/pages/overview.rs:233-266` | B10 | M | client |
| G71 | A community's owner settings (public or private, Discover category, language) have no UI, so Discover's filters match nothing made from the app. | B | `client/core/src/backend/directory.rs:71-76` (no caller) | B11 | M | client |
| G72 | Overview's Save gives no feedback, stays enabled with nothing changed, and an empty name isn't checked in place. | B | `features/admin/src/pages/overview.rs:126-145,265`; `client/view/src/admin/words.rs:54` | B12 | S | client |
| G73 | First run's "Discover communities" card is still disabled "Coming soon", though Discover is live. | B | `client/view/src/onboarding/first_run.rs:8,58-59` | B13, F-S19 (1) | S | client |
| G74 | The workspace menu's "Notification settings" is disabled though the dialog exists. | B | `client/view/src/workspaces/menu.rs:44-46` | B14, F-S12 (1), F-S18 (2), F-S10 (6) | S | client Fixed in batch4 (5f916d15) |
| G75 | Member rows are bare: no avatar, @username, coloured role chips or "Timed out"/"Banned" badge; docs/04 §9.4 says a Table. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/members.rs:246-253`. v1: `members.rs:369-444` | B15 | M | client |
| G76 | Roles: hierarchy and editor are stacked, not side by side; no drag or keys to reorder, only Move up/down buttons. **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/roles.rs:395-401`. v1: `roles.rs:600-640` | B16 | M | client |
| G77 | No email digest setting (the engine keeps `EmailDigest`). | B | `features/inbox/src/settings.rs:116-133` | B18 | S | client |
| G78 | Invite links opened from a browser or mail don't reach the app: no deep-link handling. | B | no `on_open_urls` or URL scheme in `apps/kizuna-desktop` or `xtask` | B21, F-S19 (4) | M | client; OWNER (scheme, domain) |
| G79 | The rail's "Join with an invite" joins blind, with no preview (S19's `JoinScreen` could be reused). | B | `features/workspaces/src/new_workspace.rs` | B22, F-S12 (3), F-S19 (3) | S | client |
| G80 | The main view gives way to first run and loses what you were typing. | B | F-S19 (10) | F-S19 (10) | S | client |
| G81 | Check on a release build that macOS shows no Local Network prompt for the network probe. | X | `client/host-native/src/network.rs:68` | F-O2 (4), F-S1 (6) | S | OWNER (one manual run) |
| G82 | `aria-haspopup` on menu buttons is possible now (the kit already sets it elsewhere); the comment saying otherwise is stale. | X | `client/ui-kit/src/press/mod.rs:85`; `text_editor/menus/toolbar.rs:114` | F-T2 (4) | S | client; **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): `Popup::mark` sets `aria-haspopup` (menu, listbox, dialog) on every press control that opens one** |
| G83 | Windows release builds open a console window. | X | `apps/kizuna-desktop/src/main.rs:1-3` | F-S1 (9) | S | client; **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): `windows_subsystem = "windows"` on release builds** |
| G84 | A missing keychain entry wipes the local database and drops unsent messages silently. | X | `client/host-native/src/local_db/keys.rs:163` → `mod.rs:164-179` | F-O5 (8) | S | client; **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): the keychain is asked again; a database that can never be read is kept, and a warning banner offers Start fresh; review fixes (commit "Batch 10: review fixes"): Start fresh asks first (alert dialog), a signed-out launch keeps such a database too, and the banner says the same whatever the reason** |
| G85 | Snapshot encoding and the database write (up to about 2 MB) run on the UI thread every 5 s and at quit or sleep. | X | `client/session/src/local.rs:291` | F-O5 (10) | M | client; **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): snapshots are copied on the UI thread, then encoded and written on the local database's own writer thread; quit and sleep wait for it; review fixes (commit "Batch 10: review fixes"): a send is written ahead of snapshots still queued, a failed or panicking write stops every later write and comes back at the next call** |
| G86 | A notification in an unfollowed thread opens the default channel: the contract can't look up one thread. | X | `client/store/src/thread_lookup.rs:5-8` | F-S10 (13), C43 | M | server; OWNER |

## P2

Area rows only. The engine, platform and server items at P2 are in the next section.

| ID | Gap | Area | Evidence | Sources | Size | Needs |
|---|---|---|---|---|---|---|
| G87 | Composer `plus` disabled, so no scheduling from the composer. | A | `features/composer/src/render.rs:104-107` | A30, F-S5 (1), F-S14 (1) | M | client |
| G88 | Code blocks: no syntax highlighting, no visible horizontal scrollbar. | A | `client/ui-kit/src/message/code.rs:13,121` | A31, F-S4 (7) | M | OWNER (highlighter dependency) |
| G89 | Hovering a mention doesn't fill it. | A | F-S4 (6) | A32, F-S4 (6) | S | client |
| G90 | Names aren't coloured by person. | A | F-S4 (3) | A33, F-S4 (3) | S | client |
| G91 | Times use the device's time zone, not the profile's. | A | F-S4 (9) | A34, F-S4 (9) | S | client |
| G92 | A message deleted on screen just vanishes; §7.3 row 35 says fade, then close the gap. | A | `features/messaging/src/rows/motion.rs` | A35 | S | client |
| G93 | The composer's emoji picker anchors to the frame, not the smile button. | A | `features/composer/src/files.rs:84-89` | A37, F-S5 (1) | S | client |
| G94 | The composer's height cap is measured against the window, not the pane. | A | F-S5 (11) | A38, F-S5 (11) | S | client |
| G95 | Focus is lost when the composer hides; F6 into a read-only composer leaves it at once. | A | F-S5 (8) | A39, F-S5 (8) | S | client |
| G96 | ↑ skips your messages still in the outbox. | A | `client/view/src/composer/build.rs:142-151` | A40, F-S5 (9) | S | client |
| G97 | Drafts: the reply target isn't kept; unsynced drafts are lost on quit; a draft over the size limit isn't kept. | A | `client/view/src/composer/draft.rs:12` | A41, F-S5 (4) | S | client |
| G98 | Slow mode isn't in the field's accessible description. | A | `features/composer/src/view.rs:78` | A42, F-S5 (10) | S | client |
| G99 | An edit can't empty the words of a message with files; messages mentioning a role, @here, @channel or an unknown channel can't be edited, with no reason shown. | A | F-S5 (2), F-S5 (3) | A43 | M | client |
| G100 | No edit history view; scheduled, held and earlier versions are plain text, not formatted. | A | `client/core/src/backend/messaging/keeping.rs:114`, `moderation.rs:32`, `changes.rs:36` | A44, F-C31 (2), F-S5 (7) | M | client |
| G101 | Link cards have no image or site icon, and the author can't remove one. | A | `client/core/src/backend/messaging/mod.rs:168-174` | A45 | M | server |
| G102 | A link split across differently marked runs isn't linked. | A | F-C31 (4) | A46, F-C31 (4) | S | client |
| G103 | Video and audio attachments: poster frame, duration, playback. | A | none | A47 | L | server (range requests wait for a player) |
| G104 | Message list accessibility: day divider heard twice; positions count dividers; ↑↓ with a chip focused; add-reaction chip doesn't say "expanded"; a continuation's author has no name to press or Tab to; list label doesn't follow a rename. | A | F-S4 (10), F-S4 (13), F-S11 (4) | A49, F-S4 (10), F-S4 (13), F-S11 (4) | S | client |
| G105 | New-message announcements: throttle words not in docs/04; the live region is inserted already holding words. | A | F-S4 (14) | A50, F-S4 (14) | S | client |
| G106 | Per-frame rebuilds of marked runs, labels and tooltips; the row estimate starts at 0. | A | `features/messaging/src/frame.rs:52-54` | A51, F-S4 (15) | M | client |
| G107 | No follow or unfollow control for a thread. | A | `features/threads/src/lib.rs:19` | A55, F-S9 (3) | S | client |
| G108 | Threads inbox: summary and Mark all read sit in a bar, not the header; Mark all read covers loaded pages only; no more than 200 cards load. | A | F-S9 (5), F-S9 (6) | A56, F-S9 (5), F-S9 (6) | M | client |
| G109 | Search: a jump isn't centred; a thread-reply hit opens the thread but doesn't show the reply; NotFound is taken as an unloaded DM. | A | `features/search/src/host.rs:333` | A57, C38, F-S15 (3), F-S15 (8) | M | client; contract can't tell NotFound cases apart |
| G110 | DMs: list rows show no time; muted DMs count and draw like others; a DM left elsewhere stays open; found DMs go stale; search has no debounce; picker Enter shows no busy state; All-DMs selection follows the engine, not navigation. | A | `features/dms/src/lib.rs:22` | A58, F-S8 (1), F-S8 (2), F-S8 (5), F-S8 (6), F-S8 (7), F-S8 (10), F-S8 (12) | M | client |
| G111 | DMs: the DM half of the presence watch isn't kept; DND and status expiry aren't redrawn (no clock tick). | A | F-S8 (8), F-S8 (9) | F-S8 (8), F-S8 (9) | S | client |
| G112 | A late send answer skips the slow-mode countdown. | A | `client/engine/src/events.rs:98-100` | A59, F-O7 (2) | S | client; **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): a late answer to a send that landed by its own copy still starts the countdown** |
| G113 | No status says the outbox is in memory only. | A | F-O4 (3) | A60, F-O4 (3) | S | client |
| G114 | Composer tests missing: inline refusal, slow-mode countdown, files-only send, Esc leaving reply. | A | F-S5 (12) | A61, F-S5 (12) | S | client |
| G115 | Motion tests on drawn rows; no test or shot presses a thread summary. | A | `features/messaging/src/rows/tests.rs` | F-S6 (7), F-S9 (9) | S | client |
| G116 | Forward, Copy link to message, Mark unread. Not in v1 or docs/04. | A | none | A62 | L | server; OWNER |
| G117 | The typing line's motion is defined but never used. | A | `client/ui-kit/src/motion/choreography.rs` | C52 | S | client |
| G118 | Overview's description is a single-line field (v1: multi-line). | B | `features/admin/src/pages/overview.rs:82` | B27 | S | client |
| G119 | Audit log Export is "coming soon", but the catalog makes the CSV export client-side. | B | `features/admin/src/pages/audit.rs:159-172` | B28, F-S18 (3b) | M | client |
| G120 | Discover is thin: plain rows, no community tile or colour, admin's hidden list not shown, exact-tag language filter, preview in place not in a dialog. | B | `features/admin/src/discover.rs:315-345` | B29, F-S18 (4) | M | client |
| G121 | Channel access: list and editor stacked (v1 side by side); in a Team, private channels the admin isn't in may be missing from the select. | B | `features/admin/src/pages/channel_access.rs:381-430`; `client/view/src/admin/channel_access.rs:151` | B30 | M | client |
| G122 | Channel details don't link to Channel access. | B | F-S18 (1) | B31, F-S18 (1) | S | client |
| G123 | Held messages are approved or rejected without a reason; Kick and Ban refetch the member list (place and selection lost). **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/pages/moderation_parts.rs:179`; `members_ask.rs:83-86` | B32, F-S18 (5), F-S18 (6) | S | client |
| G124 | Admin navigation icons differ from docs/04 §9.4 (Overview, Invites). **Fixed in batch5a (the "Batch 5a" commit).** | B | `features/admin/src/nav.rs:42-57` | B33 | S | client |
| G125 | The rail ignores a workspace's icon colour and picture. | B | `client/view/src/shell/rail.rs:9-11,89-95` | B34 | M | client Partial: the tile keeps its ID's hue (the batch-4 chosen-colour mapping was reverted in review); the chosen colour waits on G39's mapping (owner decision 15: 16 hues per identity) and the picture on batch 1b's file reader |
| G126 | Role colour is "Coming soon": the kit has no swatch picker; colours show nowhere. | B | `features/admin/src/pages/roles_editor.rs:204-206` | B25, F-S18 (3a) | M | OWNER |
| G127 | Accessibility settings: Always show focus rings and Underline links disabled though the contract has both; other open settings questions. | B | `features/settings/src/pages/accessibility.rs:123-145` | B38, F-S17 (7) | S | OWNER |
| G128 | Notifications settings page cut down: no per-channel overrides, no "Preview a notification", rows not in a panel. | B | `features/inbox/src/settings.rs:116-133,145` | B39 | M | client |
| G129 | The keybinding recorder takes one keystroke, not a sequence. | B | `features/settings/src/pages/recorder.rs` | B40, F-S17 (4) | M | client |
| G130 | The data export shows no download progress; ⌘0 isn't synced. | B | `client/view/src/settings/privacy.rs:55` | B41, F-S17 (5), F-S17 (8) | S | client |
| G131 | Invite people search asks the server on every keystroke, ↓ doesn't enter the results, and it says nothing while slow. | B | `features/workspaces/src/invite_people.rs` | B42, F-S12 (5), F-S12 (10) | S | client; OWNER (slow wording) |
| G132 | The quick-switcher key cap on the workspace head isn't drawn. | B | `features/workspaces/src/head.rs` | B43, F-S12 (4) | S | client |
| G133 | First run and join loose ends: no skip without a workspace; signed-out "Not now" duplicates "Sign in"; a refused invite takes two presses; a corner tag can cover a narrow card's title. | B | `features/onboarding/src/first_run.rs:113-118` | B44, F-S19 (6), F-S19 (12) | S | client |
| G134 | Workspaces loose ends: invite link age from `SystemTime`; focus after create or join through the app-wide `Arrived`; `InviteLink.asking` holds one request. | B | `features/workspaces/src/invite.rs:13,47`; `client/view/src/workspaces/invite_link.rs:117` | F-S12 (7), F-S12 (11), F-S12 (12) | S | client |
| G135 | The invite tile's hue comes from the name. | B | F-S19 (11) | F-S19 (11) | S | client |
| G136 | Tests and shots not written for workspaces, settings and onboarding; settings re-check lows; the joins rebase check. | B | F-S12 (9), F-S17 (9), F-S17 (10), F-S19 (8), F-S19 (9) | F-S12 (9), F-S17 (9), F-S17 (10), F-S19 (8), F-S19 (9) | M | client |
| G137 | The licences window waits for a design. | B | `features/settings/src/screen.rs:33` | F-S1 (4) | S | client |
| G138 | Email verification happens in the browser only. | B | F-S19 (7) | F-S19 (7) | S | OWNER (by design unless changed) |
| G139 | Overview's "Activity over time" is coming soon; the server gives messages this week only. | B | `features/admin/src/pages/overview.rs:279-288` | B35, F-S18 (3b) | L | server |
| G140 | Retention, Legal holds, eDiscovery export, Integrations and Agents are coming-soon pages; v1 had full pages. | B | `features/admin/src/pages/soon.rs`; v1 `features/admin/src/{retention,holds,ediscovery,integrations,agents}.rs` | B36, F-S18 (3b) | L | server; OWNER |
| G141 | Privacy → Consents is coming soon (14.7 has no contract). | B | `features/settings/src/pages/privacy.rs:304-311` | B37, F-S17 (1b) | M | server |
| G142 | "Invite by email" is disabled; the server sends no mail invites. | B | `contracts/directory/.../invites.proto:93-97` | B45, F-S12 (2) | M | server |
| G143 | The right panel landmark is named "Details" while it shows Members, Profile or Pins. | C | `apps/kizuna-desktop/src/shell/people.rs:55-61` | C26 | S | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G144 | Compact window: the right panel slides in full width; §5.1 says a full-height sheet. | C | `client/ui-kit/src/shell/arrange.rs:131-139` | C28 | M | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G145 | No title bar band with the centred search trigger. | C | `apps/kizuna-desktop/src/lib.rs:171-173` | C29, F-S2 (5), F-S15 (6) | M | client |
| G146 | The sidebar is the first 200 rows, not virtualized; DMs aren't paged in; no Saved or Browse shortcuts. | C | `apps/kizuna-desktop/src/shell/sidebar.rs:132,200` | C30, F-S2 (3), F-S8 (4), F-S14 (3) | M | client Open after batch4: Saved and Browse shortcuts and DM paging (the next page loads near the list's end) are done; virtualizing the sidebar waits on batch 1a's virtual list (`client/ui-kit/src/virtual_list/{mod.rs, edit.rs, render.rs, row.rs, hold.rs}`) |
| G147 | Channels, sections and rail tiles can't be reordered (drag or keys); personal sections can't collapse; A–Z sort open. | C | `client/view/src/channel_list/groups.rs:2,21` | C31, B34, F-S14 (2), F-S14 (7), F-S12 (6) | L | client; OWNER (A–Z sort) |
| G148 | Shift+F10 row menu can open under the previous row; Saved "Remind" sends a stale item. | C | `features/channels/src/row_menu.rs`; `saved_rows.rs` | C32, C33, F-S14 (8) | S | client Fixed in batch4 (5f916d15) |
| G149 | Channel browser search asks the server on every keystroke and has no length cap. | C | `features/channels/src/browser.rs:99` | C34, F-S14 (4) | S | client |
| G150 | Scheduled message "Send now" disabled. | C | `features/channels/src/saved_rows.rs:199-200` | C35 | S | server (or reschedule to now) |
| G151 | DM details in the right panel are "coming soon". | C | `features/channels/src/details.rs:292` | C36, F-S14 (1) | M | client |
| G152 | The Announcement kind is disabled in Create channel. | C | `features/channels/src/create.rs:202` | C37, F-S14 (1) | S | client; check the server |
| G153 | Forum: no tag management; more than 200 cards never load. | C | `features/forum/src/screen.rs:85` | C39, F-S16 (3), F-S16 (6) | M | client |
| G154 | Forum new post: title and tags lost on close; a failed or held post is stuck; a post opened before its forum loads is headed "Thread"; a push-made channel later listed as a forum keeps its old kind. | C | `features/forum/src/new_post.rs:15,59` | C40, F-S16 (5), F-S16 (10), F-S16 (11) | S | client |
| G155 | Inbox: no in-app preview toast, no "Preview a notification", no dip on arrival, ⌘⇧I not wired. | C | `features/inbox/src/lib.rs:25-27` | C41, F-S10 (2), F-S10 (5), B39 | M | client |
| G156 | DND schedule days are three presets (v1 had seven day toggles); a failed Save is silent. | C | `features/inbox/src/schedule.rs:3-4` | C42, F-S10 (7) | S | client |
| G157 | Alerts from unknown people are titled "Someone". | C | `features/inbox/src/alerts.rs` | C43, F-S10 (11) | S | client |
| G158 | Notification sounds: switch shown off and disabled. | C | `features/inbox/src/settings.rs:91-95,148` | C44, F-S10 (1), B39 | M | OWNER (dependency) |
| G159 | Profile popover menu has only Copy username (no mute, block, report). | C | `features/people/src/card.rs:291-302` | C45, F-S11 (2) | L | server; OWNER |
| G160 | The member list shows the workspace's members even for a private channel; no store, no type-ahead. | C | `client/core/src/backend/directory.rs:124-134` | C46, F-S11 (5) | M | server |
| G161 | Rail: Tab stop doesn't follow the open workspace; loader shows at once with no words; tiles are buttons, not a list. | C | `apps/kizuna-desktop/src/shell/rail.rs:3,263-266` | C48, F-S2 (11), F-S2 (12) | S | client Fixed in batch4 (5f916d15) |
| G162 | Channel header glyph size and tone unchecked; a private forum has no lock. | C | `apps/kizuna-desktop/src/shell/header.rs` | C49, F-S2 (13) | S | client Fixed in batch4 (5f916d15) |
| G163 | Layout sync: a remote "right panel open" opens it without focus; a remote change during a drag can be lost. | C | `apps/kizuna-desktop/src/shell/panes.rs:38-50` | C50, F-S2 (9) | S | client Fixed in batch3 (00418c6b, 1ebe4c1e) |
| G164 | The status bar never says "Resumed" or "Resynced", nor that it shows saved state. | C | F-O1 (1), F-O5 (3) | F-O1 (1), F-O5 (3) | S | client |
| G165 | The main window's size isn't in the spec (GPUI default). | C | `apps/kizuna-desktop/src/lib.rs:32` | F-S1 (2) | S | client |
| G166 | Remaining coming-soon places such as Call. | C | `apps/kizuna-desktop/src/shell/header.rs:158` | F-S2 (4) | L | server |
| G167 | Shell accessibility and tests: heading order; "Inbox" heard twice; overlay focus, live property and "Synced" tests; desktop notification tests; no shot of the forum layout. | C | F-S2 (15), F-S2 (16), F-S10 (14), F-S16 (7) | F-S2 (15), F-S2 (16), F-S10 (14), F-S16 (7) | M | client |
| G168 | People: the profile clock uses the device's zone database; state changed while drawing; the list re-sorts in full; a third clock. | C | `features/people/src/clock.rs:78` | F-S11 (7), F-S11 (12) | S | client |

## X items: engine, platform, server

Items outside the screens. All are P2 except the six P1s already in the P1 table (G81–G86) and four merged into screen rows (F-T5 (1) in G52, F-S6 (1) in G51, F-S11 (3) in G65, F-S19 (4) in G78).

**Engine and client core**

| ID | Item | Fix | Sources | Size | Needs |
|---|---|---|---|---|---|
| X01 | Commands that only set a state (react, pin, save, mark read, prefs, grants, mutes) aren't retried after a drop. | A new set-state kind that may safely go again | F-C21 (1)–(6) | M | OWNER (the rule); **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): `Kind::SetState`: set-state commands go again after a drop; an older one superseded by a newer change to the same state is answered with its failure; review fixes (commit "Batch 10: review fixes"): commands unanswered at a drop go again only if their kind may (the rest are answered "The connection stopped."), marking notifications read is per id (a sweep of all or a channel is not retried), and the server writes nothing for a grant that changes nothing** |
| X02 | `client/core/src/mock.rs` is 1,030 lines. | Split by area into `mock/` modules; then close F-C1 | F-C1 (3) | S | client |
| X03 | One unused workspace dependency. | Delete `objc2-foundation` (Cargo.toml:154); close F-C2 | F-C2 (1) | S | client |
| X04 | The mock backend differs from the server (strangers, rate limits, scheduled sends, search filters, DND schedule, media limits, access on send, audit, export lifecycle). | Fix each when its area next changes; each fix closes a conformance `Gap` | F-C32 (1)–(6) | M | client |
| X05 | Resync: known profiles not refetched after an overflow; some fetches sent twice; handover worst case about 190 MB. | Refetch on-screen profiles; dedupe in-flight fetches; measure and cap by bytes | F-C11 (1)–(3) | S | client |
| X06 | Capability names kept twice. | Shared dependency-free names crate | F-C20 (1) | S | client |
| X07 | `GAP_GRACE` is a guess; held alerts can be released before the resync's read states. | Measure under load; hold alerts until `fetch_read_states` answers | F-O1 (5), F-O1 (6) | S | client |
| X08 | In-run resend after a day reuses an expired key; a held send isn't kept across restart. | Stop resending past the key window; keep held sends as display-only | F-O4 (4), F-O4 (5) | M | client |
| X09 | Not cached across runs: names, presence, read states, policy, thread and forum windows, channel lists; other snapshot loose ends. | Add snapshots; version outbox and snapshots apart; retry `open_local`; drop gone workspaces' windows | F-O5 (1), (2), (5), (7), (7b), (9), (11), F-S14 (5) | L | client |
| X10 | After repeated panics the status says "Offline"; a restart doesn't resume; the panic hook prints to stderr. | "Can't connect" status with Retry; hand the resume token over; log through `log` | F-O6 (1)–(3) | M | OWNER (status words); **Fixed in batch10 (commit "Batch 10: engine, data safety and platform"): "Can't connect" with Retry after repeated panics; a restart resumes with the kept resume ticket; the panic hook and the supervisor log through `log`; review fixes (commit "Batch 10: review fixes"): a restart resumes from one place once (no loop on an event that panics), "Can't connect" is read out politely, and the log is also written to `kizuna.log` in the app's state folder** |
| X11 | The mock keeps the default `send_keyed`. | Override it to reuse the key | F-O7 (1) | S | client |
| X12 | Account wipe has two owners; weak wipe-order test; sign-in loopback serves one connection; `Startup::from_env` untested. | Engine owns the wipe; record call order; one thread per stream; inject settings | F-S1 (3), (10), (11), (12) | S | client |
| X13 | Sample mode keeps no synced preference. | Let the mock store preference changes | F-S17 (2) | S | client |
| X14 | `Limits::hold` not clamped; emoji hover test bypasses GPUI; still check at one size only. | Clamp and fix the doc; simulated hover; more sizes | F-K20 (1)–(3) | S | client |
| X15 | The picture cache counts frames app-wide. | Per window, when multi-window ships | F-K22 (2) | S | client |
| X16 | Kit accessibility: pane preview exposes nothing; splitter value missing; empty field has an empty text run; a disabled control keeps focus. | Name the children; set the value; skip the empty run; give up focus when disabled | F-T2 (1)–(3), F-S18 (9) | S | client |
| X17 | Bench notes: GPUI's per-view timing floor; draw counts include copy-back; clippy with `profiler` not in CI. | Revisit at the next GPUI bump; document; owner runs the clippy (CI is not edited) | F-T5 (2)–(4) | S | OWNER (manual run) |
| X18 | Forum card votes aren't live. | Bump the count on a 👍 reaction push to the post's root | F-S16 (4) | S | client |

**Platform**

| ID | Item | Fix | Sources | Size | Needs |
|---|---|---|---|---|---|
| X19 | Text emoji use OS art, not bundled Noto. | Try COLRv1 Noto at each GPUI bump | F-D6, A52 | M | blocked on GPUI |
| X20 | Reduce motion and increase contrast aren't read from the OS on Windows and Linux. | Win32 and xdg-desktop-portal reads | F-K5, C51 | M | OWNER (`unsafe` or new dependency) |
| X21 | The network watcher probes every 5 s; Windows and Linux untried. | `nw_path_monitor` on macOS; try at V4.6 | F-O2 (1), F-O2 (3) | M | OWNER (`unsafe` or new dependency) |
| X22 | No desktop release size budget. | Add the desktop binary to `just size` | F-S1 (5) | S | client |
| X23 | No Quit on Windows and Linux. | A Quit row in the shell's menu off macOS | F-S1 (8) | S | client |
| X24 | Search highlight can't have rounded corners on text runs. | GPUI limit; keep as a note | F-S15 (5) | S | blocked on GPUI |
| X25 | Shot baselines not accepted. | Owner runs `just shots-accept` | F-K25 (2) | S | OWNER (manual run) |

**Server and contracts**

| ID | Item | Fix | Sources | Size | Needs |
|---|---|---|---|---|---|
| X26 | Create role, create thread, open DM, begin upload and compliance requests aren't keyed. | Key them on the server, then mark them keyed | F-C21 (b) | M | server |
| X27 | Conformance can't force a resync or cut a socket; replay limits aren't in the envelope contract. | Test hooks on the test node; constants in the contract | F-O1 (2)–(4) | M | server |
| X28 | No "Animate emoji" preference field. | Add it to `preferences.proto` and the server, then the switch | F-S6 (4), F-S17 (1b), B38 | S | server |
| X29 | No setting to leave message text out of OS notifications. | Preference field, server, setting; client strips the body | F-S10 (10) | M | server |

**Docs**

| ID | Item | Fix | Sources | Size | Needs |
|---|---|---|---|---|---|
| X30 | Words used on screens aren't in docs/04 yet, and docs/04 lacks the S6 motion rules. | One docs/04 copy pass | F-S6 (5), F-S8 (11), F-S9 (10), F-S10 (12), F-S11 (6), F-S11 (8), F-S11 (11), F-S12 (8), F-S14 (6), F-S15 (7), F-S16 (9), F-S17 (6), F-S18 (7), F-S19 (5) | M | OWNER (sign-off) |

## Stale F-rows

The code shows these are done or out of date; the rows in `docs/CLIENT-WORK.md` should be updated when the work list is next edited.

| Row | What is stale | What the code shows |
|---|---|---|
| F-S4 (1), F-S5 (5), F-S6 (2), F-S9 (2), F-S14 (1) | Point at "the message actions task" | No such task exists in `docs/CLIENT-WORKLIST.md`. Batch 1 below is that task |
| F-S18 (3a) and S19 | Agree-to-rules handed from S18 to S19 | F-S19 doesn't carry it; it is G26 now |
| F-C1 (1), (2), (4), (5), (6) | Oversized files | Done: `live_backend.rs` 434 lines, `backend/` and `message_store/` are folders, session split, hybrid gone. Only (3) is open (X02) |
| F-C2 | Seven unused dependencies | All but `objc2-foundation` are used now (X03) |
| F-S3 (4) | `Outgoing.body` should be a `Body` | Done: `client/store/src/message_store/outbox.rs:51` |
| F-S18 (3) | Transfer ownership and icon colour listed as server work | Contracts exist (`workspaces.proto:167,209`); client only (G68, G69). Workspace picture, community settings and the audit CSV export are client only too (G70, G71, G119) |
| F-S18 (3b) | Audit export listed as needing the server | The catalog makes it the viewer's own CSV (G119) |
| F-T2 (4) | `aria-haspopup` blocked | Unblocked: the kit already sets it (G82); the comment at `press/mod.rs:85` is stale |
| F-S19 (1) | Discover card waits for Discover | Discover is live since S18 (G73) |
| F-O2 (2), F-O5 (4), F-O5 (6), F-T2 (5) | Open | Accepted behaviour or framework notes; close them as notes |

## Owner decisions (answered 2026-12-18)

1. **D1, composer column (G12): both full width.** Remove the message list's 860 cap so the rows, the thread root, the typing line and the composer all span the pane, as in v1. docs/04 §5.1, §9.3 and §9.6 are brought in line.
2. **D2, right panel close (G17): fade and narrow together.** The surface starts narrowing as its content fades, so no blank column is left; docs/04 §7.3 row 2 is updated.
3. **D3, row motion cost (G51): yes.** Make the views above the message list thin and uncached so only the animating row redraws, and change the render-count tests to the new shape.
4. **D4, server work now: the messaging extras only.** Video and audio playback (G103), link-card image and remove (G101), mute, block and report (G159), the member list per channel (G160), "Mentions me" (G57), scheduled "send now" (G150) and the one-thread lookup (G86) get server slices. Compliance pages (G139–G141), invite by email (G142), notification text privacy (X29), animated emoji (X28), calls (G166), integrations and agents (G140) stay coming soon for now.
5. **D5, extra message actions (G116): build all three:** Copy link, Mark unread and Forward (each needs its server and contract part). Pin and Unpin from a message are part of batch 1 (G07); the pins list already exists (S14).
6. **D6, role colour (G126): a kit swatch picker** with a fixed palette tuned per identity, readable in light, dark and high contrast.
7. **D7, accessibility (G127): turn on** Always show focus rings and Underline links.
8. **D8 (G66, G147): one shared people picker** in the kit, used for private channel members, group DMs, invites and roles; an **A–Z sort** option beside the manual order; **drag and keyboard reordering** of channels, sections and rail tiles.
9. **D9, new dependencies:** a small OSI-licensed audio crate for **notification sounds** only. No code highlighter, no Windows and Linux OS-settings crates or `unsafe`, no push network watcher for now.
10. **D10, deep links (G78): both** a `kizuna://` scheme and https links on the server's domain that open the app when installed and a web page otherwise.
11. **D11, retry rule (X01): retry set-state commands** after a reconnect (sending the same state twice changes nothing).
12. **D12, manual runs:** the owner does the Local Network prompt check on a release build (G81) and `just shots-accept` (X25); clippy with `profiler` stays out of CI (X17).
13. **D13 (X10, X30): "Can't connect" with Retry,** and a restart resumes; the docs/04 copy pass is done as part of the batches.
14. **D14:** coming-soon places are turned on as soon as they work end to end, without asking each time (F-S2 (14)); New post stays in the right panel (F-S16 (8)); the macOS menu keeps Sign Out (F-S11 (9)); email verification stays in the browser (G138); the invite search wording while slow follows the kit's usual "Still looking…" line (G131).

### Owner decisions (answered 2026-12-21)

15. **G39, avatar colours: 16 hues, tuned per identity.** The avatar palette widens to 16 hues, each tuned for Matsuri, Washi and Sumi in light, dark and high contrast. A colour the person chose is used; with none chosen, one is picked from the account ID, so a person keeps the same colour everywhere. Built as a follow-up after batches 1a and 1b land, together with avatar pictures.
16. **⌘. after a full close: reopen the last content, as v1 did** (the thread, members, profile or pins that was open), not Details. Details opens only when nothing was open before. Taken by batch 4; done in 5f916d15.
17. **Right panel motion: stay and uncover.** Batch 3's way stays: the panel's content is drawn once in place and revealed as the surface opens, not slid in.
18. **Narrow-window sheet height: 85% of the window** (docs/04 §10). Batch 3 built it full height; batch 4 changes it, and docs/04 §5.1 is brought in line. Done in 5f916d15 (the kit's pane uses `compact-sheet-height-fraction`).

## Fix plan

Ten batches, grouped by code area so writers don't edit the same files. P0 work comes first; each batch also takes the P1 gaps in the same code. P2 gaps are folded in only where the batch already has that file open; the rest wait for a later pass. Sizes are rough.

| # | Batch | Closes | Crates and files | Depends on | Server or owner | Size, writers |
|---|---|---|---|---|---|---|
| 1 | **Message actions and attachments.** Hover toolbar, reply, react (first reaction, quick row, picker), edit, delete with confirm, thread from a message, actions menu with right-click and Shift+F10, keys on the focused message, pin, save, who reacted; attachments mapped end to end, shown (image grid, file cards) and downloaded, previews made on the sender's device. | P0: G01–G11. P1: G36, G37, G38, G39, G44, G49 | Writer 1a (actions): `features/messaging/src/{lib.rs, actions.rs, rows/mod.rs, rows/reactions.rs, rows/cache.rs}`, `client/view/src/channel/parts.rs`, `features/composer/src/send.rs`, `client/ui-kit/src/message/name_line.rs`; kit `toolbar`, `menu`, `clipboard`, dialog. Writer 1b (attachments): `client/protocol/src/wire/messaging/messages.rs`, `client/core/src/backend/message.rs`, `client/store` message store, `client/view/src/channel/{build.rs, rows.rs}`, a new attachments module in `features/messaging/src/rows/`, `client/ui-kit/src/media/`, `features/composer/src/files.rs` | None. 1a and 1b share `features/messaging/src/rows/mod.rs`: agree the row's attachment slot first | Client only | L, 2 writers |
| 2 | **Threads and the reading column.** One kit reading-column helper used by the list row, thread root, typing line and composer; thread root always present, scrolling with the replies, correct reply count; spoilers; empty DM state. | P0: G12, G13, G14, G15. P1: G40, G47. P2: G107, G117 | `client/ui-kit/src/layout` (new helper), `client/ui-kit/src/virtual_list/row.rs`, `client/ui-kit/src/message/{typing.rs, body.rs}`, `client/ui-kit/src/composer/frame.rs`, `features/composer/src/render.rs` (put the composer's column inside `ComposerView::render`, not in `shell/row.rs`, which batch 3 owns), `features/messaging/src/{thread.rs, screen.rs}`, `apps/kizuna-desktop/src/shell/main_pane.rs`, `features/threads` | Rebase over batch 1 on `features/messaging/src/lib.rs` | OWNER-D1 before landing G12 | M, 1 writer |
| 3 | **Pane motion and the right panel.** Keep the panel's content until it has closed; draw the moving edge on the surface and keep the splitter slot while drawing; reveal with a curtain so the content is drawn once; a Region slot of its own for panes; no fade replay across the breakpoint; render-count test. | P0: G16–G20. P1: G51 (if approved). P2: G143, G144, G163 | `client/ui-kit/src/shell/{pane.rs, motion.rs, arrange.rs}`, the motion budget token source (then regenerate `budget.rs`), `apps/kizuna-desktop/src/shell/{actions.rs, people.rs, right_panel.rs, row.rs, panes.rs}`, motion tests | None | OWNER-D2 for the close timing; OWNER-D3 for G51 | M (L with G51), 1 writer |
| 4 | **Sidebar, rail and header marks.** Unread weight, mention badges and muted marks on channel and DM rows; rail pills and badges; Threads count; header faces and count; rail account avatar; Notifications in the row and workspace menus. | P0: G21, G22. P1: G53, G54, G55, G56, G74. P2: G125, G146, G148, G161, G162 | `apps/kizuna-desktop/src/shell/{sidebar.rs, sidebar_rows.rs, rail.rs, header.rs}`, `client/view/src/channel_list/`, `client/view/src/shell/rail.rs`, `client/view/src/workspaces/menu.rs`, `features/channels/src/row_menu.rs`, the kit's rail tile | Touches `apps/kizuna-desktop/src/shell/mod.rs` only for wiring; coordinate with batch 3 | Client only | M–L, 1 writer |
| 5 | **Workspace settings (admin).** Fix the setting-row measure, the members action bar, search debounce (a kit debounce token other batches reuse), scrolling navigation, narrow layouts, errors beside the control, invites page, sideways table scroll, wrapping coming-soon lines, steady loading heights; then Overview's stale coming-soon items and Save feedback, member rows and roles layout. | P0: G23, G24, G28–G35. P1: G68–G72, G75, G76. P2: G118, G119, G123, G124 | Writer 5a (kit and pages): `client/ui-kit/src/form/setting_row.rs`, `client/ui-kit/src/text_editor/element.rs`, `client/ui-kit/src/table/`, kit debounce token, `features/admin/src/{nav.rs, screen.rs, pages/members.rs, pages/roles.rs, pages/roles_editor.rs, pages/invites.rs, pages/soon.rs, pages/mod.rs, pages/moderation_parts.rs}`, `features/settings/src/nav.rs`. Writer 5b (Overview): `features/admin/src/pages/{overview.rs, audit.rs}`, `client/view/src/admin/` | None. 5a lands the debounce token first; batches 6, 8 and 9 reuse it | Client only | L, 2 writers |
| 6 | **Personal settings, invites and onboarding.** Profile page; newcomer rules step; invites received (Inbox row, list, Accept, Decline); Discover card; email digest; announcements in a live region; deep links; join preview; first run keeps your typing. | P0: G25, G26, G27. P1: G67, G73, G77, G78, G79, G80. P2: G129, G130, G131, G133, G134 | `features/settings/src/pages/` (profile, plain), `apps/kizuna-desktop/src/shell/settings.rs`, `features/onboarding/`, `client/view/src/onboarding/`, `features/workspaces/src/{invite_people.rs, new_workspace.rs}`, `features/inbox/src/settings.rs`, the inbox's alert kinds, `apps/kizuna-desktop/src/lib.rs` (URL opening), xtask bundling (URL scheme) | After batch 5a for `features/settings/src/nav.rs` and the debounce token | OWNER-D10 for G78 | L, 2 writers (6a settings and profile, 6b invites, onboarding, deep links) |
| 7 | **Composer.** Drop and paste files; @ mentions from members, DM and thread people, @here, @channel and roles; `:` autocomplete; picker anchor; height cap; focus; ↑ and the outbox; drafts; slow-mode description; edit limits; tests. | P1: G41, G42, G43. P2: G87, G93–G99, G114 | `features/composer/src/`, `client/view/src/composer/`, `client/ui-kit/src/composer/` | After batch 1 (`send.rs`, `files.rs`) and batch 2 (`render.rs`) | Client only | M–L, 1 writer |
| 8 | **Channels, inbox and people panels.** Files panel; pins jump; notification Reply focus and jump to message; inbox paging; timed mutes; add people to a private channel; member search debounce; one-thread lookup; DM details; announcement channels; inbox toast; DND days; "Someone". | P1: G45, G46, G50, G60, G63, G64, G66, G86. P2: G151, G152, G155, G156, G157 | `features/channels/src/{pins.rs, details.rs, create.rs}`, `features/inbox/src/{screen.rs, sync.rs, level.rs, alerts.rs, lib.rs, schedule.rs}`, `features/people/src/members.rs`, `apps/kizuna-desktop/src/shell/actions.rs` (notification open), `client/store/src/thread_lookup.rs` | After batch 3 (`shell/actions.rs`); after batch 5a (debounce) | Server and OWNER-D4 for G86; OWNER-D8 for G66 | L, 2 writers (8a channels and people, 8b inbox) |
| 9 | **Search and forum.** Filter pickers; recent searches; selection scrolled into view; centred jumps and replies shown in their thread; forum post edit and pin; grid arrows by row; tags; paging past 200; new-post loose ends. | P1: G57, G58, G59, G61, G62. P2: G109, G149, G153, G154 | `features/search/src/`, `client/view/src/search/`, `features/forum/src/`, kit grid axis and a scroll-into-view helper | After batch 5a (debounce) | Server for "Mentions me" (OWNER-D4) | M–L, 1 writer |
| 10 | **Engine, data safety and platform.** Load around the first unread; presence re-sent on connect; keychain loss never drops sends silently; snapshot writes off the UI thread; Windows console; `aria-haspopup`; benches for typing and history; late send slow mode. | P1: G48, G52, G65, G82, G83, G84, G85, G81 (owner run). P2: G112 | `client/engine/src/{events.rs, messages paging}`, `client/store/src/presences.rs`, `client/host-native/src/local_db/`, `client/session/src/local.rs`, `apps/kizuna-desktop/src/main.rs`, `client/ui-kit/src/press/mod.rs` and a11y baselines, `apps/kizuna-desktop/benches/app_frames/`, `client/ui-gallery/benches/virtual_list/`; the pill in `features/messaging/src/frame.rs` | Mostly separate crates, so it can start at once; the `frame.rs` part waits for batch 1 | OWNER-D12 for G81 | M–L, 1 writer |

**Order.** Batches 1, 3, 4, 5 and 10 can start together (no shared files beyond the noted wiring). Batch 2 follows batch 1's first landing, batch 6 follows batch 5a, and batches 7, 8 and 9 come after the P0 batches. The P2 rows not named above, and the X items, wait for a later pass.

**Coverage.** Every P0 gap (G01–G35) and every P1 gap (G36–G86) is in exactly one batch.
