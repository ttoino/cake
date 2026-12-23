# Relm4 UI guide

## Primitive map

| Need | Primitive | Rule |
| --- | --- | --- |
| View-backed component | `SimpleComponent` + `#[relm4::component(pub)]` | Default choice. `view!` renders the model; mark every dynamic property `#[watch]`. |
| Custom view/update flow | `Component` | Only when `SimpleComponent` cannot express it. |
| Headless stream pump | `relm4::Worker` | `ServiceWorker<T>` forwards an event stream to a parent; `StateHub` stores state streams in `SharedState`; own the `Controller` in the parent. |
| Dynamic row in a container | `FactoryVecDeque` / `FactoryHashMap` + `FactoryComponent` | Workspace buttons, notification rows, device rows. `ParentWidget` is the container (`gtk::Box`, `gtk::ListBox`, ...). Update in place with `guard.send(i, msg)`, `push_back`, `remove`. |
| Dynamic top-level window | `Controller<T>` in a manager model | `Bars` owns `Bar` controllers; `Sidebar` owns panels; `App` owns sidebar/popups/scrim. Never a factory. |
| Shared state | `SharedState<T>` from `src/state.rs` | Subscribe in `init`; read the initial snapshot. |
| Local events | `ComponentSender<Self>` + `Input` | Internal UI events and subscription updates. |
| Parent-coordinated value | `Output` + `.forward(...)` | Only values the parent must handle (e.g. zbus replies); ordinary actions call injected handles. |

## Init and subscriptions

`Init` carries dependencies (handles, `RouteHandle`, `GdkMonitor`). Use a named
struct when there is more than one field. Components that perform actions keep
cloned handles in their model.

Canonical subscription in `init`:

```rust
fn init(init: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
    // Subscribe first: an update between subscribe and read is queued and
    // idempotent; reading first can drop that update.
    state::AUDIO.subscribe_optional(sender.input_sender(), |audio| {
        Some(PanelInput::Audio(audio.clone()))
    });
    let initial = (*state::AUDIO.read()).clone();

    let model = Self { /* init handles + initial state */ };
    let widgets = view_output!();
    ComponentParts { model, widgets }
}
```

- Subscribe only to the states the component renders; map them to its own
  `Input` via `subscribe_optional`.
- Subscription callbacks are pure: clone/map and return a message. Never read
  or write any `SharedState` inside a callback (the write lock and subscriber
  list are held during notification; re-entry deadlocks).
- Clone the initial snapshot and drop the read guard before touching widgets or
  sending messages. Never store a guard in the model.
- Apply state in `update`. Do not subscribe per factory row; the owning
  component subscribes once and updates rows with `guard.send(index, msg)`.
- Subscribers whose sender is dropped are pruned on the next write. Don't keep
  subscription handles or unsubscribe manually.

## Views and factories

- Every property derived from model state needs `#[watch]`, including inside
  factory `view!` blocks. Without it the property is applied once at init and
  the widget goes stale (e.g. workspace occupancy glyphs).
- When setting a GTK control that has a signal handler from model state, block
  the handler (as the network panel does with `block_signal`) to avoid a
  feedback loop.
- Keep layer-shell setup in `src/ui/windows/mod.rs`; call it from `init`
  before the view is first shown (`init_layer_shell` must run before mapping).
- Use factories for varying rows inside a container. Update rows in place with
  `guard.send(index, msg)`; rebuild rows only when the set of rows changes.

## Windows, bars, and monitor hotplug

**Windows are owned controllers; factories are for child widgets.** A
`FactoryComponent` is inserted into a container `ParentWidget`; a layer-shell
`ApplicationWindow` is an independent toplevel.

`Bars` (`src/ui/bars.rs`, hidden `SimpleComponent`) manages all bar windows:

- Owns `monitor_list: gtk::gio::ListModel` and `bars: Vec<MonitorBar>` with
  `MonitorBar { monitor, invalidate_handler, controller: Controller<bar::Bar> }`.
- `init` connects `monitor_list.connect_items_changed(...)` to
  `BarsInput::SyncMonitors`, then creates bars for the current valid monitors.
  For each monitor it launches, connect `monitor.connect_invalidate(...)` to
  `BarsInput::SyncMonitors` (`invalidate` fires on output disconnect; the
  monitor is already invalid).
- `sync_monitors` is idempotent: read current monitors filtered by `is_valid()`;
  keep matching bars; for removed monitors call `controller.widget().close()`
  before dropping the controller; launch a `Bar` for each new monitor.
- Hidden layer-shell surfaces are not remapped by `gtk4-layer-shell` on monitor
  changes; `flake.nix` carries the patch that skips invisible windows.
