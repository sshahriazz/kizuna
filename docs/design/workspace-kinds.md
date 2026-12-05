# Workspace kinds: Team and Community

Version 2, **approved by the owner 2026-12-05** (every proposal in it, including #random for teams, the community categories, members creating channels in teams and the Discover listing rules). It replaces version 1 of the same day (its decisions are kept in §10, marked where superseded).

**What changed.** The owner said (2026-12-05):
- a Team is for work and businesses: private, invite only;
- a Community is open and publicly discoverable;
- the two should not have the same structure, the way Slack and Discord are different products;
- Kizuna blends them "the most seamless way possible without losing the flexibility";
- a private community must be possible (a paid feature later);
- privacy, discovery and moderation are to be planned properly.

Version 1's principle ("kind sets defaults and presentation, never features") is too weak for that, so §2 replaces it.

**Marking:** **(P)** marks what was proposed in this version; the owner approved all of it on 2026-12-05.

Sources:
- Kizuna: [software design §1.3](../01-SOFTWARE-DESIGN.md), [database design §5.2–§5.4](../03-DATABASE-DESIGN.md), [ROADMAP](../../ROADMAP.md), [authz schema](../../contracts/authz/schema.zed).
- Discord: Community servers ([enabling Community](https://support.discord.com/hc/en-us/articles/360047132851), [Server Discovery](https://support.discord.com/hc/en-us/articles/360030843331-Enabling-Server-Discovery), [Rules Screening](https://support.discord.com/hc/en-us/articles/1500000466882), [Community Onboarding](https://discord.com/blog/community-onboarding-welcome-your-new-members)).
- Slack: [permissions by role](https://slack.com/help/articles/201314026-Permissions-by-role-in-Slack), [default channels](https://slack.com/help/articles/201898998-set-default-channels-for-new-members).

---

## 1. What we are blending

| | Slack (work) | Discord (community) |
|---|---|---|
| **Getting in** | Invited, or anyone with an approved email domain; workspaces are never listed publicly | Invite links; a Community server can apply to be listed in Server Discovery (Discord asks for ≥ 1,000 members, ≥ 8 weeks old, clean names, 2FA for moderators) |
| **Your channel list** | Only the channels **you joined**. You browse public channels and join or leave them. New members are put in #general (always) and the admin's "default channels" | **Every channel your roles let you see**, in the server's order. You can mute or hide channels; Community Onboarding lets newcomers pick channels |
| **Grouping** | No workspace-wide groups by default: each person makes **their own sidebar sections** | **Categories** made by admins, the same for everyone (collapse is personal); a category can also carry permissions |
| **Who makes channels** | **Every member** (not guests) by default; owners can restrict it. Renaming and archiving belong to admins and the channel's managers | Only roles with **Manage Channels** (admins) |
| **Starting channels** | #general (everyone is in it and can't leave) | #general; turning Community on adds a rules channel and a moderator-only updates channel |
| **Newcomers** | No screening; colleagues are trusted | Verification level, **Rules Screening** (agree to the rules before you can talk), Onboarding questions, AutoMod |
| **Identity** | Real names, titles, a member directory | Nicknames per server, roles shown in the member list |

## 2. The principle: one engine, two shapes

Kizuna keeps **one data model, one protocol, one permission system**: channels, categories, roles, grants and channel access lists in SpiceDB. On top of it, a workspace's kind decides three things:

1. **Template.** What is created with the workspace: channels, categories, roles and grants. It is written once, at creation; afterwards it is ordinary data the owner may change.
2. **Settings.** Stored per workspace. Their starting values come from the kind, and each kind allows only some values. These hold the structural differences: who may get in, how the channel list works, who creates channels. The owner changes them in Workspace settings within what the kind allows.
3. **Presentation.** The client reads the kind live, for example to lay out the member list, order the settings and word the forms.

This is how the blend stays seamless *and* flexible:
- Every capability exists once, in the engine. A team can still have categories, and a community can still let members make channels by granting a role.
- Each kind still *feels* like the product it imitates from the first minute.
- Kind is still **never an access fact**: permissions come only from roles, grants and access lists. A workspace's visibility is a directory setting checked when someone joins, not a SpiceDB relationship.

## 3. Team and Community, side by side

| | **Team** (work, business) | **Community** (open) |
|---|---|---|
| **Visibility** (setting) | **Private** only: invite links and invite by username (4.7). Never listed. Later, perhaps, joining with a verified email domain **(P, no slice)** | **Public** (default): listed on the server's Discover page; anyone signed in may join after the newcomer steps. **Private**: invite only, not listed. Possible from the start; **may become a paid feature later** (owner, 2026-12-05) |
| **Channel list** (setting `channel_list`) | **Joined** (Slack): the sidebar shows the channels you're in. Browse all public channels and join or leave them (5.2). Everyone is in #general and can't leave it; admins pick other **default channels** that newcomers are put in | **All** (Discord): the sidebar shows every channel you can see, in the workspace's order; you can mute a channel, or hide it (5.2) |
| **Categories** | Available, none made at creation **(P)**. Each person groups their own sidebar into **personal sections** (new slice 5.5) | Made at creation **(P)**: **Information** (#rules, #announcements) and **Text channels** (#general). Admins add and order more; collapsing is personal |
| **Starting channels** (template) | #general (everyone posts). **#random** (everyone posts; a place for non-work chat) **(P)** | Information: **#rules** (everyone sees, Admins post), **#announcements** (everyone sees, Moderators and Admins post). Text channels: **#general**. With 5.2, **#moderators** (private: Moderators and Admins) **(P)** |
| **Who creates channels** (setting, as grants) | **Every member** may create public and private channels (Slack's default). The creator manages their own channel; Admins manage all **(P)** | **Admins** (Manage channels). Moderators keep order in conversations, not in the structure **(P)** |
| **Who creates categories** | Admins (the workspace's shared structure; members use personal sections) | Admins |
| **Base role "Member"** (template) | Invite, create channels, pin, @everyone/@here (owner decision Q2, plus channel creation) | Invite only |
| **Getting in** | Invite → join (4.2, built) | Public: Discover or a link → preview → **join** → **rules screening** (agree to #rules) → in. Private: invite → join → rules screening if turned on |
| **Newcomers** (settings) | No screening; new-member restrictions off | Rules screening **on**; links blocked for new members' first 10 minutes (owner decision Q4); slow mode available |
| **Identity** | Display name and title, A–Z member directory | Nickname offered on join; member list grouped by role, online first |
| **Records** | Retention, legal hold and eDiscovery near the top of settings | Moderation near the top of settings |

**Changing kind** (owner decision Q1, kept):
- The owner may change the kind later, from Overview (4.6).
- What changes at once: presentation, and the **allowed values** of the settings. A community made into a team becomes private (it leaves Discover); a team made into a community stays private until the owner makes it public.
- Templates are never rewritten: channels, categories and grants stay as they are.

## 4. Categories in detail

- **A category is a shared, ordered group of channels in a workspace**, made by Admins. It has a name (≤ 50 characters, unique in the workspace) and a position. Collapsing one is personal and syncs between your devices (3.6).
- **A category carries no permissions.** Access stays on each channel. That is simpler and safer than Discord's category sync, where moving a channel silently changes who can see it. Later, the category menu can offer "Make every channel here private to …" as a one-off action that writes the channels' access lists **(P)**.
- **Personal sections** (Slack's model) are separate from categories. A person groups the channels in their own sidebar (for example "Clients", "This sprint") without changing anyone else's. They sync between their devices and are available in both kinds, but a team's sidebar shows them by default (new slice **5.5**).
- **Sidebar order:**
  - **Team:** your starred channels and personal sections, then "Channels" (the ones you joined, A–Z), then direct messages.
  - **Community:** the workspace's categories in the Admins' order, uncategorised channels first, then direct messages.

## 5. Who creates channels, and why

- **Team: every member, as in Slack.** People at work organise their own projects; making them ask an admin for each channel slows them down, and Slack's default proves it works. The person who creates a channel becomes its manager (rename, topic, archive, its access list). Admins manage every channel. An owner who wants control removes the grant from Member in the role editor (10.1).
- **Community: Admins, as in Discord.** In an open group with strangers, channel spam and impersonation (#official-announcements) are real risks, and the shape of the space is part of the community's identity.
- **Engine change:** a new capability, **`create_channels`**, separate from `manage_channels`. In a Team, Member gets `create_channels`; in a Community, Admin has it. `manage_channels` stays "manage every channel" (Admins). A channel's creator gets `manager` on that channel. The capability goes into the authz schema and the default grants in slice 5.1.

## 6. Privacy, discovery and moderation: the plan

Opening communities to strangers is only safe with moderation in place, so they ship together, before community testers, after Milestone A (two people chat):

| Order | Slice | What | Why here |
|---|---|---|---|
| 1 | **5.1** Channels and categories (next) | Templates by kind (§3); `create_channels`; the `channel_list` and `visibility` settings stored with their defaults (public communities are still invite-only until 4.8, see below) | The structure every later step needs |
| 2 | **5.2** Browse, join and private channels | Team: browse and join or leave public channels, default channels. Community: hide channels. Both: private channels; #moderators for new communities | Completes the Slack and Discord channel models |
| 3 | 6.1–6.3, 2.11 | Messaging; Milestone A done | Unchanged |
| 4 | **4.5** Leave, kick (and ban) | Bans exist in access since 2.9; the UI and the live drop come here | Needed before strangers can join |
| 5 | **10.4** Moderation | Timeouts, slow mode, delete others' messages, reports to moderators, new-member link block, word filter | Already planned to come forward before community testers |
| 6 | **10.6** Rules screening (new) | A newcomer to a community sees #rules and agrees before they can post, react or DM; Admins turn it on or off; "Agreed to the rules" in the member's details | Discord's main defence for open servers |
| 7 | **4.8** Discover and open join (new) | The Discover page: public communities on this server, searchable by name and description, with member count and icon. Preview → Join without an invite. Owners set Public or Private. Server admins can hide a community from Discover | Last, because it opens the door |

**Listing rules for Discover (P):**
- The community is Public.
- It has a description.
- Rules screening is on.
- It is at least 1 day old.
- The owner's email is verified (already required to sign up).
- It isn't hidden by a server admin.

Discord's thresholds (1,000 members, 8 weeks) suit one global directory. A self-hosted server's Discover lists only that server's communities, so a lower bar is enough. The owner can set the thresholds in the server config.

**Safety for open joining (P):**
- Join is rate limited per account and per address, like invites.
- Banned people can't rejoin.
- Joining is refused while a community is hidden.
- Audit events record joins.

**Private communities:**
- Built in 5.1 as a setting value; free for now.
- "Paid later" needs a billing design that doesn't exist yet. When it does, the setting checks the plan. Nothing else changes.

## 7. What 5.1 delivers (revised)

**Templates:**
- Team: #general and #random, no categories.
- Community: the Information and Text channels categories with #rules, #announcements and #general.
- `Conversation::create_general` becomes "create the default channels" for a kind.
- `access::Store::new_workspace` picks the default roles and grants by kind (Q2 and §5).

**Engine:**
- `conversation.categories`.
- Create channel and create category (`conversation.create_channel`, `conversation.create_category`), checked against `create_channels` and `manage_channels`.
- A new channel reaches **every member who can see it**, live: the first event fanned out to a workspace's members.
- The fetch of a workspace's channels and categories.

**Settings stored:**
- `visibility` (team: private; community: public by default), with no effect yet: joining stays by invite until 4.8.
- `channel_list` (team: joined; community: all). Until 5.2 adds joining channels, a team's sidebar shows every channel the person can see, as in a community.

**App:**
- The sidebar from the server: a community's categories, a team's flat list.
- The create dialog, live; Private, Forum and Announcement stay "Coming soon" as now.
- The channel header: name, topic and member count.

Existing dev workspaces keep their #general; templates apply to new workspaces only.

## 8. Changes to other documents (made 2026-12-05)

- **[software design §1.3](../01-SOFTWARE-DESIGN.md):** replace "the flavour only changes defaults and UI emphasis" with §2's three layers. "Private by default" becomes "private and invite only"; "join by invite" for communities becomes "public and discoverable, or private".
- **ROADMAP:**
  - add 4.8 (Discover and open join), 5.5 (Personal sidebar sections) and 10.6 (Rules screening);
  - move 4.5 and 10.6 into the "before community testers" group;
  - revise the 5.1 and 5.2 rows to §7 and §6.
- **[docs/03](../03-DATABASE-DESIGN.md):**
  - `directory.workspaces.settings` gains `visibility` and `channel_list`;
  - `conversation.channel_members` also records which public channels a team member joined (5.2);
  - the authz schema gains `create_channels`.

## 9. Open points (decide later, not blocking 5.1)

- Joining a team with a verified email domain: wanted? (Slack offers it.)
- Pricing of private communities: when billing is designed.
- A signed-out, public web page for Discover (search engines): not planned; Discover is for signed-in people.

## 10. Earlier decisions (version 1, 2026-12-05)

- **Q1 A** (kind changeable, nothing rewritten): kept.
- **Q2 A** (team members also pin and use @everyone): kept, and team members also create channels (§5).
- **Q3 C** (community gets #general, #announcements, #rules): kept, now in categories (§3).
- **Q4 A** (new-member restrictions on in communities): kept.
- **Q5 A** (nothing deleted by default): kept.
- **Q6 A** (a community can't be `regulated_phi`): kept.
- **Q7 A** (guests as their own later slice): kept.
- **Q8 A** (invite defaults by kind): kept, and built in 4.2.
- **Superseded:**
  - "Kind never hides a feature; nothing is fixed by kind": replaced by §2's three layers.
  - "How people join: invite only for both kinds": replaced by §3's visibility (team private; community public or private).
  - "Discovery: none": replaced by §6.
