# manual_empty

Minimal handwritten probe of the public `brul` API. Live launch and headless
capture share one raw GPU window definition and clear pass without a widget
tree, `.brul` file, or `build.rs`.

- `cargo run -p manual_empty` opens the 640x480 GPU window titled `Empty probe`.
- `cargo run -p manual_empty -- --capture <dir>` writes `empty.png`.
- `cargo test -p manual_empty` checks fixture comparison and CLI capture
  dimensions.
- `cargo bench -p manual_empty --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`
  measures stable CPU/GPU frame, raw input latency, cold start and draw
  allocations.

`fixtures/empty.png` is blessed from the `brul` capture of the `empty` clear
color and verified pixel-for-pixel against `rust-gui-examples/apps/empty` on the
same machine. `BRUL_DISPLAY_BLESS=1` writes blessed PNGs to
`target/brul-display/blessed/` and leaves `fixtures/` unchanged.
