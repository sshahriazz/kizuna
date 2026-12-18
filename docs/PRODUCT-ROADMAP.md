# Kizuna product roadmap: from foundations to a complete Slack + Discord platform

Agreed with the owner on 2026-12-18. The full feature list, with each feature's status, is [PRODUCT-FEATURES.md](PRODUCT-FEATURES.md); the desktop gaps and their fix batches are [design/v2-gap-audit.md](design/v2-gap-audit.md). This page says where the product is going, in what order, and how the work is done. When it and an older plan disagree, this page wins.

## What Kizuna is

One account, one app, two kinds of space:

- **Teams** work like Slack: private, invite-only, built for getting work done (threads, @here, reminders, scheduled and saved messages, search, compliance).
- **Communities** work like Discord: public or private, role-based, social (roles, Discover, automod, forums, events, custom emoji, voice later).

Unified across both: one rail, one DMs list, one inbox, one search, one set of keyboard shortcuts. Each space can show you differently (nickname, avatar, status), and a community never sees which teams you are in.

## Our edge (owner, 2026-12-18: all four)

1. **Self-hosted and open source.** One binary on a small box, OSI licences only; people own their data.
2. **Native, fast and accessible.** A keyboard-first GPUI desktop app with three identities (Matsuri, Washi, Sumi), not an Electron feel.
3. **Work and community in one place, privately.** Per-space identity and a privacy wall between Teams and Communities.
4. **AI agents as members.** Agents with scoped, audited rights through the Zanzibar access model.

## The phases

The foundations (server, contracts, client core, kit, the v2 shell) are built. What is left is making every feature full and right.

| Phase | Goal | What it holds | Done when |
|---|---|---|---|
| **A. Daily driver** (now) | A small group uses Kizuna every day instead of Slack or Discord | The gap audit's P0 and P1 batches (1–6, 10, then 7–9); V5 offline and resilience; the 2026-12-18 decisions (Copy link, Mark unread, Forward; the messaging-extras server slices; swatch picker; shared people picker, A–Z sort, drag reorder; retrying set-state commands; "Can't connect" with Retry; notification sounds); the keyboard shortcuts sheet (⌘/); the Server status and diagnostics window; the Developer menu in local and dev builds only; what docs/04 promises (expanded composer, folding long code blocks, image viewer, ⌥↑/↓ between channels) | 5–10 people use it daily for two weeks; every bug they hit is fixed |
| **B. Slack-grade work** | Teams can run on it | Search you trust (filter pickers, recent searches, jumps); files browser and link previews; announcement channels (server part left in 10.4); **shared channels** between workspaces of one deployment; **workflows-lite** (recurring messages, simple "when X, post Y" rules per channel) | A team works a full week in it without falling back |
| **C. Discord-grade community** | Communities can run on it | **Events** (schedule, RSVP, reminders); **custom emoji and stickers** per community, usable by role; **community onboarding** (questions that give roles and channels, growing from rules screening); community insights | A community runs its week in it |
| **D. Mobile** (starts after B, runs beside C) | Kizuna on the phone | Flutter mobile on the shared client core (ADR 038); push notifications back on; then Flutter web | Daily use from the phone |
| **E. Production and trust** | Real organisations can rely on it | MFA, corporate SSO, session policies (16); off-site backups (R2); small-box proof, graceful restart, SLOs, cluster (15); compliance (14: retention, legal hold, eDiscovery, consents) **with their admin pages** | A real organisation signs on |
| **F. Platform** | Others build on it | Webhooks, bots and slash commands, the integrations page (18); AI agents as members (19) | A bot and an agent run in a real workspace |
| **Calls** (after D and E) | Talk, not only type | Voice channels, huddles, screen share; self-hosted LiveKit (Apache-2.0) on its own media node, since the 1 vCPU app node can't carry media (17) | A huddle and a voice channel work across desktop and mobile |

## Smaller decisions (owner, 2026-12-18)

- **Consent switches:** only for things we really collect. No switch until the thing exists (crash reports, if added later, come with theirs).
- **Compliance admin pages:** built with Phase E; "coming soon" until then.
- **Developer menu:** back, in local and dev builds only, never in releases (jump to screens, simulate states, render counts), so the owner can check UI quickly.

## How we work (so nothing goes missing again)

1. **[PRODUCT-FEATURES.md](PRODUCT-FEATURES.md) is the single list.** Every task names the feature rows it finishes; a feature is ✅ only when a person can use it in the app.
2. **Vertical slices.** A task delivers a feature end to end: server, client, design, tests.
3. **No silent deferral.** A v1-sample or docs/04 feature never moves to a follow-up row without the owner's OK. "Coming soon" only where the server truly lacks it.
4. **The owner looks at every batch** (about 10 minutes in a dev build) before it lands; reviewers compare against the `ui-v1` sample screen by screen.
5. **Visual evidence:** the owner runs `just shots` for touched screens, since agents can't open windows.
6. **A weekly demo:** what landed, what is next, the decisions needed.
