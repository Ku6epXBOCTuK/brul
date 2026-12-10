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
- `Handler::new` with `EventKind::Click` and a captured view for each of the
  five rail buttons.
- Inline SVG weather icons rasterized through `Image`.
- A shader that draws the background behind the interface.
- A fixed offline forecast that mirrors the sample data of the reference app.

The five pages are now, 10-day forecast, rain radar stub, temperature chart and
settings. Network access, live map tiles and place search are out of scope.

## Run

```powershell
cargo run -p manual_weather
```

The application draws an opaque background behind the widgets with a shader. The
window declares the GPU backend in code: `--backend software` fails with an
error instead of drawing an empty background. `fixtures/weather.png` is a
captured frame of the app.

## Test

```powershell
cargo test -p manual_weather
```

The headless tests check shader compilation, effect uniforms, page rebuild and
rail/content geometry. A captured frame is in `fixtures/weather.png`.
