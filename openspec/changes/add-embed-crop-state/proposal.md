# Proposal

## Why

mbv's GUI shows a video on a Wayland subsurface of its pinned window: mpv
presents the frames on a surface of its own, under a transparent box in the
window. pinwin tweens a size change by cropping the panel surface with its own
`wp_viewport`. A crop of a surface does not cut its child surfaces, so for the
length of the tween the video shows past the panel's visible edge. The embedder
has to hide its child surfaces while the panel is cropped, and show them again
when the crop ends.

Today the embedder cannot know either moment. `embed::Host` answers the size
command when it is applied, not when the tween ends; a grow tween starts only
after the app's commit; the proxy forwards frame callbacks unchanged; and the
tween's state is private to the proxy. A timer on the requested duration would
be a guess that can drift from the real tween.

## What Changes

- `embed::Host` gains `cropped()`: whether a size change's tween crops the panel
  surface now. It is shared state the panel thread publishes, read without a
  round trip, as `output_size()` is.
- `embed::Host` gains `on_crop_change(listener)`: the panel thread calls the
  listener with the new value each time the published value changes, at the
  start of a cropping tween and at its end. The embedder uses it to wake its
  own loop, because nothing else redraws the embedder during pinwin's crop.
- The daemon, the binary, and the wire format do not change.

## Non-goals

- No change to how the tween crops or how long it runs.
- No crop state for `hide`, `show`, or `toggle`: they unmap and map at once and
  crop nothing.
- No event on the daemon's `subscribe` stream.
