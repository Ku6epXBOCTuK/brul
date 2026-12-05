# password input

A standalone brul example of a password field.

`src/password.rs` defines a local `password_editor` attach. It owns the buffer
and paints one star for each character. The buffer keeps the original text.
`src/password_input.brul` declares a focusable `Canvas` and uses that attach.

Run with `cargo run -p password_input`. Check the behavior with
`cargo test -p password_input`.
