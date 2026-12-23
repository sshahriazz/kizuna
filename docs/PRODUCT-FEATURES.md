# Kizuna when complete: every feature, and where each one stands

When complete, Kizuna is one chat app with two flavours: a **Team** workspace shaped like Slack (private, threads, search, compliance) and a **Community** workspace shaped like Discord (public or private, roles, presence, forums, voice later). It has a native desktop app for macOS, Windows and Linux, its own server, and later Flutter apps for phones and the web. This page lists every feature the finished product has, so the owner and every agent work towards the same thing.

**The rule (owner, 2026-12-18).** The v1 sample (git tag `ui-v1`) is the UX spec. Nothing counts as done while a feature the sample shows is left out. "Coming soon" is allowed only where the server really lacks the feature.

**How to read the tables.** Each row is one thing a person can do.
- **In v1 mock?** ✓ means the v1 sample showed it, with the item of [the frozen screen inventory](design/screen-inventory.md) (written `Parent › part`) or the sample file at `ui-v1`. – means the sample didn't show it; the source is named instead (docs/01, ROADMAP, docs/04, an owner decision).
- **Server.** *Built 7.3* is a server slice that is done ([SERVER-WORK.md](SERVER-WORK.md)). *Planned 14.3* is a slice still to do. *Approved (D4)* means the owner approved the server work on 2026-12-18 but no slice number exists yet. *n/a* means no server part is needed.
- **Desktop v2.** ✅ done · 🟡 partial (works, but something the sample or the spec shows is missing or broken) · ❌ missing, though the server is ready · 🔜 coming soon, because the server lacks it · ⏳ a later phase. "Unverified" means nobody has checked it in the running app.
- **What finishes it.** Gap ids (`G…`, `X…`) and fix batches (`b1`–`b10`) are from [the v2 gap audit](design/v2-gap-audit.md); owner decisions `D1`–`D14` are in its "Owner decisions" section. **No plan** means no plan row anywhere covers it; those are collected at the end.

Sources: docs/01 §1, §2.1, §2.2, §6.3–6.5; the screen inventory (151 items, every one cited below); the v1 sample code; `contracts/catalog.toml`; SERVER-WORK.md and ROADMAP.md; the gap audit, `inventory-v2.toml` and CLIENT-WORK.md; docs/04. Main at `eebba31b`.

## At a glance

| Area | Features | ✅ Done | 🟡 Partial | ❌ Missing | 🔜 Coming soon | ⏳ Later |
|---|---|---|---|---|---|---|
| Accounts and sign-in | 10 | 10 | 0 | 0 | 0 | 0 |
| Onboarding and first run | 12 | 6 | 1 | 5 | 0 | 0 |
| Workspaces (Team and Community) | 12 | 5 | 2 | 4 | 1 | 0 |
| Channels | 22 | 11 | 6 | 4 | 1 | 0 |
| Messaging | 73 | 29 | 6 | 29 | 7 | 2 |
| Conversations: DMs, group DMs, threads | 13 | 5 | 3 | 4 | 1 | 0 |
| Awareness: presence, typing, read state | 9 | 5 | 1 | 3 | 0 | 0 |
| People and profiles | 9 | 5 | 1 | 1 | 2 | 0 |
| Search and quick switcher | 9 | 3 | 2 | 3 | 1 | 0 |
| Notifications and inbox | 14 | 3 | 4 | 6 | 1 | 0 |
| Access and roles | 8 | 4 | 3 | 1 | 0 | 0 |
| Moderation | 9 | 6 | 1 | 1 | 1 | 0 |
| Workspace admin and settings | 14 | 4 | 3 | 6 | 1 | 0 |
| Personal settings | 14 | 10 | 3 | 1 | 0 | 0 |
| Files | 3 | 2 | 0 | 1 | 0 | 0 |
| Discover (communities) | 4 | 0 | 2 | 1 | 0 | 1 |
| Offline and resilience | 14 | 8 | 2 | 4 | 0 | 0 |
| Desktop platform | 15 | 6 | 5 | 3 | 0 | 1 |
| Compliance | 8 | 1 | 0 | 0 | 1 | 6 |
| Security and identity policy | 6 | 1 | 0 | 0 | 0 | 5 |
| Integrations | 4 | 0 | 0 | 0 | 0 | 4 |
| AI agents | 8 | 0 | 0 | 0 | 0 | 8 |
| Calls (optional) | 4 | 0 | 0 | 0 | 0 | 4 |
| Ops and scale (server only, no app UI) | 14 | 5 | 1 | 0 | 0 | 8 |
| Later: Flutter mobile and web | 4 | 0 | 0 | 0 | 0 | 4 |
| **Total** | **312** | **129** | **46** | **77** | **17** | **43** |

What stands out:

1. **Almost every ❌ is client work only.** Of the 77 missing features, 76 need nothing new from the server: 48 have their server part built and 28 need none. The one exception is the https page for invite links (D10). Six of the 77 have **no plan** yet.
2. **Messaging carries the weight:** 29 of the 77 missing features, most of them in fix batch 1 (message actions and attachments).
3. **Ops counts the server work itself**, since it has no screen. Compliance, security policy, integrations, agents and calls are later phases on both sides.

