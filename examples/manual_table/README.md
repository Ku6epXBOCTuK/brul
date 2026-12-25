# manual_table

Handwritten virtualized table probe of the public `brul` API. Live launch,
headless capture and benchmarks share one `WindowDef` and one `Runtime`.

- `cargo run -p manual_table -- --backend gpu` opens the 1000x700 GPU window.
- `cargo run -p manual_table -- --backend gpu --capture <dir>` writes the ten
  scenario PNGs.
- `cargo test -p manual_table` checks model transitions, scenario states and
  captured PNG dimensions.
- `cargo bench -p manual_table --bench frame` measures CPU and GPU frame paths
  for 1000, 10000 and 100000 rows.

`fixtures/` holds the blessed PNGs of this probe; `fixtures/reference/` holds
the PNGs from `rust-gui-examples/apps/table`. Layout, colors, font family and
weight match the reference. Glyph and rounded-border anti-aliasing differs
because `brul` renders with `cosmic-text`/`swash` while the reference harness
uses `ab_glyph`.

`BRUL_DISPLAY_BLESS=1` writes blessed PNGs to `target/brul-display/blessed/` and
leaves `fixtures/` unchanged.
