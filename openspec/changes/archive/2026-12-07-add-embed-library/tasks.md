# Tasks: add-embed-library

Ordered for bounded worker dispatches. Each unit is one dispatch: implement,
run the unit's verification in the foreground, commit with an imperative
subject. Global gates for every unit unless noted: `cargo fmt --all`,
`cargo clippy --all-targets -- -D warnings` (all targets, both feature sets
once features exist), `cargo nextest run`. No lint suppression without
per-instance user approval.

## Unit 1 — Crate split and feature plumbing (no behavior change)

- [x] 1.1 Add `[lib]` (`src/lib.rs`); move all module declarations into it;
  reduce `src/main.rs` to a thin binary calling the library's daemon entry.
- [x] 1.2 Move `Amount` from `cli.rs` to `geometry.rs` (re-export or fix the
  `apply.rs` import); update `cli.rs` to use it.
- [x] 1.3 Move `daemon/panel.rs` to crate-root `panel.rs` and
  `daemon/events.rs` to crate-root `bus.rs` (no logic changes; fix imports).
  Keep the `subscribe` stream and `Event` serialization in daemon-gated code.
- [x] 1.4 Introduce features in `Cargo.toml`: `default = ["daemon"]`,
  `daemon` (empty feature list for now, deps become optional in unit 2),
  `embed` (empty until unit 6).
- [x] 1.5 Verify: `cargo build` default and `cargo nextest run` green; binary
  behavior unchanged (no manual live test needed — pure plumbing).

## Unit 2 — Extract `settings` and `control` core modules

- [x] 2.1 New `src/settings.rs`: move `PanelSettings`, `Layer`, `Keyboard`,
  `FocusRing`, `Rgb` out of `config.rs`, pure and serde-free. `config.rs`
  keeps the file rule, tables, precedence and parsing, now producing
  `settings::PanelSettings`.
- [x] 2.2 New `src/control.rs`: the typed panel command enum stripped of panel
  names (toggle/show/hide/set-size/resize/set-edge/set-reserve/set-layer/
  set-keyboard/set-gutters/focus/set-output/status) plus `ErrorKind`,
  `ErrorReply` and `PanelStatus`, all without serde derives. Add the two embed
  variants `ArmCapture(PanelSettings)` and `DisarmCapture`.
- [x] 2.3 Convert `ipc.rs`/`ipc/requests.rs`/`ipc/reply.rs` into the
  serialization/routing adapter: parsing a request line yields a panel name
  plus a `control::Command` or a daemon-owned verb; wire serialization of
  `ErrorReply`/`PanelStatus` lives here (serde impls or wire-mirror types).
- [x] 2.4 Repoint `proxy.rs`, `proxy/apply.rs`, `panel.rs` (the command
  channel), daemon registry/connection at `control::Command`; the channel now
  carries typed commands with no names.
- [x] 2.5 Verify: all gates green including `tests/command_line_ipc.rs`;
  wire format byte-identical (the ipc tests prove it).

## Unit 3 — Feature-gate the daemon cluster

- [x] 3.1 Gate `tray`, `daemon/`, `run`, `cli`, `config`, `ipc` (client and
  serialization) behind `feature = "daemon"`; make `ksni`, `toml`, `serde`,
  `serde_json` optional deps of `daemon`. Keep `libc`/`wl-proxy` unconditional.
- [x] 3.2 Resolve stragglers: any serde derive left in always-compiled code
  (e.g. `Event`) moves behind the gate or to a wire mirror.
- [x] 3.3 Verify — the feature audit: `cargo build`,
  `cargo build --no-default-features` (fails to produce the binary or produces
  a stub — decide and document), `cargo tree -e normal --no-default-features`
  shows no `ksni`/`toml`/`serde`/`serde_json`; `cargo clippy --all-targets
  -- -D warnings` for both feature sets; `cargo nextest run` green.

## Unit 4 — Decouple the panel thread

- [x] 4.1 Make `Panel`'s pidfd `Option`; daemon always passes `Some`. End rule:
  no watched process → end only on channel disconnect or upstream death.
- [x] 4.2 Extract `install_client` from `PanelState::new_client` into a free
  function both the acceptor path and a socketpair path can call.
