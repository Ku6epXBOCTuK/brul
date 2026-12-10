# Debug screenshots

Debug builds capture a frame as PNG without external scripts. Release builds
compile out the screenshot code and the PNG encoder; every flag below is ignored
and no file is written.

## Take a screenshot

```powershell
cargo run -p <app> -- --list
cargo run -p <app> -- --set name=value --capture "state: name=value, frames: N"
```

`--list` prints the state names of the running app. `--set name=value` changes a
state before the first frame. Several `--capture` flags are allowed.

From app code the same request is `handle.capture_state("name", N)`. The call
also exists in release builds, where it does nothing.

## States

A state is a named value of the app component: a script property or a seed. Its
name comes from the app's `.brul` script or from the component seeds in
handwritten apps. `--list` is the runtime source of truth. Values parse as
`true`, `false`, a number, or text.

`state: name=value` fires when that state changes to `value`. `frames: N` counts
logical frames after the change; one logical frame is 100 ms. `frames: 0`
captures the frame of the change itself.

## Output

The app writes `target/screenshots/<state>-NNN.png` and prints `saved: <path>`.
`NNN` always increases, so an existing file is never overwritten. The PNG is
straight RGBA: software premultiplied alpha is unpremultiplied and GPU BGRA/sRGB
pixels are converted.
