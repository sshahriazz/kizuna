# Kizuna

A fast, fault-tolerant chat platform (Slack's structure plus Discord's realtime feel), built in Rust: one clusterable server binary (`kizuna`) and one GPUI desktop client (`kizuna-desktop`).

**Plan and progress:** [ROADMAP.md](ROADMAP.md): every phase and slice with its status (✅ done · 🚧 in progress · ⬜ to do).

## Documentation

| Document | Contents |
|---|---|
| [docs/01-SOFTWARE-DESIGN.md](docs/01-SOFTWARE-DESIGN.md) | Goal, scope, bounded contexts, protocol, client design, phase-by-phase delivery plan |
| [docs/02-ARCHITECTURE.md](docs/02-ARCHITECTURE.md) | Actors and supervision, NATS, caching, failure model, security, scaling, observability |
| [docs/03-DATABASE-DESIGN.md](docs/03-DATABASE-DESIGN.md) | PostgreSQL 18 schema, data modeling, event pipeline, retention and erasure |
| [docs/04-DESIGN-LANGUAGE.md](docs/04-DESIGN-LANGUAGE.md) | Desktop design language: principles, colour (contrast-verified), type, spacing, motion, components, voice. Visual reference: `docs/design/design-language.html` |
| [docs/DEV-SETUP.md](docs/DEV-SETUP.md) | **New device setup** and full rebuild of the dev infrastructure |

## Infrastructure

`deploy/dokploy/` holds the Dokploy compose services (`kizuna-vault`, `kizuna-storage`, `kizuna-infra`) and the scripts that restore secrets and verify the environment. No secrets are stored in this repository.
