# Desktop UI v1 (archived)

This is Kizuna's first desktop UI, as it was at the tag `ui-v1` (commit
`fc2b231`): the GPUI app, its UI kit, the Gallery, the feature crates and
v1's design-token outputs. The desktop UI is being rebuilt from scratch as v2
(`docs/CLIENT-WORK.md`); task P5 moved v1 here so v2 starts on a clean
workspace.

**For reading and porting only. It is not built.** The workspace excludes
`archive/` (`Cargo.toml`), and no recipe, CI job or check uses it. The paths
inside these files are v1's paths from before the move.

| Here | Was |
|---|---|
| `apps/kizuna-desktop/` | the desktop app, with its tests, benches, `licenses.json`, `mock-reads.toml` and assets |
| `client/ui-kit/` | the UI kit |
| `client/ui-gallery/` | the Gallery and accessibility inspector |
| `features/*` | the feature crates |
| `docs-design/` | v1's design outputs from `docs/design/`: `tokens.py`, `tokens.json`, `design-tokens.json`, `contrast-report.txt`, `design-language.html`, `build_reference.py` |

To build or run v1, use the tag in a worktree of its own:

```sh
git worktree add ../kizuna-ui-v1 ui-v1
cd ../kizuna-ui-v1 && cargo run -p kizuna-desktop
```

This folder is deleted as soon as nothing ports from it any more (work-list task P6, after K2, K5–K9, S1 and C33); the `ui-v1` tag keeps it in history.
