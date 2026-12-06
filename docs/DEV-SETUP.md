# Kizuna: Development Setup

How to get a working Kizuna development environment on a **new device**, and how to **rebuild the dev infrastructure from scratch** if it is ever lost.

> Shared dev infrastructure runs on Dokploy (`dp.bitbound.app`), project **`kizuna`**, environment **`development`**, on the one Dokploy server. In **dev every service is public** (`<svc>-dev.bitbound.app`, HTTPS, each behind its own credentials), so every laptop and the dev server share one database and one set of services. **Prod is internal**: only identity (ZITADEL, `idm.bitbound.app`) has a hostname; operators use the SSH tunnel (`just tunnel`).
> Secrets never live in this repository. They live in Dokploy, in OpenBao, in your password manager, and in owner-only files under `~/.kizuna/secrets/`.

---

## 1. What lives where

| Thing | Where | Recoverable from |
|---|---|---|
| Infrastructure definitions | this repo: `deploy/dokploy/*.compose.yml` | git |
| Service passwords and keys (`vault.env`, `storage.env`, `infra.env`, `identity.env`, `authz.env`, `db.env`; dev also `mail.env`) | Dokploy compose environments (source of truth); storage, infra, authz and the two database roles are also copied into OpenBao KV `kizuna/dev/app/*` | `pull-dev-secrets.sh` |
| OpenBao seal key | Dokploy env of `kizuna-vault` (+ `vault.env` locally) | `pull-dev-secrets.sh` |
| **OpenBao operator token** | password manager + `openbao-operator.json` | **password manager only** |
| **OpenBao recovery keys** (3, any 2 can generate a new root token) | password manager + `openbao-init.json` | **password manager only** |
| **ZITADEL**: masterkey, DB password, human admin `kizuna-admin` password (all in `identity.env`); automation token `zitadel-admin.pat` (IAM owner, expires yearly) | `identity.env` as above; the token only in the password manager + `zitadel-admin.pat` | password manager; a lost token is replaced in the Console (service user `kizuna-automation`). **The masterkey can never change**: losing it loses ZITADEL's encrypted data |
| **kizuna's ZITADEL service key** (`kizuna-server`, read-only in the org; the 10-minute account re-check, slice 3.3) | OpenBao KV `kizuna/dev/app/identity` only (`ZITADEL_SERVICE_KEY`; never on disk) | `zitadel-configure.sh` makes a new one (it expires yearly) and removes the old |
| Dev data (Postgres `kizuna_dev`) | the `kizuna-db` volume on the Dokploy server; from slice 2.11 backed up by pgBackRest to SeaweedFS on the **same** server (35 days PITR; `deploy/backup/README.md`), off-site not yet, so nothing real goes in | `deploy/RUNBOOK-recovery.md` §2.1–2.2; lost with the server until off-site is on |
| **Backup encryption** (`PGBACKREST_REPO1_CIPHER_PASS`, `_REPO2_`, `OFFSITE_CRYPT_PASSWORD`/`_SALT`; slice 2.11) | `db.env`, `backup.env`, OpenBao KV `kizuna/dev/backup`; **can never change** | **password manager only** (offline kit, runbook §1): without them the backups can't be read |
| OpenBao snapshot AppRole (`kizuna-dev-snapshot`) | `backup.env` (`backup-credentials.sh`) | re-issue with `backup-credentials.sh` |
| Traefik extras (Postgres TLS option) | this repo: `deploy/dokploy/traefik/kizuna.yml`, installed at `/etc/dokploy/traefik/dynamic/` | git |
| App credentials (AppRole) | issued per device by `pull-dev-secrets.sh` | re-issue any time |
| **Dokploy API key** | Dokploy → Settings → Profile → API/CLI | Dokploy UI login |
| DNS (`*-dev.bitbound.app`) | Cloudflare zone `bitbound.app` (managed via Dokploy's Cloudflare DNS provider) | Cloudflare |

### Keep these in your password manager (one entry each)

1. **Kizuna Dokploy**: panel URL `https://dp.bitbound.app` and your login. (An API key can be regenerated in the UI.)
2. **Kizuna OpenBao operator token**: the `token` value from `~/.kizuna/secrets/dev/openbao-operator.json`.
3. **Kizuna OpenBao recovery keys**: the whole `~/.kizuna/secrets/dev/openbao-init.json` file (attach it, or paste the three `recovery_keys_base64` values).
4. **Kizuna ZITADEL automation token (dev)**: the whole `~/.kizuna/secrets/dev/zitadel-admin.pat` file (and `ZITADEL_MASTERKEY` from `identity.env`, which can never be regenerated).

Without item 3 nobody can ever create a new OpenBao root token. Without item 2 you need item 3 to mint a new operator token (§5).

---

## 2. New device (the usual case)

### 2.1 Install the tools (macOS)

```bash
# Postgres 18: Postgres.app (https://postgresapp.com), version 18, then add its CLI to PATH:
echo 'export PATH="/Applications/Postgres.app/Contents/Versions/latest/bin:$PATH"' >> ~/.zshrc

brew install gh git nats-server valkey          # NATS + Valkey for running the server locally
brew install just cargo-nextest cargo-deny      # task runner, test runner, licence/advisory gate
brew install authzed/tap/spicedb openbao toxiproxy   # throwaway stacks: `just loadgen`, `just chaos` (slice 2.6)
cargo install cargo-about --locked --features cli --version 0.9.3   # third-party notices (version pinned: it is written into licenses.json)
brew install node                               # or use nvm; needed for the Dokploy CLI
npm install -g @dokploy/cli                     # Dokploy CLI (tested with 0.30.7)
# Rust toolchain (rust-toolchain.toml pins the exact version; rustup installs it on first build):
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Xcode (App Store) is required for the GPUI desktop client: it compiles Metal shaders.
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
xcodebuild -downloadComponent MetalToolchain     # separate download since Xcode 26
xcrun metal --version                            # must print "Apple metal version …"
```

Then, in the repo: `just check` runs every CI gate locally (format, layer boundaries, clippy, tests, licences), `just desktop` starts the client, and `just size` builds the shippable binaries and enforces the size budgets.

### 2.2 Get the code

```bash
gh auth login                                   # GitHub account sshahriazz
gh repo clone sshahriazz/kizuna ~/Desktop/chat-app
cd ~/Desktop/chat-app
```

### 2.3 Connect to Dokploy

In Dokploy (`https://dp.bitbound.app`), go to **Settings → Profile → API/CLI** and create an API key. Then, in **your own terminal** (keeps the key out of shell history shared with tools):

```bash
dokploy auth -u https://dp.bitbound.app -t <api-key>
dokploy project all                              # should list "kizuna"
```

### 2.4 Restore the secrets

```bash
deploy/dokploy/scripts/pull-dev-secrets.sh
```

It will:
1. pull `vault.env`, `storage.env`, `infra.env`, `identity.env`, `authz.env`, `db.env` (and in dev `mail.env`) from the Dokploy compose environments into `~/.kizuna/secrets/dev/` (chmod 600);
2. ask once for the **OpenBao operator token** (paste it from the password manager; input is hidden), check it, and renew it;
3. issue a **new AppRole secret-id for this device** (`openbao-approle.json`). Each device gets its own credential, so a lost laptop can be revoked alone (§6).

Copy `openbao-init.json` (recovery keys) from the password manager into `~/.kizuna/secrets/dev/` only if you need it on this device. Normally you don't.

### 2.5 Check everything

```bash
deploy/dokploy/scripts/verify.sh
```

Expected output ends with `ALL CHECKS PASSED`: no raw service port open on the server (only 22 and 443), Let's Encrypt on every public host, ZITADEL (health, OIDC discovery with PKCE, login UI, open sign-up, anonymous API refused), dev mail (Mailpit behind its password; ZITADEL's SMTP provider active and pointing at it), OpenBao unsealed, OpenObserve, OpenSearch auth + green cluster, NATS WebSocket upgrade, SpiceDB key check, Postgres (TLS login, version 18, role ownership, superuser and wrong password refused), S3 anonymous denial and per-key bucket scoping, AppRole login + transit round-trip. Prod: start `KIZUNA_ENV=prod just tunnel` in another terminal first.