## 1. Accounts and sign-in

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Create an account (open sign-up) in the system browser | ✓ Sign in › create an account | Built 3.1 (ZITADEL) | ✅ | – |
| Sign in through the system browser, with the waiting screen | ✓ Sign in; Sign in › opens the identity server in the system browser; waiting | Built 3.1 | ✅ | – |
| See a clear message when sign-in is cancelled or fails, and try again | ✓ Sign in › cancelled and failed states | Built 3.1 | ✅ | – |
| Choose your username once, after the first sign-in | ✓ Sign in › choose your username | Built 3.1 | ✅ | – |
| Verify your email (on the identity server's page) | – (slice 3.2) | Built 3.2 | ✅ | D14: stays in the browser (G138) |
| Passkeys, password and one-time codes (managed in ZITADEL) | – (docs/01 §2.1) | Built 3.1 | ✅ | – |
| Stay signed in across restarts (session in the keychain) | ✓ Launch screen | Built 3.1 | ✅ | – |
| Pick a server, or add another server's address | ✓ Splash / server picker | n/a | ✅ | – |
| Sign out (last row of the presence picker; macOS app menu) | ✓ v1 `apps/kizuna-desktop/src/shell` | Built 3.1 | ✅ | D14 keeps the menu item; Quit on Windows and Linux is X23 |
| Lose access within 10 minutes when deactivated in ZITADEL; a revoked session ends in under a second | – (docs/01 §2.1) | Built 3.3 | ✅ | – |

## 2. Onboarding and first run

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Launch screen: animated mark and what it is loading | ✓ Launch screen › animated mark; Launch screen › what it is loading | n/a | ✅ | – |
| "Taking longer than usual": retry, work offline, details | ✓ Launch screen › taking longer than usual: retry or work offline; Launch screen › details | n/a | ✅ | – |
| "Update required": get the update, or quit | ✓ Update required; Update required › get the update; Update required › quit | Built (Welcome's minimum version) | ✅ | – |
| First run: create or join a workspace | ✓ First-run "create or join workspace" | Built 4.1, 4.2 | ✅ | – |
| First run's "Discover communities" card | – (slice 4.8, S19) | Built 4.8 | ❌ | G73, b6 |
| First run keeps what you were typing; skip it without a workspace | – (F-S19) | n/a | ❌ | G80, G133, b6 |
| Join by invite: preview the workspace, accept | ✓ Join by invite; Join by invite › accept | Built 4.2 | ✅ | – |
| Join by invite without an account: sign in or create one, then join | ✓ Join by invite › sign in or create an account; then join | Built 3.2, 4.2 | ✅ | – |
| Join with an invite from the rail, with a preview first | ✓ Workspace rail › add/join | Built 4.2 | 🟡 | Joins blind today: G79, b6 |
| Invite links from mail or a browser open the app (`kizuna://` and https links) | – (docs/01 §2.1 "invite links") | Approved (D10; the https page needs the server) | ❌ | G78, b6, D10 |
| See personal invites sent to you (Inbox row, list), accept or decline | ✓ v1 `features/onboarding/src/mock_invites.rs` | Built 4.7 | ❌ | G27, b6 |
| Newcomer reads the rules and agrees before posting (rules screening) | – (slice 10.6) | Built 10.6 | ❌ | G26, b6 (P0: once an admin turns screening on, newcomers can't post) |

## 3. Workspaces (Team and Community)

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Create a Team workspace (Slack-style: private, joined channels, #general and #random) | ✓ v1 `features/onboarding/src/create.rs` | Built 4.1, 5.1 | ✅ | – |
| Create a Community workspace (Discord-style: categories, #rules, #announcements) | ✓ v1 `features/onboarding/src/create.rs` | Built 4.1, 5.1 | ✅ | – |
| Switch workspaces on the rail | ✓ Workspace rail; Workspace rail › icons | Built 4.1 | ✅ | – |
| Rail tiles show each workspace's icon colour and picture | ✓ Workspace rail › icons | Built 4.6, 11.5 | ❌ | G125, b4 |
| Reorder the rail by drag or keys, synced across devices | ✓ Workspace rail › drag to reorder | Built 4.4 | ❌ | G147, D8 |
| Workspace menu: invite, create channel, settings, notifications, leave | ✓ Sidebar › workspace header menu | n/a | 🟡 | "Notification settings" disabled (G74), key cap missing (G132): b4 |
| Invite people with a link: copy, expiry, max uses, revoke | ✓ Invite modal | Built 4.2 | ✅ | – |
| Invite people by username (search the server's people) | ✓ Invite modal | Built 4.7 | 🟡 | No debounce, ↓ doesn't enter results: G131 |
| Invite people by email | – (v1 had username only) | Not built | 🔜 | G142; D4 keeps it coming soon |
| Leave a workspace, with a confirmation | ✓ Confirmations | Built 4.5 | ✅ | – |
| Owners hand the workspace to an admin (transfer ownership), then may leave | ✓ v1 `features/admin/src/overview.rs` | Built 4.6 | ✅ | – |
| Community owner sets public or private, Discover category and language | – (slice 4.8) | Built 4.8 | ✅ | – |

## 4. Channels

Voice channels are in §23, Calls.

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Sidebar lists channels in categories that fold | ✓ Sidebar; Sidebar › categories with collapse | Built 5.1 | ✅ | – |
| Private channels show a lock and reach only their people | ✓ Sidebar › channels with unread/muted/private states | Built 5.2 | ✅ | – |
| Create a channel (text, private, forum) | ✓ Create channel / category modal | Built 5.1, 5.2, 9.5 | ✅ | – |
| Create a category | ✓ Create channel / category modal | Built 5.1 | ✅ | – |
| Add people to a private channel (one shared people picker) | ✓ v1 `features/admin/src/channel_access.rs` ("Add people or roles") | Built 5.2 | ❌ | G66, b8, D8 |
| Browse channels and join or leave them (Team) | – (slice 5.2) | Built 5.2 | 🟡 | Search asks the server on every key: G149 |
| Hide a channel (Community) | – (slice 5.2) | Built 5.2 | ✅ | – |
| Rename, change the topic, archive a channel | ✓ v1 `features/overlays/src/confirm.rs` ("Archive channel") | Built 5.3 | ✅ | – |
| Reorder channels and categories by drag or keys; an A–Z sort option | – (ROADMAP 5.3, D8) | Built 5.3 | ❌ | G147, D8 |
| Personal sidebar sections: add, rename, move channels, star | – (slice 5.5) | Built 5.5 | 🟡 | Sections can't fold: G147 |
| Channel header: name and topic | ✓ Channel header; Channel header › name; Channel header › topic | Built 5.1, 5.3 | ✅ | – |
| Channel header: three faces and the member count | ✓ Channel header › members count | Built 5.4 | 🟡 | Icon only: G54, b4 |
| Channel header: pins and details buttons | ✓ Channel header › pins; Channel header › details | Built 5.4, 7.5 | ✅ | – |
| Channel details panel: about, created by, members | ✓ Right panel › channel details | Built 5.4 | 🟡 | No link to Channel access: G122 |
| Announcement channels (only some roles post) | ✓ v1 `features/overlays/src/create_channel.rs` (kind "Announcement") | Planned 10.4 ("Left" in ROADMAP; `CREATABLE_KINDS` has text and forum only) | 🔜 | G152 |
| Forum: a grid of posts | ✓ Forum channel grid; Forum channel grid › posts | Built 9.5 | ✅ | – |
| Forum: filter by tags | ✓ Forum channel grid › tags | Built 9.5 | ✅ | – |
| Forum: sort (latest activity, newest, most replies, most votes) | ✓ Forum channel grid › sort | Built 9.5 | ✅ | – |
| Forum: new post (title, tags) in the right panel | ✓ v1 `features/conversations/src/forum.rs` | Built 9.5 | 🟡 | Loose ends G154; D14 keeps it in the right panel |
| Forum: edit a post, pin a post | ✓ v1 `features/conversations/src/forum.rs` ("Pinned") | Built 9.5 | ❌ | G61, b9 |
| Forum: manage tags | – (slice 9.5) | Built 9.5 | ❌ | G153, b9 |
| Forum: votes update live; more than 200 posts; arrows move by row | ✓ v1 `features/conversations/src/forum.rs` ("Most votes") | Built 9.5 | 🟡 | X18, G153, G62, b9 |

## 5. Messaging

### 5a. Composer and formatting

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Rich-text composer: markdown formats as you type, formatted paste | ✓ Composer; Composer › rich text | Built 6.4 | ✅ | – |
| `/` commands, selection toolbar, ⌘K link, block handle | – (docs/01 §6.5, kit slice 1.5) | n/a | ✅ | The kit editor has them; not re-checked inside the composer (unverified) |
| Enter sends, Shift-Enter adds a line | ✓ Composer | Built 6.1 | ✅ | – |
| Drafts kept per conversation and synced across devices | ✓ v1 `apps/kizuna-desktop/src/shell` | Built 6.4 | 🟡 | Reply target and unsynced drafts lost on quit: G97, b7 |
| Composer and message list share one width (both full width) | ✓ Composer | n/a | ❌ | G12, b2, D1 (owner report) |
| Expanded composer for long messages (⌘⇧E) | – (ROADMAP 6.5) | Built 6.5 (`composer_expanded`) | ❌ | **No plan** |
| Mentions picker: workspace members, DM and thread people, @here, @channel, roles | ✓ Composer › mentions | Built 7.4 | 🟡 | Knows only people already loaded: G42, b7 |
| Emoji button and picker | ✓ Composer › emoji; Emoji picker | n/a | ✅ | Picker anchors to the frame: G93 |
| `:` emoji autocomplete | – (docs/01 §6.5) | n/a | ❌ | G43, b7 |
| Slow-mode countdown | ✓ Composer › slow-mode countdown | Built 10.4 | ✅ | Small fixes G98, G112 |
| "You can't post here" state | ✓ Composer › disabled-by-permission state | Built 10.3 | ✅ | – |
| Offline: messages queue and send when you're back | ✓ Composer › offline queued state | Built 6.7 | ✅ | – |
| Optimistic send: sending, sent, failed with Retry or Discard | ✓ v1 `features/messaging/src/row.rs` | Built 6.3 | ✅ | – |
| Spoilers (written `\|\|text\|\|`), revealed on press | – (docs/01 §6.5) | Built 6.4 | ❌ | Can't be revealed: G40, b2 |

### 5b. The message list

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| History with older pages and smooth scrolling | ✓ Main pane; Message list | Built 6.2 | ✅ | Bench gaps G52, b10 |
| Day dividers | ✓ Message list › day dividers | Built 6.2 | ✅ | – |
| "New messages" divider | ✓ Message list › "New messages" divider | Built 8.3 | ✅ | – |
| Messages grouped by author | ✓ Message list › author grouping | n/a | ✅ | – |
| System messages ("joined", "pinned a message") | ✓ Message list › system messages | Built 4.2, 7.5 | ✅ | – |
| Jump to the present | ✓ Message list › jump-to-present button | Built 6.2 | ✅ | – |
| Jump to the first unread, loading around it | – (ROADMAP 6.2) | Built 6.2 | 🟡 | Pages one page at a time: G48, b10 |
| Avatars show profile pictures and chosen colours | ✓ v1 `features/messaging/src/row.rs` | Built 3.4, 11.5 | ❌ | Initials only: G39, b1 |
| Names coloured by person; times in your profile's time zone | – (F-S4) | n/a | ❌ | G90, G91 |
| Motion: send, arrive, sent tint, without redrawing every row | ✓ v1 `features/messaging/src/row.rs` | n/a | 🟡 | About 11 rows redraw a frame: G51, b3, D3 |
| A deleted message fades, then the gap closes | – (docs/04 §7.3) | n/a | ❌ | G92 |
| Thread summary under a message ("12 replies · last 3m ago") | ✓ Message list › thread summary "12 replies · last 3m ago" | Built 9.3 | ✅ | – |
| Typing indicator ("Mei is typing…") | ✓ Typing indicator | Built 8.2 | ✅ | Its motion is unused: G117 |

### 5c. Message actions: send, edit, delete, reply, react

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Hover toolbar: add a reaction, reply, reply in thread, edit, more | ✓ Message list › hover toolbar: react/reply/thread/more | n/a | ❌ | G01, b1 (owner report) |
| Actions menu (More, right-click, Shift+F10) | ✓ v1 `features/messaging/src/lib.rs` `open_actions()` | n/a | ❌ | G07, b1 |
| Keys on the focused message: Enter, R, T, E, +, P, Delete | ✓ v1 `features/messaging/src/lib.rs` `shortcuts()` | n/a | ❌ | G08, b1 |
| Edit your last message with ↑ | ✓ Composer › edit mode | Built 7.1 | ✅ | – |
| Edit any of your messages (toolbar, menu, E) | ✓ v1 `features/messaging/src/lib.rs` `edit()` | Built 7.1 | ❌ | G04, b1 |
| See "(edited)" on every edited message | ✓ Message list › edited marker | Built 7.1 | 🟡 | Missing on continuations: G49, b1 |
| See a message's edit history | – (docs/01 §2.1 "with history", ROADMAP 7.1) | Built 7.1 | ❌ | G100 (P2, no batch yet) |
| Delete your message, with a confirmation | ✓ v1 `features/messaging/src/lib.rs` `delete()` | Built 7.1 | ❌ | G05, b1 |
| A deleted message leaves a tombstone | ✓ Message list › deleted tombstone | Built 7.1 | ✅ | – |
| Reply to a message (R, toolbar, menu) | ✓ Composer › reply mode | Built 7.2 | ❌ | G02, b1 (owner report) |
| See the quoted message above a reply | ✓ Message list › reply quote | Built 7.2 | ✅ | – |
| Jump from a quote to the original | – (ROADMAP 7.2) | Built 7.2 | 🟡 | Unverified |
| Toggle a reaction on an existing chip | ✓ Message list › reactions bar | Built 7.3 | ✅ | – |
| Add the first reaction: quick row of 8, "More emoji…", + key | ✓ v1 `features/messaging/src/lib.rs` (quick reactions) | Built 7.3 | ❌ | G03, b1 (owner report) |
| See who reacted (tooltip, screen reader) | – (ROADMAP 7.3) | Built 7.3 | ❌ | G38, b1 |
| Copy a message's text; view the author's profile; retry a failed send | ✓ v1 `features/messaging/src/lib.rs` (menu items) | n/a | ❌ | Part of the menu, G07, b1 |
| Copy link to a message | – (owner, D5) | Approved (D5) | 🔜 | G116 |
| Mark a message unread | – (owner, D5) | Approved (D5; `mark_read` only moves forward) | 🔜 | G116 |
| Forward a message | – (owner, D5) | Approved (D5) | 🔜 | G116 |
| Mentions of you are highlighted | ✓ Message list › mentions highlight | Built 7.4 | ✅ | Hover fill G89 |

### 5d. Pins, saved, reminders, scheduled

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Pin or unpin from the message; "Pinned" mark | ✓ v1 `features/messaging/src/lib.rs` ("Pin to channel", "Unpin") | Built 7.5 | ❌ | G36, b1 |
| Pinned messages panel | ✓ Right panel › pins | Built 7.5 | ✅ | – |
| Jump from a pin to its message | ✓ v1 `features/messaging/src/panels.rs` | Built 7.5 | ❌ | G45, b8 |
| Save a message for later, from the message | ✓ v1 `features/messaging/src/lib.rs` ("Save") | Built 7.5 | ❌ | G37, b1 |
| Saved list: reminders (in an hour, tomorrow, none), done and open | ✓ Sidebar › threads/inbox/saved shortcuts | Built 7.5 | ✅ | "Remind" can send a stale item: G148 |
| Schedule a message from the composer (+) | – (ROADMAP 7.5) | Built 7.5 | ❌ | G87, b7 |
| Scheduled list: reschedule, cancel | – (ROADMAP 7.5) | Built 7.5 | ✅ | – |
| Scheduled message: send now | – | Approved (D4) | 🔜 | G150 |

### 5e. Attachments, previews and link cards

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Attach files with + and see upload progress | ✓ Composer › attachments with progress | Built 11.1 | ✅ | – |
| Drop files onto the composer or list; paste images and files | – (docs/01 §6.5) | Built 11.1 | ❌ | G41, b7 |
| Image previews made on your device (thumbnail, BlurHash) | – (slice 11.2 decision) | Built 11.2 | ❌ | G11, b1 |
| See attachments in messages: image grid and file cards | ✓ Message list › attachments grid | Built 11.1 | ❌ | G09, b1 (owner report; the client drops them) |
| Download or open a file | ✓ v1 `features/messaging/src/row.rs` | Built 11.1 | ❌ | G10, b1 |
| Preview a file in the system's previewer (macOS Quick Look: Space or the eye button) | – (owner 2026-12-21) | Built 11.1 | ✅ (macOS only) | Thumbnails on cards: open (`block2` not approved) |
| Animated GIF and WebP play | – | n/a | ❌ | G44, b1 |
| Open an image full size (lightbox) | – (ROADMAP 11.2) | n/a | ❌ | **No plan** |
| Video and audio: poster frame, length, playback | – | Approved (D4) | 🔜 | G103 |
| Link cards under messages (title, description) | ✓ Message list › link unfurl cards | Built 11.3 | ✅ | – |
| Link card image and site icon; the author removes a card | – | Approved (D4) | 🔜 | G101 |

### 5f. Emoji and code

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Emoji picker: search, categories, skin tone | ✓ Emoji picker | n/a | ✅ | – |
| Animated emoji | – (owner, 2026-12-08) | n/a | ✅ | – |
| "Animate emoji" switch, synced | – (docs/04) | Not built | 🔜 | X28; D4 keeps it for later |
| Text emoji drawn with the bundled Noto set, not the OS's | – (docs/04 §8.8) | n/a | ⏳ | X19, waits for GPUI |
| Code blocks with a Copy button | ✓ Message list › code blocks | Built 6.6 | ✅ | – |
| Syntax highlighting in code blocks | – (docs/01 §6.5) | n/a | ⏳ | G88; D9 adds no highlighter dependency for now |
| Long code lines show a sideways scrollbar | – | n/a | ❌ | G88 |
| Long code blocks fold ("Show all N lines"); language picker; Copy code and Copy as markdown | – (docs/01 §6.5, ROADMAP 6.6) | n/a | ❌ | **No plan** |

## 6. Conversations: DMs, group DMs, threads

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Direct messages in the sidebar, with presence | ✓ Sidebar › DM list with presence | Built 9.1 | ✅ | DMs not paged in: G146 |
| All direct messages (⌘⇧K) with search | ✓ DM list | Built 9.1 | 🟡 | No times, muted DMs count: G110 |
| Start a DM or group DM (⌘N) | ✓ New DM / group DM picker | Built 9.1, 9.2 | ✅ | – |
| Group DMs: rename, add people, leave | ✓ v1 `features/conversations/src/new_dm.rs` | Built 9.2 | ✅ | – |
| An empty DM shows a DM's empty state | ✓ v1 `features/messaging/src/lib.rs` | n/a | ❌ | G47, b2 |
| DM details in the right panel | ✓ v1 `apps/kizuna-desktop/src/shell/people.rs` | Built 9.1, 3.4 | ❌ | G151, b8 |
| Open a thread in the right panel from its summary | ✓ Right panel › thread; Thread panel | Built 9.3 | ✅ | – |
| Start a thread from a message (Reply in thread, T) | ✓ v1 `features/messaging/src/lib.rs` `open_thread()` | Built 9.3 | ❌ | G06, b1 (owner report) |
| The thread's root is always shown, scrolls with the replies, right reply count | ✓ v1 `features/messaging/src/threads.rs` | Built 9.3 | 🟡 | G13, G14, G15, b2 (owner report) |
| Reply in a thread, and also send to the channel | ✓ Thread panel | Built 9.3 | ✅ | – |
| Follow or unfollow a thread | – (slice 9.3) | Built 9.3 | ❌ | G107, b2 |
| Threads inbox (⌘⇧A): followed threads, unread, mark all read | ✓ Threads inbox | Built 9.4 | 🟡 | 200-card cap, bar placement: G108 |
| A notification from an unfollowed thread opens that thread | – | Approved (D4: one-thread lookup) | 🔜 | G86, b8 |

## 7. Awareness: presence, typing, read state

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Presence dots on people | ✓ Sidebar › DM list with presence | Built 8.1 | ✅ | – |
| Presence picker: online, away, do not disturb for a while, appear offline | ✓ Presence picker | Built 8.1 | ✅ | – |
| Your presence choice is sent again after a reconnect | – (F-S11) | Built 8.1 | 🟡 | G65, b10 |
| Custom status: emoji, text, presets, clear after | ✓ Custom status editor | Built 8.4 | ✅ | Expiry not redrawn: G111 |
| Read state follows what you read | ✓ Message list › "New messages" divider | Built 8.3 | ✅ | – |
| Channel and DM rows: unread weight, mention badge, muted look | ✓ Sidebar › channels with unread/muted/private states | Built 8.3 | ❌ | G21, G53, b4 |
| Rail: unread dot and mention badge on each workspace | ✓ Workspace rail › unread dot; Workspace rail › mention badge | Built 8.3 | ❌ | Only the DM tile counts: G22, b4 |
| Threads shortcut shows its unread count | ✓ Sidebar › threads/inbox/saved shortcuts | Built 9.4 | ❌ | G56, b4 |
| Others see do not disturb, including your schedule | – (follow-up 13.3) | Built 13.3 | ✅ | – |

## 8. People and profiles

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Member list in the right panel, grouped by role, loaded as you scroll | ✓ Right panel › members; Member list; Member list › grouped by role; Member list › lazy | Built 4.3 | ✅ | – |
| Find a member | ✓ Member list | Built 4.3 | 🟡 | Restarts on every key: G60, b8 |
| A private channel's member list shows only its people | – | Approved (D4) | 🔜 | G160 |
| Profile popover from a member or a message's author | ✓ Profile popover | Built 3.4 | ✅ | – |
| Full profile: local time, channels in common, roles | ✓ Right panel › profile; Full profile | Built 3.4 | ✅ | Clock loose ends G168 |
| Message someone from their profile | ✓ v1 `features/people/src/card.rs` ("Message") | Built 9.1 | ✅ | – |
| Mute, block or report a person (popover menu) | – (docs/04 §9.9) | Approved (D4; reports are "Left" in 10.4) | 🔜 | G159 |
| Your account strip at the sidebar's foot | ✓ v1 `apps/kizuna-desktop/src/shell/rail.rs` | n/a | ✅ | – |
| Your avatar at the rail's foot when the sidebar is collapsed | ✓ v1 ("Your avatar on the rail") | n/a | ❌ | G55, b4 |

## 9. Search and quick switcher

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Quick switcher (⌘K): channels, people, DMs, recent | ✓ Quick switcher; Quick switcher › ⌘K | Built 12.1 | ✅ | ↑↓ don't scroll: G59, b9 |
| Switcher recents kept across runs | – (F-S15) | n/a | ❌ | G58, b9 |
| Search messages (⌘F), DMs included, highlighted words | ✓ Search overlay with filters and results in context | Built 12.2 | ✅ | – |
| Search trigger in the sidebar | ✓ Sidebar › search trigger | n/a | ✅ | – |
| Search trigger in a title-bar band | – (docs/04 §5.1) | n/a | ❌ | G145 |
| Filters: from, in, date pickers; has link, has image | ✓ v1 `features/overlays/src/search.rs` | Built 12.2 | 🟡 | Chips only insert words: G57, b9 |
| Filter: mentions me | – | Approved (D4) | 🔜 | G57 |
| Recent searches | ✓ v1 `features/overlays/src/search.rs` ("Recent searches") | n/a | ❌ | G58, b9 |
| Open a result in context: centred, a thread reply shown in its thread | ✓ Search overlay with filters and results in context | Built 12.3 | 🟡 | G109 |

## 10. Notifications and inbox

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Inbox (⌘⇧I) of mentions, replies and reactions, with filter chips | ✓ Inbox; Inbox › mentions; Inbox › replies; Inbox › reactions | Built 13.1 | ✅ | ⌘⇧I not wired: G155 |
| Mark an item read or unread (M); mark all read | ✓ v1 `features/notifications/src/inbox.rs` | Built 13.1 | ✅ | – |
| Older inbox pages load | – | Built 13.1 | ❌ | Stops at 200: G63, b8 |
| Opening a notification jumps to the message; Reply focuses a composer | ✓ v1 `apps/kizuna-desktop/src/shell/notifications.rs` | Built 13.1, 12.3 | ❌ | G50, b8 |
| OS notifications, with Reply and Mark as read | ✓ OS notification | Built 13.2 | ✅ | – |
| "Preview a notification"; in-app toast | ✓ v1 `features/notifications/src/os.rs` ("Preview a notification") | n/a | ❌ | G155, b8 |
| Notification levels (all, mentions, nothing) per workspace and channel, timed mutes | ✓ Notifications | Built 13.3 | 🟡 | G53, G64, G74 |
| Per-channel overrides on the Notifications settings page | ✓ v1 `features/settings/src/notifications.rs` ("Give a channel its own setting") | Built 13.3 | ❌ | G128 |
| Do not disturb schedule: seven day toggles, urgent mentions through | ✓ DND schedule | Built 13.3 | 🟡 | Three presets only: G156, b8 |
| Alerts held through do not disturb, then a summary | – (follow-up 13.3) | Built 13.3 | 🟡 | Client side unverified |
| Email digest: never, daily, weekly | ✓ v1 `features/settings/src/notifications.rs` ("Email digest") | Built 13.4 | ❌ | G77, b6 |
| Notification sounds | ✓ v1 `features/settings/src/notifications.rs` ("Sounds") | n/a | ❌ | G158; D9 allows an audio crate |
| Leave message text out of OS notifications | – (F-S10) | Not built | 🔜 | X29; D4 keeps it for later |
| Alerts from people the app doesn't know yet show their name | – | n/a | 🟡 | Says "Someone": G157 |

## 11. Access and roles

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Roles: create, rename, delete | ✓ Roles; Roles › editor | Built 10.1 | ✅ | – |
| Reorder roles by drag or keys | ✓ Roles › hierarchy drag | Built 10.1 | 🟡 | Move up and down buttons only; stacked layout: G76, b5 |
| Role colour from a swatch picker, shown on names and chips | ✓ v1 `features/admin/src/roles.rs` ("Colour") | Built 10.1 | ❌ | G126, D6 |
| Permission matrix that scrolls sideways | ✓ Roles › permission matrix | Built 10.1 | 🟡 | G33, b5 |
| Mentionable roles | ✓ v1 `features/admin/src/roles.rs` | Built 10.1 | ✅ | – |
| Give members roles, for good or until a time | ✓ Members › roles | Built 10.1 (and O8) | ✅ | – |
| Channel access: who can see, post, manage, by role or person, for a while | ✓ Channel access; Channel access › who can see; Channel access › post | Built 10.2 | 🟡 | Stacked layout; Team private channels may be missing: G121 |
| Controls are disabled with the reason when you can't use them | – (slice 10.3) | Built 10.3 | ✅ | – |

## 12. Moderation

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Kick a member | ✓ Members › kick/ban/timeout | Built 4.5 | ✅ | – |
| Ban (with their recent messages removed), unban, list of bans | ✓ Moderation; Moderation › bans | Built 10.4 | ✅ | – |
| Time out a member, and end it | ✓ Members › kick/ban/timeout | Built 10.4 | ✅ | – |
| Mute someone in a channel | ✓ Channel access › manage; mutes | Built 10.2 | ✅ | – |
| Slow mode | ✓ Moderation › slow mode | Built 10.4 | ✅ | – |
| Automod: block links from new members, filter listed words | ✓ v1 `features/admin/src/moderation.rs` | Built 10.4 | ✅ | – |
| Review held messages, with a reason | ✓ v1 `features/admin/src/moderation.rs` | Built 10.4 | 🟡 | No reason; place lost after Kick or Ban: G123 |
| Moderators delete others' messages | ✓ v1 `features/messaging/src/lib.rs` `delete()` | Built 7.1 | ❌ | G05, b1 |
| Reports to moderators | – (ROADMAP 10.4) | Planned 10.4 ("Left"), approved (D4) | 🔜 | G159 |

## 13. Workspace admin and settings

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Workspace settings open from the workspace menu | ✓ v1 `features/admin/src/lib.rs` | n/a | ✅ | – |
| Settings work in short and narrow windows (navigation scrolls, rows adapt) | ✓ v1 `features/admin/src/ui.rs` | n/a | ✅ | – |
| Errors appear beside the control; pages keep their height while loading | – | n/a | ✅ | – |
| Overview: name, multi-line description, default channel, Save feedback | ✓ Overview | Built 4.6 | ✅ | – |
| Overview: members, channels and messages this week | ✓ v1 `features/admin/src/overview.rs` | Built 4.6 | ✅ | – |
| Overview: activity over time chart | ✓ v1 `features/admin/src/overview.rs` | Not built | 🔜 | G139 |
| Icon colour | ✓ v1 `features/admin/src/overview.rs` ("Icon colour") | Built 4.6 | ✅ | – |
| Workspace picture | ✓ v1 `features/admin/src/overview.rs` ("Icon") | Built 11.5 | 🟡 | Upload, remove and the preview of a picture made here are built; showing a picture set from another device waits for batch 1b's picture reader |
| Members: search, rows with avatar, @username, role chips, badges | ✓ Members; Members › search | Built 4.3 | 🟡 | G28, G75, b5 |
| Members: choose someone, act from a bar pinned at the bottom | ✓ v1 `features/admin/src/members.rs` | Built 4.5, 10.4 | ❌ | Actions drawn under the list: G24, b5 (owner report) |
| Invites page: list with uses and expiry, revoke, create, copy link | ✓ Invites | Built 4.2 | 🟡 | No create or copy; fixed-height box: G32, b5 |
| Audit log with filters | ✓ Audit log viewer | Built 10.5 | ✅ | – |
| Audit log export (CSV, made on your device) | ✓ v1 `features/admin/src/audit.rs` | Built 10.5 | ✅ | – |
| Rules screening on or off | – (slice 10.6) | Built 10.6 | ✅ | – |

## 14. Personal settings

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Profile: display name, picture, pronouns, title, time zone | ✓ Profile | Built 3.4, 11.5 | ❌ | Shows "Coming soon": G25, b6 |
| Appearance: pick an identity (Matsuri, Washi, Sumi) with live previews | ✓ Appearance; Appearance › theme | Built 3.6 | ✅ | – |
| Appearance: mode (System, Light, Dark) and contrast (System, Standard, High) | ✓ Appearance › theme | Built 3.6 | ✅ | – |
| Density: comfortable or compact | ✓ Appearance › density | Built 3.6 | ✅ | – |
| Text size (⌘+, ⌘−, ⌘0) | ✓ Appearance › font size | Built 3.6 | ✅ | ⌘0 not synced: G130 |
| Accessibility: reduce motion, increase contrast, announce new messages | ✓ Accessibility | Built 3.6 | ✅ | – |
| Accessibility: always show focus rings, underline links | ✓ v1 `features/settings/src/accessibility.rs` | Built 3.6 | ✅ | – (G127, D7: done in D7) |
| Keybindings: find, rebind, reset; key sequences | ✓ Keybindings | Built 3.6 | 🟡 | One keystroke only: G129 |
| Sessions and devices: where you're signed in, revoke, sign out all others | ✓ Sessions and devices; Sessions and devices › revoke | Built 3.3, 3.7 | ✅ | – |
| Security activity: sign-ins, failed sign-ins, new devices, "This wasn't me" | ✓ Security activity | Built 3.5 | ✅ | – |
| Export my data, with progress and a download | ✓ Privacy; Privacy › export my data | Built 14.1 | 🟡 | No download progress: G130 |
| Delete my account (typed words, 30-day grace) | ✓ Privacy › delete my account | Built 14.2 | ✅ | – |
| Settings, layout and pane sizes synced across devices | – (slice 3.6) | Built 3.6 | ✅ | G163 |
| Open-source licences | ✓ v1 `apps/kizuna-desktop/src/licences.rs` | n/a | 🟡 | Waits for a design: G137 |

## 15. Files

Uploads, previews and attachments in messages are in §5e.

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| A channel's Files panel, filtered by kind | ✓ Right panel › files | Built 11.4 | ❌ | "Coming soon" though ready: G46, b8 |
| Uploads checked on the server (type from the bytes, programs refused, size) | – (slice 11.1) | Built 11.1 | ✅ | Nothing to show |
| Files sealed at rest, served only to people who may see them | – (slice 11.1) | Built 11.1 | ✅ | Nothing to show |

## 16. Discover (communities)

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Browse public communities: search, category, language | – (slice 4.8) | Built 4.8 | 🟡 | Plain rows; exact-tag language filter: G120 |
| Preview a community in a dialog, then join without an invite | – (slice 4.8) | Built 4.8 | 🟡 | Preview opens in place: G120 |
| A server admin hides a community; the hidden list | – (follow-up 4.8) | Built 4.8 | ❌ | G120 |
| Ranking by recent activity | – (follow-up 4.8) | Not planned yet (open follow-up) | ⏳ | When Discover has more than a few communities |

## 17. Offline and resilience

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Status bar: connection state | ✓ Status bar; Status bar › connection pill | Built 2.2 | ✅ | – |
| Status bar: round trip | ✓ Status bar › RTT | Built 2.2 | ✅ | – |
| Status bar: synced or syncing; "Resumed" and "Resynced" | ✓ Status bar › sync state | Built 2.4 | 🟡 | Never says Resumed or Resynced: G164 |
| Status bar: "Slow down" when sending too fast | ✓ Status bar › slow down | Built 6.3 | ✅ | – |
| Resume after a blip; one-round-trip resync | – (slice 2.4) | Built 2.4 | ✅ | O1 |
| Sleep, wake and network changes reconnect at once | – (V5) | n/a | ✅ | O2 (macOS polls every 5 s: X21) |
| Local data encrypted on disk (SQLCipher, key in the keychain) | – (V5) | n/a | ✅ | O3 |
| Queued messages survive quitting and send within 24 h | – (slice 6.7) | Built 6.7 | ✅ | O4; loose ends X08, G113 |
| Open from the cache, then sync | – (V5) | n/a | 🟡 | O5 done; more to cache: X09 |
| The connection recovers after a crash in its thread | – (V5) | n/a | ✅ | O6 |
| "Can't connect" with Retry after repeated failures; a restart resumes | – | n/a | ❌ | X10, D13 |
| Set-state commands (react, pin, save, mark read, settings) retried after a drop | – | n/a | ❌ | X01, D11 |
| A lost keychain entry never drops unsent messages silently | – | n/a | ❌ | G84, b10 |
| Saving the cache never stalls the screen | – | n/a | ❌ | G85, b10 |

## 18. Desktop platform

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| macOS app | ✓ (v1 was macOS) | n/a | ✅ | Local Network prompt check: G81 (owner run, D12) |
| Windows app | – (docs/01 §2.2) | n/a | 🟡 | Release opens a console window: G83, b10; no Quit row: X23 |
| Linux app | – (docs/01 §2.2) | n/a | 🟡 | No Quit row: X23; little tried (unverified) |
| Dev releases on GitHub for 5 platforms, dev and prod channels | – (release plan) | n/a | ✅ | – |
| The window: rail, sidebar, main pane, right panel, status bar; F6 moves between them | ✓ Workspace rail; Sidebar; Main pane; Right panel; Status bar | n/a | ✅ | – |
| Right panel opens and closes smoothly (fade and narrow together) | ✓ Right panel | n/a | 🟡 | G16–G20, b3, D2 (owner report) |
| Adaptive layout at every window size; compact window shows the panel as a sheet | ✓ Main pane | n/a | 🟡 | G144, G165 |
| Collapse the sidebar (⌘⇧D) | ✓ Sidebar | n/a | ✅ | – |
| Confirmation dialogs | ✓ Confirmations | n/a | ✅ | – |
| App menu: Settings, Sign Out, Quit, Licences | ✓ v1 `apps/kizuna-desktop/src/lib.rs` | n/a | ✅ | – |
| Keyboard shortcuts sheet (⌘/, Help → Keyboard Shortcuts) | ✓ v1 `apps/kizuna-desktop/src/lib.rs` | n/a | ❌ | The kit has it (`client/ui-kit/src/shortcut_sheet`); the app doesn't mount it. **No plan** |
| Server status and diagnostics window (checks, memory, uptime, copy trace ID) | ✓ v1 `apps/kizuna-desktop/src/lib.rs` | Built 0.3 (`infra.diagnostics`) | ❌ | **No plan** |
| ⌥↑/↓ previous or next channel; ⌥⇧↑/↓ previous or next unread | – (docs/01 §6.4) | n/a | ❌ | **No plan** |
| Screen readers hear what changed (live announcements), clean accessibility tree | ✓ v1 a11y baselines | n/a | 🟡 | G67, G104, G167; VoiceOver pass A.3 (owner) |
| Reduce motion and contrast read from Windows and Linux settings | – (F-K5) | n/a | ⏳ | X20; D9 adds no crate or `unsafe` for now |

## 19. Compliance

Export, erasure and security activity are in §14; the audit log in §13.

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Consents: terms and privacy acceptance, consent switches, history | ✓ Privacy › consents | Planned 14.7 | 🔜 | G141; no client step (`inventory-v2.toml`) |
| Retention: per workspace and channel, with an impact preview | ✓ Retention | Planned 14.3 | ⏳ | G140; no client step |
| Legal holds: custodians and channels, release | ✓ Legal holds | Planned 14.4 | ⏳ | G140; no client step |
| eDiscovery export by date, people and channels, with a manifest | ✓ eDiscovery export | Planned 14.5 | ⏳ | G140; no client step |
| Security dashboard: failed logins, privilege changes, mass-export alerts | – (ROADMAP 14.6) | Planned 14.6 | ⏳ | No client step |
| Erasure respects legal holds and is certified once backups age out | – (follow-up 14.2) | Planned with 14.4, 14.5 | ⏳ | – |
| A workspace erased with its last member is purged | – (follow-up 14.2) | Open follow-up | ⏳ | – |
| Tamper-evident audit chain (`kizuna audit verify`) | – (slice 3.5) | Built 3.5 | ✅ | Nothing to show |

## 20. Security and identity policy

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Sessions last 90 days idle, one year at most | – (slice 3.1 decision) | Built 3.1 | ✅ | – |
| MFA required (passkey, or password plus TOTP) | – (docs/01 §2.1) | Planned 16.1 | ⏳ | – |
| Corporate SSO (OIDC, SAML) through ZITADEL, with admin settings | – (docs/01 §2.1) | Planned 16.2 | ⏳ | – |
| Session policies: idle and absolute timeouts per workspace | – (docs/01 §2.1) | Planned 16.3 | ⏳ | – |
| External pen test passed | – (ROADMAP phase 16) | Planned 16 | ⏳ | – |
| SCIM provisioning, device trust | – (ROADMAP phase 16, "later") | Not sliced | ⏳ | – |

## 21. Integrations

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Integrations page: list, enable switch, remove | ✓ Integrations | Planned 18.1 | ⏳ | G140; no client step |
| Incoming webhooks: secret URL shown once, posts land in a channel | ✓ v1 `features/admin/src/integrations.rs` | Planned 18.1 | ⏳ | No client step |
| Bots with scoped tokens, bot badge on their messages | ✓ v1 `features/admin/src/integrations.rs` | Planned 18.2 | ⏳ | No client step |
| Outgoing webhooks, slash commands, public API tokens | – (ROADMAP phase 18, "later") | Not sliced | ⏳ | – |

## 22. AI agents

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Agents page in Workspace settings | ✓ Agents | Planned 19.x | ⏳ | V4.13 |
| Connect an agent; agent profile with a badge | ✓ Connect agent | Planned 19.1 | ⏳ | V4.13 |
| Grant consent: scopes, channels, expiry; revoke | ✓ Grant consent screen; Grant consent screen › scopes; Grant consent screen › expiry | Planned 19.2 | ⏳ | V4.13 |
| MCP endpoint and tool list | – (ROADMAP 19.3) | Planned 19.3 | ⏳ | V4.13 |
| Pending approvals | ✓ Pending approvals | Planned 19.4 | ⏳ | V4.13 |
| Agent activity feed | ✓ Agent activity feed | Planned 19.5 | ⏳ | V4.13 |
| Kill switch; pause one agent | ✓ Kill switch | Planned 19.5 | ⏳ | V4.13 |
| Agents reply in DMs and threads, streaming | – (ROADMAP 19.6) | Planned 19.6 | ⏳ | V4.13 |

## 23. Calls (optional)

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Start a call from the channel header | ✓ Channel header › call | Planned 17 (optional, not sliced) | ⏳ | G166; "Voice calls are coming soon" today; no client step |
| Voice channels with who is in them | – (docs/01 §2.1) | Planned 17 | ⏳ | No client step |
| Huddles: call bar, mute, deafen | – (ROADMAP phase 17) | Planned 17 | ⏳ | No client step |
| Screen sharing | – (docs/01 §2.1) | Planned 17 | ⏳ | No client step |

## 24. Ops and scale (server only, no app UI)

Here the status column tells whether the server work itself is done.

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Health, readiness and diagnostics endpoints | – | Built 0.2, 0.3 | ✅ | – |
| Dashboards and alerts in OpenObserve (runtime, events, jobs) | – | Built 2.1, 2.5, 2.7 | ✅ | – |
| `kizuna` CLI: doctor, ops tree, jobs, dead letters | – | Built 2.1–2.7 | ✅ | – |
| Chaos tooling, nightly | – | Built 2.6 | ✅ | – |
| Load gate: 5,000 connections on 1 CPU and 2 GB in CI | – | Built A.1 | ✅ | – |
| Off-site backups and a restore drill (needed before real data) | – | In progress 2.11 | 🟡 | Off-site copy waits for R2 credentials |
| Shared cache (Valkey L2) | – | Planned 2.8 | ⏳ | With 15.5 |
| Small-box proof: the targets of docs/01 §1.4 measured | – | Planned 15.1 | ⏳ | – |
| Graceful restart: redeploys unseen by people | – | Planned 15.2 | ⏳ | – |
| Game days | – | Planned 15.3 | ⏳ | – |
| SLOs and burn-rate alerts | – | Planned 15.4 | ⏳ | – |
| Cluster (same binary, several nodes) | – | Planned 15.5 | ⏳ | Also clears the cluster follow-ups (moderation caches, join limits, exports, erasure) |
| Mail: on in dev; a production relay | – | Open follow-ups 13.4 | ⏳ | Before testers and before prod |
| Search: least-privilege OpenSearch user with TLS; per-language analyzers | – | Open follow-ups 12.2 | ⏳ | Before prod |

## 25. Later: Flutter mobile and web

| Feature | In v1 mock? | Server | Desktop v2 | What finishes it |
|---|---|---|---|---|
| Pick the Rust-to-Dart binding (short test) | – (CLIENT-WORK F.1) | n/a | ⏳ | F.1 |
| Flutter mobile app reusing the Rust core | – (docs/01 §2.2) | n/a | ⏳ | F.2–F.7 |
| Flutter web app | – (docs/01 §2.2) | n/a | ⏳ | F.8 accessibility check, F.9 browsers |
| Push notifications to phones | – (follow-up decisions) | On hold (owner) | ⏳ | – |


## Added by the roadmap (owner, 2026-12-18)

New features agreed in [PRODUCT-ROADMAP.md](PRODUCT-ROADMAP.md). Not in v1 and not in the earlier plan; each joins its area's table when its phase is sliced.

| Feature | Area | Phase | Desktop v2 |
|---|---|---|---|
| Keyboard shortcuts sheet (⌘/) (in v1; the kit has it) | Desktop platform | A | ❌ |
| Server status and diagnostics window (in v1; the server side is built) | Desktop platform | A | ❌ |
| Developer menu, local and dev builds only (in v1) | Desktop platform | A | ❌ |
| Expanded composer, folding long code blocks, image viewer, ⌥↑/↓ between channels (docs/04) | Messaging, Channels | A | ❌ |
| Shared channels between workspaces of one deployment | Channels | B | ⏳ |
| Workflows-lite: recurring messages, "when X, post Y" rules | Messaging | B | ⏳ |
| Events: schedule, RSVP, reminders | Workspaces (Community) | C | ⏳ |
| Custom emoji and stickers per community, usable by role | Messaging | C | ⏳ |
| Community onboarding: questions that give roles and channels | Onboarding | C | ⏳ |
| Voice channels, huddles, screen share (LiveKit, own node) | Calls | after D and E | ⏳ |
| Consent switches: only for things really collected | Personal settings | when collected | ⏳ |
| Retention, Legal holds, eDiscovery, Integrations and Consents admin pages | Compliance | E | ⏳ |

## Out of scope

From docs/01 §2.2:
- End-to-end encryption by default (it conflicts with server-side search, retention, legal hold and eDiscovery). Optional E2EE DMs are a possible future ADR.
- Federation between deployments.
- Payments and billing.
- Mobile and web clients *for now* (they are §25, later).

Decided by the owner:
- Deleting channels: channels are archived, never deleted (2026-12-06).
- A code highlighter dependency, Windows and Linux OS-settings crates, `unsafe`, and a push network watcher: not now (D9, 2026-12-18).
- Email verification inside the app: it stays in the browser (D14).
- Ops UI inside the app: ops lives in OpenObserve, Dokploy and the `kizuna` CLI (docs/01 §2.1).
- React for the web: dropped for Flutter web (2026-12-08).

## The path to complete

In order. Each step names the plan rows that own it, so every task lines up with a row of this page.

1. **Finish the gap batches, P0s first.** [The gap audit's fix plan](design/v2-gap-audit.md#fix-plan): batches 1, 3, 4, 5 and 10 together; 2 after 1; 6 after 5a; 7, 8 and 9 after the P0 batches. Plus the work the owner's decisions added: the swatch picker (D6), the shared people picker, A–Z sort and drag reorder (D8), deep links (D10), retrying set-state commands (D11), "Can't connect" (D13), notification sounds (D9), focus rings and underlined links (D7). Then the P2 rows the batches don't name, and the X items. Owner checks: G81 and `just shots-accept` (D12), the VoiceOver pass (A.3).
2. **V5 offline: close it out.** O1–O6 are landed (CLIENT-WORKLIST.md; CLIENT-WORK.md's C5.1–C5.6 still show ⬜ and should be marked). Left: G84, G85, G113, G164, X01, X05, X07–X10.
3. **Messaging-extras server slices (D4, D5), then their screens.** Video and audio (G103), link-card image and remove (G101), mute, block and report (G159), the member list per channel (G160), "Mentions me" (G57), scheduled "send now" (G150), the one-thread lookup (G86), Copy link, Mark unread and Forward (G116). Announcement channels (G152, ROADMAP 10.4 "Left") belong here too. None has a slice number yet; each needs one in SERVER-WORK.md.
4. **Production identity, phase 16:** 16.1–16.3 and the pen test. With 2.11's off-site copy, this lets real data in.
5. **Compliance, phase 14:** 14.3–14.7 on the server, then **new client steps** for Retention, Legal holds, eDiscovery, Consents and the security dashboard (CLIENT-WORK has none; `inventory-v2.toml` lists them with no phase).
6. **Scale and ops, phase 15:** 2.8, 15.1–15.5, and the open ops follow-ups (mail relay, OpenSearch user, search languages).
7. **Integrations, phase 18:** 18.1, 18.2, then a **new client step** for the Integrations page.
8. **AI agents, phase 19:** 19.1–19.6, then V4.13.
9. **Calls, phase 17 (optional):** slice it first, then a client step.
10. **Flutter:** F.1–F.9.

## Things the v1 mock showed that have no plan anywhere

The key check: nothing here is in a plan row, a gap row or a server slice that ends in a screen. Each needs the owner to say "plan it" or "drop it".

| What v1 showed | Where in v1 | What exists today | Missing plan |
|---|---|---|---|
| **Server status and diagnostics** window: server checks, CPU, memory, uptime, "Copy trace ID" | `apps/kizuna-desktop/src/lib.rs` (app menu, `OpenServerStatus`) | The server's `infra.diagnostics` endpoint (0.3) | No client step, no gap row |
| **Keyboard shortcuts sheet** (⌘/, Help → Keyboard Shortcuts) | `apps/kizuna-desktop/src/lib.rs` (`ShowShortcuts`) | The kit's `shortcut_sheet` is built; the v2 app never mounts it; docs/01 §6.4 promises ⌘/ | No gap row |
| **Consent subjects**: crash reports, product analytics, product announcements by email, research invitations | `features/settings/src/privacy.rs` | Slice 14.7 plans "consent toggles" in general; nothing collects crash reports or analytics, and no such emails exist | No plan for what the switches would control |
| **Retention, Legal holds, eDiscovery, Integrations** pages (full pages in v1) | `features/admin/src/{retention,holds,ediscovery,integrations}.rs` | Server slices 14.3–14.5 and 18.1–18.2; "coming soon" pages (G140) | No client step in CLIENT-WORK; `inventory-v2.toml` has no phase for them |
| **Privacy → Consents** | `features/settings/src/privacy.rs` | Server slice 14.7; "coming soon" (G141) | No client step |
| **Start a call** in the channel header | `features/messaging/src/lib.rs` ("Calls are coming later") | Phase 17 is optional and not sliced | No slices, no client step |
| **Developer menu**: screen states, go to a screen, simulated sign-in outcomes, restart server | `apps/kizuna-desktop/src/dev.rs` | v2 ported the launch "without its Developer outcomes" (`app_view/flow.rs`); the sample mode remains | Dropped without a recorded owner decision (unverified whether that was intended) |

**Promised in the design documents, not in v1, with no plan.** These are not v1 features, so the rule doesn't force them, but docs/01 or ROADMAP describe them:
- The expanded composer, ⌘⇧E (ROADMAP 6.5; its server preference is built).
- Code blocks that fold after 15 lines, a language picker, "Paste as code block", and the "Copy code" and "Copy as markdown" message actions (docs/01 §6.5, ROADMAP 6.6).
- An image lightbox (ROADMAP 11.2).
- ⌥↑/↓ to the previous or next channel and ⌥⇧↑/↓ to the previous or next unread (docs/01 §6.4).
- Access reviews for compliance officers (docs/01 §1.2 names them; no slice does).
