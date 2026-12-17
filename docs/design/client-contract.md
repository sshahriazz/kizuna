# The client contract: from mock screens to live data

Every screen of the desktop app was built against mock data first (ROADMAP slices 1.10 and 1.11). This note says how the screens are wired to the server, slice by slice, without losing a feature the mock shows and without defining the same data or command twice. The architecture behind it: [software design §6.1](../01-SOFTWARE-DESIGN.md) (layers, stores, keeping the mock honest) and [architecture §15](../02-ARCHITECTURE.md) (client runtime).

## The rule: one fact, one owner, one path

1. **Every piece of data is an entity with exactly one owner.** A channel, a member, a message, a read position: each has one owning **store** in the client (the single source of truth the screens read) and one owning **context** on the server (identity, directory, access, conversation, messaging, readstate, media, …; the schemas of the [database design](../03-DATABASE-DESIGN.md), later one contract crate each).
2. **The server speaks in entities, never in screens.** Events are entity-level (`conversation.channel_updated`), never screen-level ("refresh the sidebar"). Each event updates exactly one entity, so exactly one store applies it. Screens never receive events; they read stores and redraw when a store changes.
3. **What several screens show is derived once.** An unread dot appears on the rail, the sidebar, the switcher and the window title; a member count in the channel header, the details panel and the invite preview. Each such value is a **derived** value with one definition in the store layer, and every screen uses that definition. Two screens can't disagree about "unread" because there is only one "unread".
4. **Commands are mutations; queries fetch pages.** A command (`conversation.create_channel`) is idempotent, gets a reply and causes entity events; the client applies it optimistically and reconciles on the reply. A query (`messaging.fetch_history`) returns entities that go into the same stores as pushed events. Out-of-band HTTP (sign-in callback, uploads) are **endpoints**. Client-only state (window position, recent emoji, this device's notification switches) is **local** and never touches the server; anything that should follow the person to their other devices (theme, pane sizes, collapsed categories) is an entity instead.
5. **The backend swaps whole.** The app runs on the mock backend or on the live one, never a mix (software design §6.1). Commands the server doesn't implement yet answer `UNAVAILABLE`, which the screens already show as their error state.

## The two files, and the check that holds them together

> **Archived with v1 (task P5):** `ledger.toml`, `mock-reads.toml` and the ledger test below are in `apps/kizuna-desktop/` at the `ui-v1` git tag only and no longer run, and `transition-ledger.md` is frozen at `ui-v1`. **In v2:** `cargo xtask check-catalog` keeps `contracts/catalog.toml` consistent (T0; and, since T4, what a done slice ships is spelled by a contract const: its commands, queries and events by name, an HTTP-only command, marked `http = "/path"`, and an endpoint by its path). `just ledger` (`cargo xtask ledger`, T4) reports coverage: which entries the shipped client code has a path for (a contract const it names; for entities, derived values and local state a doc comment saying ``the catalog's `X` ``), which derived values and local state nothing reads yet, and which screen-inventory items have no v2 phase ([`inventory-v2.toml`](inventory-v2.toml)). It lists those gaps (planned work) and fails only on broken data.

| File | Holds |
|---|---|
| [`contracts/catalog.toml`](../../contracts/catalog.toml) | Every context, store, entity (its store, context, fields), derived value (its one definition), command, event, query, endpoint and local state, each with the slice that **introduces** it. The protobuf contracts (slice 2.2 onwards) implement exactly these names. |
| [`apps/kizuna-desktop/ledger.toml`](../../apps/kizuna-desktop/ledger.toml) | Every item and part of the screen inventory (§6.3), plus *extras* (behaviour the inventory doesn't list but must survive: shortcuts, optimistic sending, the seven screen states, …): the slice that makes it real, what it reads, sends, queries and calls, and its **status**: `mock` (static mock data), `store` (reads stores fed by the mock backend) or `live` (the server delivers it). |

`just ledger` (the windowless test `apps/kizuna-desktop/tests/ledger.rs`, also run by CI) fails when:

- an inventory item or part has no ledger entry, or an entry is stale;
- a name in the catalog is defined twice, or refers to something undefined;
- the ledger refers to something the catalog doesn't define;
- a slice doesn't exist in the ROADMAP;
- **something is scheduled before its data**: an item, derived value, command, event or query whose slice comes earlier, in the ROADMAP's delivery order, than the slice of anything it uses;
- a catalog entry is used by nothing (and isn't marked `protocol = true`);
- a slice is marked done in the ROADMAP while any of its items isn't `live`;
- screen code reads mock data directly (`mock::`) more often than recorded in `apps/kizuna-desktop/mock-reads.toml` (counts may only go down);
- the generated overview, [transition-ledger.md](transition-ledger.md), is out of date.

The overview lists, per slice in delivery order, the items it makes real and the contracts it introduces, and for every contract all its consumers. That table is where reuse is visible: before adding a command or a value, look it up there.

## Wiring a slice: the recipe

For each slice, in delivery order:

1. **Read the slice's rows in the overview.** They list the items to make live and the contracts to introduce. If the server work needs something the catalog lacks, add it to the catalog first: one definition, with the earliest slice that needs it. If an existing entry almost fits, extend it (more fields) rather than adding a twin.
2. **Write the contract.** The protobuf messages for the slice's commands, events and queries, named as in the catalog, in the owning context's contract crate.
3. **Bring the mock up to the contract.** The mock backend answers the new commands and pushes the new events with the real shapes: paging, permission errors, ordering. Where the mock guessed differently, the contract wins and the mock changes.
4. **Move the screens onto stores.** The slice's screens stop reading `mock::` data and read the owning stores and derived values instead, still on the mock backend. Their items become `store`; the mock-read count goes down. Every screen state (loading, empty, populated, error, offline, reconnecting, permission denied) keeps working, and accessibility snapshots change only where intended.
5. **Build the server side and the live backend.** The same conformance tests run against the mock and the live backend; where they disagree, the server's behaviour is the spec and the mock is fixed.
6. **Finish.** The slice's demo script passes against the dev server, its items are `live`, the ROADMAP marks it done, and the ledger check is green.

Mock screens of later phases (10–19) are sketches, not specs: each is redesigned against the contract when its slice starts (software design §6.1).