### 2.6 Database and local services

The database is the **shared dev Postgres** (`db-dev.bitbound.app:443`, role `kizuna_app`, password `KIZUNA_DB_APP_PASSWORD` from OpenBao or `db.env`); nothing to create. Postgres.app stays installed for `psql` and for working offline:

```bash
psql "host=db-dev.bitbound.app port=443 dbname=kizuna_dev user=kizuna_app sslmode=verify-full sslrootcert=system"   # password: db.env
# offline: createdb kizuna_dev in Postgres.app, then (trust auth never asks for the password)
#   KIZUNA__POSTGRES__URL=postgres://localhost:5432/kizuna_dev just serve
```

NATS and Valkey stay local by default (fast, and Valkey is never public); the config shows how to switch NATS to the shared one:

```bash
just nats                                        # local NATS WITH JetStream (Homebrew's service starts it without)
brew services start valkey                       # local L2 cache (an installed Redis works too: same protocol)
```

Then check and run the server:

```bash
cargo run -p kizuna-server -- config   # effective config + where every secret came from (no values)
just migrate    # brings the modules' schemas up to date as kizuna_migrator (KIZUNA_DB_MIGRATOR_PASSWORD, from OpenBao or db.env); safe to run again. Until it has, /readyz says "N migration(s) pending … run `kizuna migrate`"
just doctor     # checks all 7 dependencies once; exit 1 if a required one fails
just serve      # http://127.0.0.1:7400/livez, /readyz and /diagz; telemetry to OpenObserve
just desktop    # the app shell (mock content, signed in as a made-up user): rail (unread dots, mention badges; drag or ⌥⇧↑ ↓ to reorder, + adds a workspace), sidebar (workspace menu, search, Threads / Inbox / Saved, collapsible categories: ↑ ↓ ← → and typing), messages, composer, right panel, status bar; drag the pane edges or Tab to them and use ← → Home End (Enter collapses the sidebar); ⌘⇧D sidebar, ⌘. right panel, F6 cycles the panes. Pane sizes and the rail's order are saved in ~/Library/Application Support/Kizuna (KIZUNA_STATE_DIR overrides). Your avatar → Sign out (or `-- --onboarding`) shows onboarding: server picker, sign in (mock: no browser opens; Developer → Sign-in outcome picks success, cancelled, a failure or never returning; a new account then chooses its username), join by invite (mock codes on the screen, then the one-time setup link with Open in browser · Copy · QR), first run. Window → Server status (or `-- --splash`): server status, dependency checklist, Diagnostics panel, environment badge. Every screen of the software design §6.3 has mock data and works by keyboard alone (slice 1.10): ⌘K go to, ⌘F search, ⌘⇧A threads, ⌘⇧K direct messages, ⌘⇧I inbox, ⌘N new message, ⌘, settings; the workspace menu has Invite, Create channel, Workspace settings and Leave; your avatar has presence, status, Do not disturb (and its schedule) and Settings. **Developer** (menu bar, or your avatar → Developer): *Go to a screen…* (⌘⌥O) lists every screen of the inventory, type to filter and Enter goes there; *Network* simulates the server's network (normal, offline, high latency, flaky: every third command fails) and *Restart server* drops the connection until it reconnects with backoff (slice 1.11): screens show the offline or reconnecting banner, posts say Sending…, Queued or Couldn't send (Retry, also in the message's actions), the status bar follows and screen readers hear each change; *Screen state* follows the connection, or forces every screen loading, empty, populated, failing, offline, reconnecting or without permission
just gallery    # design-system Gallery (also Window → Gallery, ⌘⇧G in the app; the `kizuna-ui-gallery` crate, built with the desktop's default `dev-tools` feature, which `just dist` leaves out): tokens, themes, type, depth, motion, keyboard (⌘/ lists every shortcut); ⌘⌥I opens the accessibility inspector, ⌘+ / ⌘− / ⌘0 change the text size; **Text input** shows the search field, plain notes and the rich composer (what it sends appears below as markdown); in the composer type `/` for commands (`/shrug` is a custom one) and `@` for made-up people, select text for the toolbar (Alt-F10 by keyboard), ⌘⇧U for links, right-click or Shift-F10 for the menu, and drag the ⠿ handle or press ⌥⇧↑ ↓ to move blocks; **Overlays** has a menu button, a popover, a dialog, a sheet, toasts, tooltips on icon buttons and a context-menu target, all usable by keyboard alone; **Buttons**, **Choices**, **People** and **Status** show every core component in every state (disabled, loading, error, empty, reduced motion), and **Text input** adds a field that checks its value and a disabled one; **Virtual list** scrolls 100,000 made-up messages (Tab into it, then ↑ ↓, Page Up / Page Down, Home / End; scroll up to load older pages; "New message" while scrolled up shows the pill)
just bench-list # frame-time bench for the virtual list (in `kizuna-ui-gallery`): 100,000 messages scrolled, loaded and appended with real text shaping and GPU rendering, headless (no window); fails on any frame whose work takes over 16 ms. Run it on a quiet machine, not while building
just a11y       # macOS: accessibility-tree snapshots from real windows, one per inventory screen too (tests/a11y/screens/; opens and focuses a window per screen for ~3 min: don't type meanwhile; `UPDATE=1 just a11y` after an intended change, `ONLY=screens/people just a11y` for some)
just shots     # headless screenshots of the shell, Gallery and every screen in each theme (target/shots/; no window opens), drawn with reduced motion so each is the same every run, compared pixel for pixel with this machine's baseline: changes go to target/shots-diff/ (changed pixels in magenta) and it fails if anything changed. `just shots-accept` keeps the run as the baseline (target/shots-baseline/, not committed: text drawing differs between machines). Take a baseline before a change that should not move a pixel, then compare. THEMES=dark ONLY=settings WIDTH=480 SUFFIX=-narrow HOVER=x,y TAB=n narrow it down
just inventory  # the screen-inventory checklist: every item of the software design §6.3 shown by some screen (docs/design/screen-inventory.md; `UPDATE=1 just inventory` rewrites it)
just e2e        # builds, runs doctor, starts serve, asserts /livez and /readyz
just package    # this Mac's installable .dmg, without the Gallery and Developer menu (target/dist/)
```

