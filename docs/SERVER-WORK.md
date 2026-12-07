# Server work: the trackable plan

**Owner decision (2026-12-06):** build the server for everything the sample app shows before more screens switch to real data, so nothing the sample offers is lost when they do.

This file is the checklist. It gives the order and status of the server work. The details of each slice live in its row in [ROADMAP.md](../ROADMAP.md): what it builds and how it is checked. What each slice must provide (entities, commands, events, queries) is listed in [contracts/catalog.toml](../contracts/catalog.toml), and the screen parts it feeds are in [the transition ledger](design/transition-ledger.md). When a slice's status changes, update it here and in ROADMAP.md in the same commit.

**Status:** ✅ Done · 🚧 In progress · ⬜ To do

## The gate: a slice is done only when all of this holds

1. **Contract first.** The catalog entries and protobuf messages are written before the code. Each catalog fact has one owning module. Golden tests pass.
2. **Built in the owning module, with nothing duplicated.** Existing pieces are reused: the outbox and relay, permission checks through the decision cache, keyset paging, rate limits and idempotency keys. The work includes:
   - migrations with the indexes each query needs;
   - permission checks;
   - input limits;
   - audit entries where needed;
   - tracing and metrics.
3. **Fast by design:**
   - every hot query uses an index, with no N+1;
   - counts the server keeps up to date are stored, not recounted on every read;
   - events are pushed only to subscribers.
4. **Tests at every level:**
   - unit tests;
   - store tests against real Postgres;
   - permission tests against real SpiceDB;
   - gateway tests over the real protocol;
   - the conformance suite, so the mock backend and the live server answer alike.
5. **Checks pass:**
   - the full nextest suite, clippy `-D warnings` and fmt;
   - `check-boundaries`, the licence checks, `just deny` and `cargo machete`;
   - `sqlx-prepare --check`;
   - the ledger;
   - the secret scan.

   Loadgen also passes for anything on the message path.
6. **Shipped:** pushed, CI green, deployed to dev through the Dokploy CLI, and checked live.

## 0. Make sure the plan covers everything the sample shows

| Status | Step | What |
|---|---|---|
| ✅ | 0.a | Field-by-field audit: every field and behaviour of the mock data (`client/core/src/mock.rs`, `features/*/src/model.rs`) against the catalog |
| ✅ | 0.b | Add every gap the audit finds to the catalog, the ledger and ROADMAP, each in its owning module and slice (2026-12-06: 17 gaps and the hydration and count gaps folded in; 5.2 gets minimal channel access, 8.3 gets mute) |
| ✅ | 0.c | Owner decision (2026-12-06): channels are archived, never deleted; the sample's "Delete channel" now says "Archive channel" |

## 1. Close Milestone A (server side done; checks left)

| Status | Step | What | Who |
|---|---|---|---|
| ✅ | A.1 | First CI run of the Loadgen gate (5,000 connections, 1 CPU, 2 GB) on the pushed main: passed on a33d8c0 (2026-12-06) | me |
| ⬜ | A.2 | Two-person check on the latest dev build: create an account, join by invite, chat; kill the server between commit and ack, then Retry | owner |
| ⬜ | A.3 | VoiceOver pass (`UPDATE=1 just a11y`) | owner |
| ⬜ | A.4 | File the offline recovery kit, then delete its two HTML copies | owner |

## 2. Milestone B: usable every day

