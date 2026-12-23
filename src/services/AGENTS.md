# Services and shared state guide

## Service contract

A service module in `src/services/` is plain tokio async code. It never imports
GTK, Relm4, or `src/ui`.

- **State** — a plain-data snapshot implementing
  `Clone + Debug + Default + PartialEq + Send + Sync + 'static`. Strings,
  numbers, vecs, options only; no GTK objects or handles. Services emit full
  snapshots; consumers replace their copy.
- **Handle** — `Clone + Send + Sync`, cheap to pass around. Wraps the tokio
  runtime handle and/or configuration. Methods spawn work and log failures so
  UI call sites stay synchronous.
- **Start/stream** — `start(handle, ...) -> (impl Stream<Item = State>, Handle)`
  or a stream function (`notify::stream()`) when the service only emits events.
- Keep blocking filesystem/process work in `spawn_blocking`. Never block the
  tokio runtime.
- Backend failures are logged with `tracing`; snapshots degrade gracefully
  (`available: false`, empty lists) instead of panicking.
- Requests that need a UI reply (Bluetooth agent, NetworkManager secrets) are
  sent over a channel as request objects and resolved by `App`.

## Shared state (`src/state.rs`)

`SharedState<T>` is Relm4's global reactive store. One static per domain:

```rust
pub static HYPR: SharedState<HyprState> = SharedState::new();
pub static CLOCK: SharedState<String> = SharedState::new();
pub static AUDIO: SharedState<AudioState> = SharedState::new();
pub static MEDIA: SharedState<MprisState> = SharedState::new();
pub static SYSTEM: SharedState<SystemState> = SharedState::new();
pub static BRIGHTNESS: SharedState<BrightnessState> = SharedState::new();
pub static BLUETOOTH: SharedState<BluetoothState> = SharedState::new();
pub static NETWORK: SharedState<NetworkState> = SharedState::new();
pub static CALENDAR: SharedState<CalendarState> = SharedState::new();
pub static NOTIFICATIONS: SharedState<NotificationState> = SharedState::new();
```

Rules:

- Values use the same bounds as service `State`; plain data only.
- Write through the `state::set(&STATIC, value)` helper. It compares with
  `PartialEq` and calls `SharedState::write()` only on real changes, preventing
  notification storms from polling services.
- Clone values out and drop read/write guards before sending messages,
  awaiting, or taking another lock.
- `NOTIFICATIONS` (`NotificationState { history, dnd }`) is app-level state:
  `App` appends incoming notifications and mirrors `RouteHandle::dnd()`; UI
  mutations call `src/state.rs` helpers (`clear_notifications`,
  `dismiss_notification`). DND changes go through `RouteHandle::toggle_dnd()`.
- Keep domains separate. One combined state object would re-clone and wake
  every consumer on unrelated updates.

## StateHub

`StateHub` is a `relm4::Worker` in `src/state.rs`, owned by `App`.

- `App` passes it every pure state stream returned by service `start()` calls.
- One task selects over all streams (map each into a `StateUpdate` enum, then
  `futures::stream::select_all`) and stores snapshots with `state::set`.
- The Worker controller ties stream pumps to the Relm4 component tree; `App`
  holds one `Controller<StateHub>` instead of per-stream worker fields.
- `AppMsg` has no service-state variants and `App::update` has no per-state
  forwarding loops.

Two kinds of streams stay in `App` as `ServiceWorker`s:

- `notify::stream()` — each notification triggers app-level history, DND and
  toast side effects.
- Bluetooth/Network secret request channels — they carry one-shot response
  channels that `App` must hold while a popup collects user input.

## Adding or changing a service

1. Define `State`, `Handle`, and `start`/`stream` in `src/services/<name>.rs`.
   Put parsing/protocol logic in pure functions and unit-test them.
2. Add the `SharedState` static in `src/state.rs` and include its stream in
   `StateHub`.
3. Start the service in `App::init`; keep the handle and pass clones to
   components that act on it through their `Init` structs.
4. Subscribe to the shared state in the component that renders it (see
   `src/ui/AGENTS.md`). Do not add an `AppMsg` state variant or parent-forwarding
   input.
5. Run `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.

If a value is only displayed and changed by a user action, keep it in the
service's `State`/`Handle`; do not add a copy to `App` or a component model.