**Signing in for real (slice 3.1).** With a server (`KIZUNA_SERVER_URL=https://kizuna-dev.bitbound.app just desktop`, or a dev release) the app opens at onboarding until someone signs in: Sign in or Create an account opens the identity server (`idm-dev.bitbound.app`, Kizuna-branded) in your browser, which comes back to the app on `127.0.0.1`; a new account then chooses its username (once). The session is kept in the macOS Keychain (item "Kizuna Dev" for dev releases, "Kizuna" for prod releases and local builds; `KIZUNA_NO_KEYCHAIN=1` keeps it in memory, for scripted runs), so the next start is signed in. Dev sign-up emails go to Mailpit (`mail-dev.bitbound.app`). A plain `just desktop` without a server stays on the mock.

**SQL is checked at compile time.** Every query uses sqlx's `query!` macros, which check it against the schema while compiling, from the metadata committed in `.sqlx/` (builds never need a database: `.cargo/config.toml` sets `SQLX_OFFLINE=true`). After adding or changing a query or a migration, refresh it and commit `.sqlx/` with the change; CI fails if it's out of date:

```bash
KIZUNA_TEST_DATABASE_URL=postgres://localhost:5432/postgres cargo xtask sqlx-prepare   # --check only compares
```

It makes a throwaway database, applies every module's migrations, recompiles the crates that use the macros against it and drops it again (sqlx-cli isn't needed).

