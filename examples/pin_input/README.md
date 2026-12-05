# pin input

A standalone brul example of a six-digit PIN field.

`src/pin.rs` defines a local `pin_editor` attach. It owns the six digits, moves
the caret as digits arrive, accepts a paste of several digits, and paints six
cells. `src/pin_input.brul` declares a focusable `Canvas` and uses that attach.

Run with `cargo run -p pin_input`. Check the behavior with
`cargo test -p pin_input`.
