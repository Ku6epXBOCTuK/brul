# Measurements

A snapshot comes from one machine. It is not an acceptance criterion. Compare
only runs on the same machine and toolchain. Time is the Criterion estimate.
Spread and outliers stay in the run report.

Machine: Intel Core i7-8700K (6 cores, 12 threads), Windows 10 Home 10.0.19045
x86_64, `nightly-2026-11-25`, rustc 1.102.0-nightly (739adecd4 2026-11-24),
cargo 1.102.0-nightly (ae8f06eb4 2026-11-21). Criterion: 50 samples, 1 s
warm-up, 2 s measurement for `brul-reactive` and 3 s for `brul`.

Scenarios and code: `crates/brul-reactive/benches/reactive.rs`,
`benches/each.rs`, `benches/read.rs`, `benches/layout.rs`, `benches/dpi.rs`,
`benches/paint.rs`, `benches/tree_topology.rs`, `benches/scale.rs`, and
`examples/manual_table/benches/frame.rs`. Scripts:
`docs/dev/scripts/measure-startup.ps1`, `compare-frames.ps1`, and
`measure-second-window.ps1`. The core contract is in
[architecture.md, "Reactive core"](architecture.md#reactive-core). Measurement
rules for reference probes are in
[product.md](product.md#manual-reference-applications).

## Manual probe against the reference

`examples/manual_table` reproduces `apps/table` on the public `brul` API:
1000x700 GPU window, 100 000 rows, 14 visible slots, 56 cell widgets, virtual
scroll extent `rows * 34`. Command:
`cargo bench -p manual_table --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`.

`Scenario` in `examples/manual_table/benches/frame.rs` owns `prepare`, `apply`,
`cycle_len`, `check_change` and `reversible`. Hover alternates between a cell
and the neutral point; scroll alternates +3 and -3 wheel steps. Criterion
`iter_custom` runs whole cycles only, so each batch starts and ends in the
canonical state. `stable`, `stable-idle`, `hover` and `scroll` assert that
readback equals the canonical frame; `hover` and `scroll` also assert a
non-empty frame and a real pixel change before sampling. `type`, `cell_edit`,
`add_delete` and `sort` change undo history or rows.

`iter_custom` measures wall time per batch and, for GPU groups, adds one
`readback_target` wait after the batch. Stage attribution: 4 discarded warm-up
cycles, then 10 batches of 10 cycles. Each iteration records `input`
(`apply_action`), `reactive` (`dispatch` + `flush`), and five `FrameStages`
values from `Headless::take_stages()`: `advance`, `layout`, `snapshot`,
`gpu_buffers`, `submit`. `cpu` is the sum of those seven stages. GPU groups call
`finish_gpu()` once per batch and divide elapsed time by the iteration count.
Values below are median / p95 in us.

Forced CPU stages at 100 000 rows:

| Scenario |            cpu |      input |    reactive |   advance |    layout |      snapshot |   gpu_buffers |        submit |
| -------- | -------------: | ---------: | ----------: | --------: | --------: | ------------: | ------------: | ------------: |
| stable   |  221.8 / 425.3 |  0.0 / 0.0 |   0.0 / 0.0 | 0.1 / 0.3 | 0.0 / 0.0 |  76.8 / 149.3 |  64.2 / 102.8 |  83.6 / 173.1 |
| hover    |  395.7 / 762.9 | 4.7 / 13.7 | 26.3 / 48.3 | 0.1 / 0.2 | 0.0 / 0.0 | 112.9 / 203.0 | 108.3 / 224.6 | 131.2 / 314.9 |
| scroll   | 454.1 / 1019.4 |  2.4 / 6.0 | 16.3 / 35.0 | 0.1 / 0.2 | 0.0 / 0.0 |  57.8 / 116.9 | 255.2 / 495.2 | 122.2 / 300.4 |

Incremental CPU stages at 100 000 rows (`FramePolicy::Incremental`):

| Scenario |           cpu |     input |    reactive |   advance |    layout |    snapshot |   gpu_buffers |        submit |
| -------- | ------------: | --------: | ----------: | --------: | --------: | ----------: | ------------: | ------------: |
| stable   |     0.1 / 0.2 | 0.0 / 0.0 |   0.0 / 0.0 | 0.1 / 0.2 | 0.0 / 0.0 |   0.0 / 0.0 |     0.0 / 0.0 |     0.0 / 0.0 |
| hover    | 193.7 / 320.5 | 2.7 / 5.4 | 19.3 / 30.7 | 0.1 / 0.2 | 0.0 / 0.0 | 30.3 / 49.0 |   59.3 / 94.3 |  77.3 / 135.9 |
| scroll   | 386.7 / 958.7 | 2.1 / 4.6 | 15.1 / 31.5 | 0.1 / 0.1 | 0.0 / 0.0 | 26.4 / 57.2 | 231.4 / 541.4 | 111.8 / 352.6 |

GPU-complete frame time with CPU total:

| Scenario |     Forced cpu | Forced gpu_complete | Incremental cpu | Incremental gpu_complete |
| -------- | -------------: | ------------------: | --------------: | -----------------------: |
| stable   |  236.2 / 385.8 |       792.0 / 866.7 |       0.0 / 0.2 |            391.7 / 477.0 |
| hover    |  282.7 / 671.0 |       604.2 / 656.6 |   232.3 / 357.8 |            494.6 / 617.5 |
| scroll   | 891.7 / 1802.4 |     1218.6 / 1672.0 |   414.7 / 818.0 |            757.6 / 905.5 |

`stable-idle` under `render_if_dirty` is 0.0 / 0.1 us. Reference `apps/table`
(`apps/table/NOTES.md`, same backend and viewport): 180-220 us CPU, 198-228 us
GPU complete, 13.56 ms sort. Sort 100 000 rows on `manual_table`: 13.88 ms CPU.

## Steady hover frame allocations

BRUL-owned stages keep reusable buffers. A warmed incremental hover frame makes
0 `alloc` and 0 `realloc` calls in `brul-gui` and `brul-window`, through
`FrameCache::update` and the software `Frame::paint`.

```powershell
cargo test -p brul-window --lib warmed_hover_frames_allocate_nothing_in_brul_stages
```

The `wgpu` backend allocates on every frame outside BRUL: `create_view`,
`create_command_encoder`, `finish`, `submit`, and a staging buffer per
`queue.write_buffer` call. Floor on this machine (Vulkan, hardware adapter,
40x20 offscreen, 8 warmed hover frames, median 63, range 63-64 `alloc`, 0
`realloc`; call stacks in `wgpu_hal` and `wgpu_core`):

```powershell
cargo test -p brul-window --lib gpu_hover_frame_allocation_floor -- --ignored --nocapture
```

## Startup, backend comparison, and second window

`docs/dev/scripts/measure-startup.ps1` builds `hello` and compares first-frame
time of the `software` and `gpu` backends with `BRUL_STARTUP_LOG = 1`.
`docs/dev/scripts/compare-frames.ps1` compares steady raster time of both
backends with `BRUL_STARTUP_LOG`, `BRUL_FRAME_DUMP` and `BRUL_LOG_FILE`.
`docs/dev/scripts/measure-second-window.ps1` builds
`brul-window/examples/two_windows.rs` and reports `Instance`, `request_adapter`,
`request_device`, and surface configure marks for both windows.

## DPI: text and atlas

`cargo bench -p brul --bench dpi`: 16 UI rows at sizes 14/16/18/24, scales
1.00/1.25/1.50/2.00, system scale 100% on both 2560x1440 screens.

| Scale | Cold layout | Repeat | Atlas entries |
| ----- | ----------: | -----: | ------------: |
| 1.00  |     11.6 ms | 651 us |           428 |
| 1.25  |     11.3 ms | 627 us |           430 |
| 1.50  |     13.1 ms | 631 us |           425 |
| 2.00  |     13.1 ms | 649 us |           427 |

Cold layout creates a new `TextEngine` per iteration and shapes all 64 "row x
size" pairs. Font loading is excluded. Repeat uses a ready atlas.

## Tree topology and active animation registry

`cargo bench -p brul --bench tree_topology -- --sample-size 10` with a counting
`GlobalAlloc`. Synthetic trees of 60, 500 and 2000 nodes: root column, row
containers, text leaves. The build row counts allocations of `WidgetTree::new`
only. Median / p95 over 200 samples with 10 warm-up passes:

| Operation      | Nodes |  Median |     p95 | Allocs/op |
| -------------- | ----: | ------: | ------: | --------: |
| build          |    60 |  211 us |  284 us |        35 |
| layout         |    60 |   38 us |   89 us |         0 |
| hit            |    60 |  0.4 us |  0.5 us |         1 |
| snapshot-hover |    60 |   14 us |   18 us |       1.1 |
| build          |   500 | 1318 us | 2593 us |        51 |
| layout         |   500 |  257 us |  610 us |         0 |
| hit            |   500 |  0.6 us |  1.2 us |         1 |
| snapshot-hover |   500 |  253 us |  681 us |       1.2 |
| build          |  2000 | 4424 us | 7058 us |        61 |
| layout         |  2000 | 1817 us | 3078 us |         0 |
| hit            |  2000 |  0.8 us |  0.8 us |         1 |
| snapshot-hover |  2000 |  952 us | 1967 us |       1.3 |

Leaf widgets carry a 10 s opacity transition triggered on 0, 1 or 10% of leaves
before sampling. Median / p95 in us and mean allocations per `advance` call over
200 timed samples:

| Scenario             | Nodes | Median / p95 | Allocs/op |
| -------------------- | ----: | ------------ | --------: |
| advance/idle         |    60 | 0.1 / 0.1    |       0.0 |
| advance/idle         |   500 | 0.1 / 0.1    |       0.0 |
| advance/idle         |  2000 | 0.1 / 0.1    |       0.0 |
| advance/one          |  2000 | 0.2 / 0.2    |       0.0 |
| advance/active-10pct |  2000 | 25.3 / 29.6  |       0.0 |
| animating/idle       |  2000 | 0.0 / 0.1    |         - |

`advance` and `animating` read one sparse active set in `Arena` keyed by `Slot`.
`advance/active-10pct` cost grows with the active count, not tree size. Run
noise on this machine is above 20% for time; allocation counts are exact.

## Local frame scalability thresholds

`cargo bench --bench scale` (`benches/scale.rs`), `bench` profile, 800x600
viewport, scale 1.0. Synthetic rows of text leaves at 100, 500, 2000, 5000 and
10000 nodes, with 1 or 8 glyphs per leaf. `DIRTY` is 1, 10 or 100 leaf ids,
split between geometry and visual. `snapshot-full` runs `WidgetTree::layout` as
setup outside the timer and times `WidgetTree::snapshot` (full `build_scene`);
`snapshot-patch` times `WidgetTree::snapshot_with_dirty`; `commands-*` times
`draw_commands` into reused buffers; `paint-*` times `Frame::paint` at 320x200.
A counting `GlobalAlloc` reports allocations per operation. Each stage has 100
samples after 3 warm-ups; values are median / p95 in us.

CPU stages, 1 glyph per leaf (median / p95 us, mean allocs per op):

| Nodes | Scene glyphs | snapshot-full | snapshot-patch D=1 |      D=10 |       D=100 | commands-full |  paint-full |
| ----: | -----------: | ------------: | -----------------: | --------: | ----------: | ------------: | ----------: |
|   100 |           90 |   34.6 / 37.7 |          0.2 / 0.3 | 3.0 / 3.3 |           - |     2.0 / 2.9 | 24.3 / 26.7 |
|   500 |          477 | 375.3 / 657.6 |          0.5 / 0.6 | 6.5 / 6.8 | 60.2 / 72.5 |   15.9 / 28.5 | 64.0 / 72.8 |
|  2000 |         1955 |   1957 / 3035 |          0.2 / 0.3 | 3.1 / 3.6 | 35.4 / 39.9 |   83.3 / 90.2 |  78.8 / 144 |
|  5000 |         4929 |   4841 / 6750 |          0.4 / 0.4 | 5.2 / 5.6 | 40.8 / 68.7 |     120 / 308 |   246 / 432 |
| 10000 |         9900 |  9571 / 12430 |          0.3 / 0.4 | 4.6 / 5.1 | 36.7 / 38.2 |     260 / 505 |  436 / 1045 |

CPU stages, 8 glyphs per leaf (median / p95 us):

| Nodes | Scene glyphs | snapshot-full | snapshot-patch D=1 |      D=10 |       D=100 | commands-full |  paint-full |
| ----: | -----------: | ------------: | -----------------: | --------: | ----------: | ------------: | ----------: |
|   100 |          720 |   34.9 / 37.8 |          0.5 / 0.5 | 3.0 / 3.1 |           - |   13.0 / 17.6 |   150 / 295 |
|   500 |         3816 |     330 / 520 |          0.2 / 0.3 | 3.1 / 3.2 | 53.7 / 58.7 |   47.4 / 54.3 |   205 / 330 |
|  2000 |        15640 |   1742 / 2717 |          0.2 / 0.3 | 3.1 / 3.2 | 35.3 / 56.0 |     203 / 328 |   429 / 916 |
|  5000 |        39432 |   4689 / 6930 |          0.2 / 0.3 | 3.1 / 3.2 | 35.7 / 58.2 |    611 / 1160 | 1004 / 1665 |
| 10000 |        79200 |  9645 / 13579 |          0.5 / 0.6 | 6.4 / 6.6 | 69.5 / 72.9 |   1510 / 2479 | 2551 / 3888 |

GPU staged frame via `Headless::take_stages()`, 1 glyph per leaf, one dirty leaf
id on patch frames, 50 samples, median / p95 us:

| Nodes | full snapshot | full gpu_buffers | full submit | patch snapshot | patch gpu_buffers | patch submit |
| ----: | ------------: | ---------------: | ----------: | -------------: | ----------------: | -----------: |
|   500 |     176 / 358 |         90 / 180 |    51 / 127 |      0.6 / 0.8 |         5.6 / 7.7 |      48 / 64 |
|  2000 |   1435 / 1953 |        441 / 748 |    99 / 181 |      1.0 / 1.3 |        9.6 / 12.4 |      82 / 95 |
|  5000 |   4822 / 6285 |      1249 / 2707 |   143 / 216 |      0.6 / 0.8 |         5.6 / 7.6 |      47 / 59 |

Thresholds on this machine and toolchain:

- Full `build_scene` costs about 0.95 us per node and does not depend on glyph
  count. It crosses the 16.7 ms frame budget near 17 000 nodes.
- A patch costs about 0.5 us per dirty id plus 0.2 us lookup, flat in tree size:
  1 id is 0.2-0.5 us, 10 ids are 3-6.6 us, 100 ids are 35-70 us.
- Glyph count scales `draw_commands` and `Frame::paint`: 1 to 8 glyphs per leaf
  multiplies `commands-full` by about 5.8 and `paint-full` by about 5.9 at 10
  000 nodes; `commands-patch` at 100 dirty ids goes from 4.8 to 20.4 us.
- The full GPU frame (`snapshot` + `gpu_buffers` + `submit`) is about 6.2 ms at
  5 000 nodes and extrapolates to 16.7 ms near 13 000 nodes. `submit` is a wgpu
  floor near 50-140 us on full and patch frames.