**Server tests that need Postgres** (the identity module's store and routes, the gateway's signed-in end-to-end test) run when `KIZUNA_TEST_DATABASE_URL` points at a Postgres where the user may create databases; each test makes its own `kizuna_test_<uuid>` and drops it. Without it they pass without checking anything. Locally, with Postgres.app:

```bash
KIZUNA_TEST_DATABASE_URL=postgres://localhost:5432/postgres cargo nextest run -p kizuna-module-identity -p kizuna-server
```

Installable builds for testers (dev) and users (prod), versions and the changelog: [RELEASING.md](RELEASING.md).

The accessibility snapshots can also be rewritten without opening windows here: GitHub → Actions → **CI** → **Run workflow** with **update_a11y** ticked, then copy the `a11y-snapshots` artifact into `apps/kizuna-desktop/tests/a11y/` and commit it.

Required dependencies (`/readyz` returns 503 without them): PostgreSQL ≥ 18, NATS with JetStream, OpenBao (unsealed). Optional ones (Valkey, OpenSearch, OpenObserve, S3) only mark the node **degraded**.

### 2.7 How configuration is resolved

`config/kizuna.dev.toml` holds endpoints, settings and the **names** of secrets, never values. At startup:

1. **The file** is read.
2. **Overrides:** any setting can be overridden with `KIZUNA__SECTION__KEY`. Examples: `KIZUNA__SERVER__LISTEN=0.0.0.0:7400`, `KIZUNA__TELEMETRY__EXPORT=false`. A misspelt key fails at startup instead of being ignored.
3. **Secrets, by name, first match wins:**
   1. the environment variable of the same name;
   2. **OpenBao**: AppRole login with this device's `openbao-approle.json`, read `kizuna/dev/app/{infra,storage,db}`, then revoke the token;
   3. the `*.env` files in `~/.kizuna/secrets/dev/`.

If OpenBao is unreachable, dev **falls back to the files** with a warning in the log and in `kizuna config`.

**`[deployment] mode = "prod"`** (staging and production) refuses to boot, listing every problem at once, when:
- the fake token verifier is on (`[auth] fake_auth`);
- any secret, including the AppRole credential, comes from a file on disk (containers pass `OPENBAO_ROLE_ID` / `OPENBAO_SECRET_ID` as environment variables);
- OpenBao can't be read;
- a remote endpoint uses plain `http://` (loopback is allowed).

Try it safely: `KIZUNA__DEPLOYMENT__MODE=prod cargo run -p kizuna-server -- config`.

### 2.8 Licences (slice 0.5)

- **Adding or updating a crate:** run `just notices` (= `cargo xtask licences`) and commit the changed `apps/*/licenses.json`. CI fails with `STALE` otherwise. The files are embedded in the binaries: `kizuna licenses` prints the server's, and the desktop shows its own under Diagnostics → *Open-source licences…*.
- **A crate is rejected by `cargo deny`:** its licence is not on the allowlist in `deny.toml`. Pick another crate; don't widen the allowlist without updating the policy in docs/02 §2.2. `cargo xtask licence-gate-selftest` proves the gate still rejects GPL, LGPL, BUSL and SSPL (and accepts MIT, Boost, MPL and AGPL).
- **Adding a container image under `deploy/`:** add (or extend) its entry in `deploy/licence-register.toml`, or `cargo xtask check-infra-licences` fails.

