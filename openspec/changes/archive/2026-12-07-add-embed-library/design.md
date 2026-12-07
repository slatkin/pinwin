# Design: embed library

## Context

pinwin is a binary-only crate. Every panel is created by the daemon: the IPC
`create` request resolves settings, `proxy::spawn` starts the panel thread with
a filesystem acceptor, a pidfd of the watched app, and the daemon's `Lifetime`.
mbv's GUI needs the same panel machinery in-process: it links pinwin as a
library, starts one panel against a socketpair, and connects its own Wayland
client to the other end. A scout pass (2026-11-30) confirmed the reuse seam:
`Request` is already cloned onto the panel's command channel as typed in-memory
Rust, so an in-process host needs no wire format — but it must not reuse
`ipc::Request` itself, because that type is serialization-coupled and carries
daemon concerns (panel names, `create`, `quit`, `reload`, `subscribe`).

## Decisions

### DE1 — `release_panel` is disarm-only (deliberate contract, non-goal)

`release_panel` does NOT live-convert a docked layer-surface window back to a
floating window. Converting back would be genuinely new protocol work (the
inverse of the slot capture: layer-surface and reserve teardown, upstream
re-forward of a toplevel whose xdg_surface never went upstream, viewport crop
and commit-handler unwinding, pending configure acks). Instead `release_panel`
disarms the capture; the docked window stays docked until the host application
destroys it. The host unpins by destroying and recreating its window. This
matches mbv's accepted design. The inverse-dock conversion is a non-goal of
this change.

### DE2 — `open_panel` arms only the next newly-created toplevel

A toplevel that already passed through while disarmed is fully upstream and
cannot be retro-captured. `open_panel` arms the slot; only a toplevel created
after the arm docks. Hosts must destroy/recreate their window (or xdg toplevel
role) after arming. Documented in rustdoc on both methods.

### DE3 — Typed control vocabulary extracted; IPC becomes an adapter

New crate-root module `control.rs`: the panel command enum (`Toggle`, `Show`,
`Hide`, `SetSize { size, reserve, ms }`, `Resize { by, reserve, ms }`,
`SetEdge`, `SetReserve`, `SetLayer`, `SetKeyboard`, `SetGutters`, `Focus`,
`SetOutput`, `Status`) stripped of panel names and serialization, plus
`ErrorKind`/`ErrorReply` and `PanelStatus` without serde derives. The panel
command channel (`daemon::panel::Command`, moved toward crate root) carries
`control::Command` values. `ipc::Request` keeps the wire format: it parses the
JSON line and yields a panel name plus a `control::Command` (or one of the
daemon-owned verbs: `create`, `quit`, `reload`, `subscribe`); serialization of
`ErrorReply`/`PanelStatus` lives in the daemon-gated ipc modules, either by
serde impls local to `ipc` or by wire-mirror types. This is what keeps
serde/serde_json out of the embed build.

### DE4 — Domain settings move out of `config.rs`

New crate-root module `settings.rs`: `PanelSettings`, `Layer`, `Keyboard`,
`FocusRing`, `Rgb` — all pure, no TOML. `config.rs` keeps the file path rule,
the tables, the precedence and the serde/TOML parsing, producing
`settings::PanelSettings`. `Amount` moves from `cli.rs` to `geometry.rs` (it is
a size arithmetic type; `apply.rs` already consumes it far from the CLI).
`cli.rs` and `config.rs` compile only under the `daemon` feature.

### DE5 — Crate shape: library plus thin binary

Add `[lib]` `src/lib.rs`; `src/main.rs` becomes a thin binary calling one
library entry (`pinwin::cli_main()` or equivalent behind the `daemon` feature).
No duplicate module trees: the binary compiles no modules of its own. Features:

- `default = ["daemon"]`
- `daemon`: tray (`ksni`), `daemon/` socket/registry/lifetime/connection/
  spawn/ready, `run`, `cli`, `config`, `ipc` serialization, `tray`
- `embed`: `src/embed.rs`
- always compiled: `geometry`, `guard`, `fd`, `settings`, `control`, `proxy`
  (whole tree), `name` (small; the embed host uses one fixed internal name),
  plus the panel-channel and event-bus primitives, moved from `daemon/panel.rs`
  and `daemon/events.rs` to crate-root `panel.rs` and `bus.rs` (they carry no
  daemon logic; the `subscribe` stream and `Event` serialization stay in
  daemon-gated code).

Optional deps: `ksni` and `toml` behind `daemon`; `serde`/`serde_json` behind
`daemon` — feasible because DE3/DE4 strip every derive from the core. `libc`
and `wl-proxy` unconditional. A feature-audit task proves
`cargo tree --no-default-features --features embed` contains neither `ksni`,
`toml`, `serde` nor `serde_json`.

### DE6 — Explicit upstream connect, no environment reads

`Host::start(display: &str)` (accepting the usual display name forms). The
connect replicates the ~15 lines of `sockaddr_un` logic (join against
`XDG_RUNTIME_DIR` for relative names, the 108-byte `sun_path` limit, abstract
sockets unchanged) in the embed/proxy shared connect path, then hands the fd to
wl-proxy `StateBuilder::with_server_fd`. Neither `WAYLAND_DISPLAY` nor
`WAYLAND_SOCKET` is consulted. The daemon path may keep its current builder
behavior; parameterizing it to share the manual connect is allowed but not
required.

### DE7 — Optional pidfd; channel-drop lifetime for embed

`Panel`'s pidfd becomes `Option`. The end rule gains the policy "no watched
process": the embed panel ends only when the host drops the command channel
(the existing `Disconnected` path) or the upstream connection dies. Daemon
behavior unchanged: the pidfd is always `Some` there.

