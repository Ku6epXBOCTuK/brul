# Product

BRUL is a framework for native desktop applications in Rust. The product is the
framework. Applications must be fast to write, easy to read, and fast to run.

## Framework requirements

Review checks three requirements on every task. There is no separate stage for
them.

### DX

Application development must have ideal DX. Use as little boilerplate as
possible. Provide reactivity out of the box. Allow only magic that a developer
can understand. Do not keep a rule that one sentence cannot explain.

Build developer tools on the same foundation. Do not attach them later. LSP, the
formatter, and the linter grow from the same AST and styles as codegen.
Therefore the DSL must parse without execution.

Move boilerplate that repeats across applications into `brul`. Do not copy it.

### Rust-way

The framework and the `.rs` files it generates read as ordinary Rust. Use a type
at a boundary. Match on an enum. Return a type, not `String`, from a public
boundary.

A module from codegen passes the same review as hand-written code. Names come
from the source. There are no numbered wrappers and no baked-in ASTs. Code
preferences are in [AGENTS.md](../../AGENTS.md#rust-way).

### Performance

Speed of the resulting applications is part of the contract, not an optimization
for later. Cold start, memory, and frame time are part of acceptance. Reactivity
must not trigger a redraw that the data did not cause.

Measurements and comparison rules are in [benchmarks.md](benchmarks.md).

## Example

`examples/hello` is a consumer in the working copy. It has one window, one host
command, a kit, and a layout test. See
[its README](../../examples/hello/README.md) for its contents.

## Manual reference applications

`examples/manual_*` are hand-written consumers of the public runtime API. They
have no `build.rs` and no `.brul` file. Each mirrors an application that also
has a generated counterpart.

The purpose is a stable contract. A manual view and a generated view go through
the same `WindowDef`, `Built`, and runtime path, so either can show the result.
The manual version is written first, against the current API. Every place that
needs unusual code is a rough edge in the tracker. The root cause is fixed in
the runtime, the emitter is updated, and only then the generated counterpart is
written to confirm the same behavior.

Keep both versions. They are references for future API work, not the target
shape of applications. Maturity still means an application built from
`build.rs`, `main.rs`, and `.brul`.

## Maturity criteria

The framework is mature when these three requirements hold in real scenarios. An
application builds and starts without boilerplate beyond `build.rs`, `main.rs`,
and `.brul`. It reads as ordinary Rust. It passes cold start, memory, and frame
measurements. Tracker tasks show what is verified and what remains.