---

## 3. Endpoints (development)

| Service | URL | Notes |
|---|---|---|
| OpenBao | `https://vault-dev.bitbound.app` | UI at `/ui`; log in with the operator token |
| SeaweedFS S3 | `https://s3-dev.bitbound.app` | buckets `kizuna-dev-{files,quarantine,backups,ledger}`; region string `us-east-1` |
| OpenSearch | `https://search-dev.bitbound.app` | user `admin`, password `OPENSEARCH_ADMIN_PASSWORD` in `infra.env` |
| OpenObserve | `https://observe-dev.bitbound.app` | `OPENOBSERVE_ROOT_EMAIL` / `OPENOBSERVE_ROOT_PASSWORD` in `infra.env` |
| NATS | `wss://nats-dev.bitbound.app` | users `kizuna` (`NATS_PASSWORD`) and read-only `ops` (`NATS_OPS_PASSWORD`). **WebSocket only**: a browser visit shows `400 Bad Request`, which is expected |
| Postgres | `db-dev.bitbound.app:443` | database `kizuna_dev`; roles `kizuna_app` (runtime) and `kizuna_migrator` (migrations), passwords in `db.env`. Postgres protocol with TLS through Traefik (STARTTLS, SNI): clients need `sslmode=require` or `verify-full`. The superuser `postgres` is refused over the network (`docker exec` on the server only) |
| ZITADEL | `https://idm-dev.bitbound.app` | sign-up and sign-in (OIDC; issuer `https://idm-dev.bitbound.app`); a new account verifies its email with a code (in Mailpit) before its first sign-in. The login pages are rate limited per IP (sign-in and sign-up pages 30 requests a minute: a 429 means wait a minute); there is no account lockout. Policies, branding and clients are code: `KIZUNA_ENV=dev deploy/dokploy/scripts/zitadel-configure.sh`. Console at `/ui/console`: human admin `kizuna-admin@kizuna.idm-dev.bitbound.app`, password `ZITADEL_ADMIN_PASSWORD` in `identity.env`; API automation with `zitadel-admin.pat`. The name is permanent (ADR 027) |
| Mailpit (dev mail) | `https://mail-dev.bitbound.app` | every email dev sends (sign-up verification codes, password resets, passkey links) lands here and goes nowhere else. User `MAILPIT_UI_USER`, password `MAILPIT_UI_PASSWORD` in `mail.env`; same login for its API (`/api/v1/messages`). SMTP is `mail:1025`, private network only |
| SpiceDB | `authz-dev.bitbound.app:443` | gRPC over TLS; `authorization: Bearer <SPICEDB_PRESHARED_KEY>` from `authz.env` (e.g. `zed context set dev authz-dev.bitbound.app:443 <key>`) |
| Valkey | internal only | not exposed; use local Valkey/Redis for development |
| **Kizuna server** | `https://kizuna-dev.bitbound.app` | the dev server (slice 2.3): `/livez`, `/readyz`, the WebSocket gateway at `wss://kizuna-dev.bitbound.app/ws`. Dev desktop releases talk to it; a local build does with `KIZUNA_SERVER_URL=https://kizuna-dev.bitbound.app just desktop`. Operators: `ssh bitbound 'sudo docker exec $(sudo docker ps -qf name=kizuna-dev-server) kizuna ops sessions'`. Deploying it: §4a |

---

## 4. Rebuild the dev infrastructure from scratch (disaster recovery)

Use this only if the Dokploy project is gone. Everything is driven by the files in `deploy/dokploy/` and the Dokploy CLI (`dokploy auth` first, §2.3). Last done on 2026-12-04.

