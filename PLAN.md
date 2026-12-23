# Cake Plan

Living plan for the `cake` Hyprland bar. Completed items are kept in the
**Completed** section for context; active and upcoming work is in the
**Current plan**.

## Architecture

The authoritative architecture and Relm4 conventions are in `AGENTS.md`,
`src/ui/AGENTS.md`, and `src/services/AGENTS.md`.

Services publish streams into `StateHub`, which writes per-domain
`SharedState<T>` statics; components read/subscribe directly and call injected
handles. `App` coordinates routes, IPC, agent/secret requests, notifications,
and top-level window controllers. The `Bars` manager owns one `Bar` controller
per `GdkMonitor`.

Phase 5 migration is complete: no App-forwarded service state or parent state
caches remain.

## Completed

- Top-level `App` component tree with per-monitor `Bar`s, `Sidebar`, popups, and
  `Scrim`.
- Consistent service streams for `hypr`, `clock`, `notify`, `audio`, `mpris`,
  `system`, `brightness`, `bluetooth`, and `network`.
- `clap` CLI, `toml` config, typed errors, and IPC.
- Real sidebar panels: **Audio**, **Media**, **System**, **Brightness**, **Notifications**, **Calendar**.
- Bluetooth and network panels with D-Bus actions.
- Phase 1 fixes: Run popup entry wiring, Lock action, blocking fs reads moved
  off async runtime, hardened network/bluetooth error paths, Sidebar dismissal,
  `App` converted to `SimpleComponent`, and dead code/dependency cleanup.
- Phase 2 structural cleanups: generic `ServiceWorker`, per-route module buttons,
  PipeWire audio backend.
- Phase 3 panels: notification history with DND, calendar month grid + event list.
- Phase 4 polish: per-monitor bars and unit tests for launcher, calendar,
  battery thresholds, and audio volume conversion.
- Audio rendering fix: keep `pw-dump` child alive, skip empty keep-alive dumps,
  and parse dumps incrementally so device rows populate instantly.
- Run dialog fix: launch `.desktop` files through `setsid uwsm app [-T]` so
  spawned apps are detached from the bar and survive its death.
- Bar module-button fix: create the icon label once and update it in place so
  state updates no longer replace the click target; also fix the scrim so
  clicking outside an open sidebar/popup dismisses it.
- Sidebar layer fix: move the sidebar from `Layer::Overlay` to `Layer::Top` and
  disable the scrim for sidebars so bar buttons remain clickable while a
  sidebar is open.
- Route-state feedback-loop fix: add change guards to `RouteHandle` and the
  sidebar `Dismissed` output so hiding an already-hidden sidebar no longer
  spams `RouteChanged` messages and starves the UI event loop.
- Network sidebar VPN support: recognize NetworkManager `wireguard` profiles in
  addition to `vpn` profiles, show a persistent VPN section header with an
  empty-state message, and label each entry as "VPN" or "WireGuard".
- Monitor hotplug manager: add `Bars` owning one `Bar` per valid `GdkMonitor`,
  syncing on display `items-changed` and per-monitor `invalidate`, closing
  removed bars and launching new ones whose shared-state subscriptions start
  up-to-date.
- Phase 5 architecture migration: added `src/state.rs` (`SharedState` statics,
  guarded `state::set`, notification helpers, and `StateHub`); pumped pure
  service streams through `StateHub`; moved bars, widgets, sidebar panels,
  scrim, and popups to shared-state subscriptions and injected handles; removed
  App-forwarded service state and legacy outputs. Verified in a private
  headless desktop including monitor hotplug via output off/on.
- UI consistency and hotplug fixes: load embedded icon fonts via in-process
  memfd/Pango (no user-home writes); add M3 switch/scale/scrollbar styles and
  `BoundSwitch`/`BoundScale` helpers; give `Sidebar` one shared vertical scroll
  container; add `ListSection` with built-in empty states and shared device-row
  layout; keep popups and sidebars mutually exclusive; patch
  `gtk4-layer-shell` to skip hidden surfaces on monitor remaps so hotplug logs
  no GTK criticals.

## Current plan

### Phase 1 — Critical fixes (done)

| # | Task | Files |
|---|------|-------|
| 1.1 | Fix Run popup search entry wiring | `src/ui/popups/run.rs` |
| 1.2 | Implement Lock action in power popup | `src/ui/popups/power.rs`, `src/services/power.rs` |
| 1.3 | Move blocking `/proc`/`/sys` reads off the async runtime | `src/services/system.rs`, `src/services/brightness.rs` |
| 1.4 | Harden NetworkManager service against panics | `src/services/network.rs` |
| 1.5 | Harden Bluetooth agent mutex against poisoning | `src/services/bluetooth.rs` |
| 1.6 | Stop Sidebar from emitting `Dismissed` on every update while hidden | `src/ui/sidebar/component.rs` |
| 1.7 | Convert `App` from `Component` to `SimpleComponent` | `src/app.rs` |
| 1.8 | Remove unused `relm4-components` dependency and dead helpers | `Cargo.toml`, `src/config.rs`, `src/cli.rs`, `src/services/popup.rs` |

### Phase 2 — Relm4 structural cleanups (done)

