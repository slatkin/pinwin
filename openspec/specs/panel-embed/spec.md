# panel-embed Specification

## Purpose
Lets a host application link pinwin as a library and run the panel machinery
in-process: one panel thread on a socket pair, no daemon, no tray, no config
file, with a typed API to open, control and release the panel.

## Requirements

### Requirement: Host lifecycle

The library SHALL provide `Host::start(display)`, taking the Wayland display
as an explicit input, starting one panel thread and returning the `Host` and
one end of a Unix socket pair the host application connects its Wayland
client to. A connect failure SHALL be returned as an error; `Host::start`
SHALL NOT exit the process and SHALL NOT panic across the API boundary.

#### Scenario: Start against a compositor

- **WHEN** a host application calls `Host::start` with a display that answers
- **THEN** it receives a `Host` and a `UnixStream`, and no daemon socket file
  is created anywhere

#### Scenario: Display does not answer

- **WHEN** a host application calls `Host::start` with a display name nothing
  listens on
- **THEN** the call returns an error that names the display, and the process
  keeps running

#### Scenario: End with the host

- **WHEN** the host application drops the `Host`
- **THEN** the panel thread ends within one loop tick and the upstream
  connection closes

### Requirement: Environment-independent upstream connect

The embed panel thread SHALL connect to the compositor through an explicit
Unix socket connect built from the display input and wl-proxy's
`with_server_fd`. It SHALL NOT read `WAYLAND_DISPLAY` or `WAYLAND_SOCKET`
from the process environment.

#### Scenario: Environment variables are ignored

- **WHEN** `Host::start` runs in a process whose `WAYLAND_DISPLAY` names a
  different display than the explicit input
- **THEN** the panel thread connects to the explicit input's display

### Requirement: Capture contract

The embed panel SHALL start disarmed. `open_panel` SHALL arm the capture of
the next newly-created xdg toplevel, which docks as the panel with the given
`PanelOptions`; a toplevel that already passed through SHALL NOT be captured.
`release_panel` SHALL disarm the capture only: it SHALL NOT convert a docked
panel window back into a floating window; the docked window stays docked until
the host destroys it, and every later toplevel passes through as a normal
window.

#### Scenario: Arm then create

- **WHEN** the host calls `open_panel` and then creates a new window
- **THEN** the window's toplevel docks as the panel with the given options

#### Scenario: Already-floating window is not captured

- **WHEN** the host creates a floating window, then calls `open_panel`
- **THEN** the floating window stays floating, and only a toplevel created
  after the arm docks as the panel

#### Scenario: Release is disarm-only

- **WHEN** a docked panel exists and the host calls `release_panel`
- **THEN** the docked window stays a panel, and the next newly-created
  toplevel passes through as a normal window

#### Scenario: Host recreates its window to unpin

- **WHEN** the host calls `release_panel`, destroys its window and creates a
  new one
- **THEN** the new window is a normal floating window and no panel exists

### Requirement: Panel options

`PanelOptions` SHALL carry `edge`, `size_px`, `reserve`, `focus_ring`,
`gutters` and `tween_ms`. The embed panel SHALL use the layer `overlay` and
the keyboard mode `on-demand`, fixed. `size_px` SHALL be a whole number of
logical pixels; percent sizes are not part of the embed API. `reserve` SHALL
be one of `Push`, `Cover` or `None` with the same meaning as the daemon's
reserve modes. Invalid options SHALL be refused with an error before any
panel state changes.

#### Scenario: Fixed layer and keyboard

- **WHEN** a panel is opened with any `PanelOptions`
- **THEN** its layer surface is on the `overlay` layer with `on-demand`
  keyboard interactivity

#### Scenario: Invalid size refused

- **WHEN** `open_panel` or `set_size` gets a size of zero pixels
- **THEN** the call returns an error and the panel does not change

### Requirement: Panel control commands

`set_size`, `set_edge`, `set_gutters` and `set_reserve` SHALL apply the same
change as the daemon's panel commands of the same name, with the same
validation and the same refusal reasons. An animation SHALL use the request's
duration or the panel's `tween_ms` with the existing clamp. Every API call
SHALL validate and return without waiting for compositor roundtrips; a refusal
SHALL be returned as a typed error, never a process exit and never a panic.

#### Scenario: Set edge applies live

- **WHEN** a docked panel gets `set_edge` to another edge
- **THEN** the panel moves to the new edge without the app restarting, as the
  daemon's `set-edge` does

#### Scenario: Refusal surfaces as an error value

- **WHEN** a `set_size` asks for a geometry the output cannot hold
- **THEN** the call returns a `PanelError` carrying the refusal reason and the
  panel keeps its previous size

### Requirement: Output size

`output_size` SHALL return the logical size of the output the panel is docked
on as `Option<(u32, u32)>`, `None` while the size is unknown. The value is
eventually consistent shared state written by the panel thread; the call SHALL
NOT roundtrip the compositor and SHALL NOT block on the panel thread's answer.

#### Scenario: Unknown before the compositor reports

- **WHEN** the host calls `output_size` before the compositor has reported an
  output size
- **THEN** it returns `None`

#### Scenario: Size after docking

- **WHEN** the panel has docked on an output of 1920x1080 logical pixels
- **THEN** a later `output_size` returns `Some((1920, 1080))`

### Requirement: No daemon coupling

The embed build SHALL create no daemon socket, start no tray icon, read no
config file and run no CLI parsing. With `default-features = false,
features = ["embed"]` the build SHALL NOT link `ksni` or `toml`. The daemon,
its wire format and the binary SHALL remain the default build, unchanged.

#### Scenario: Embed feature build

- **WHEN** the crate is built with `default-features = false, features = ["embed"]`
- **THEN** the build succeeds and neither `ksni` nor `toml` appears in its
  dependency tree

#### Scenario: Default build unchanged

- **WHEN** the crate is built with default features
- **THEN** the `pinwin` binary behaves exactly as before this change

### Requirement: Typed control vocabulary

The panel commands and their error and status types SHALL live in a
feature-independent core module with no serialization and no panel names. The
daemon's IPC SHALL be a serialization and routing adapter over that vocabulary,
and the embed host SHALL send the typed commands to the panel thread in memory.

#### Scenario: One command path

- **WHEN** the embed host sends `set_edge` and the daemon routes a `set-edge`
  IPC request for a panel
- **THEN** both reach the panel thread as the same typed command value and get
  the same validation
