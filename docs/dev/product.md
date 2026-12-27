# Product

BRUL is a framework for native desktop applications in Rust. The product is the
framework. Applications must be fast to write, easy to read, and fast to run.

## Framework requirements

Review checks three requirements on every task. There is no separate stage for
them.

### DX

Build developer tools on the same foundation. Do not attach them later. LSP, the
formatter, and the linter grow from the same AST and styles as codegen.
Therefore the DSL must parse without execution.

Move boilerplate that repeats across applications into `brul`. Do not copy it.

### Rust-way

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

`examples/manual_*` are hand-written consumers of the public typed `brul` API.
They have no `build.rs`, no `.brul`, and no codegen, and their application path
carries no `brul::Value` and no downcast `dyn Any`. Each probe mirrors one
application from `C:\+XBOCTuK\+projects\rust-gui-examples\apps\` and checks the
capability that application exercises.

The typed minimal runtime is the entry contract. Probes then follow this order,
each on its own:

1. The window starts and a headless display test passes.
2. Input latency, window drag, frame time, and cold start are measured on the
   same machine and toolchain against the mirrored application. A visible lag, a
   hang, or a wrong window decoration is fixed in the runtime, not in the
   application. Measurement rules are in [benchmarks.md](benchmarks.md).
3. Once the probes cover the repeated parts of state, scene, and input, one
   module layout is fixed and repeated scaffolding moves into `brul`, still
   without `.brul` components.
4. The `.brul` to typed Rust contract is defined before the emitter, DSL, and
   runtime API change under it. A generated view goes through the same
   `WindowDef`, `Built`, and runtime path and passes the same measurements as
   its hand-written twin.

Keep both hand-written and generated versions as references for future API work.

## Maturity criteria

The framework is mature when these three requirements hold in real scenarios. An
application builds and starts without boilerplate beyond `build.rs`, `main.rs`,
and `.brul`. It reads as ordinary Rust. It passes cold start, memory, and frame
measurements. Tracker tasks show what is verified and what remains.