```bash
export KIZUNA_ENV=dev
S=deploy/dokploy/scripts
IP=$(dokploy settings get-ip)          # the Dokploy server

# 1. secrets (refuses to overwrite existing files)
$S/generate-secrets.sh bitbound.app

# 2. the private network the kizuna-* services share, and the Traefik extras
ssh bitbound "sudo docker network create kizuna-$KIZUNA_ENV"
ssh bitbound 'sudo tee /etc/dokploy/traefik/dynamic/kizuna.yml >/dev/null' < deploy/dokploy/traefik/kizuna.yml

# 3. project, environment and the compose services, each with its environment
#    (kizuna-mail, Mailpit, exists in dev only: prod gets a real SMTP relay)
dokploy project create --name kizuna --description "Kizuna chat platform"
dokploy environment create --projectId <projectId> --name development
for svc in vault storage infra db authz identity $([[ $KIZUNA_ENV == dev ]] && echo mail); do
  id=$(dokploy compose create --name kizuna-$svc --appName kizuna-$KIZUNA_ENV-$svc \
    --environmentId <environmentId> --composeType docker-compose --sourceType raw \
    --composeFile "$(cat deploy/dokploy/kizuna-$svc.compose.yml)" --json | python3 -c 'import json,sys;print(json.load(sys.stdin)["composeId"])')
  dokploy compose save-environment --composeId $id --env "$(cat ~/.kizuna/secrets/$KIZUNA_ENV/$svc.env)" --createEnvFile
  echo "$svc $id"
done

# 4. HTTP domains (Dokploy-managed, Let's Encrypt). ZITADEL, SpiceDB and Postgres
#    route by labels in their compose files instead (two containers split by path, gRPC, TCP).
d() { dokploy domain create --composeId "$1" --domainType compose --serviceName "$2" --host "$3" --path / --port "$4" --https --certificateType letsencrypt; }
d <id-vault>   openbao     vault-$KIZUNA_ENV.bitbound.app   8200
d <id-storage> seaweedfs   s3-$KIZUNA_ENV.bitbound.app      8333
d <id-infra>   opensearch  search-$KIZUNA_ENV.bitbound.app  9200
d <id-infra>   openobserve observe-$KIZUNA_ENV.bitbound.app 5080
d <id-infra>   nats        nats-$KIZUNA_ENV.bitbound.app    8080

# 5. DNS: A records → the server, DNS-only (grey cloud), via Dokploy's Cloudflare provider
#    (dokploy dns-provider all / list-zones give the two ids)
for h in vault s3 search observe nats db authz idm mail; do   # prod: idm only
  dokploy dns-provider create-record --dnsProviderId <provider-id> --zoneId <bitbound.app-zone-id> \
    --type A --name $h-$KIZUNA_ENV --content $IP --ttl 300
done

# 6. deploy; OpenSearch needs ~90 s to boot on its 0.6-CPU cap. ZITADEL's role and
#    database go into kizuna-db before kizuna-identity's first start.
for id in <id-vault> <id-storage> <id-infra> <id-db> <id-authz>; do dokploy compose deploy --composeId $id; done
$S/zitadel-bootstrap.sh db
dokploy compose deploy --composeId <id-identity>
```

Then initialise and configure:

```bash
# 7. OpenBao: initialise (writes root token + recovery keys to an owner-only file, prints nothing)
umask 077
curl -s -X PUT https://vault-$KIZUNA_ENV.bitbound.app/v1/sys/init \
  -d '{"recovery_shares":3,"recovery_threshold":2}' -o ~/.kizuna/secrets/$KIZUNA_ENV/openbao-init.json
# → put openbao-init.json in the password manager NOW

# 8. engines, key, policies, AppRole, operator token, KV copies of the credentials (needs the root token)
$S/openbao-configure.sh
# → put the operator token (openbao-operator.json) in the password manager NOW

# 9. buckets (admin key from storage.env), then revoke the root token
for b in files quarantine backups ledger; do
  curl -s --aws-sigv4 "aws:amz:us-east-1:s3" -H "x-amz-content-sha256: UNSIGNED-PAYLOAD" \
    --user "$(source $S/lib.sh; env_get ~/.kizuna/secrets/$KIZUNA_ENV/storage.env S3_ADMIN_ACCESS_KEY):$(source $S/lib.sh; env_get ~/.kizuna/secrets/$KIZUNA_ENV/storage.env S3_ADMIN_SECRET_KEY)" \
    -X PUT https://s3-$KIZUNA_ENV.bitbound.app/kizuna-$KIZUNA_ENV-$b
done
ROOT=$(python3 -c 'import json,os;print(json.load(open(os.path.expanduser("~/.kizuna/secrets/'$KIZUNA_ENV'/openbao-init.json")))["root_token"])')
curl -s -X POST -H "X-Vault-Token: $ROOT" https://vault-$KIZUNA_ENV.bitbound.app/v1/auth/token/revoke-self; unset ROOT

# 10. ZITADEL's automation token (over SSH; writes zitadel-admin.pat, prints nothing,
#     deletes it from the server)
$S/zitadel-bootstrap.sh token
# → put zitadel-admin.pat in the password manager NOW
# 10b. ZITADEL settings as code, idempotent, re-run after changes: SMTP (dev → Mailpit),
#      the project "Kizuna" (role kizuna_admin), the desktop app's public client, and
#      kizuna's read-only service user (its key goes to OpenBao, with the operator token;
#      the server reads it as [zitadel] service_key_secret to re-check accounts every 10 min)
$S/zitadel-configure.sh
# → a rebuilt ZITADEL gives the desktop client a NEW ID: put the one it prints in
#   [zitadel] desktop_client_id of config/kizuna.$KIZUNA_ENV*.toml

# 11. app credentials for this device + full check
$S/pull-dev-secrets.sh && $S/verify.sh
```

