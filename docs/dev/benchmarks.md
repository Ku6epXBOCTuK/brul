# Measurements

A snapshot is from one machine. It is not an acceptance criterion. Compare only
runs on the same machine and toolchain. Scenarios and code are in
`crates/brul-reactive/benches/reactive.rs`, `benches/each.rs`, and
`benches/read.rs`. The core contract is in
[architecture.md, "Reactive core"](architecture.md#reactive-core).

All snapshots below come from one machine:

- CPU: Intel Core i7-8700K, 6 cores and 12 threads.
- OS: Windows 10 Home, 10.0.19045, x86_64.
- Toolchain: `nightly-2026-11-25`, rustc 1.102.0-nightly (739adecd4 2026-11-24),
  cargo 1.102.0-nightly (ae8f06eb4 2026-11-21).
- Criterion mode: 50 samples, 1 s warm-up, 2 s measurement for `brul-reactive`
  and 3 s for `brul`.

Snapshots recorded before 2026-12-02 used `nightly-2026-10-15`, rustc
1.101.0-nightly (7df81381d 2026-10-14), cargo 1.101.0-nightly.

Time is the Criterion estimate. Spread and outliers stay in the run report.

## 2026-11-17, after the performance series (BRUL-415 to BRUL-489)

Runs use the same machine and `nightly-2026-10-15`. This snapshot replaces two
earlier sections on the core and on reads. Earlier steps of the series stay in
the file history.

`cargo bench -p brul-reactive`

| Scenario         | Size |    Time |
| ---------------- | ---: | ------: |
| chain            |   10 |  637 ns |
| chain            |  100 | 5.43 µs |
| chain            | 1000 | 55.6 µs |
| diamond          |    — |  262 ns |
| many_subscribers |   10 |  649 ns |
| many_subscribers |  100 | 11.3 µs |
| many_subscribers | 1000 |  557 µs |
| batched_writes   |   10 |  410 ns |
| batched_writes   |  100 | 3.69 µs |

`cargo bench -p brul --bench read`

| Scenario                |    Time |
| ----------------------- | ------: |
| read/property_string    | 32.6 ns |
| read/property_string_id | 20.9 ns |
| read/property_scalar    | 46.1 ns |
| read/property_scalar_id | 25.6 ns |
| binding/props_read      |  138 ns |
| binding/props_read_id   | 87.9 ns |

`cargo bench -p brul --bench each`

| Scenario                  |    Time |
| ------------------------- | ------: |
| each_row/scope_6_bindings | 1.16 µs |
| each_row/widgets          |  888 ns |
| scope_depth/depth_1       | 10.0 ns |
| scope_depth/depth_3       | 9.73 ns |
| apply_row/scope_swap      | 12.8 ns |

`cargo bench -p brul --bench layout`

| Scenario             |    Time |
| -------------------- | ------: |
| layout/window        | 83.4 µs |
| layout/synthetic-500 |  551 µs |

What changed since the last snapshot:

- BRUL-415: a property is read through its own signal, not through a shared
  component revision. `chain/1000` went from 182 to 55.6 µs. `diamond` went from
  0.99 to 0.26 µs. `batched_writes/100` went from 16.5 to 3.69 µs. The cost is
  an environment variable read. It subscribes to the coarse `external` signal,
  so the read became a signal read. Do not read differences below 3 ns.
- BRUL-416, BRUL-485, and BRUL-489: the arena reuses slots. Marking uses its own
  stack and queue. The dependency list does not lose capacity. The bench does
  not allocate a push. `brul-reactive/tests/alloc_notify.rs` and the rebuild
  section below hold that guarantee.
- BRUL-419 and BRUL-118: a matching `each` row is not built at all. The key is
  hashed separately from the element. Earlier `each_row/*` results stayed as
  they were.

Two runs of `read` and `each` differ by up to 15% across rows. Run noise is
above a difference of a few nanoseconds.

## Allocations on a steady hover frame (BRUL-907)

BRUL-owned stages keep reusable buffers. A warmed incremental hover frame makes
0 `alloc` and 0 `realloc` calls in `brul-gui` and `brul-window`, through
`FrameCache::update` and the software `Frame::paint`. A thread-local counting
`GlobalAlloc` checks the invariant on the current test thread:

```powershell
cargo test -p brul-window --lib warmed_hover_frames_allocate_nothing_in_brul_stages
```

The `wgpu` backend allocates on every frame outside BRUL: `create_view`,
`create_command_encoder`, `finish`, `submit`, and a staging buffer per
`queue.write_buffer` call. `wgpu-core` and `wgpu-hal` own those calls, and
`brul-window` has no API to reuse them. The same counter reports the floor on
this machine (Vulkan, hardware adapter, 40x20 offscreen, 8 warmed hover frames,
median 63, range 63-64 `alloc`, 0 `realloc`; call stacks are in `wgpu_hal` and
`wgpu_core`):

```powershell
cargo test -p brul-window --lib gpu_hover_frame_allocation_floor -- --ignored --nocapture
```

The generated `BRUL_ALLOC_COUNT` counter was removed with the codegen hook. It
counted the whole application and could not reach 0 on the GPU backend.

## 2026-11-16, cold start and config (BRUL-196)

Cold start method: run `cargo build --release`, then start the application five
times with `$env:BRUL_STARTUP_LOG = "1"`. Stop the process after 2.5 s. Take the
line `brul startup: first frame in ...` from `~/.config/brul/<exe>.log`.

The measurement runs from entry into the event loop (`run_windows`) to the first
shown frame. It includes window creation, GPU context, fonts, and tree building.
EXE loading and log initialization are not included. Add process startup to get
the "time from click". Only `BRUL_STARTUP_LOG` prints the line. By default there
is no line. An elevated process does not inherit the caller's environment. Set
the variable in the user profile.

Config check method: replace the file with broken TOML (`unclosed array`). Start
the application. Capture the exit code and the tail of the log. The parse error
and line number go to `~/.config/brul/<exe>.log` at `WARN` level. The
application starts with defaults. The broken file is not overwritten. The next
settings save replaces it.

## 2026-11-17, DPI: text and atlas (BRUL-196)

The monitor scale did not change. Both screens are 2560×1440 at 100%. winit
takes scale only from the system. One build was measured with
`cargo bench -p brul --bench dpi`: 16 UI rows at four sizes (14/16/18/24), at
scales 1.00/1.25/1.50/2.00.

| Scale | Cold layout | Repeat | Atlas entries |
| ----- | ----------: | -----: | ------------: |
| 1.00  |     11.6 ms | 651 µs |           428 |
| 1.25  |     11.3 ms | 627 µs |           430 |
| 1.50  |     13.1 ms | 631 µs |           425 |
| 2.00  |     13.1 ms | 649 µs |           427 |

Cold layout uses a new `TextEngine` on each iteration. It shapes and rasterizes
all 64 "row × size" pairs. Font loading is not included. Iteration setup creates
the engine.

Repeat uses the same rows against a ready atlas.

What the data shows:

- Rasterization at 150–200% costs 13% more. There are the same glyphs, but each
  is larger.
- Repeat layout does not depend on scale. It is atlas hits.
- A 1024×1024 atlas holds the whole set even at 200%. That is 4 MiB of RGBA at
  any scale.

Not measured: real window startup at a fractional scale. That needs a screen
with a setting other than 100%. Tests in `brul-gui` (text metrics) and
`brul-window` (surface and frame) hold that surface and layout follow
`config × scale`.

## 2026-11-17, rebuild without arena growth (BRUL-416)

A temporary test counts allocations in the global allocator. It makes 2000
rebuilds. Each has a scope with ten effects and `EffectScope::dispose`. `alloc`
and `realloc` are counted separately. Bytes are the requested size.

| Build         | Allocs | Reallocs |   Bytes |
| ------------- | -----: | -------: | ------: |
| without reuse |  66003 |     4015 | 6462176 |
| reuse         |  66004 |     4006 | 1746000 |

The call counts are the same. An effect and its closure are allocated as before.
What disappears is `Vec<Node>` growth. 20 000 created and stopped effects
request 1.7 MiB instead of 6.5 MB.

## 2026-11-18, example start on two backends (BRUL-530)

One `hello` binary switches backends through the `--backend` flag, which is
`software` or `gpu`. The launcher writes the choice to
`WindowConfig.settings.backend` before `run_generated_with_platform`.

`docs/dev/scripts/measure-startup.ps1` makes the measurement: build with
`cargo build --release -p hello`, run five times per backend, delete the log
before each run, wait for the line
`brul startup: first frame in ... ms, backend ...`, then stop the process. The
binary path comes from `cargo metadata`. In this copy the target directory is
`F:/Cache/cargo-target/brul`.

```powershell
.\docs\dev\scripts\measure-startup.ps1
```

| Backend  | First frame, median |        Min / max | From start to line, median |
| -------- | ------------------: | ---------------: | -------------------------: |
| software |             69.7 ms |   63.1 / 75.1 ms |                   193.4 ms |
| gpu      |            629.9 ms | 602.9 / 689.0 ms |                   746.6 ms |

The inner mark runs from entry into the event loop to the first frame. The outer
mark runs from process start to the log line.

The software path does not search for an adapter and does not create a GPU
context. It reaches the first frame about 9 times faster.

The numbers come from one machine. They do not transfer to another. An elevated
process does not inherit the caller's environment. Set `BRUL_STARTUP_LOG` in the
user profile and pass the backend as a command-line argument. Frame equality
between the two paths was not checked. Only time to first frame was compared.

## 2026-11-18, GPU frame against CPU frame (BRUL-537, BRUL-546)

This dev check does not run in CI. The adapter is not reliable, so compare on a
machine with a window. Build and run:

```powershell
cargo build --release -p hello
.\docs\dev\scripts\compare-frames.ps1
```

The script starts `hello` on the `software` and `gpu` backends in turn.
`BRUL_STARTUP_LOG=1` makes the application redraw every 16 ms and print startup
and raster marks. `BRUL_FRAME_DUMP` sets the path to an RGBA frame after 60
redraws, when animations have settled. `BRUL_LOG_FILE` sends the log to
`target/frame-compare` instead of the user directory. The script closes the
window with `CloseMainWindow` so the raster mark can be written. Then it swaps R
and B in the GPU dump if the surface is BGRA. It counts a byte-by-byte
difference.

| Backend  | First frame | Raster first | Raster steady, median | Frames |
| -------- | ----------: | -----------: | --------------------: | -----: |
| software |      192 ms |       7.2 ms |                8.5 ms |    384 |
| gpu      |     1279 ms |      10.8 ms |               16.5 ms |    241 |

`raster steady` is `renderer.render` time without the first frame.

A repeat run gives the same order. The software backend starts faster. It draws
a steady frame more slowly.

## 2026-12-08, two GPU windows in one loop (BRUL-379)

`docs/dev/scripts/measure-second-window.ps1` builds
`brul-window/examples/two_windows.rs`, runs it five times, and prints medians.
The example opens one window, opens a second one through a `Waker`, and closes
both. `BRUL_STARTUP_LOG=1` prints one line per instance, device, and surface.

| Mark                     |   Median |
| ------------------------ | -------: |
| device creations         |        1 |
| `Instance`               | 130.8 ms |
| `request_adapter`        | 205.1 ms |
| `request_device`         |  46.3 ms |
| first surface configure  | 211.9 ms |
| second surface configure |  28.7 ms |

The second window no longer pays for `Instance`, `request_adapter`, or
`request_device`. The task's original four runs measured about 380 ms for those
steps in the second window of `bropicker`. A repeated surface configure is still
a separate cost. Numbers come from one machine.

## Input latency on reference applications

The working stage in [product.md](product.md#manual-reference-applications)
measures the delay from an input event to the committed frame that shows its
result. Measure it on the same machine and toolchain as the other sections and
compare only runs in this section.

Measure a rail click, a window drag, and the first frame with the GPU and the
software backend. A delay that a user can see is a bug. Record the method next
to the number: the application, the backend, the event, and the toolchain. A run
on another machine or toolchain opens a new section.

## 2026-12-25, virtual table probe on brul runtime (BRUL-892)

The CPU and GPU tables below were taken on `fee1fb8`, before `4d1239d` removed
the unconditional layout call from `Headless::sync`. The stage section after
them replaces those numbers on the current code.

`examples/manual_table` reproduces `apps/table` with the public `brul` API: one
window-level capability, 14 fixed visible slots (56 cell widgets), a virtual
scroll extent of `rows * 34`, and the same 100 000 generated rows. Window size
is 1000x700 on the GPU backend.
`cargo bench -p manual_table --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`.
Machine and toolchain are the ones listed at the top of this file.

CPU, time per iteration (input plus layout plus draw commands):

| Scenario   |   1 000 |  10 000 | 100 000 |
| ---------- | ------: | ------: | ------: |
| stable     |  644 µs |  465 µs |  421 µs |
| hover      |  648 µs |  432 µs |  576 µs |
| scroll     |  872 µs |  447 µs |  470 µs |
| type       | 1.08 ms |  751 µs |  883 µs |
| cell_edit  | 1.34 ms |  782 µs |  884 µs |
| add_delete |  770 µs |  998 µs |  717 µs |
| sort       | 2.49 ms | 4.60 ms | 46.5 ms |

GPU complete (CPU work plus `readback_target` wait):

| Scenario |  1 000 | 10 000 | 100 000 |
| -------- | -----: | -----: | ------: |
| stable   | 730 µs | 587 µs |  502 µs |
| hover    | 556 µs | 454 µs |  453 µs |
| scroll   | 494 µs | 497 µs |  488 µs |

The reference `apps/table` probe (`apps/table/NOTES.md`, same GPU backend and
window size) reports 188-220 µs stable CPU, 200-360 µs interaction CPU, 380 µs /
1.24 ms / 13.56 ms sort, and 198-331 µs GPU complete.

The difference is runtime layers, not row materialization. The reference draws
straight from its own layout and painter lists. `manual_table` adds reactive
graph flush, widget tree layout and snapshot, dirty tracking, and per-node GPU
clip buffer uploads. That adds roughly 250-400 µs to every frame and roughly 2
ms to a sort iteration. Sorting 100 000 rows also rebuilds the `view_index` map
on every toggle and pays the reactive graph cost on top. Visible row count stays
at 14 at all three sizes; frame time does not grow with row count outside sort.

## 2026-12-25, staged frame measurement (BRUL-918)

Measured on `4d1239d` with the same machine, toolchain, viewport and command as
the BRUL-892 section. `Headless::sync` and the live `TreeApp` now share one
frame driver in `crates/brul-window/src/frame.rs`. Layout runs only when
`layout_dirty()` is set.

Method: `Headless::take_stages()` returns the named stage durations of the
shared driver (`advance`, `layout`, `snapshot`, `gpu_buffers`, `submit`).
`gpu_buffers` covers draw commands, instance bytes and `queue.write_buffer`;
`submit` covers binding, encode and present. The benchmark times `input`
(`apply_action`) and `reactive` (`dispatch` + `flush`) around the same
iteration. Each `b.iter_custom` batch records per-iteration CPU stages and, for
GPU groups, one `readback_target` wait after the batch divided by the iteration
count. That GPU method matches `apps/table/benches/frame.rs`. The `stable-idle`
scenario uses `Headless::render_if_dirty`, which applies the live window skip
policy; other scenarios force a frame on every iteration, as `apps/table` does.
The benchmark asserts a non-empty frame before sampling and real pixel changes
for hover and scroll. Values are median / p95 in us.

Total CPU time per iteration, Criterion median:

| Scenario    |   1 000 |  10 000 |  100 000 |
| ----------- | ------: | ------: | -------: |
| stable      |  474 us |  367 us |   365 us |
| hover       |  602 us |  568 us |   355 us |
| scroll      | 1259 us |  885 us |  1128 us |
| type        | 1239 us | 1237 us |  1490 us |
| cell_edit   | 1700 us | 1076 us |  1304 us |
| add_delete  |  789 us |  929 us |   837 us |
| sort        | 3840 us | 5308 us | 55129 us |
| stable-idle | 0.52 us | 0.47 us |  0.56 us |

Stage breakdown at 100 000 rows, median / p95 in us:

| Scenario |      input |      reactive |   advance |      layout |  snapshot | gpu_buffers |    submit |
| -------- | ---------: | ------------: | --------: | ----------: | --------: | ----------: | --------: |
| stable   |  0.0 / 0.0 |     0.0 / 0.0 | 0.5 / 2.4 |   0.0 / 0.0 | 0.1 / 0.2 |   183 / 411 |  68 / 213 |
| hover    |  1.2 / 5.4 |     0.3 / 1.6 | 0.4 / 2.0 |   0.0 / 0.0 | 0.1 / 0.2 |   196 / 425 |  73 / 207 |
| scroll   |  2.2 / 6.5 |     100 / 223 | 0.5 / 1.9 |   112 / 245 |  49 / 110 |   403 / 910 | 150 / 355 |
| type     |  0.6 / 1.5 |     253 / 491 | 0.7 / 1.6 |   0.0 / 0.0 |   13 / 65 |  415 / 1507 | 146 / 947 |
| sort     | 7.0 / 16.0 | 53277 / 59580 | 0.9 / 1.8 | 1026 / 5003 |  92 / 198 |   456 / 694 | 212 / 995 |

GPU-complete frame time, median / p95 in us:

| Scenario |       1 000 |      10 000 |     100 000 |
| -------- | ----------: | ----------: | ----------: |
| stable   |  629 / 4728 |  509 / 3994 |  425 / 3408 |
| hover    |  426 / 3891 |  486 / 5413 |  749 / 6825 |
| scroll   | 1226 / 6618 | 1207 / 4584 | 1242 / 5996 |

What the stages show:

- Hover no longer runs layout. On stable and hover the `layout` and `reactive`
  stages are empty, so the remaining gap to `apps/table` (180-220 us stable CPU,
  199-361 us hover CPU) sits in `gpu_buffers` plus `submit`: 251 us at 100 000
  rows against 180 us for the reference. BRUL-904 and BRUL-906 own that path.
- Scroll pays about 100 us in reactive flush, 112 us in layout, 49 us in
  snapshot and 553 us in GPU buffers and submit. The layout and snapshot costs
  come from scroll invalidating geometry; BRUL-898 and BRUL-899 own that.
- Sorting 100 000 rows spends 53 ms in the reactive flush against 13.56 ms in
  `apps/table`; BRUL-923 owns the `view_index` rebuild.
- `stable-idle` is about 0.5 us, matching the live window that skips a frame
  with no dirty state.

## 2026-12-25, flat scene with geometry and visual passes (BRUL-920)

Measured on the same machine, toolchain, viewport and command as the BRUL-918
section:
`cargo bench -p manual_table --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`.
The scene is now a flat `Scene` with shared clip ranges and first-class
collapsed border segment items. `Dirty` carries separate `geometry` and `visual`
id sets. The GPU cache uses flat typed instance arrays indexed by scene item and
coalesces uploads into at most three `queue.write_buffer` calls. Values are
median in us.

| Scenario | input | reactive | advance | layout | snapshot | gpu_buffers | submit |
| -------- | ----: | -------: | ------: | -----: | -------: | ----------: | -----: |
| stable   |   0.0 |      0.0 |     0.5 |    0.0 |    118.7 |       144.4 |   66.7 |
| hover    |   2.4 |    286.7 |     0.5 |    0.0 |    137.5 |       156.2 |   84.7 |
| scroll   |   1.7 |     79.1 |     0.4 |    0.0 |    126.9 |       170.0 |   69.4 |

Forced GPU groups, median in us (`/incremental` uses
`FramePolicy::Incremental`):

| Scenario               | snapshot | gpu_buffers | submit | gpu_complete |
| ---------------------- | -------: | ----------: | -----: | -----------: |
| stable/gpu             |    119.0 |       142.9 |   67.0 |        505.4 |
| hover/gpu              |    121.5 |       140.3 |   70.5 |        854.7 |
| hover/gpu/incremental  |     75.5 |       159.9 |   69.9 |        873.6 |
| scroll/gpu             |    116.3 |       141.1 |   66.0 |        554.7 |
| scroll/gpu/incremental |     83.9 |       252.0 |   67.6 |        644.6 |

What changed:

- Forced `gpu_buffers` at 100 000 rows dropped from 183 to 143 us on stable, 196
  to 140 us on hover, and 403 to 141 us on scroll. The cache no longer walks a
  `WidgetId` hash map or diffs padded slots per node.
- Forced `snapshot` is now about 115-120 us because `Dirty::all()` rebuilds the
  whole flat scene; the BRUL-918 snapshot column measured a partial patch.
  Forced frames still exercise the full rebuild path, so this is an honest
  comparison of full-frame cost.
- `layout` stays at 0 us on hover and scroll. Text and image updates on
  fixed-size boxes no longer invalidate layout.
- `submit` stays near 66-70 us. It is wgpu encode and present cost, with no
  scene walk, so this change does not target it.
- Incremental scroll falls back to a full GPU cache rebuild when a cell's text
  changes its glyph count: flat slots have fixed byte offsets within a frame, so
  a changed instance length cannot be patched in place. Incremental hover
  updates the changed visual items and their collapsed border segments.
- The hover action now alternates two cells to produce a real state change in
  incremental mode; its 287 us `reactive` stage is `manual_table::project`
  application work, owned by BRUL-922.

## 2026-12-26, container-owned grid lines (BRUL-930, BRUL-931)

Measured on the same machine, toolchain, viewport and command as the BRUL-918
and BRUL-920 sections:
`cargo bench -p manual_table --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`.
The table now uses one outer border and container-owned inner grid lines on a
`display: grid` container. Every cell is a flat `Widget` child instead of a
nested bordered row of cells. Values are median in us.

| Scenario | input | reactive | advance | layout | snapshot | gpu_buffers | submit |
| -------- | ----: | -------: | ------: | -----: | -------: | ----------: | -----: |
| stable   |   0.0 |      0.0 |     0.4 |    0.0 |     73.0 |       354.9 |   62.9 |
| hover    |   1.8 |     86.2 |     0.3 |    0.0 |     85.5 |       407.6 |   79.5 |
| scroll   |   1.7 |     98.2 |     0.3 |    0.0 |     72.3 |       354.4 |   68.0 |

Forced GPU groups, median in us (`/incremental` uses
`FramePolicy::Incremental`):

| Scenario               | snapshot | gpu_buffers | submit | gpu_complete |
| ---------------------- | -------: | ----------: | -----: | -----------: |
| stable/gpu             |     82.8 |       362.5 |   69.7 |        732.5 |
| stable/gpu/incremental |      0.1 |         0.0 |    0.0 |          2.3 |
| hover/gpu              |     93.0 |       381.3 |   95.0 |       1363.2 |
| hover/gpu/incremental  |     42.7 |        48.5 |  101.2 |        766.1 |
| scroll/gpu             |     76.3 |       360.4 |   68.5 |        835.5 |
| scroll/gpu/incremental |     65.4 |       296.4 |   72.4 |        855.9 |

What changed:

- Forced `gpu_buffers` at 100 000 rows rose from 143 to 363 us on stable. The
  flat cell widgets add text instances that a forced frame rebuilds in full.
- Incremental `gpu_buffers` on hover dropped from 160 to 49 us. A hover patch
  changes the grid line color on the container and the background on one cell,
  so the dirty item set is small.
- `snapshot` on a forced frame dropped from 119 to 83 us. There are no per-cell
  border strips to resolve; grid lines are emitted directly from the container
  tracks.
- `layout` stays at 0 us on hover and scroll. `submit` stays near 63-101 us.

## 2026-12-26, kernel-owned slots and text cache (BRUL-922)

Measured on the same machine, toolchain, viewport and command as the BRUL-920
section:
`cargo bench -p manual_table --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`.
`TextEngine` now holds one bounded `Rc<TextLayout>` cache keyed by text and
style, and `WidgetTree` dropped its duplicate per-widget text cache. Scrolling
shifts offset descendants, so `manual_table` rebases one `ID_GRID` instead of
offsetting all 56 cells, uses kernel hit-test and hover, and keeps one canvas
editor. `Component::assign_id` skips equal-value writes. Values are median in us
at 100 000 rows.

Forced frames, median in us:

| Scenario | input | reactive | advance | layout | snapshot | gpu_buffers | submit | gpu_complete |
| -------- | ----: | -------: | ------: | -----: | -------: | ----------: | -----: | -----------: |
| stable   |   0.0 |      0.0 |     0.4 |    0.0 |     67.9 |        61.8 |   56.8 |        389.9 |
| hover    |   2.0 |     11.8 |     0.2 |    0.0 |     67.0 |        56.0 |   58.6 |        317.7 |
| scroll   |   2.2 |     13.6 |     0.2 |    0.0 |     67.8 |        55.8 |   59.4 |        323.4 |

Incremental frames, median in us (`FramePolicy::Incremental`):

| Scenario               | input | reactive | advance | layout | snapshot | gpu_buffers | submit | gpu_complete |
| ---------------------- | ----: | -------: | ------: | -----: | -------: | ----------: | -----: | -----------: |
| hover/gpu/incremental  |   2.1 |     12.2 |     0.3 |    0.0 |     30.0 |        17.0 |   66.0 |        348.6 |
| scroll/gpu/incremental |   2.2 |     13.8 |     0.2 |    0.0 |     57.3 |        65.8 |   59.4 |        310.9 |

CPU is the sum of input, reactive, advance, layout, snapshot, gpu_buffers and
submit. Reference numbers come from `apps/table/NOTES.md`.

| Scenario           | BRUL CPU | Reference CPU | BRUL gpu_complete | Reference gpu_complete |
| ------------------ | -------: | ------------: | ----------------: | ---------------------: |
| stable forced      |      193 |           180 |               390 |                    198 |
| hover forced       |      207 |           199 |               318 |                    210 |
| scroll forced      |      209 |           220 |               323 |                    228 |
| hover incremental  |      128 |           199 |               349 |                    210 |
| scroll incremental |      199 |           220 |               311 |                    228 |

What changed:

- Forced `gpu_buffers` at 100 000 rows dropped from 363 to 62 us on stable, from
  381 to 56 us on hover and from 360 to 56 us on scroll. Cached text layouts and
  fixed cell geometry replace 56 canvas painters per frame.
- `reactive` dropped from 86-98 us to 12-14 us on hover and scroll. Only changed
  state wakes the reactive graph.
- Incremental scroll CPU dropped from about 520 to 199 us, and incremental hover
  CPU from about 191 to 128 us. The remaining gap to the reference is `submit`
  and GPU-complete time, owned by BRUL-904 and BRUL-906.
- Sorting 100 000 rows still takes 54.8 ms against 13.56 ms in the reference.
  That path is BRUL-923.

## 2026-12-26, one raw delivery per physical input (BRUL-923)

Measured on the same machine, toolchain, viewport and command as the BRUL-922
section:
`cargo bench -p manual_table --bench frame -- "manual_table/cpu/100000/sort"`.
`WidgetTree` emits one window-targeted raw event at the start of each physical
input batch. `Ui` calls window raw capabilities once per batch and keeps widget
raw delivery per hit-path node. `PointerPolicy` derives the pressed path and
hover path from `build.hit` and `build.path_to`. `TableModel` stores slots in
`order` and `view_pos` on each row, so sorting no longer rebuilds `index` or the
`view_index` hash map.

| Scenario     | BRUL CPU | Reference CPU |
| ------------ | -------: | ------------: |
| sort 100 000 | 13.88 ms |      13.56 ms |

What changed:

- The earlier 54.8 ms sort was four model rebuilds per click, not a slow sort or
  a slow `view_index` rebuild. One `TableModel::rebuild` took about 13.5 ms
  before this change; `view_index` was about 1.65 ms of that.
- Window raw capabilities ran once for each of the four nodes in the hit path.
  `TableApp` sorted on every press, and four toggles left the same sorted order,
  so capture tests did not catch the duplicate work.
- `order: Vec<usize>` and `view_pos` remove the `view_index` hash map and the
  `index` rebuild on sort. Sorting uses `sort_by`, not `sort_unstable_by`:
  string comparisons dominate, and the stable sort needs fewer of them.

## 2026-12-26, tree topology and hot/cold split (BRUL-900, BRUL-901)

Measured on the same machine and toolchain with
`cargo bench -p brul --bench tree_topology -- --sample-size 10`. The bench
installs a counting `GlobalAlloc`. Each synthetic tree has 60, 500 or 2000
nodes: a root column, row containers, and text leaves. The build row counts
allocations of `WidgetTree::new` only; the input `Widget` description is built
before the measured call.

| HotNode | ColdNode | Widget | WidgetTree |
| ------: | -------: | -----: | ---------: |
|      32 |     2928 |   1512 |       2056 |

`ColdNode` holds `Option<Box<Transition>>`, so an inactive transition costs 8
bytes instead of two inline `WidgetStyle` values. Every child traversal reads
`HotNode` only: 32 bytes per step instead of a full `Node` with inline styles,
layout, content and transition.

Median and p95 over 200 samples with 10 warm-up passes:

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

What changed:

- `Arena` owns `Vec<HotNode>`, `Vec<ColdNode>`, `links: Vec<Slot>` with
  free-range reuse, the id index and the free-slot stack. Children live in
  contiguous ranges; no container owns a `Vec<Slot>`.
- Build allocations rise from 35 to 61 when the tree grows from 60 to 2000
  nodes. That is flat vector and hash table growth, not one allocation per
  container. Layout allocates zero times at every size.
- `Pass`, `resolve_anchors`, `dirty_subtree`, scene patch and reconciliation
  reuse one `Scratch` struct. The public `Widget` description and
  `NodeShape.children: &[u32]` contract are unchanged.

Run noise on this machine is above 20% for time; allocation counts are exact.

## 2026-12-26, active animation registry (BRUL-902, BRUL-903)

Measured on the same machine and toolchain with
`cargo bench -p brul --bench tree_topology -- --sample-size 10`. The bench
installs a counting `GlobalAlloc`. Each synthetic tree has 60, 500 or 2000
nodes; leaf widgets carry a 10 s opacity transition that is triggered on 0, 1 or
10% of the leaves before sampling. `advance` and `animating` are measured with
200 timed samples; values are median / p95 in us and mean allocations per
`advance` call.

| Scenario             | Nodes | Before      | After       | Allocs/op |
| -------------------- | ----: | ----------- | ----------- | --------: |
| advance/idle         |    60 | 0.2 / 0.2   | 0.1 / 0.1   |       0.0 |
| advance/idle         |   500 | 1.0 / 1.1   | 0.1 / 0.1   |       0.0 |
| advance/idle         |  2000 | 14.6 / 22.6 | 0.1 / 0.1   |       0.0 |
| advance/one          |  2000 | 14.1 / 26.9 | 0.2 / 0.2   |       0.0 |
| advance/active-10pct |  2000 | 42.3 / 47.9 | 25.3 / 29.6 |       0.0 |
| animating/idle       |  2000 | 7.2 / 9.7   | 0.0 / 0.1   |         - |

Before the change, `WidgetTree::advance` scanned every `ColdNode` twice and
`animating()` scanned all nodes once more when no transition was active. Active
transitions, animated canvases, animated effects and external images now live in
one sparse active set in `Arena`, keyed by `Slot`. `ColdNode` dropped
`Option<Box<Transition>>` and shrank from 2928 to 2920 bytes. `WidgetTree`
dropped its duplicate `transitioning` set. The slot-to-entry index uses
`Option<NonMaxU32>`, 4 bytes per slot, so absence needs no sentinel value.

The remaining cost of `advance/active-10pct` is `mark_dirty` for each active
node; it grows with the active count, not with the tree size. The reference
applications in `examples/` have no active style transitions: `manual_table` and
`manual_minimal` define none, `canvas` has one animated canvas and `aurora` has
one animated effect. The idle gain matters only for large trees.

## 2026-12-27, local frame scalability thresholds (BRUL-908)

Method: `cargo bench --bench scale` (`benches/scale.rs`) on the machine and
toolchain listed at the top of this file, `bench` profile, 800x600 viewport,
scale 1.0. A synthetic tree has 100, 500, 2000, 5000 or 10000 nodes in rows of
text leaves; each leaf carries 1 or 8 glyphs. `DIRTY` is 1, 10 or 100 leaf ids,
split between geometry and visual; `Dirty` deduplicates them. `snapshot-full`
runs `WidgetTree::layout` as setup outside the timer and times one
`WidgetTree::snapshot` (full `build_scene`). `snapshot-patch` times
`WidgetTree::snapshot_with_dirty`. `commands-*` times `draw_commands` into
reused buffers, and `paint-*` times `Frame::paint` at 320x200. A counting
`GlobalAlloc` reports allocations per operation. Each stage has 100 samples
after 3 warm-ups; values are median / p95 in us.

CPU stages, 1 glyph per leaf (median / p95 us, mean allocs per op):

| Nodes | Scene glyphs | snapshot-full | snapshot-patch D=1 |      D=10 |       D=100 | commands-full |  paint-full |
| ----: | -----------: | ------------: | -----------------: | --------: | ----------: | ------------: | ----------: |
|   100 |           90 |   34.6 / 37.7 |          0.2 / 0.3 | 3.0 / 3.3 |           - |     2.0 / 2.9 | 24.3 / 26.7 |
|   500 |          477 | 375.3 / 657.6 |          0.5 / 0.6 | 6.5 / 6.8 | 60.2 / 72.5 |   15.9 / 28.5 | 64.0 / 72.8 |
|  2000 |         1955 |   1957 / 3035 |          0.2 / 0.3 | 3.1 / 3.6 | 35.4 / 39.9 |   83.3 / 90.2 |  78.8 / 144 |
|  5000 |         4929 |   4841 / 6750 |          0.4 / 0.4 | 5.2 / 5.6 | 40.8 / 68.7 |     120 / 308 |   246 / 432 |
| 10000 |         9900 |  9571 / 12430 |          0.3 / 0.4 | 4.6 / 5.1 | 36.7 / 38.2 |     260 / 505 |  436 / 1045 |

Full snapshot allocations rise from 26 to 54 as nodes go from 100 to 10000;
patch stages, draw commands and paint stay near 0 allocations per operation.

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
- A patch costs about 0.5 us per dirty id plus a fixed 0.2 us lookup, and is
  flat in tree size: 1 id is 0.2-0.5 us, 10 ids are 3-6.6 us, 100 ids are 35-70
  us. Full traversal loses to a partial patch whenever the dirty set is smaller
  than roughly the node count; at 10 000 nodes, 100 dirty ids are about 140
  times cheaper than full `build_scene`.
- Glyph count scales `draw_commands` and `Frame::paint` for both full and patch
  frames. Going from 1 to 8 glyphs per leaf multiplies `commands-full` by about
  5.8 and `paint-full` by about 5.9 at 10 000 nodes; `commands-patch` at 100
  dirty ids goes from 4.8 to 20.4 us. Rasterization dominates once glyphs exceed
  roughly 8 per dirty node on the software backend.
- The full GPU frame (`snapshot` + `gpu_buffers` + `submit`) is about 6.2 ms at
  5 000 nodes and extrapolates to 16.7 ms near 13 000 nodes. `submit` is a wgpu
  floor near 50-140 us on both full and patch frames; BRUL-904 and BRUL-906 own
  that path.
- Benchmark scenarios to keep for future decisions: node sizes 100-10000, glyphs
  per leaf 1 and 8, dirty ids 1 / 10 / 100 against full, software
  `draw_commands` and `Frame::paint`, and GPU `snapshot` / `gpu_buffers` /
  `submit` stages from `Headless` with one dirty id.

## 2026-12-27, typed frame scenarios and clean stage samples (BRUL-909)

Measured on the machine and toolchain listed at the top of this file with
`cargo bench -p manual_table --bench frame -- --warm-up-time 0.5 --measurement-time 1 --sample-size 10`.
Viewport is 1000x700 on the GPU backend with 100 000 rows and 14 visible slots.

`Scenario` in `examples/manual_table/benches/frame.rs` owns `prepare`, `apply`,
`cycle_len`, `check_change` and `reversible`. Hover alternates between a cell
and the neutral point; scroll alternates +3 and -3 wheel steps. Criterion
`iter_custom` runs whole cycles only, so each batch starts and ends in the
canonical state. For `stable`, `stable-idle`, `hover` and `scroll`, the bench
asserts that readback equals the canonical frame after warm-up and measurement.
For `hover` and `scroll`, it also checks a non-empty frame and a real pixel
change before sampling. `type`, `cell_edit`, `add_delete` and `sort` change undo
history or rows, so they do not assert a return to the canonical frame.

`iter_custom` measures wall time per batch and, for GPU groups, adds one
`readback_target` wait after the batch. Stage attribution is separate: 4
discarded warm-up cycles, then 10 batches of 10 cycles. Each iteration records
`input` (`apply_action`), `reactive` (`dispatch` + `flush`), and the five named
`FrameStages` values from `Headless::take_stages()`. `cpu` is the sum of those
seven stages per iteration. GPU groups call `finish_gpu()` once per batch and
divide elapsed time by the iteration count. Warm-up samples never enter the
reported median or p95. Values below are median / p95 in us.

Forced CPU stages at 100 000 rows:

| Scenario |            cpu |      input |    reactive |   advance |    layout |      snapshot |   gpu_buffers |        submit |
| -------- | -------------: | ---------: | ----------: | --------: | --------: | ------------: | ------------: | ------------: |
| stable   |  221.8 / 425.3 |  0.0 / 0.0 |   0.0 / 0.0 | 0.1 / 0.3 | 0.0 / 0.0 |  76.8 / 149.3 |  64.2 / 102.8 |  83.6 / 173.1 |
| hover    |  395.7 / 762.9 | 4.7 / 13.7 | 26.3 / 48.3 | 0.1 / 0.2 | 0.0 / 0.0 | 112.9 / 203.0 | 108.3 / 224.6 | 131.2 / 314.9 |
| scroll   | 454.1 / 1019.4 |  2.4 / 6.0 | 16.3 / 35.0 | 0.1 / 0.2 | 0.0 / 0.0 |  57.8 / 116.9 | 255.2 / 495.2 | 122.2 / 300.4 |

Incremental CPU stages at 100 000 rows, matching the live window policy:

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

`stable-idle` under `render_if_dirty` is 0.0 / 0.1 us. The reference
`apps/table` reports 180-220 us CPU and 198-228 us GPU complete in the BRUL-922
section. Earlier stage tables mixed Criterion warm-up batches into their
percentiles; single-iteration warm-up waits inflated p95 to 3.4-6.8 ms, so
compare only this section with later runs.

`FrameStages::into_iter()` now yields `(Stage, Duration)` instead of
`(&'static str, Duration)`. `Stage::ALL` and `Stage::as_str()` are public, so
consumers key by `Stage` and get names without positional indexes.

A snapshot is from one machine. It is not an acceptance criterion.
