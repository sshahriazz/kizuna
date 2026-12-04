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
- Server status and diagnostics (Window → Server status).

### Known limitations

- Conversations and people are sample data on a simulated server: nothing you
  write is sent anywhere yet. Live messaging arrives with the server phases
  (see the roadmap).
