# Design

## Context

- The tween crops the panel surface through the proxy's own `wp_viewport`
  (`proxy::compose`): the visible fraction of the destination length maps to
  the same fraction of the source length, taken from the docked edge.
  `Fraction::whole()` is the value for a change that is not animated.
- The tween driver (`proxy::tween::drive`) knows whether a tween runs
  (`is_running`) and its current fraction (`tween_fraction`). Both are private
  to the proxy.
- `embed::Host::output_size()` reads a value the panel thread publishes once
  per loop pass (`proxy::size_cell`, add-embed-library DE9): one atomic, never
  blocking, eventually consistent.

## Decisions

### DC1. The fact is "the panel surface is cropped"

`cropped()` is true while the composition the proxy applies to the panel
surface has a visible fraction other than whole, and false otherwise. It is the
fact an embedder with child surfaces needs: while it is true, a child surface
can show outside the panel's visible part. A grow tween that waits for the
app's commit is not cropped until the crop starts.

### DC2. A published cell, like the output size

The panel thread stores the value in a shared atomic each time the composition
it applies changes between cropped and not cropped. `cropped()` loads it. A read
never blocks and needs no command round trip, the same contract as
`output_size()` (DE9).

### DC3. A listener for the change

`on_crop_change(listener: impl Fn(bool) + Send + 'static)` stores one listener;
a later call replaces it. The panel thread calls it after it stores a changed
value, with that value, once per change and in order. The listener runs on the
panel thread, so it must return quickly and must not call back into the
`Host` (the embedder sends itself a wake and returns). The listener is the
embedder's only signal at the end of a crop: the embedder's own window does not
redraw during pinwin's crop.

### DC4. Embed-only

The cell and the listener belong to the embed host. The daemon build does not
compile the listener; the shared core keeps only the cell, under the same
gating as the output-size cell.

## Risks

- [A listener that blocks stalls the panel thread] → DC3 documents the rule,
  and the doc example sends a wake and returns.
- [The value lags the compositor's frame by one loop pass] → Accepted, as for
  `output_size()`: the crop starts and ends at the proxy's own commits, which
  the same pass publishes.
