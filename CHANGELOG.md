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

### Known limitations

- Only the connection and signing in are real so far. Conversations and
  people are still sample data, answered on your device: nothing you write
  is sent anywhere yet. Joining a workspace by invite and creating one are
  still samples too. Live messaging arrives with the server phases (see the
  roadmap).
- The app connects to the one server it was built for; servers you add in
  the server picker are listed and checked but can't be used yet.
- macOS may ask to let Kizuna use its keychain item after an update
  (builds aren't signed yet): choose Always Allow.
- Builds aren't signed yet: macOS and Windows ask once before the first
  launch (the install notes say how).
