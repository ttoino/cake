# AGENTS.md

## Project Overview

Hyprland desktop bar built with Relm4 and GTK 4 layer-shell.

**Type**: Rust crate (binary)
**Package Manager**: Cargo

## Development Environment

A Nix flake is present for local dev. If using direnv, it loads automatically:

```bash
direnv allow
```

Otherwise:

```bash
nix develop
```

The flake provides Cargo, rustc, Clippy, rustfmt, and the native libraries
needed to build the bar.

## Commands

- `cargo build` — build (binary: `target/debug/cake`)
- `nix build` — build the Nix package (`./result/bin/cake`)
- `cargo test` — run tests (inline `#[cfg(test)]` modules)
- `cargo clippy --all-targets -- -D warnings` — lint
- `cargo fmt` — format
- `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` — verify before finishing
- `RUST_LOG=debug ./target/debug/cake` — run with runtime diagnostics

## CI Pipeline

GitHub Actions runs independent jobs on PRs/pushes to `rust`:

1. `fmt` — `cargo fmt --check`
2. `clippy` — `cargo clippy --all-targets -- -D warnings`
3. `test` — `cargo test`

## Code Style

- `rustfmt` for formatting
- `clippy` with warnings denied in CI
- `unsafe_code = "forbid"` (use safe wrappers such as `rustix` or `gtk4-layer-shell`)
- Unit tests are colocated with source in `#[cfg(test)]` modules

## Important Files

- `Cargo.toml`: crate metadata and dependencies
- `src/main.rs`: binary entry point
- `src/lib.rs`: library entry point
- `src/state.rs`: shared UI state, notification helpers, and `StateHub` worker
- `src/theme/font.rs`: loads embedded icon fonts in-process via memfd/Pango without writing user files
- `flake.nix`: Nix package/dev shell (patches `gtk4-layer-shell` monitor remapping)
- `PLAN.md`: migration status and history

## Architecture

```
services (tokio) ──streams──▶ StateHub (Relm4 Worker) ──▶ SharedState<T> ──subscribers──▶ components
components ──injected handles──▶ services
RouteHandle (guarded watch) ──▶ App ──▶ window visibility + scrim
App ──▶ Bars manager ──▶ Bar controllers (one per GdkMonitor)
```

- `src/services/`: plain async backends. Each exposes full-state `Stream`s and
  cloneable action `Handle`s; no GTK or Relm4 imports.
- `src/state.rs`: app-wide reactive state. One `relm4::SharedState<T>` static
  per domain (`HYPR`, `CLOCK`, `AUDIO`, `MEDIA`, `SYSTEM`, `BRIGHTNESS`,
  `BLUETOOTH`, `NETWORK`, `CALENDAR`, `NOTIFICATIONS`) plus the `StateHub`
  worker that feeds them from service streams.
- `src/ui/`: Relm4 components. Each component reads/subscribes to the shared
  state it renders and receives the handles/`RouteHandle` it needs through
  `Init`.
- `src/app.rs`: coordinator only. Owns the runtime, `RouteHandle`, IPC,
  agent/secret requests, notification side effects, and top-level window
  controllers. It does not cache or forward service state.
- `src/services/popup.rs`: `RouteHandle` is the navigation state. Components
  mutate it through injected clones; `App` watches it and drives window
  visibility/scrim. Mutators are change-guarded.

## Rules

- **One source of truth.** Service data belongs to its service; the rendered
  snapshot belongs to one `SharedState<T>`; widget-local state belongs to a
  component model. Never mirror state in `App` or a second cache.
- **Subscribe, don't forward.** Components read the initial snapshot and
  subscribe in `init`; parents do not forward service state to children.
- **Inject handles, return events.** Pass cloneable service handles and
  `RouteHandle` via `Init` to components that perform actions. Use `Output` only
  for values the parent must coordinate (e.g. replies to pending requests).
- **State flows one way.** UI actions call injected handles; services update
  state and publish streams; `StateHub` writes `SharedState`; subscribers
  update themselves. UI never writes service-owned shared state.
- **Windows are controllers; rows are factories.** Bars, sidebar, panels,
  popups and scrim are owned `Controller`s. Factories are only for child
  widgets inside one container (workspaces, notification rows, device rows).
- **Relm4 first.** Use the primitive map in `src/ui/AGENTS.md`; don't
  hand-roll channels, subscriptions, or lifetimes Relm4 already owns.
- **No legacy forwarding paths.** Keep new services and components on this
  flow; do not reintroduce App-forwarded state, parent state caches, or
  component state seeding.

`Reducer` and `MessageBroker` are intentionally unused: `SharedState` supports
reading the current snapshot when a component is created, and explicit `Init`
dependencies keep data flow visible.

## Pointers

- Touching Relm4 components, views, bars, sidebar, popups, or monitor hotplug:
  read `src/ui/AGENTS.md`.
- Touching service streams/handles, `src/state.rs`, or adding a service:
  read `src/services/AGENTS.md`.
- `PLAN.md` records migration status and history.

## Dependency Automation

This project uses **Renovate** for dependency updates. Renovate opens a single monthly PR grouping all Cargo, GitHub Actions, and Nix input updates, plus a monthly lock-file maintenance PR that refreshes `Cargo.lock`.

## Deployment

Deploy the built binary as appropriate for the target environment. No deployment workflow is included by default.
