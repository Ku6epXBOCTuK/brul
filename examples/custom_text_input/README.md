# custom_text_input

A `.brul` component with a Rust attach. The example changes display and key
handling without changing the BRUL engine.

## Run

```sh
cargo run -p custom_text_input
```

## Files

| File                    | Purpose                                                              |
| ----------------------- | -------------------------------------------------------------------- |
| `src/window.brul`       | window state, mode buttons, raw value, kit `TextInput` field         |
| `src/custom_input.brul` | `CustomTextInput` component: `value` and `mode` props, `input` event |
| `src/main.rs`           | `custom_keys` attach, mode helpers, launcher                         |
| `build.rs`              | `brul::build::app("src/window.brul")`                                |

`CustomTextInput` uses a focusable `Canvas`. The `canvas_editor` attach owns the
edit buffer and draws text, caret, selection, and preedit. `mode` selects the
display: `mask`, `reverse`, `digest`, or `pin`. The app receives the raw value
through `on input`. `custom_keys` catches `Tab` and `Escape` on the same
focusable element. The window also shows the default `TextInput` from the kit.

## Tests

```sh
cargo test -p custom_text_input
```
