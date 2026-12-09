# Icons used by the identity pages

Copied unchanged from three open-source sets (only renamed to a shared name, so one chat mock-up can draw any set). `build.py` inlines them into the pages. Each folder keeps the set's licence.

| Name here | Tabler 3.56.0 (MIT), outline | Phosphor core 2.1.1 (MIT), duotone | Bootstrap Icons 1.13.1 (MIT), 16 px |
|---|---|---|---|
| at | at | at | at |
| bell | bell | bell | bell |
| bell-off | bell-off | bell-slash | bell-slash |
| check | check | check | check2 |
| chevron | chevron-down | caret-down | chevron-down |
| compass | compass | compass | compass |
| dm | message-circle | chat-circle | chat |
| download | download | download-simple | download |
| file | file-text | file-text | file-earmark-text |
| hash | hash | hash | hash |
| inbox | inbox | tray | inbox |
| lock | lock | lock-simple | lock |
| paperclip | paperclip | paperclip | paperclip |
| plus | plus | plus | plus-lg |
| reply | arrow-back-up | arrow-bend-up-left | reply |
| search | search | magnifying-glass | search |
| send | send | paper-plane-tilt | send |
| smile | mood-smile | smiley | emoji-smile |
| threads | messages | chats-circle | chat-left-text |
| users | users | users | people |

Sources: the npm packages `@tabler/icons`, `@phosphor-icons/core` and `bootstrap-icons`, fetched through jsDelivr on 2026-12-08.

## The icon-weight comparison (D11)

Added on 2026-12-09 by `../../fetch_icons.py` for `../../icon-weights.html`, where the owner compares Phosphor's weights for the three identities before they are locked (docs/04 §8):

| Folder | What |
|---|---|
| `phosphor/<weight>/` | Phosphor core 2.1.1, unchanged and under upstream names (`<name>-<weight>.svg`; regular is `<name>.svg`): every bundled name of docs/04 §8.4 plus `star` in regular, light and duotone; the comparison glyphs in thin and bold too (the context glyphs in each identity's weight and mark weight only); `push-pin` and `bookmark-simple` in fill; `smiley` and `user-circle-plus` in every weight (to draw ours); `warning-circle` in five weights |
| `own/<weight>/smiley-plus.svg` | **Our own drawing** on Phosphor's 256 grid (`../../draw_icons.py`), for `add-reaction` (approved by the owner on 2026-12-09): Phosphor has no smiley-plus. Made from Phosphor's `smiley` face and `user-circle-plus` plus and ring opening in each weight. Not upstream, so it has no upstream hash; `draw_icons.py --check` holds it to its drawing instead |
| `tabler/`, `bootstrap/` | D0's 20 plus `wifi-off`, `arrow-down`, `alert-circle` and (Tabler only: `mood-plus`) `add-reaction`, under our names. Bootstrap has no smiley-plus |
| `manifest.json` | Every mapped Phosphor name in all six weights: upstream path, size and SHA-256 (hex). `icon_files.verify` checks every committed file under `phosphor/<weight>/` against it |

Every file is validated on download and again by `tokens.py --check` (`docs/design/icon_files.py`): Phosphor's root is `viewBox="0 0 256 256" fill="currentColor"` with no size, only `<path d>` children and no stroke; duotone has two paths, the first at `opacity="0.2"`. A file with a DOCTYPE or ENTITY, or over 64 KB, is refused.