### DE8 — `install_client` extraction

`PanelState::new_client`'s body (bump connections, latch `ever_connected`,
install `PanelClient`, install `ClientDisplay::new(routing, display, app_id)`)
becomes a free function `install_client(...)`. The embed setup calls it on the
`Rc<Client>` from `state.connect()` before the first dispatch. The acceptor
creation in `Panel::open` splits into "build state + handler + routing"
(shared), "add acceptor" (daemon) and "install socketpair client" (embed).
Connection counting and `ever_connected` stay (harmless), because
`PanelClient::disconnected` frees the slot owner, which embed needs if the
host's Wayland connection drops.

### DE9 — Output size as eventually-consistent shared state

`Arc<AtomicU64>` packed `width << 32 | height`, zero = unknown, cloned into the
panel thread and written where the effective answer changes
(`Routing::on_output_size_ready`, `on_panel_entered`, or once per loop pass in
`Panel::step` — implementer's choice, documented). `Host::output_size` reads
the atomic and returns `Option<(u32, u32)>`. No new wake plumbing.

### DE10 — Public API shape (mbv design D2)

```rust
// feature = "embed", all types in `pinwin::embed`
impl Host {
    pub fn start(display: &str) -> Result<(Host, UnixStream), StartError>;
    pub fn open_panel(&self, options: PanelOptions) -> Result<(), PanelError>;
    pub fn release_panel(&self) -> Result<(), PanelError>;
    pub fn set_size(&self, px: u32, reserve: Reserve, ms: Option<u32>)
        -> Result<(), PanelError>;
    pub fn set_edge(&self, edge: Edge) -> Result<(), PanelError>;
    pub fn set_gutters(&self, gutters: Gutters) -> Result<(), PanelError>;
    pub fn set_reserve(&self, reserve: Reserve) -> Result<(), PanelError>;
    pub fn output_size(&self) -> Option<(u32, u32)>;
}
pub struct PanelOptions { pub edge: Edge, pub size_px: u32,
    pub reserve: Reserve, pub focus_ring: Option<FocusRing-ish>,
    pub gutters: Gutters, pub tween_ms: Option<u32> }
pub enum Reserve { Push, Cover, None }
```

Fixed internally: `Layer::Overlay`, `Keyboard::OnDemand`, `output: None`,
`hidden: false`, one fixed internal panel name. `open_panel`/`release_panel`
are capture-arm commands, not panel-thread lifecycle. API calls validate and
return without waiting for compositor roundtrips — they wait only for the panel
thread's typed answer over the command channel, exactly as the daemon's
`PanelHandle::call` does. No API call exits the process; no panic crosses the
API (the panel thread already runs under the shared guard; the host side adds a
guard at each public method boundary). `Drop` for `Host` drops the command
handle; the thread ends within one tick. `Gutters` maps into a `GutterChange`
with all four fields set (absent-keeps-current never applies — the embed API
always passes full values). `Reserve` maps one-to-one onto `ReserveMode`.

### DE11 — Capture modes in the slot

`Slot` (display-free, already unit-tested) or the routing gains
`Capture::Armed`/`Capture::Disarmed`. Disarmed: every `get_toplevel` takes the
existing pass-through `forward()` path. Armed empty slot: unchanged capture
through the `Ready`/`Wait` dock machinery. The daemon passes "armed from
birth", so no binary behavior changes. `open_panel`/`release_panel` are new
`control::Command` variants (`ArmCapture(PanelSettings)`, `DisarmCapture`)
routed through the same channel; the daemon never sends them. Events
(`added`/`removed`) do not apply to arm/disarm — the embed bus has no
subscribers.

## Non-goals

- Live un-dock conversion of a docked window (DE1).
- Retro-capture of an already floating toplevel (DE2).
- Multiple panels per host, named panels, or any registry in the embed path.
- Percent sizes in the embed API.
- Changing daemon, CLI, wire-format or tray behavior in any way.
- Publishing the crate or rustdoc beyond what the gates need.

## Risks

- Feature unification: if a downstream build compiles both the binary and the
  embed feature, features are additive — harmless because `daemon` is a strict
  superset. The audit is over `--no-default-features --features embed` only.
- `serde` removal from the core may leave one straggler derive (e.g. on
  `Event` or `PanelStatus`); the wire-mirror approach in `ipc` is the fallback
  and is acceptable.
- The hidden-state/focus-ring/keyboard machinery survives re-docks already;
  capture/release cycles inherit that, but the disarm path must not tear down
  the reserve surface or layer surface — they belong to the docked window,
  which stays.

## Verification

- `cargo build` (default) and `cargo build --no-default-features --features embed`
- `cargo tree -e normal --no-default-features --features embed` shows no
  `ksni`, `toml`, `serde`, `serde_json`
- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`
  (both feature sets), `cargo nextest run`, `cargo audit`,
  `make check-code-file-lines`
- Display-free unit tests per tasks; live verification in niri by the user.

## Test strategy

All new logic is display-free (`port-to-rust` D10): capture-mode routing
decisions in `slot.rs`, `PanelOptions`→`PanelSettings` mapping, pixel-size
validation, `Reserve`→`ReserveMode`, `Gutters`→`GutterChange` conversion, the
output-size cell roundtrip, command-vocabulary extraction equivalence, and a
host↔thread channel smoke test with a stand-in panel thread (the
`daemon/tests.rs` pattern — no compositor). Live embed behavior (real docking
through the socketpair) is exercised in niri manually or through mbv, not in
automated tests, matching the existing suite's approach.
