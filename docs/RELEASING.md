# Releasing the desktop app

> **Paused** until v2 is usable every day (V4.6): v1's desktop app was archived (task P5; the `ui-v1` git tag keeps it), and every job of the release workflow is skipped (`if: false`; its header says how to restore it). Server releases are the Server image workflow and are unaffected.

How installable builds reach testers and users: versions, the changelog, the
two channels and the release workflow ([`.github/workflows/release.yml`](../.github/workflows/release.yml)).

## Channels

| | dev | prod |
|---|---|---|
| For | testers, while we build | everyone |
| App name | **Kizuna Dev** (amber icon) | **Kizuna** (indigo icon) |
| Talks to | `KIZUNA_DEV_SERVER_URL` | `KIZUNA_PROD_SERVER_URL` |
| Version | `X.Y.Z-dev.N` (N = workflow run) | `X.Y.Z` |
| Started by | every push to `main` (code, not docs), or by hand | pushing the tag `vX.Y.Z` |
| GitHub release | pre-release | release |

Both install side by side, each with its own settings folder and app id
(`app.bitbound.kizuna.dev`, `app.bitbound.kizuna`). The server address is set
at build time (`KIZUNA_DEFAULT_SERVER_URL`); `KIZUNA_SERVER_URL` still
overrides it when the app starts. A dev or prod build without a server address
fails to compile, so a release can't quietly point at localhost.

Release builds leave out everything that is only for us: the Gallery, the
accessibility inspector and the Developer menu (Go to a screen, Network,
Screen state), via `--no-default-features` (the `dev-tools` feature).
`cargo run` and the tests keep them.

## Versions

One SemVer version for the whole workspace: `[workspace.package] version` in
[Cargo.toml](../Cargo.toml). `cargo xtask version` prints it. Before 1.0,
bump the minor version for features and the patch version for fixes.

The app shows its full version (`0.2.0`, or `0.2.0-dev.14`) with the commit in
the title bar, the server status window and Diagnostics, so a tester can say
exactly which build they're on.

## Changelog

[CHANGELOG.md](../CHANGELOG.md) is written for the people who use the app
([Keep a Changelog](https://keepachangelog.com/en/1.1.0/)). With every change
someone will notice, add a line under `## [Unreleased]`, in plain words, in
the same commit: Added, Changed, Fixed, Removed, or Known limitations.

Each GitHub release carries notes made of that changelog section, the commit
list since the previous release of the same channel, and install steps
([deploy/desktop/INSTALL.md](../deploy/desktop/INSTALL.md)). CHANGELOG.md and
SHA256SUMS.txt are attached as files.

## A dev build for testers

Every push to `main` that changes code builds one: about 30–40 minutes later
the pre-release **Kizuna Dev X.Y.Z-dev.N** has every installer, and its notes
show the Unreleased section. A newer push cancels the build of an older one.
Until `KIZUNA_DEV_SERVER_URL` is set, these builds are dry runs (nothing is
published). To build another branch, or again: GitHub → Actions → **Release**
→ **Run workflow**.

Tick **Dry run** to build and package everything without publishing: the
installers stay on the workflow run as artifacts, and it works before
`KIZUNA_DEV_SERVER_URL` is set (they then point at a placeholder address).
Use it to check a change to the packaging. **Platforms** builds only the
ones you list (e.g. `linux-aarch64`, or `macos-arm64,windows-x64`), always as
a dry run: the quick way to test one platform.

## A prod release

```sh
just release 0.2.0          # = cargo xtask release 0.2.0
cargo check                 # refreshes Cargo.lock with the new version
git commit -am "Release 0.2.0"
git tag v0.2.0
git push origin main v0.2.0
```

`cargo xtask release` refuses a version that isn't higher than the current one
and an empty Unreleased section. The workflow refuses a tag that doesn't match
Cargo.toml's version.

## What each release holds

| File | For |
|---|---|
| `Kizuna-X.Y.Z-macos-arm64.dmg` | Macs with Apple silicon |
| `Kizuna-X.Y.Z-windows-x64-setup.exe`, `…-portable.zip` | Windows PCs |
| `Kizuna-X.Y.Z-windows-arm64-setup.exe`, `…-portable.zip` | Windows on Arm |
| `Kizuna-X.Y.Z-linux-x86_64.deb`, `….AppImage` | Linux (Wayland and X11) |
| `Kizuna-X.Y.Z-linux-aarch64.deb`, `….AppImage` | Linux on Arm |

Packaging uses each system's own tools, scripted in [deploy/desktop/](../deploy/desktop/):
`package-macos.sh` (an `.app` with its `Info.plist` and icon, signed, in a
`.dmg`), `package-windows.sh` with `kizuna.nsi` (a per-user NSIS installer:
no administrator prompt, Start menu entry, uninstaller in Settings → Apps)
and `package-linux.sh` (`.deb` via `dpkg-deb`, AppImage via `appimagetool`).
`just package` made the macOS `.dmg` locally; it is archived with v1 and returns with v2's app.

## Signing (later)

Builds are signed ad hoc, so macOS and Windows ask once before the first
launch (INSTALL.md says how). To sign properly:

- macOS: an Apple Developer ID (Apple Developer Program, $99/year). Set
  `MACOS_SIGNING_IDENTITY` for `package-macos.sh` (it already signs with it
  and the hardened runtime), import the certificate in the workflow, then
  notarise with `xcrun notarytool` and staple the ticket.
- Windows: a code-signing certificate, then `signtool` on the .exe and the
  installer.

Certificates go in GitHub secrets, never in the repository.

## Icons

[deploy/desktop/make_icons.py](../deploy/desktop/make_icons.py) draws them
(`just icons`), following each platform's guidelines: Apple's icon grid on
macOS, Fluent on Windows (the mark without a plate, bolder at small sizes),
GNOME's on Linux (a plate with a lip). The mark is two speech bubbles linked
like a chain: 絆, a bond made of conversation.

## Cost

The repository is public, so GitHub Actions minutes are free, macOS and
Windows runners included. (While it was private, macOS minutes counted ten
times and a release cost about 170 of the plan's minutes; if it goes private
again, start dev builds by hand instead of on every push.)
