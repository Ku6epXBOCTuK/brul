# manual_video

Handwritten video probe of the public `brul` API. Live launch, headless capture
and benchmarks share one `WindowDef`, one `VideoSurface` and one typed `Hooks`.

- `cargo run -p manual_video` opens the 1280x800 GPU window.
- `cargo run -p manual_video -- --capture <dir>` writes the five scenario PNGs.
- `cargo test -p manual_video` compares all five scenarios to the reference
  PNGs.
- `cargo bench -p manual_video --bench frame` measures frame stages, input, GPU
  completion and cold start.

`fixtures/` holds verbatim PNGs from `rust-gui-examples/apps/video`. Frames come
from a synthetic GPU YUV decoder (NV12 or I420) through
`brul::frame::VideoSurface` and `Texture::from_video`. No RGBA atlas or CPU
readback is used for video. `Component::every` drives the frame clock;
`Element::set_layout` updates the progress width.

Measured on this machine against `apps/video` (release, `--quick`):

| Metric                             | reference | manual_video |
| ---------------------------------- | --------- | ------------ |
| streaming CPU frame                | 261 us    | 214 us       |
| streaming GPU frame                | 290 us    | 280 us       |
| cold start (GPU + first frame)     | 306 ms    | 389 ms       |
| input to frame (press and release) | -         | 182 us       |

`fixtures/` uses `ab_glyph` text and antialiased rect edges. `brul` uses
`cosmic-text`/`swash` and crisp integer rects. The comparison allows 56 per 4x4
block average and 1% of blocks for glyph and edge anti-aliasing. Layout, colors,
font family, focus outline and frame content match the reference.