The Postgres roles (`kizuna_migrator`, `kizuna_app`) are created by the `kizuna-db` container on its first start, from `db.env`; ZITADEL's role and database by `zitadel-bootstrap.sh db` (step 6).

**Production** uses the same files with `KIZUNA_ENV=prod`, the `production` environment and its own secrets. The differences come from `scripts/lib.sh` and `generate-secrets.sh`: no `DB_PUBLIC` / `SPICEDB_PUBLIC`, no Dokploy Domains and no DNS records except `idm`; every operator step runs with `KIZUNA_ENV=prod just tunnel` open in another terminal. See `docs/02-ARCHITECTURE.md` §12.1 for the production memory budget.

---

## 4a. Deploy the Kizuna server (dev)

The server runs as the compose `kizuna-server` (`deploy/dokploy/kizuna-server.compose.yml`), from the image `ghcr.io/sshahriazz/kizuna-server:dev`, which `.github/workflows/server-image.yml` builds on every push to `main` that touches the server (native arm64; the Dokploy server is aarch64). Its only credentials are its own OpenBao AppRole secret-id; everything else is read from OpenBao at start.

```bash
export KIZUNA_ENV=dev
# once: the compose, its domain and DNS record (A, DNS-only, like the others)
id=$(dokploy compose create --name kizuna-server --appName kizuna-$KIZUNA_ENV-server \
  --environmentId <environmentId> --composeType docker-compose --sourceType raw \
  --composeFile "$(cat deploy/dokploy/kizuna-server.compose.yml)" --json | python3 -c 'import json,sys;print(json.load(sys.stdin)["composeId"])')
dokploy domain create --composeId $id --domainType compose --serviceName kizuna \
  --host kizuna-$KIZUNA_ENV.bitbound.app --path / --port 7400 --https --certificateType letsencrypt
dokploy dns-provider create-record --dnsProviderId <provider-id> --zoneId <bitbound.app-zone-id> \
  --type A --name kizuna-$KIZUNA_ENV --content $(dokploy settings get-ip) --ttl 300
# its secret-id (again to rotate), then deploy; every later deploy pulls the newest image
deploy/dokploy/scripts/server-credentials.sh
dokploy compose deploy --composeId $id
curl -s https://kizuna-$KIZUNA_ENV.bitbound.app/readyz
```

Every deploy first runs the compose's `migrate` service (`kizuna migrate`, same image, as `kizuna_migrator`); `kizuna` starts only once it has finished successfully, so a failed migration leaves the running version alone (its logs, in Dokploy or `dokploy compose read-logs`, say why).

After changing the compose file, update it in Dokploy (`dokploy compose update --composeId $id --composeFile "$(cat deploy/dokploy/kizuna-server.compose.yml)"`) and deploy.

## 5. A temporary root token (lost operator token, policy changes)

Every root token takes 2 of the 3 recovery keys. Since OpenBao 2.5.3 the old
unauthenticated `sys/generate-root` API is off by default
(`disable_unauthed_generate_root_endpoints`), so:

- **With the operator token:** `BAO_TOKEN=<operator> bao operator generate-root`
  (2.6+ uses the authenticated `sys/generate-root-token` API; the operator
  policy allows it once `openbao-configure.sh` has run with it).
- **Without it** (lost, or the policy predates that rule): add
  `disable_unauthed_generate_root_endpoints = false` to the `listener "tcp"`
  block of `kizuna-vault.compose.yml`, update and deploy the compose, generate
  the token with `sys/generate-root`, then **remove the line and deploy again**
  at once. Anyone who can reach the listener can cancel an attempt while it's on.
  A change only to the compose's `configs:` content doesn't recreate the
  container, so also add a throwaway environment variable (e.g.
  `KIZUNA_CONFIG_REV=generate-root`) with the line and drop it with the line:
  each deploy then really restarts OpenBao (it unseals itself). Done this way
  on dev 2026-12-05 (slice 2.11), which also gave the operator policy the
  `sys/generate-root-token` rule, so next time the first way works.

Then:

```bash
BAO_TOKEN=<temporary-root> deploy/dokploy/scripts/openbao-configure.sh   # recreates the operator token if the file is missing
# revoke the temporary root token afterwards (auth/token/revoke-self)
```

The operator token is **periodic (30 days)**. Every run of `pull-dev-secrets.sh` renews it. If no device runs it for 30 days, it expires; recover as above.

---

## 6. Lost or retired a device?

Each device has its own AppRole secret-id (the metadata records the hostname). Revoke the lost one:

```bash
# list secret-id accessors (operator token)
curl -s -X LIST -H "X-Vault-Token: $(python3 -c 'import json,os;print(json.load(open(os.path.expanduser("~/.kizuna/secrets/dev/openbao-operator.json")))["token"])')" \
  https://vault-dev.bitbound.app/v1/auth/approle/role/kizuna-dev-app/secret-id
# destroy the one issued for the lost host
curl -s -X POST -H "X-Vault-Token: <operator-token>" -d '{"secret_id_accessor":"<accessor>"}' \
  https://vault-dev.bitbound.app/v1/auth/approle/role/kizuna-dev-app/secret-id-accessor/destroy
```