| Status | Slice | The server gains | Sample parts it feeds |
|---|---|---|---|
| ✅ | 2.6 | Chaos tooling: `tools/chaos` (`just chaos`, nightly **Chaos** workflow): Postgres and SpiceDB outages, every task killed, sessions dropped, a 5 s network cut and latency through Toxiproxy, all under `loadgen soak` (reconnects, catches up, resends under the same keys). Kill switches only with `[server] chaos = true`, refused in prod. Found and fixed: a command waiting on Postgres held up its session's events, so the session was closed as too slow | (the 2.4 test needs it) |
| ✅ | 2.4 | Resume (replay buffer, resume token) and one-round-trip resync (`channel_events`, deltas for changed channels only, heads in the heartbeat, slow client → resync). Server side done 2026-12-06 (docs/02 §9.2): resume over sockets, `fetch_channel_deltas`, `Control.Resync` on a full queue, heads in the heartbeat, partition upkeep and resume sweep as kernel tasks; `loadgen soak` resumes, then resyncs; chaos requires resumes after a cut or a dropped session. **Mind (found by 2.6):** two sends to one channel can be *published* out of seq order (each delivers after its own commit), so a client's gap detection waits for the heartbeat's head or the next event before resyncing (documented in §9.2). The desktop's side (pill, resume, deltas) waits for the client work | "Resumed" / "Resynced", nothing lost after a blip |
| ✅ | 7.2 | Replies: `reply_to` on messages. Server side done 2026-12-06: same-channel check in the send's statement, kind reply (in the AAD), the original in `MessagePosted.quoted`, `History.quoted`, `ChannelDelta.quoted`; loadgen sends replies and checks quotes. The desktop's chip and reply mode wait for the client work | Reply quote, reply mode |
| ✅ | 7.4 | Mentions (people), member search for the picker. **Mentions on the message path done** (2026-12-06, docs/02 §9.1): tokens in the body's text, parsed by the contract; the server keeps members, mentionable roles, and any role, @here and @channel only with `mention_everyone`, and drops the rest without refusing; stored (`mention_here` added) and carried on `Message`; @channel and roles move `last_broad_mention_seq` for counting on read (the count query must repeat the partial index's predicate, found by the store test); loadgen mentions every fifth send. **The picker's reads done:** `directory.fetch_members` (members from directory, names matched in identity, roles held from access: three reads, no module reading another's tables; the people search index takes over at the design point), `access.fetch_roles` (a new access contract), `Channel.can_mention_everyone` from the cached decisions; a `members` rate class (5/s, burst 20) for typing | Mention highlight, `@` picker |
| ✅ | 8.3 | Read state: read markers, unread and mention counts, `@everyone` / `@role` counted on read; channel mute. Server side done 2026-12-06 (docs/02 §9.4, docs/03 §5.6): a `readstate` module and contract; `mark_read` (batched, forward only, clamped to the head, other devices told), `fetch_read_states` (a fixed number of reads; never read = the position at the join, nothing written per member; broad mentions counted on read with the index's predicate), direct mentions and replies counted in the send's transaction and pushed to the person; mute (global, workspace, channel; `level` stored nullable for "inherit", 13.3). **Found by the wire test:** "tell the other sessions" must leave out the caller's session, not its connection | Unread dots and badges, "New messages" divider |
| ✅ | 8.1 | Presence: set, subscribe, push. Server side done 2026-12-06 (docs/02 §9.8): in memory, never stored; offline 10 s after the last connection goes (a tick every 2 s); the person's choice (do not disturb until a time, idle), else idle when every device is away; invisible is offline to others; `subscribe_presence` keeps co-members only (at most 500) and events go only to watching connections. **Found by the socket tests:** telling a person's own sessions unasked broke every test expecting a particular next event, and would cost every client; now a connection watches itself to hear its own. the member list sorted by presence within its role groups came with 4.3 | Presence dots everywhere |
| ✅ | 9.1 | DMs: open a DM, the DM list, channel members. Server side done 2026-12-06 (docs/02 §9.9): `channel_members` and `dm_pairs`; `conversation.open_dm` (people who share a workspace; one per pair, one statement) with the participants in the authz outbox (the DM its own aggregate); places know DMs, so subscribe, send (the author's personal key, scope 2), history, deltas and read state work unchanged; every message counts for the other person; `conversation.fetch_dms` (newest activity first, cursor, name filter, last message opened); the reconcile compares participants. **Open for the owner:** who may DM whom (now: anyone you share a workspace with, as Slack and Discord) | DM list, new DM picker, DM header |
| ✅ | 7.3 | Reactions: add and remove, a summary on messages with "me". Server side done 2026-12-06 (docs/02 §9.10, docs/03 §5.5): `messaging.reactions` plus the summary on the message (count and first time, so the bar keeps its order), one transaction with the message row locked (100 concurrent reactors count right), each change the channel's next seq and an event (resync: `ChannelDelta.updated`), at most 20 emoji; `add_reaction` (react), `remove_reaction` (see), `fetch_reactions` (who, paged); counts on every message, `me` for the reader in one read; live `reaction_added` / `_removed` to subscribers only; rate class `react` (4/s, burst 10). The author's "reacted to your message" comes with 13.1 | Reactions bar |
| ✅ | 13.1 | Inbox: notifications for mentions, replies and reactions; read and unread. Server side done 2026-12-06 (docs/02 §9.11, docs/03 §5.6): `readstate.notifications` (monthly partitions by UUIDv7 id, 90 days, kernel task `readstate.notifications`); written in the send's and the reaction's transaction (one per person and message; once per reactor and emoji, taken away with the reaction; never the author); `fetch_notifications` (by tab, cursor, texts opened in one batch, unread counts per tab, only channels one can see now) and `set_notifications_read` (ids, all or a conversation; other sessions told); live `notification_created` / `_updated`. Partition upkeep moved out of `main.rs` into `upkeep.rs` | Inbox, deep links |
| ✅ | 13.2 | Whether to notify (decided per recipient). Server side done 2026-12-06 (docs/02 §9.12): `readstate.alert` to every session of whoever the inbox told, and the other people of a DM for every message; not to the author, nor to those who muted the channel, its workspace or everything (one read per message), can't see it now, or chose do not disturb; carries what the OS notification shows and what Mark as read needs. Focus and the device's own settings stay on the device | OS notifications |
| ✅ | 11.1 | Uploads through the server. Done 2026-12-06 (docs/02 §9.13, docs/03 §5.7): `media.begin_upload` (post; name sealed; one-time token on the row), `POST /v1/media/uploads/{id}` (type sniffed from the bytes, programs refused, exact size, scanner port, 64 KiB AES-GCM chunks bound to file/key/place/end, one PUT or 5 MiB multipart, 8 at once per node), `SendMessage.attachment_ids` attached in the send's transaction (all or nothing), `Message.attachments` on every read, `media.authorize_downloads` (grants in Postgres, 10 min) and `GET /v1/media/files/{id}` (streamed, opened per chunk; inline only for media, else nosniff attachment), `media.cancel_upload`, kernel task `media.sweep` (unsent after a day, expired grants). Range/previews with 11.2; ClamAV adapter later | Attachments grid, upload progress |
| ✅ | 7.1 | Edit and delete, with revision history. Done 2026-12-06 (docs/03 §5.5): `messaging.edit_message` (author with post; the replaced words kept as revisions numbered without gaps, sealed as they were; mentions retaken but nobody newly told), `messaging.delete_message` (own with see, others' with manage_messages, never another's in a DM; tombstone in place; revisions, reactions, files, inbox items and the mention counts it added go in the same transaction), `messaging.fetch_revisions`, events `message_edited` / `message_deleted` in the channel's order, resync via `ChannelDelta.updated`, `Message.edited_at_ms` / `deleted`. Moderator reason with audit in 10.4 | Edited marker, tombstone, edit mode |
| ✅ | 6.4 | Formatted bodies and drafts kept per conversation, synced. Done 2026-12-06: `Body.rich` (Kizuna markdown AST v1, `formatting.proto`) checked on every send and edit, its plain text written by the server (docs/01 §6.5); drafts (docs/02 §9.15, docs/03 §5.5): `messaging.update_draft` (Loro updates sealed with the person's own key, numbered under the head's lock, snapshots compact, 256 KiB budget, clear), `fetch_drafts`, `fetch_draft` (head and updates in one snapshot, `cleared_seq`), `draft_updated` to the person's other sessions; rate classes `draft` and `draft_fetch` | Composer formatting, drafts that survive switching |

## 3. Everything else the sample shows, in phase order

| Status | Slice | The server gains | Sample parts it feeds |
|---|---|---|---|
| ✅ | 3.4 | Profile editing; common channels; roles of a person. Done 2026-12-06 (docs/02 §9.16): `identity.update_profile` (display name, pronouns, title, IANA time zone, colour; checked by the contract, one statement), `identity.profile_updated` to the person's other sessions and their presence watchers, `fetch_profiles` carries the new fields, `conversation.fetch_common_channels`, `directory.fetch_members` by `principal_ids` for a card's role | Profile popover, page and panel; local time |
| ✅ | 3.5 | Audit foundation. Done 2026-12-06 (docs/02 §9.17): the `audit` module (16 SHA-256 chains, append-only, monthly partitions), `kizuna audit verify`, sign-ins / new devices / sessions ending recorded, ZITADEL's event API read every minute and written once each, `audit.fetch_audit_events` (own) and `audit.event_recorded`. On deploy: `zitadel-configure.sh` grants `kizuna-server` IAM_OWNER_VIEWER | Security activity |
| ✅ | 3.6 | Preferences and layout sync. Done 2026-12-06 (docs/02 §9.18): `identity.fetch_preferences`, `update_preferences`, `update_layout` (patches merged under the row lock by the contract's rules), pushed to the person's other sessions | Appearance, accessibility, keybindings, pane sizes |
| ✅ | 3.7 | Coarse session places (city, country). Done 2026-12-06 (docs/02 §9.19): DB-IP Lite (owner decision), set at sign-in and followed on connect, on sessions and sign-in audit events; deploy needs a volume and `[geoip]` on | Sessions list |
| ✅ | 4.3 | Member list, grouped by role, paged. Done 2026-12-06 (docs/02 §9.20): `directory.fetch_members` with `by_group` puts each member under their most senior hoisted role, everyone else last; within a group by presence as the asker sees it, then name; each group's total (of the matches) with every page. Four reads whatever the page | Members panel and screen |
| ✅ | 4.4 | Workspace order, synced. Done 2026-12-06 (docs/02 §9.21): `directory.reorder_workspaces` keeps the person's own order on their memberships (placed ones as placed, the rest by when they joined), `fetch_my_workspaces` lists in it, `directory.workspaces_reordered` to their other sessions when it changed | Rail drag to reorder |
| ✅ | 4.5 | Leave and kick. Done 2026-12-06 (docs/02 §9.22): `directory.leave_workspace` (not the owner) and `directory.kick_member` (kick_members and a role above theirs; the owner may kick anyone) in one transaction with access forgetting their roles, grants and channel access; `directory.member_left` to the person's sessions. Joined channels (5.2) and followed threads (9.3) join that transaction in their slices | Workspace menu; the rail updates live |
| ✅ | 4.6 | Workspace stats, ownership transfer. Done 2026-12-07 (docs/02 §9.23): `directory.update_workspace` (name, description, icon colour, default channel; manage_workspace) and `directory.transfer_ownership` (the owner, to an admin), `directory.workspace_updated` to every member; `messaging.fetch_workspace_stats` with daily message counts kept in the background from the channel event log (settled steps, one node at a time) | Overview |
| ✅ | 4.7 | Invite by username, people search. Done 2026-12-07 (docs/02 §9.24): `identity.search_people` (start of a confirmed @username or display name, two index ranges, active people only, flagged member/invited for a workspace; rate class `people`), `directory.invite_members` (personal invites: one use, the invitee's alone, 30 days; sorted into invited, members, invited before, not invited), `directory.invite_received` to each invitee, `directory.fetch_my_invites`, `directory.decline_invite` | Invite by username |
| ✅ | 5.2 | Browse, join and leave channels; private channels with their minimal access list. **Part 1 done 2026-12-07** (docs/02 §9.25): `conversation.browse_channels`, `join_channel` and `leave_channel` (a team's), `hide_channel` (a community's), `Channel.joined`/`.hidden`, a team's sidebar lists joined channels, default channels for newcomers (`Workspace.default_channel_ids`), unread follows the sidebar, joined channels leave with the member, the older-teams backfill. **Part 2 done 2026-12-07:** private channels (`CreateChannel.member_ids`, at most 50), their minimal people-only access list (`access.set_channel_access`/`remove_channel_access`; someone new hears `channel_created`), a private channel's member count from its access list, leaving a private channel, a new community's private #moderators | Browse channels, joined channels, private lock |
| ✅ | 5.3 | Channel settings, archive. **Done 2026-12-07** (docs/02 §9.26): `conversation.update_channel` (rename and topic: managers; move: Admins, serialized per workspace, every shifted place in the event, private places only to those who see them), `conversation.archive_channel` (managers, not the default channel, leaves the defaults, once per key) | Topic editing, confirmations |
| ✅ | 5.4 | Channel details. **Done 2026-12-07** (docs/02 §9.26): `conversation.fetch_channel_details` (the channel as the caller sees it, created by, can manage, everyone or up to 500 member ids) | Right panel › channel details |
| ✅ | 5.5 | Personal sidebar sections. **Done 2026-12-07** (docs/02 §9.18): `LayoutState.sections` changed by `UpdateLayout.sections` operations (add, rename, remove, move, place a channel, star), applied in order under the layout row's lock by the contract's `apply_sections` (the same in the apps), synced with `identity.layout_updated` | Custom sidebar sections |
| ✅ | 6.5 | Composer, expanded (server parts it needs). **Done 2026-12-07:** same AST, no new command; remembered per person as `Preferences.composer_expanded` (docs/02 §9.18) | Expanded composer |
| ✅ | 6.6 | Code blocks in the message body. **Done 2026-12-07:** the 6.4 AST already carries code lines and their language; a code block is bounded by the body (500 lines, 8,000 characters) and comes back byte for byte (test) | Code blocks |
| ✅ | 6.7 | Offline: deltas for the cache, outbox replay. **Done 2026-12-07:** deltas (`fetch_channel_deltas`), resume and idempotency keys (6.3) were built; the key window the outbox may replay within is now in the envelope contract (`IDEMPOTENCY_WINDOW_HOURS`, checked against the server's retention; docs/02 offline-first) | Offline queue, cached history |
| ✅ | 2.7 | Durable jobs (before 7.5). **Done 2026-12-07** (docs/02 §7, §9.30): our own Postgres queue `modules/jobs` (owner decision 2026-12-07, instead of Apalis): enqueue in the caller's transaction, `SKIP LOCKED` claims by priority, leases and the rescue of a job whose node stopped, retries with backoff, unique jobs, interval cron (the `jobs.heartbeat` every minute), per-node concurrency and rate, pruning; `kizuna jobs ls / show / retry / cancel / discard` (audited); OpenObserve Jobs dashboard and the discarded-jobs alert | (pins' reminders and scheduled messages need it) |
| ✅ | 7.5 | Pins, saved items, reminders, scheduled messages. **Done 2026-12-07** (docs/02 §9.31): pin/unpin (needs pin; one transaction with the flag, `pin_count`, a seq and the event log; "pinned a message" posted by the pinner; at most 50) and `fetch_pins`; `set_saved` / `fetch_saved` (open or done, paged); reminders as durable jobs (`messaging.saved_reminder`, once); scheduled messages sealed like a message and sent by `messaging.send_scheduled` at their time, once, after a restart too (claimed in the send's transaction); reschedule, cancel, `fetch_scheduled` | Pins panel and button, saved |
| ✅ | 8.2 | Typing. **Done 2026-12-07** (docs/02 §9.27): `messaging.start_typing` (post; no database read or write), throttled to one per 3 s per person and channel in memory, `typing_started` to the channel's subscribers who can see it, not the typer | Typing indicator |
| ✅ | 8.4 | Custom status with expiry. **Done 2026-12-07** (docs/02 §9.28): `identity.set_status` (text sealed with the person's key, expiry ≤ 8 days or never), `Profile.status` on every profile read and `profile_updated`, an expired status left out at read time (no job) | Status editor, status everywhere |
| ✅ | 9.2 | Group DMs. **Done 2026-12-07** (docs/02 §9.29): `open_dm` with more people (exactly that set given again, at most 10), `add_to_group_dm`, `rename_group_dm`, `leave_group_dm` (access gone at commit, place cache forgotten), `dm_updated` per person and `dm_left` | Group DM picker and header |
| ✅ | 9.3 | Threads (threads are channels), thread summaries. **Done 2026-12-07** (docs/02 §9.32): `conversation.create_thread` (once per root; the maker and, from 9.4, the root's author follow; `thread_started` at the channel's seq without moving unread), replies by `send_message` to the thread (own seq and head; the replier follows; the root's author told), `also_to_channel` (a copy in the channel with `sent_from_thread_id`), stored summaries (`recent_author_ids` on the head; `ThreadSummary` in history and deltas; `thread_updated` to the channel), `set_thread_following`; access inherited through SpiceDB `parent`; follows go with a workspace or group DM leave | Thread panel, "12 replies · last 3m ago" |
| ✅ | 9.4 | Followed threads, unread. **Done 2026-12-07** (docs/02 §9.33): `conversation.fetch_followed_threads` (the followed threads the caller can see, newest activity first, cursor, summary, opened root, `unread` and `unread_count`), followed threads in `fetch_read_states` (read from when followed), the root's author follows a new thread; Mark all read is `mark_read` | Threads inbox |
| ✅ | 9.5 | Forum posts, tags, sort. **Done 2026-12-07** (docs/02 §9.34): forum channels (`CREATABLE_KINDS`), a post made by its first message (`send_message` with `new_post`: title, tags; one transaction, idempotent), `conversation.fetch_forum_posts` (pinned first; activity, newest, replies or 👍 votes; tag filter "any of"; cursor; summary, opened first message, votes), `set_forum_tags` (manage), `update_forum_post` (title and tags by the author or a manager, pin by a manager), `thread_created` / `forum_post_updated` / `forum_tags_updated` to the forum's subscribers | Forum grid |
| ✅ | 10.1 | Roles: editor, order, grants. **Done 2026-12-07** (docs/02 §9.35): `access.create_role` / `update_role` / `reorder_roles` / `delete_role`, `set_member_roles` (for good or until a time), `grant` / `revoke` (a role or one person, with ends) through the authz outbox; the role-position rule in application code (nobody changes a role or person at or above their own); `fetch_roles` with member counts, every grant and the caller's position; every member hears each change. The default Guest role is deferred to the guests slice (owner decision) | Roles screens |
| ✅ | 10.2 | Channel access (see, post, manage), mutes. **Done 2026-12-07** (docs/02 §9.36): `access.set_channel_access` / `remove_channel_access` for roles and people, every level, for good or until a time, public channels too (the base role seeing it is what makes it public); `fetch_channel_access` (entries and mutes in force) for managers and muters; `mute_member` / `unmute_member` (an hour, a day, a week; only those below the caller); a property test against `spicedb serve-testing` and the spec | Channel access |
| ✅ | 10.3 | Effective permissions pushed to clients. **Done 2026-12-07** (docs/02 §9.37): `access.fetch_effective_permissions` (capabilities and each visible channel's permissions from the decision cache, each denial with why: not granted, timed out, muted, and until when; owner and position), `access.permissions_changed` to whoever a role, grant, channel access, mute or kick change touched, once SpiceDB has it; every command audited for its check; a permission fuzz against `spicedb serve-testing`: no forbidden command succeeded | Controls hidden or disabled, saying why |
| ✅ | 10.4 | Moderation: bans, timeouts, slow mode, automod. **Done 2026-12-07** (docs/02 §9.38): `access.ban_member` (one transaction: membership ends as banned, roles, grants, channel access and joined channels go, the last hour, day or week of their messages in the workspace deleted, at most 1,000; they can't rejoin by invite) / `unban_member` / `fetch_bans` (with names, and every timeout in force), `access.timeout_member` / `end_timeout` (a sender told `TIMED_OUT`; the member list shows it to moderators), slow mode on `conversation.update_channel` (the offered choices; `RATE_LIMITED` with `retry_after_ms`, `next_post_at_ms` on the send and the channel details; moderators not slowed), automod (`fetch_automod_rules`, `update_automod`: a community's new members' links refused for 10 minutes by default; listed words hold the message for `messaging.fetch_held_messages` / `review_held_message`, approval posting it once as its author); `permissions_changed` after bans, timeouts and ownership transfers; security follow-ups (search_people's invited flags need manage_invites, channel access of senior people and roles, drafts and presence after lost access). Not yet: reports to moderators, announcement channels | Members › kick/ban/timeout, moderation, slow-mode countdown |
| ⬜ | 10.5 | Audit log viewer queries | Audit log |
| ⬜ | 10.6 | Rules screening | Rules before joining |
| ⬜ | 4.8 | Discover and open join (after 4.5, 10.4, 10.6) | Discover |
| ✅ | 11.2 | Previews (thumbnails). **Done 2026-12-07** (docs/02 §9.42): owner decision, the sender's app makes them, the server never decodes: `media.begin_preview` (the uploader's ready, unsent image or video; a video's size, length and BlurHash with it), the preview uploaded as a small file of its own and checked from its header (PNG/JPEG/WebP, 256 KiB, 640 px, the original's shape), `Attachment.preview` / `duration_ms` / `blurhash` on every read, served by `media.authorize_downloads`; no preview: "preview unavailable" | Image previews |
| ✅ | 11.3 | Link unfurls. **Done 2026-12-07** (docs/02 §9.43): owner decision, the server fetches after the send (durable job `messaging.link_cards`, ids only) through a guarded fetcher (public addresses only after DNS and at every redirect, 80/443, 3 redirects, 512 KiB, 5 s, no cookies; 169.254.169.254 refused), reads the head's OpenGraph/Twitter tags and title with html5ever, no images; cards cached per link in memory, stored sealed with the message (`messaging.link_cards`), `Message.link_cards` on every read, `messaging.link_cards_updated` live; admins can turn them off (`Workspace.link_cards_off`) | Link cards |
| ✅ | 11.4 | Files in a channel. **Done 2026-12-07** (docs/02 §9.44): `media.fetch_channel_files` (see): the channel's sent, ready files newest first, 50 a page with a cursor, filtered by kind (images, videos, audio, other), each with its message id, sender and time; previews never listed (they come with their file, now also on `media.Attachment`) | Right panel › files |
| ⬜ | 11.5 | Avatars and workspace icons | Pictures everywhere |
| ✅ | 12.1 | Channel search. **Done 2026-12-07** (docs/02 §9.46): `conversation.search_channels` (every workspace of the caller's or one; ranked by prefix, a word, the topic, anywhere, letters in order; only channels the caller can see, checked best first; each as their channel list carries it), a group DM found by its name in `fetch_dms`; DMs and people from `fetch_dms` / `fetch_members` with a query | Quick switcher (⌘K) |
| ⬜ | 2.5 | Event bus: the JetStream part (before 12.2) | (search indexing needs it) |
| ⬜ | 12.2 | Message search with the permission filter | Search |
| ⬜ | 12.3 | Jump to a message in context | Search results in context |
| ⬜ | 13.3 | Notification preferences, mute, DND | Notifications settings, DND, muted channels |
| ⬜ | 13.4 | Email digest | Digest setting |
| ⬜ | 14.1 | Export my data | Privacy › export |
| ⬜ | 14.2 | Account erasure | Privacy › delete my account |

## 4. Production, compliance, scale, integrations

| Status | Slice | The server gains |
|---|---|---|
| ⬜ | 16.1 | MFA enforced in ZITADEL (with 2.11's off-site copy, this unlocks real data) |
| ⬜ | 16.2 | Corporate SSO through ZITADEL |
| ⬜ | 16.3 | Session policies |
| ⬜ | 14.3 | Retention |
| ⬜ | 14.4 | Legal hold |
| ⬜ | 14.5 | eDiscovery |
| ⬜ | 14.6 | Security dashboard |
| ⬜ | 14.7 | Consents and policies |
| ⬜ | 15.1 | Small-box proof |
| ⬜ | 15.2 | Graceful restart |
| ⬜ | 15.3 | Game days |
| ⬜ | 15.4 | SLOs and alerts |
| ⬜ | 2.8 | Caching: the Valkey L2 (with 15.5) |
| ⬜ | 15.5 | Cluster (same binary) |
| ⬜ | 18.1 | Webhooks |
| ⬜ | 18.2 | Bots |
| ⬜ | 19.1–19.6 | AI agents: principals, delegated grants, MCP server, approvals, activity and kill switch, agents in conversation |

Phase 17 (voice and video) is optional and not sliced yet.

## 5. Follow-ups found while building

Not blocking any slice. Each is picked up when its condition shows up (or with 15.1's small-box proof, whichever comes first).

| Status | Found in | Follow-up | When it matters |
|---|---|---|---|
| ⬜ | 9.4, 9.5 | **Stored sort keys for long lists.** The threads inbox (`conversation.fetch_followed_threads`) and the forum grid (`conversation.fetch_forum_posts`) sort the caller's rows in memory. Give each a stored sort key (last activity; for forums also replies and votes) with a keyset index, so a page reads only its rows | Fine up to thousands of threads per person or posts per forum; needed well beyond that |
| ⬜ | 9.3 | **Batch the thread facts in the authz reconcile.** It reads SpiceDB once per thread's `parent` relationship | Threads in the hundreds of thousands |
| ⬜ | 12.1 | **Fuzzy people and DMs in the quick switcher.** Channels match by letters in order; people and DMs by prefixes only. Letters-in-order or typo-tolerant matching for them needs trigram (`pg_trgm`) indexes on `identity.profiles` (an identity migration) | When people ask for it, or with 12.2's typo tolerance |