- `BarsInit { handle, route, hypr }` carries the dependencies each `Bar` needs.
  `BarsInput::Notify` broadcasts a toast to all bars. There is no state cache
  or seeding: each `Bar` subscribes to `SharedState` and reads its initial
  snapshot in `init`, so bars created after hotplug start up-to-date.
- `Bars` and `Bar` have `Output = ()`; bar actions call injected handles.

`Bar` (`src/ui/bar/component.rs`):

- `BarInit { handle, monitor, route, hypr }`; call
  `windows::setup_bar(&root, BAR_HEIGHT, Some(&monitor))` in `init`.
- Subscribes to `HYPR` and `CLOCK` and seeds its initial snapshot before
  building the view; updates workspace occupancy in place on state changes.
- `ActiveWindow` subscribes to `HYPR` itself. Each `ModuleButton` receives
  `ModuleButtonInit { route, route_handle }`, subscribes to the single shared
  state for its route, and calls `route.toggle_sidebar(route)` on click. The
  clock label toggles the Calendar sidebar via the injected `RouteHandle`.
- Workspace button clicks call the injected `HyprHandle::switch_workspace`.
- `Bar` and `Bars` have `Output = ()`.

## Sidebar, panels, popups, route

- `Sidebar` controls stack visibility and owns the single vertical
  `ScrolledWindow` for every route; panels must not add their own scroll
  containers. `Input = Show(SidebarRoute) | Hide`, `Output = ()`.
  `SidebarInit` carries the handles and `RouteHandle` panels need; `Sidebar`
  constructs the panels with their injected dependencies and does not forward
  state or panel actions.
- Panels subscribe to their state and call injected handles directly:
  `AudioPanel(AudioHandle)`, `MediaPanel(MprisHandle)`,
  `BrightnessPanel(BrightnessHandle)`, `BluetoothPanel(BluetoothHandle)`,
  `NetworkPanel(NetworkHandle)`, `SystemPanel(RouteHandle)`,
  `NotificationsPanel(RouteHandle)`, `CalendarPanel()`. Panel outputs are `()`.
- `SystemPanel` opens Power/Run with `RouteHandle::show_popup`.
- `NotificationsPanel` receives `RouteHandle`, subscribes to `NOTIFICATIONS`,
  and blocks its DND switch handler when applying state; Close/Clear call the
  `src/state.rs` helpers and the DND switch calls `RouteHandle::toggle_dnd`.
  `App` appends incoming notifications and mirrors DND into `NOTIFICATIONS`
  when the route changes.
- `Scrim` receives `RouteHandle`; a click calls `dismiss_popup()` and
  `close_sidebar()` directly. `Output = ()`.
- Popups that return a value to a pending request (Bluetooth pairing, Wi-Fi
  password) keep an `Output`; `App` owns the pending responders and cancels
  them on route changes. Popups that only dismiss or trigger actions use
  injected `RouteHandle` / service handles and `Output = ()`.
- Only `RouteHandle` mutates navigation. It keeps one overlay active at a time:
  opening a popup clears the sidebar and opening a sidebar clears the popup.
  `App` watches it and drives window visibility and the scrim. Components never
  derive their own visibility from the route; they receive `Show`/`Hide` inputs.

## Shared widget helpers

- `ListSection` (`src/ui/widgets/list_section.rs`) wraps a `GtkListBox` with an
  optional standard `.section-header` and a built-in `.empty-state` label. Use
  `list()` as the factory parent or manual row container, and call
  `set_empty()` after syncing rows. Standalone empty states use
  `empty_state_label()` and the same CSS class.
- `BoundSwitch` and `BoundScale` (`src/ui/widgets/controls.rs`) own their
  `gtk::Switch`/`gtk::Scale` and signal-handler IDs. Create them with an
  initial value and a user-change callback; update them from shared state via
  `set_active()`/`set_value()`, which block the handler. Do not store raw
  control handler IDs in panels.
- `device_row()` (`src/ui/widgets/device_row.rs`) builds the shared icon +
  name + status row layout used by Bluetooth and Network lists; callers append
  trailing controls or gesture controllers.

## Footguns checklist

- Dynamic view property without `#[watch]` → stale widget.
- Dropping a top-level window controller: call `controller.widget().close()`
  first.
- Holding a `SharedState` guard across an await, send, or another lock →
  deadlock; clone out and drop.
- Reading initial state before subscribing → lost update.
- Writing `SharedState` on every poll without `state::set` → notification storm.
- `Reducer` and `MessageBroker` are not used: `SharedState` supports reading
  the current value in new components, and explicit `Init` dependencies keep
  data flow visible.