| # | Task | Files |
|---|------|-------|
| 2.1 | Introduce a generic `ServiceWorker<T>` that turns a `Stream<Item = T>` into `Worker` outputs | `src/ui/worker.rs` |
| 2.2 | Wire all service streams through `ServiceWorker` instead of manual `handle.spawn` loops | `src/app.rs` |
| 2.3 | Refactor module buttons from a `FactoryVecDeque` to per-route `SimpleComponent`s | `src/ui/widgets/module_button.rs`, `src/ui/bar/component.rs` |
| 2.4 | Rewrite audio service for PipeWire (`pw-dump`/`wpctl`) and drop `libpulse-binding` | `src/services/audio.rs`, `Cargo.toml` |
| 2.5 | Update AudioPanel to update `DeviceRow`s in place instead of rebuilding | `src/ui/sidebar/panels/audio.rs` |
| 2.6 | Rewrite SystemPanel without rebuilding all rows every update | `src/ui/sidebar/panels/system.rs` |

### Phase 3 — New panels (done)

| # | Task | Files |
|---|------|-------|
| 3.1 | Notifications panel: scrollable history, Clear all, DND toggle | `src/ui/sidebar/panels/notifications.rs`, `src/app.rs` |
| 3.2 | Calendar service: poll vdirsyncer and stream events | `src/services/calendar.rs`, `src/app.rs` |
| 3.3 | Calendar panel: `gtk::Calendar` month grid + event list for selected day | `src/ui/sidebar/panels/calendar.rs` |
| 3.4 | Pass `calendar_profile` from config into the calendar service | `src/main.rs`, `src/app.rs` |

### Phase 4 — Polish (done)

| # | Task | Files |
|---|------|-------|
| 4.1 | Multi-monitor bars: create one `Bar` per detected monitor | `src/app.rs` |
| 4.2 | Add tests for launcher search, calendar parsing, battery thresholds, and audio volume conversion | various |
| 4.3 | Run `cargo fmt && cargo check && cargo clippy -- -D warnings && cargo test` | — |

### Phase 5 — Architecture migration (done)

Design is locked in `AGENTS.md`, `src/ui/AGENTS.md`, and `src/services/AGENTS.md`.

| # | Task | Files |
|---|------|-------|
| 5.1 | Add `src/state.rs`: `SharedState` statics, change-guarded `state::set`, `NotificationState` helpers, and the `StateHub` Worker | `src/state.rs`, `src/lib.rs` |
| 5.2 | Pump service streams through `StateHub`; remove state variants, forwarding loops, and per-stream workers from `App`; keep notify side effects and agent/secret requests | `src/app.rs`, `src/state.rs` |
| 5.3 | Add the `Bars` manager for monitor hotplug (`items-changed` + `invalidate`); own per-monitor `Bar` controllers; remove single-shot bar creation | `src/ui/bars.rs`, `src/ui/bar/component.rs`, `src/app.rs` |
| 5.4 | Move `Bar`, `ActiveWindow`, and `ModuleButton` to shared-state subscriptions and injected `RouteHandle`/`HyprHandle` | `src/ui/bar/*.rs`, `src/ui/widgets/module_button.rs` |
| 5.5 | Move sidebar panels to direct subscriptions + injected handles; collapse `SidebarInput`/`SidebarOutput` | `src/ui/sidebar/component.rs`, `src/ui/sidebar/panels/*.rs` |
| 5.6 | Inject `RouteHandle`/handles into `Scrim` and popups; keep outputs only for pending request replies | `src/ui/scrim.rs`, `src/ui/popups/*.rs`, `src/app.rs` |
| 5.7 | Verify with `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` and a monitor hotplug test | — |

## Design notes

- **Service lifecycle:** keep services as plain async modules with public
  `start() -> (Stream, Handle)` APIs. Feed pure state streams into `StateHub`
  (a Relm4 `Worker` writing per-domain `SharedState` statics); UI components
  read/subscribe directly. Streams with app-level side effects stay in `App`.
- **Notification state:** `NOTIFICATIONS` shared state owns the history vector
  and DND flag. `App` appends incoming notifications and mirrors DND; the notify
  service remains a thin D-Bus daemon, and DND only suppresses toast popups, not
  history logging.
- **Calendar data:** the service returns events for the current/previous/next
  month; the panel marks days with events and filters by the selected day.
- **Brightness icon:** the custom variable font has no brightness glyph, so the
  bar uses static low/medium/high Material Symbols icons.
- **Audio backend:** switch from `libpulse-binding` to native PipeWire
  (`pw-dump` for discovery, `wpctl` for actions) to match the NixOS + WirePlumber
  target.

## References

- Relm4 book, Components: https://relm4.org/book/stable/components.html
- Relm4 book, Component macro reference: https://relm4.org/book/stable/component_macro/reference.html
- Relm4 book, Workers: https://relm4.org/book/stable/threads_and_async/worker.html
- Relm4 book, Commands: https://relm4.org/book/stable/threads_and_async/commands.html
- Relm4 book, Factories: https://relm4.org/book/stable/factories.html
- Relm4 book, Async components: https://relm4.org/book/stable/threads_and_async/async.html