If the lost device held the operator token, also create a new operator token (§5) and revoke the old one.

---

## 7. Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `dokploy <x> one/all/search` returns `Request failed with status code 400` | Dokploy CLI 0.30.x bug on read commands. The scripts use the API directly (`deploy/dokploy/scripts/lib.sh → dk`) |
| `https://search-dev…` returns **502** for ~90 s after a deploy | OpenSearch is booting under its 0.6-CPU cap; wait |
| `https://nats-dev…` returns **400** in a browser | Expected: WebSocket-only endpoint (a proper upgrade returns 101) |
| OpenObserve shows no Docker health status | Distroless image (no shell). It's probed externally on `/healthz` |
| A host serves `TRAEFIK DEFAULT CERT` | DNS not pointing at the server yet, or Let's Encrypt still issuing (check `dig +short <host>`) |
| `psql`: `SSL error: tlsv1 alert no application protocol` | The Traefik TLS option `kizuna-postgres` (ALPN `postgresql`) is missing: reinstall `deploy/dokploy/traefik/kizuna.yml` (§4 step 2) |
| `psql` / `kizuna doctor`: Postgres connection reset or timeout on `db-dev` | `sslmode` must be `require` or `verify-full`: Traefik only routes TLS. Port 443, not 5432 |
| `openbao-configure.sh` fails with a JSON decode error | macOS bash 3.2 mangles `\"` inside `"$( … )"`; build JSON bodies in a variable first (the script does) |
| Dokploy panel unreachable at `https://dp.bitbound.app` | Port 3000 is closed (2026-12-04), so the panel is only served through Traefik. To get in by IP again, on the server: `sudo docker service update --publish-add published=3000,target=3000,mode=host dokploy`, then close it again with `--publish-rm` once the domain works |
| `ssh bitbound` sometimes times out | The network path to the server drops some SSH connects; retry. fail2ban bans after 5 failed logins in 10 min, for 1 h |
| `https://idm-dev…` answers **"Instance not found"** | ZITADEL's external domain, port or scheme doesn't match the URL used: `ZITADEL_EXTERNALDOMAIN` must be `IDM_HOST`, port 443, secure (the compose file sets them; never reach ZITADEL by IP or another name) |
| ZITADEL's login UI stays unhealthy, log "Awaiting file and reading token" | It can't read `login-client.pat`: it must run as `1001:1001` (the image's user has group `nogroup`), and the `zitadel-volumes` step must have run. If the first setup failed before writing the token, empty the `zitadel` database (`zitadel-bootstrap.sh db` recreates nothing that exists; drop it by hand first) and redeploy |
| A new `-dev` host serves `TRAEFIK DEFAULT CERT` long after its DNS record exists | Traefik asked Let's Encrypt before the record existed (log: `NXDOMAIN`) and doesn't retry on its own: restart that service's container (`sudo docker restart <container>`), and it tries again within a minute. Create DNS records before deploying |
| Sign-up email never shows up in Mailpit | `zitadel-configure.sh` not run after a rebuild (verify.sh: "ZITADEL sends mail through Mailpit"), or the address was checked too soon: ZITADEL sends from a background worker within a few seconds. Mailpit doesn't log received mail; look in its UI |
| `zitadel-bootstrap.sh token`: "no token on the server" | The automation token was already taken (it is in `zitadel-admin.pat`) or expired: make a new one for the service user `kizuna-automation` in the Console (`/ui/console`) |
| OpenBao sealed after a restart | The seal key in the `kizuna-vault` Dokploy env changed or is missing; restore it from `vault.env` |
| Need to rotate the OpenBao seal key | Set the new key as `OPENBAO_SEAL_KEY`, the old as `previous_key` in the compose config, bump `OPENBAO_SEAL_KEY_ID`, redeploy |
| Desktop window shows backgrounds but no text, or exits with "cannot render text" | GPUI built without a text system: `gpui_platform` needs `features = ["font-kit"]` in `apps/kizuna-desktop/Cargo.toml` (a unit test guards this) |
| Pasting into an editor loses formatting from browsers or Docs | Only the app installs the HTML clipboard (`apps/kizuna-desktop/src/clipboard.rs`, arboard). Tests and anything that skips `kizuna_desktop::run` use GPUI's text-only clipboard, which keeps formatting only between Kizuna fields. Run with `KIZUNA_LOG=debug` to see clipboard warnings |
| Desktop misbehaves with no message | Run it with `KIZUNA_LOG=debug just desktop`: GPUI's own warnings and errors go to stderr (default level `warn`) |
