# Process

Keep behavior changes and mechanical moves in separate tasks. A mechanical
change may touch any number of files.

## Checks

`just check` runs formatting, clippy, and workspace tests. It covers crates and
`examples/`.

Clippy runs for the host target and for `x86_64-unknown-linux-gnu`. This checks
code behind `#[cfg(not(windows))]`. On Windows, install LLVM 23.1.3 and add the
Linux standard library with `rustup target add x86_64-unknown-linux-gnu`. Cross
build scripts use `clang` and `ar`, so both commands must be in `PATH`.

## Tests

Application tests check configuration, selection, and whether generated code
builds and works. Numbers from codegen internals, such as structures, bindings,
children, and props, belong to engine tests. Build generated views and check the
tree or snapshot; keep one small golden for the syntax form only. A snapshot
that breaks on a markup edit tests nothing.

## Work order

Do first what becomes cheaper if you do it now. Remove coupling first. Then
remove the daily tax. Then improve readability. Then do cosmetic work.

Reference applications follow the four stages in
[product.md](product.md#manual-reference-applications). A task that changes
codegen, `.brul` components, or the DSL does not start until all five references
have a shared structure in plain Rust. Fixes to input, rendering, and startup go
into the runtime and are measured against the same application on the same
machine; see [benchmarks.md](benchmarks.md).

## Debt

Debt gate orchestration lives in `crates/brul-debt`. The
[justfile](../../justfile) provides thin wrappers:

- `just cov` writes coverage to `target/lcov.info`.
- `just debtmap` runs debtmap validation, fails when debt density exceeds the
  configured threshold, and writes `target/debt/debtmap.json`,
  `target/debt/debtmap.md`, and `summary.*`.
- `just mutants [base]` runs mutation testing on the diff against `base` (`main`
  by default). An empty diff is an error.
- `just debt [base]` runs debtmap and diff-based mutants and writes
  `target/debt/summary.json` and `target/debt/summary.md`.

The Debt workflow (`.github/workflows/debt.yml`) runs on schedule and on manual
dispatch. It installs pinned debt tools, runs the thin just wrappers, and
publishes `target/debt/`, `mutants.out`, and `phase.diff` as artifacts. Manual
dispatch can set the diff base and can skip mutants. Scheduled runs execute
debtmap; diff-based mutants require a non-empty diff, so run them manually when
you need the mutant gate.

- Debtmap ranks complexity and technical debt. Use its entropy and repetition
  signals to distinguish repetitive dispatcher tables from genuinely complex
  logic.
- `clippy::cognitive_complexity` is a cheap readability lint. Configure its
  threshold in `clippy.toml` with `cognitive-complexity-threshold`.

## Report

After a task, write one line: what changed and how to check it.

## Spec and dependencies

A spec change that alters the contract, such as making `;` mandatory, is a
separate task. A change that only brings text in line with an already accepted
contract does not open a task. State it in the report or in a comment on the
task that introduced the contract.

An external dependency is not a question. Name it before the change, state what
code it removes and why the popular library is better than local code, then use
it if it helps.
