# manual_minimal

Minimal handwritten probe of the public `brul` API. Live launch and headless
capture share one `WindowDef` and one `Runtime`.

- `cargo run -p manual_minimal` opens the 640x480 GPU window.
- `cargo run -p manual_minimal -- --capture <dir>` writes the five scenario
  PNGs.
- `cargo test -p manual_minimal` checks typed state transitions, scenario states
  and captured PNG dimensions.

`fixtures/` holds the reference PNGs from `rust-gui-examples/apps/minimal`.
Layout, colors, header icons, font family and weight match the reference. Glyph
and rounded-border anti-aliasing differs because `brul` renders with
`cosmic-text`/`swash` while the reference harness uses `ab_glyph`.
`BRUL_DISPLAY_BLESS=1` writes blessed PNGs to `target/brul-display/blessed/` and
leaves `fixtures/` unchanged.
