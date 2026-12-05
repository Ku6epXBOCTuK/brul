# vim input

A standalone brul example of vim-style text input.

`src/vim_input.brul` declares a focusable `Canvas` component. The local Rust
`vim_editor` attach owns an `InputState` and a mode flag: `i` enters insert
mode, `Escape` returns to normal mode, and normal-mode command keys do not
change the buffer.

Run with `cargo run -p vim_input`. Check the generated view and mode switching
with `cargo test -p vim_input`.
