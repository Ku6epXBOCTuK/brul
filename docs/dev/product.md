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
have no `build.rs` and no `.brul` file. Five applications are references:
weather, sequencer, draw, rv32, and player. Each mirrors an application that
also has a generated counterpart.

The work is split into four global stages. A reference starts the next stage
only after it finished the previous one. Weather is the pilot: it goes through
stages 1 and 2 before the other four start stage 1, so API and runtime fixes
found there land before the other hand-written versions are written. No
reference starts stage 3 before all five finished stage 2.

1. Hand-written versions. No `build.rs`, no `.brul`, and no change to the core
   crates or the emitter. The window starts and a headless display test passes.
2. Working versions. Input latency, window drag, frame time, and cold start are
   measured on each application. A visible lag, a hang, or a wrong window
   decoration is a bug. Fix the cause in the runtime, not in the application.
3. Shared structure. Refactor the hand-written applications in plain Rust to one
   module layout: `view`, `state`, `theme`, and `data`. Move scaffolding
   repeated in three applications into `brul`. There are no `.brul` components
   yet. This stage defines the shape the emitter must produce.
4. Generated versions. Only now change the runtime API, the emitter, and the
   DSL, and add the `.brul` counterparts. A generated view goes through the same
   `WindowDef`, `Built`, and runtime path and passes the same measurements as
   its hand-written twin.

Keep both versions. They are references for future API work, not the target
shape of applications. Maturity still means an application built from
`build.rs`, `main.rs`, and `.brul`.

## Maturity criteria

The framework is mature when these three requirements hold in real scenarios. An
application builds and starts without boilerplate beyond `build.rs`, `main.rs`,
and `.brul`. It reads as ordinary Rust. It passes cold start, memory, and frame
measurements. Tracker tasks show what is verified and what remains.