- [x] 4.3 Split `Panel::open` into shared construction, daemon acceptor setup,
  and embed socketpair-client setup.
- [x] 4.4 Add the explicit upstream connect: manual Unix socket connect from a
  display input (XDG_RUNTIME_DIR join, sun_path limit) + wl-proxy
  `with_server_fd`; no `WAYLAND_DISPLAY`/`WAYLAND_SOCKET` reads on this path.
- [x] 4.5 Add the shared output-size cell (`Arc<AtomicU64>`, 0 = unknown),
  written by the panel thread where the effective output size changes.
- [x] 4.6 DROPPED (user rule: no automated tests; manual testing only): Display-free tests: end rule without pidfd, output-size cell
  roundtrip, connect-input parsing. Verify: all gates green; daemon behavior
  unchanged.

## Unit 5 — Capture modes

- [x] 5.1 Add `Capture::Armed`/`Disarmed` to the slot/routing (pure logic);
  disarmed routes every `get_toplevel` to pass-through; the daemon arms at
  birth.
- [x] 5.2 Route `control::Command::ArmCapture`/`DisarmCapture` in the proxy:
  arm stores the new settings for the next capture; disarm only flips the mode
  (DE1: no teardown of a docked window).
- [x] 5.3 DROPPED (user rule: no automated tests; manual testing only): Display-free tests: armed-empty captures, disarmed passes through,
  re-arm after release captures the next toplevel, disarm does not touch a
  docked window's state machine.
- [x] 5.4 Verify: all gates green; binary behavior unchanged.

## Unit 6 — The embed API

- [x] 6.1 New `src/embed.rs` behind `feature = "embed"`: `Host`, `PanelOptions`,
  `Reserve`, `PanelError`/`StartError` mapping per design DE10. `Host::start`
  spawns the panel thread with no pidfd, installs the socketpair client via
  `install_client`, returns `(Host, UnixStream)`; connect failure returns
  `StartError`, never exits.
- [x] 6.2 `open_panel`/`release_panel` send the arm/disarm commands;
  `set_size`/`set_edge`/`set_gutters`/`set_reserve` synthesize typed commands
  over the channel with the fixed internal panel identity; `output_size` reads
  the shared cell. Guards at every public method boundary.
- [x] 6.3 `Drop` for `Host` ends the thread within one tick.
- [x] 6.4 DROPPED (user rule: no automated tests; manual testing only): Display-free tests: `PanelOptions`→`PanelSettings` mapping (fixed
  overlay/on-demand), pixel validation errors, `Reserve`→`ReserveMode`,
  `Gutters`→`GutterChange` all-four-set, host↔stand-in-thread channel smoke
  test (the `daemon/tests.rs` pattern), refusal mapping.
- [x] 6.5 Rustdoc on the public API documenting DE1/DE2 (recreate-the-window
  contract) with examples as prose.
- [x] 6.6 Verify — full audit: `cargo build`, `cargo build --no-default-features
  --features embed`, `cargo tree -e normal --no-default-features --features
  embed` shows no `ksni`/`toml`/`serde`/`serde_json`, clippy both feature
  sets, nextest, `cargo audit`, `make check-code-file-lines`.

## Unit 7 — Docs and live verification

- [x] 7.1 README embed section: the library use, the recreate-the-window
  contract, the feature flags, the GPL note for downstreams.
- [x] 7.2 Update `AGENTS.md` project structure for the lib/bin split and the
  new modules.
- [ ] 7.3 Live verification in a running niri session (user present): a small
  example or mbv-driven check that a host window pins/unpins through
  destroy-and-recreate.

## Final — Release (separate, explicitly user-authorized)

- [x] F.1 USER AUTHORIZATION GATE: obtain the user's explicit go-ahead for the
  version bump and tag before starting this unit.
- [x] F.2 Bump `version` to `0.5.0` in `Cargo.toml`; update README/changelog
  notes as applicable.
- [x] F.3 Full gates: `cargo fmt --all -- --check`, `cargo clippy
  --all-targets -- -D warnings` (both feature sets), `cargo nextest run`,
  `cargo audit`, `make check-code-file-lines`, plus the feature audit of 6.6.
- [ ] F.4 Tag `v0.5.0` on main and push, only on the user's explicit
  instruction.
