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

### Known limitations

- Only the connection is real so far. Conversations and people are still
  sample data, answered on your device: nothing you write is sent anywhere
  yet, and there is no sign-in. Live messaging arrives with the server
  phases (see the roadmap).
- Builds aren't signed yet: macOS and Windows ask once before the first
  launch (the install notes say how).
