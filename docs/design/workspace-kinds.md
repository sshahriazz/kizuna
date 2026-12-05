# Workspace kinds: Team and Community

Draft 2026-12-05, for the owner's review. Nothing here is built yet. Today `kind` is stored only (owner decision 2026-12-05, slice 4.1); this page defines what it will mean, so later slices don't each invent their own meaning.

Sources: [software design §1.3](../01-SOFTWARE-DESIGN.md) ("One workspace, two flavours"), [database design §5.2–§5.3, §5.9](../03-DATABASE-DESIGN.md), [ROADMAP](../../ROADMAP.md), [the review](../REVIEW-before-phase-2.md) (finding 16 and the owner's answers), [`access::Store::new_workspace`](../../modules/access/src/store.rs), [authz schema](../../contracts/authz/schema.zed), [workspaces.proto](../../contracts/directory/proto/kizuna/directory/v1/workspaces.proto).

**Marking:** anything not already in the docs, ROADMAP or an owner decision is marked **(P)** for proposal.

---

## 1. Definitions

**Team.** A group of people who work together: a company, a department, a project, a club committee. Usually tens to a few thousand people who know each other by name. People arrive because a colleague or an admin invites them, by username or with a link. It is for getting work done: channels per topic, threads, search, and the records an organisation may have to keep (retention, legal hold, export). Everyone can see who else is in it, with their name and title.

**Community.** A group of people who share an interest: an open-source project, a fan group, a book club, a game. It can be large (the design point is 100,000 members) and most members don't know each other, so they often go by nicknames. People arrive through invite links that are passed around. It is for talking and hanging out: presence, reactions, roles that show who's who, forum channels, and moderation tools that keep spam and abuse out.

**Create-form helper text** (under each choice; today the form shows only the labels, [create.rs](../../features/onboarding/src/create.rs)):

- **Team:** "For people who work together. Everyone knows who's who."
- **Community:** "For people who share an interest. Grows by invite links, with roles and moderation."

## 2. Principle: kind sets defaults and presentation, it does not fork the product

The docs already say this: "Both kinds share one data model and one protocol. The flavour only changes defaults and UI emphasis" ([§1.3](../01-SOFTWARE-DESIGN.md)). Made concrete:

1. **Every feature exists in both kinds.** Kind never hides a feature or a setting; at most it moves it lower in a list.
2. **Kind is read at only three moments:**
   - **Creation:** it picks the starting roles, grants, channels and settings written in the create transaction.
   - **When a later slice introduces a new setting:** that slice's migration fills it in for existing workspaces from their kind (for example 10.4's automod rules). After that the value is the owner's, not the kind's.
   - **Presentation:** the client reads it live to order settings, lay out the member list and pick form defaults (invite modal).
3. **Kind is never an access fact.** It stays out of SpiceDB and out of every permission check. Permissions come only from roles, grants and channel access ([schema.zed](../../contracts/authz/schema.zed)), so the two kinds can't drift apart in what they allow.
4. **Kind is never a limit.** Member, channel and role limits ([§2.3](../01-SOFTWARE-DESIGN.md)) are the same for both.

**Fixed versus defaulted.** Recommended: nothing is fixed by kind. One candidate exception is sensitivity (Q6). Joining by invite only is fixed for *both* kinds by the owner's 2026-12-04 decision, not by kind.

**Changing kind after creation (Q1).** Recommended: the owner may change it later (from Overview, with 4.6 `workspace.update`). It updates one column, writes an audit event and a `directory.workspace_updated` event. It changes presentation at once and **rewrites nothing**: roles, grants, channels and settings that were written from the old kind's defaults stay as they are (the owner may have edited them). Reasons: people pick wrong at creation; a small team can grow into a community; and since kind holds no access facts (point 3), nothing in SpiceDB or the authz outbox moves. The Overview screen says plainly: "Changing the kind changes how the workspace looks. It does not change roles, channels or settings."

## 3. Where kind matters

Columns: Team default · Community default · changeable later? · slice that delivers it · storage. "Today" means already built in 4.1.

