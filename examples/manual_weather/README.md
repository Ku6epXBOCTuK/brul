# manual_weather

A hand-written weather application built only on the public `brul` runtime API.
It has no `build.rs`, no `.brul` file and no changes to the core crates. It is
the runtime contract reference for the generated weather counterpart.

## What it exercises

- `WindowDef` and `Example` with handwritten view, seeds and theme.
- `Widget::view`, `row`, `column`, gradients, borders, shadows, images and
  scroll.
- `Binding::Text`, `Binding::Visible` and `Binding::Effect`.
- `register_structure` as a handwritten `if` that rebuilds the active page.
- `Handler::new` with `EventKind::Click` for the five rail views.
- Inline SVG weather icons rasterized through `Image`.
- `brul::effect!` with a WGSL shader for the sky, land and rain layers.
- A fixed offline forecast that mirrors the sample data of the reference app.

The five pages are now, 10-day forecast, rain radar stub, temperature chart and
settings. Network access, live map tiles and place search are out of scope.

## Run

```powershell
cargo run -p manual_weather
```

The sky shader is a GPU effect. To see it, select the GPU backend:

```powershell
$env:BRUL_EXAMPLE_BACKEND = 'gpu'
cargo run -p manual_weather
```

The software backend still shows the layout and omits the shader. On the GPU
backend the effect pass runs after the widgets, so the shader stays translucent
to keep the UI readable; see `BRUL-854`.

## Test

```powershell
cargo test -p manual_weather
```

The headless test checks shader compilation, effect uniforms, page rebuild,
rail/content geometry and a golden frame in `fixtures/weather.png`. To
regenerate the golden frame:

```powershell
$env:BRUL_DISPLAY_BLESS = '1'
cargo test -p manual_weather
```
