# Changelog

What changed in each release of the Kizuna desktop app, for the people who
use and test it. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

Add a line under **Unreleased** with every change people will notice, in
plain words. Dev builds show the Unreleased notes; `cargo xtask release X.Y.Z`
turns them into the release's notes (see [docs/RELEASING.md](docs/RELEASING.md)).

## [Unreleased]

### Added

- The whole app, clickable: workspaces, channels, direct messages, threads,
  pins, files, reactions, search, the quick switcher, people and presence,
  notifications and Do not disturb, settings and onboarding.
- A rich-text composer with formatting, mentions, emoji and slash commands.
- Keyboard first: every action has a shortcut (⌘/ or Ctrl+/ lists them), and
  everything works with a screen reader.
- Light, dark and high-contrast themes that follow the system, and the
  system's text size and reduced motion.
- Server status and diagnostics (Window → Server status), including the
  protocol version the app and the server agreed on.
- A real connection to the Kizuna server: dev builds connect to the dev
  server (kizuna-dev.bitbound.app) when they start. The status bar shows
  whether you're connected and the round trip in milliseconds, and the
  launch screen waits for the connection (Retry tries again at once).
- If the connection drops, the app says so, shows "Reconnecting" over each
  screen, and comes back by itself; messages you send meanwhile wait and go
  out when it's back.
- "Slow down": if you send too fast, the status bar counts down until you can
  send again, and screen readers hear it once.
- "Update Kizuna": if the server no longer accepts your version, the app
  says which version you need and links to the download.
- Sign in, and create an account: the app opens your browser at your
  server's sign-in page, where you use a passkey or password (Kizuna never
  sees your password), then brings you back. A new account picks its
  @username once, right after signing up. A new account confirms its email
  address with a code before its first sign-in.
- You stay signed in: the app keeps your session in the system's keychain
  for up to 90 days after you last used it. If it ends (it expired, you
  signed out on another device, or an admin turned your account off), the
  app takes you back to sign-in and says why. Sign out ends it on the
  server too.
- Settings → Sessions and devices shows where you're really signed in, this
  device first, with each device's app version and when it was last used.
  Revoke one, or sign out of all the others: they're signed out at once,
  and what the app kept of your account on them is wiped.
  The list updates by itself when you sign in or out somewhere else.
- If your account is turned off, you're signed out everywhere within 10
  minutes.
- Create a workspace on the server: a Team or a Community, with a
  #general channel ready. It appears at once on your other devices. On
  servers where only admins may create workspaces, everyone else is told so
  up front instead of being shown a form.
- Your real workspaces lead the rail; the made-up ones stay below them,
  marked "Sample", so you can keep looking around.
- Invite people to a workspace: Invite people (in the workspace menu, or
  under an empty channel) makes a link to share, lasting from 30 minutes
  to forever and usable by 1 to 100 people or any number. A team's links
  start at 7 days and 25 people, a community's at 7 days with no limit.
  Workspace settings → Invites lists the links that still work, who made
  them and how often they've been used; revoke one to stop it.
- Join with an invite: paste the link or type its code (like
  8XK2-PQ7M-4D9R) and see the workspace, who invited you and how many are
  in it before you join. No account yet? Create one in your browser, and
  you join as soon as you're back. Expired, used-up or revoked links say
  so, and whom to ask for a new one.
- Channels in your real workspaces. A team starts like Slack, with
  #general and #random, and every member may create channels. A community
  starts like Discord, with an Information category (#rules and
  #announcements, where only admins or moderators post) and Text channels
  (#general), and only admins create channels. Categories fold away, a
  category's + creates a channel right in it, and the channel header shows
  the topic and how many members can see it. New channels appear for
  everyone at once.
- Send and receive messages in your real workspaces. Type in the channel
  and press Enter (Shift-Enter for a new line); everyone in the channel
  sees it at once, in the same order, with your name. When someone joins
  by invite, #general says so. Messages are stored encrypted.
- A channel's history: scroll up for earlier messages, all the way to the
  channel's first ("This is the start of #general."), with what you're
  reading kept in place as they load. Days are divided (Today, Yesterday,
  the weekday, then the date). Scrolled away from the newest, **Jump to
  present** takes you back and counts what arrived meanwhile. After a
  reconnect the channel catches up on what you missed.
- A message sent just as the connection drops is never posted twice: when
  the app sends it again, the server recognises it.
- Sending in your real workspaces no longer waits: your message shows at
  once, faded, with "Sending…" under it, and you can keep writing and
  sending. When the server has it, it turns solid. If it can't be sent, it
  says "Couldn't send." and why, with **Retry** and **Delete** (also in its
  actions: Enter on it in the list), and screen readers hear it once.
  Retrying never posts it twice, even if it did get through.
- Anyone who signs up can now create their own workspace and owns it;
  servers can still limit this to admins.

### Changed

- Workspace settings: Channel permissions is now **Channel access**. Share
  a channel the way you share a document: add roles or people, choose Can
  see, Can post or Can manage, for good or for a day or a week. A channel
  is public when Member (everyone) is on its list. To quiet someone in one
  channel for a while, mute them there. Roles lists the 13 things a role
  can do ("Who can do what"). Allow and deny overwrites are gone.
- The workspace owner is a person, not a role: there's no Owner role any
  more. Members and profiles mark the owner, and Workspace settings →
  Overview shows who it is, with Transfer ownership (to an admin).

### Known limitations

- In your real workspaces, plain-text messages, channels, invites and
  history are real; replies, threads, reactions, editing, files, search,
  direct messages, unread marks and the "New messages" line come later (see
  the roadmap). The workspaces marked "Sample" are still made up, answered
  on your device: nothing you write there is sent anywhere.
- Messages on their way, or that couldn't be sent, are kept only while the
  app is open: quit, and they're gone (a lasting outbox comes later).
- Sessions don't show a place (city, country) yet.
- The app connects to the one server it was built for; servers you add in
  the server picker are listed and checked but can't be used yet.
- macOS may ask to let Kizuna use its keychain item after an update
  (builds aren't signed yet): choose Always Allow.
- Builds aren't signed yet: macOS and Windows ask once before the first
  launch (the install notes say how).
