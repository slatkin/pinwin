# Tasks: add-embed-crop-state

Global gates for every unit: `cargo fmt --all`, `cargo clippy --all-targets
-- -D warnings` for both feature sets, `cargo nextest run`. No lint
suppression without per-instance user approval.

## 1. The crop cell

- [ ] 1.1 Add the shared crop cell beside the output-size cell (design DC2,
  DC4): one atomic the panel thread stores and the host loads.
- [ ] 1.2 Store it where the proxy applies a composition to the panel surface:
  `true` when the applied fraction is not whole, `false` when it is (DC1).
  Test the mapping from an applied composition to the stored value.

## 2. The embed API

- [ ] 2.1 Add `Host::cropped()` and `Host::on_crop_change(listener)` (DC2,
  DC3): the panel thread calls the listener after it stores a changed value,
  once per change, in order. Document the listener rules.
- [ ] 2.2 Test the listener contract without a compositor: one call per
  change, in order, and no call when the value does not change.

## 3. Docs and release

- [ ] 3.1 Update `README.md` and `AGENTS.md` for the new API.
- [ ] 3.2 Release the next patch version (0.5.3): version bump, tag, and the
  AUR package checksum, as earlier releases were made.
