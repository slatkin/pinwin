# Spec Delta

## ADDED Requirements

### Requirement: Crop state

`cropped` SHALL return `true` while a size change's tween crops the panel
surface, and `false` otherwise. The value is shared state written by the panel
thread; the call SHALL NOT roundtrip the compositor and SHALL NOT block on the
panel thread's answer. `on_crop_change` SHALL store one listener, replacing an
earlier one, and the panel thread SHALL call it with the new value once for
each change of the value, in order.

#### Scenario: No crop at rest

- **WHEN** the panel is docked and no size change is in progress
- **THEN** `cropped` returns `false`

#### Scenario: A size change crops the panel

- **GIVEN** a listener set with `on_crop_change`
- **WHEN** the host calls `set_size` with a duration and the tween starts to crop the panel surface
- **THEN** the listener is called with `true`, and `cropped` returns `true` while the tween runs

#### Scenario: The crop ends

- **GIVEN** a tween that crops the panel surface
- **WHEN** the tween reaches its target size
- **THEN** the listener is called with `false`, and `cropped` returns `false`

#### Scenario: Hide and show crop nothing

- **WHEN** the host calls `hide`, `show`, or `toggle`
- **THEN** the listener is not called and `cropped` stays `false`
