# Icons

Written by `docs/design/kit_icons.py`; do not edit by hand.

@phosphor-icons/core **2.1.1** (MIT, Copyright (c) 2023 Phosphor Icons, https://github.com/phosphor-icons/core):
one library for every identity, which picks only the weight (docs/04 §8). The files are
upstream bytes, never edited, renamed to our names; `add-reaction` is ours, drawn on Phosphor's
grid by `docs/design/identity/draw_icons.py` (approved by the owner on 2026-12-09).

Folders: `light/`, `regular/`, `fill/`, `duotone/`. Every bundled icon ships in each outline weight a built-in identity draws
(its weight and its mark weight; regular always), because the identity switch is one redraw;
`fill/` holds only the active set (`pin`, `bookmark`). The kit embeds them
(`kizuna_ui_kit::icon::Assets`, served as `icons/<weight>/<name>.svg`). `manifest.json` holds
each file's SHA-256 and its upstream name; `LICENSE` is Phosphor's, shipped in the app's
notices.

**Adding an icon:** check that Phosphor 2.1.1 has it, add a row to
`docs/design/icons.py` (`MAPPING`) and docs/04 §8.4, fetch it in every weight
(`docs/design/identity/fetch_icons.py` records the hashes), regenerate the tokens
(`KIZUNA_UPDATE_TOKENS=1`, which adds it to `Icon`), run this folder's generator
(`python3 -I docs/design/kit_icons.py`) and the kit's tests.

| Our name | Phosphor | Source |
|---|---|---|
| `hash` | `hash` | upstream |
| `lock` | `lock-simple` | upstream |
| `dm` | `chat-circle` | upstream |
| `threads` | `chats-circle` | upstream |
| `forum` | `chat-centered-text` | upstream |
| `inbox` | `tray` | upstream |
| `bookmark` | `bookmark-simple` | upstream |
| `compass` | `compass` | upstream |
| `users` | `users` | upstream |
| `user` | `user` | upstream |
| `at` | `at` | upstream |
| `search` | `magnifying-glass` | upstream |
| `settings` | `gear` | upstream |
| `sidebar` | `sidebar-simple` | upstream |
| `server` | `hard-drives` | upstream |
| `chevron` | `caret-down` | upstream |
| `chevron-up` | `caret-up` | upstream |
| `chevron-left` | `caret-left` | upstream |
| `chevron-right` | `caret-right` | upstream |
| `arrow-down` | `arrow-down` | upstream |
| `arrow-up` | `arrow-up` | upstream |
| `send` | `paper-plane-tilt` | upstream |
| `paperclip` | `paperclip` | upstream |
| `smile` | `smiley` | upstream |
| `add-reaction` | `smiley-plus` | ours (draw_icons.py) |
| `reply` | `arrow-bend-up-left` | upstream |
| `pencil` | `pencil-simple` | upstream |
| `trash` | `trash` | upstream |
| `dots` | `dots-three` | upstream |
| `pin` | `push-pin` | upstream |
| `copy` | `copy` | upstream |
| `link` | `link` | upstream |
| `file` | `file-text` | upstream |
| `photo` | `image` | upstream |
| `download` | `download-simple` | upstream |
| `external-link` | `arrow-square-out` | upstream |
| `phone` | `phone` | upstream |
| `clock` | `clock` | upstream |
| `hourglass` | `hourglass` | upstream |
| `cloud-off` | `cloud-slash` | upstream |
| `wifi-off` | `wifi-slash` | upstream |
| `refresh` | `arrows-clockwise` | upstream |
| `loader` | `circle-notch` | upstream |
| `tag` | `tag` | upstream |
| `sort` | `arrows-down-up` | upstream |
| `filter` | `funnel` | upstream |
| `text` | `text-t` | upstream |
| `list-bullets` | `list-bullets` | upstream |
| `list-numbers` | `list-numbers` | upstream |
| `quote` | `quotes` | upstream |
| `code-block` | `code-block` | upstream |
| `bold` | `text-b` | upstream |
| `italic` | `text-italic` | upstream |
| `strikethrough` | `text-strikethrough` | upstream |
| `code` | `code` | upstream |
| `cut` | `scissors` | upstream |
| `paste` | `clipboard` | upstream |
| `paste-text` | `clipboard-text` | upstream |
| `select-all` | `selection-all` | upstream |
| `check` | `check` | upstream |
| `circle-check` | `check-circle` | upstream |
| `alert-circle` | `warning-circle` | upstream |
| `alert-triangle` | `warning` | upstream |
| `info-circle` | `info` | upstream |
| `help-circle` | `question` | upstream |
| `x` | `x` | upstream |
| `minus` | `minus` | upstream |
| `plus` | `plus` | upstream |
| `bell` | `bell` | upstream |
| `bell-off` | `bell-slash` | upstream |
| `moon` | `moon` | upstream |
| `calendar` | `calendar-blank` | upstream |
| `sun` | `sun` | upstream |
| `device-desktop` | `desktop` | upstream |
| `device-mobile` | `device-mobile` | upstream |
| `world` | `globe` | upstream |
| `keyboard` | `keyboard` | upstream |
| `text-size` | `text-aa` | upstream |
| `accessible` | `person-simple-circle` | upstream |
| `eye` | `eye` | upstream |
| `eye-off` | `eye-slash` | upstream |
| `logout` | `sign-out` | upstream |
| `shield` | `shield` | upstream |
| `ban` | `prohibit` | upstream |
| `user-x` | `user-minus` | upstream |
| `user-plus` | `user-plus` | upstream |
| `mail` | `envelope-simple` | upstream |
| `history` | `clock-counter-clockwise` | upstream |
| `plug` | `plug` | upstream |
| `robot` | `robot` | upstream |
| `power` | `power` | upstream |
| `activity` | `pulse` | upstream |
| `paw` | `paw-print` | upstream |
| `food` | `fork-knife` | upstream |
| `car` | `car` | upstream |
| `ball` | `soccer-ball` | upstream |
| `bulb` | `lightbulb` | upstream |
| `heart` | `heart` | upstream |
| `flag` | `flag` | upstream |