| Dimension | Team | Community | Changeable later? | Slice | Storage |
|---|---|---|---|---|---|
| **Roles created** | Member (base), Moderator, Admin (today) | Same three (today) | Yes: role editor | 4.1 ✅, 10.1 | `access.roles` |
| **Base role ("Member") capabilities** | `manage_invites` (today) **+ `pin_messages`, `mention_everyone` (P)**, like Slack | `manage_invites` only (today) | Yes: "who can do what" | 4.1 change, 10.1 | `access.workspace_grants` |
| **Moderator / Admin capabilities** | Today's: Moderator manages and pins messages, kicks, bans, times out, views the audit log; Admin everything | Same | Yes | 4.1 ✅, 10.1 | `access.workspace_grants` |
| **Roles shown separately in the member list** (`hoist`) | Off for all roles **(P)** (a directory, not a hierarchy) | On for Moderator and Admin (today, for both kinds) | Yes | 4.1 change, 10.1 | `access.roles.hoist` |
| **Default channels** | #general: everyone sees and posts (today) | #general (today) **+ #announcements: everyone sees, Moderators and Admins post + #rules: everyone sees, Admins post (decided Q3 = C)** | Yes: they are ordinary channels | 4.1 ✅; #announcements at 5.1, announcement kind at 10.4 | `conversation.channels`, `access.channel_access` |
| **Who can invite** | Every member (`manage_invites` on Member, today) | Same | Yes | 4.2, 10.1 | grant |
| **Invite link defaults** | Expires in 7 days, at most 25 uses **(P)**; "Invite by username" shown first (4.7) **(P)** | Expires in 7 days, no use limit **(P)**; link shown first | Per invite always; a workspace default only if owners ask **(P)** | 4.2, 4.7 | Per invite in `directory.invites`; the defaults live in the invite modal, picked by kind (no new column) |
| **How people join** | Invite only (owner decision 2026-12-04) | Invite only | No, for both kinds | 4.2 | n/a |
| **Invite and join rate limits** | Same server limits | Same (needed "before community testers") | Server config | 4.2 | server config |
| **Member identity** | Display name and profile title shown (3.4); workspace nickname allowed but not offered **(P)** | Workspace nickname offered on join and in the member menu; shown instead of the display name **(P)** | Yes, per member | 3.4, nickname: **no slice yet** (propose 4.3) | `directory.members.nickname` (exists, nothing sets it) |
| **Member list layout** | A to Z, with title and presence dot ("member directory is visible", §1.3) | Grouped by hoisted role, online first, lazy (§1.3, §6.3) | Presentation only | 4.3, 8.1 | none (client reads kind) |
| **Presence** | Shown to all members | Shown to all members; above 1,000 members the list shows online members only, offline counted **(P)** | No (presentation) | 8.1 | none |
| **New-member restrictions** | Block links from new members: **off (P)** | **On, `new_member_minutes` = 10 (P)** | Yes: Settings → Moderation | 10.4 | `AutomodRules` (in [catalog.toml](../../contracts/catalog.toml); no table yet) |
| **Word filter** | Off | Off **(P)**; the owner adds words | Yes | 10.4 | `AutomodRules` |
| **Slow mode, reports to moderators** | Available, off | Available, off; open reports shown on Overview **(P)** | Yes | 10.4 | per channel / reports (10.4) |
| **Moderation prominence** | Settings order: Overview, Members, Roles, Channel access, Invites, Retention, Legal holds, eDiscovery, Audit log, … **(P)** | Overview, Members, Moderation, Roles, Channel access, Invites, Audit log, … **(P)** | No (presentation) | 10.4, 14.x | none |
| **@everyone / @here / @channel** | Every member may use them (via base-role `mention_everyone`, row 2) **(P)** | Admins and channel managers only (today's grants) | Yes: the grant | 7.4 (gating), 8.3 (counted on read) | grant |
| **Retention** | "Default retention policies are on" (§1.3), **values not defined anywhere** (Q5) | None: kept until deleted **(P)** | Yes: retention editor | 14.3 (after Phase 16) | `compliance.retention_policies` |
| **Legal hold, eDiscovery** | Available, near the top of settings **(P)** | Available, lower in settings **(P)** | n/a | 14.4, 14.5 | `compliance.legal_holds` |
| **Personal export, erasure** | Same for everyone | Same | n/a | 14.1, 14.2 | n/a |
| **Sensitivity** | `standard` (column default) | `standard` | Q6; **no slice sets it yet** | none yet (propose with 14.3) | `directory.workspaces.sensitivity` (exists) |
| **Search scope** | Channels you can see; `regulated_phi` may opt out of indexing | Same | n/a | 12.1–12.3 | none |
| **Guests** (see only some channels) | Not in the docs; the mock shows a "Guest" role (Q7) | Not planned | n/a | **no slice** | would change the base-role rule |
| **Discovery** (finding a workspace without an invite) | None | None; any public directory would be a new slice and an owner decision | n/a | none | n/a |
| **Scale** | Same limits: 100k members, lazy list above 1,000 (§2.3) | Same | Server config | 4.3, 15.1 | n/a |
| **Notification defaults** | Mentions and DMs **(P)** | Same **(P)**; kind not read | Yes, per person | 13.3 | prefs |
| **Threads and forums** | Thread panel (9.3); forums available | Same; Forum listed first in the create-channel modal **(P)** | n/a | 9.3, 9.5 | none |
| **Integrations, agents** | Admin only (`manage_integrations`); `regulated_phi` may forbid external agents (sensitivity, not kind) | Same | Yes | 18.1, 18.2, 19.x | grant |
| **Session policies** | Available (workspace idle/absolute timeouts) | Available | Yes | 16.3 | 16.3 |

## 4. What changes now and later

**Now (small, before or with 4.2), if the owner agrees:**

- Helper text under the two choices in [create.rs](../../features/onboarding/src/create.rs).
- Create reads kind: [apps/kizuna/src/workspaces.rs](../../apps/kizuna/src/workspaces.rs) passes it as a plain value (modules never call each other, and `access` must not depend on `directory`) to `access::Store::new_workspace`, which picks `DEFAULT_ROLES` by kind (Member's grants, `hoist`) instead of one constant ([store.rs](../../modules/access/src/store.rs)). Tests: a team's Member can pin and mention everyone, a community's can't; SpiceDB agrees.
- Give the sample workspaces in [mock.rs](../../client/core/src/mock.rs) a kind (Kizuna: team; Design guild, Open source, Book club: community) so presentation work has both.
- Docs to update afterwards (by whoever applies this): §1.3 (see conflicts below), docs/03 §5.2/§5.3 defaults, the proto comment "Nothing behaves differently by kind yet", and the 4.1 row of the ROADMAP.

**Later, per slice:**

| Slice | What honours the definition |
|---|---|
| 3.4 Profile | Title shown in team member lists and popovers |
| 4.2 Invites | Invite modal defaults by kind (expiry, max uses); same rate limits for both |
| 4.3 Member list | Layout by kind (A–Z directory vs grouped by role, online first); nickname setting (needs adding to a slice) |
| 4.6 Overview | Shows kind; owner can change it (if Q1 = A), audited, no rewrite |
| 4.7 Invite by username | Shown first in a team's invite modal |
| 5.1 Channels | A community also gets #announcements and #rules (Q3 = C); `Conversation::create_general` becomes "create default channels" taking kind |
| 7.4 Mentions | Nothing reads kind; `@everyone`/`@here` follow the `mention_everyone` grant |
| 8.1 Presence | Online-first ordering and the offline cut-off for big communities |
| 10.1 Roles | Nothing reads kind; the editor shows whatever was written |
| 10.4 Moderation | `AutomodRules` table; created by kind on create; migration fills existing workspaces by kind; settings order by kind |
| 14.3 Retention | Team default policy (per Q5) on create and as a backfill; a sensitivity setting lands here or in Phase 16 (Q6) |
| 14.4–14.5 | Settings order only |
| 12.x, 13.x, 18.x, 19.x | Nothing reads kind |

## 5. Owner decisions (2026-12-05)

Decided: Q1 **A**, Q2 **A**, Q3 **C** (#general, #announcements and #rules), Q4 **A**, Q5 **A**, Q6 **A**, Q7 **A**, Q8 **A** (an invite's defaults follow the kind of the workspace it is made in). The tables above that assumed Q3 = A also get #rules: only Admins post there, everyone sees it. The questions as they were asked:

**Q1. Can the kind be changed after creation?**
- **A.** Yes, by the owner, from Overview (4.6). It changes presentation only; roles, channels and settings stay as they are.
- B. No, it is fixed at creation (simplest; a wrong pick means a new workspace).
- C. Yes, and the owner may also tick "apply the new kind's defaults" (resets roles/automod; more code, risk of undoing their edits).

**Q2. Should a team's base role (Member) start with more rights than a community's?**
- **A.** Yes: in a team every member may also pin messages and use @everyone/@here (as in Slack); in a community only Admins and channel managers may (today's grants).
- B. No: both start with today's grants (members only invite).
- C. Team members also get pin only; @everyone stays with Admins in both.

**Q3. Default channels for a community.**
- **A.** #general plus #announcements (everyone sees, Moderators and Admins post), from 5.1.
- B. #general only, for both kinds (as today).
- C. A, plus a #rules channel that only Admins post in.

**Q4. New-member restrictions by default (10.4).**
- **A.** On in communities ("block links from new members" for their first 10 minutes), off in teams.
- B. On in both.
- C. Off in both; owners turn them on.

**Q5. What does "default retention policies are on" for teams mean (§1.3)?**
- **A.** Nothing is deleted by default in either kind; a team's settings show Retention near the top and its first visit suggests a policy. Reword §1.3.
- B. From 14.3, a new team gets a preset policy (for example messages kept 2 years) that the owner can change or remove.
- C. As B, but the create form asks for it.

**Q6. Sensitivity and kind.**
- **A.** Independent of kind, except that a community can't be `regulated_phi` (health data has no place in an open group). Set by Admins from a setting added with 14.3 or Phase 16.
- B. Fully independent of kind.
- C. Only teams may leave `standard`.

**Q7. Guests (people who see only the channels they're added to).**
- **A.** Not a kind default. Plan it as its own slice after 10.2: today every member holds the base role and so sees every public channel, so a guest needs a model change, not just a role. The mock's "Guest" role stays as sample data until then.
- B. No guests at all; remove the Guest role from the mock when roles go live (removal, so only with your approval).
- C. Add guests now, before 4.2, as a member flag that skips the base role.

**Q8. Invite link defaults (4.2).**
- **A.** Team: 7 days, 25 uses. Community: 7 days, no use limit. Changeable per invite.
- B. Same for both: 7 days, no use limit.
- C. Same for both: 7 days, 25 uses.

## 6. Conflicts found in the docs

1. **"Private by default" for teams** (§1.3) has no meaning elsewhere: joining is invite-only for both kinds (owner, 2026-12-04; ROADMAP 4.2), #general is public in every workspace (4.1), and new channels are public unless made private (docs/03 §5.3). Either it means "not discoverable" (true of both) or "new channels default to private in teams" (not designed). Not used in this definition.
2. **"Join by invite" for communities** (§1.3) reads as if teams join differently; they don't.
3. **"Default retention policies are on" for teams** (§1.3): no default policy or value exists in docs/03 §5.9, retention (14.3) comes after Phase 16, and no row means "keep". See Q5.
4. **Lazy member list "for very large memberships" in communities** (§1.3) versus "lazy above 1,000" for every workspace (§2.3) and ROADMAP 4.3. Treated as kind-independent.
5. **Threads in a side panel (team) and forum channels (community)** (§1.3) are features of both kinds in the ROADMAP (9.3, 9.5). Treated as emphasis only.
6. **Guest role** appears in the mock ([admin model](../../features/admin/src/model.rs), [member list](../../features/people/src/members.rs)) but nowhere in the docs or server defaults (Member, Moderator, Admin). See Q7.
7. **`AutomodRules`** has a stale note in [catalog.toml](../../contracts/catalog.toml) ("no ROADMAP wording yet"); ROADMAP 10.4 now names "block links from new members, word filter". It still has no table in docs/03.
8. **Review finding 16** recommended teams first; the owner chose both for v1 (2026-12-04), which the ROADMAP "Before community testers" note follows. Not a conflict now, but the finding's text still reads as open.
