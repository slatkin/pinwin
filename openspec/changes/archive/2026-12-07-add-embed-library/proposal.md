# Proposal

## Why

mbv's GUI needs to pin its window to an output edge as a panel. It links pinwin
as a library (GPL, accepted by the user) so the panel machinery — layer-shell
docking, reserve strip, hide/show, tween, focus ring — runs in-process, without
the daemon or the `pinwin` executable. Today pinwin is binary-only: every panel
is created by the daemon over a socket, the panel thread's start is coupled to
`WAYLAND_DISPLAY` environment, an acceptor, a watched app pidfd and the daemon's
`Lifetime`, and the command vocabulary is the serialized IPC wire format.

## What Changes

- Add a library target to the crate. The binary becomes a thin facade over the
  library's daemon-gated modules. `default` features keep the full daemon and
  binary; an `embed` feature gates the new public embedding API. With
  `default-features = false, features = ["embed"]` the build links no tray
  (`ksni`), no TOML, no serde/serde_json, no daemon socket, CLI or config-file
  code; `wl-proxy` and `libc` remain.
- Extract a feature-independent typed panel-control vocabulary (the panel
  commands stripped of the panel name, plus the panel error and status types)
  into a core module. The daemon's `ipc::Request` becomes a serialization and
  routing adapter over it; the embed host synthesizes the typed commands
  in-memory. Move the panel domain settings (`PanelSettings`, `Layer`,
  `Keyboard`, `FocusRing`, `Rgb`) out of the TOML-coupled `config.rs` into a
  feature-independent settings module, and `Amount` out of `cli.rs`.
- New `embed` module with the public API: `Host::start(display)` returns the
  `Host` and a `UnixStream` the host application connects to as its Wayland
  display, plus `open_panel`, `release_panel`, `set_size`, `set_edge`,
  `set_gutters`, `set_reserve`, `output_size`. `PanelOptions` carries
  `edge/size_px/reserve/focus_ring/gutters/tween_ms`; `Layer::Overlay` and
  `Keyboard::OnDemand` are fixed; `Reserve` covers `Push`, `Cover` and `None`.
- Add capture modes to the window slot: the daemon path is armed from birth
  (unchanged behavior); `open_panel` arms the capture of the **next
  newly-created** toplevel, and `release_panel` disarms it.
  - **Deliberate contract:** `release_panel` is disarm-only. It does NOT
    convert an already docked layer-surface window back into a floating window.
    The host application destroys and recreates its window (or its xdg
    toplevel), and the new toplevel passes through as a normal window.
    Likewise `open_panel` cannot retro-capture an already-passed-through
    toplevel — the host must recreate the window after arming.
- Decouple the panel thread: upstream connect takes an explicit display input
  (manual Unix socket connect, wl-proxy `with_server_fd`, no `WAYLAND_DISPLAY`/
  `WAYLAND_SOCKET` environment reads), the pidfd becomes optional (embed has no
  watched app process; the panel ends when the host drops the control channel),
  client installation is extracted so the `State::connect` socketpair client
  gets the `PanelClient`/`ClientDisplay` handlers, and the output size becomes
  eventually-consistent shared state written by the proxy thread.
- **BREAKING** (internal, not wire or CLI): module moves (`config` settings,
  `daemon::events`, `daemon::panel`, `cli::Amount`). No CLI, wire-format or
  config-file behavior changes.

## Capabilities

### New Capabilities

- `panel-embed`: the in-process embedding API — host lifecycle, panel capture
  arm/disarm contract, panel control commands, output size reporting, error
  surface, feature shape.

### Modified Capabilities

None. The daemon, CLI, wire format and tray behavior are unchanged; existing
specs keep their requirements verbatim.

## Impact

- Code: `Cargo.toml` (lib target, features, optional deps), `src/main.rs` (thin
  binary), new `src/lib.rs`, new `src/settings.rs` (domain settings extracted
  from `config.rs`), new `src/control.rs` (typed command vocabulary extracted
  from `ipc.rs`), new `src/embed.rs`, moves of `daemon/panel.rs` and
  `daemon/events.rs` toward crate root, `src/proxy.rs` (pidfd optional, explicit
  upstream connect, `install_client` extraction, acceptor split),
  `src/proxy/slot.rs` and `src/proxy/routing.rs` (capture modes),
  `src/proxy/apply.rs` (`Amount` import), output-size shared cell.
- Dependencies: `ksni` and `toml` become optional (feature `daemon`);
  `serde`/`serde_json` become optional (feature `daemon`) if the extraction
  keeps all derives out of the core — verified by a feature audit task.
- Consumers: mbv's GUI (the motivating downstream). GPL-3.0 carries over.
- Release: version 0.5.0, tag `v0.5.0` — separate, explicitly user-authorized
  final tasks.
