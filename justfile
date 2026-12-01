set shell := ["pwsh", "-NoProfile", "-Command"]

target_dir := trim(`cargo metadata --format-version 1 --no-deps | ConvertFrom-Json | ForEach-Object target_directory`)

generate-rules:
    cargo run -p brul-syntax --bin rules

generate-properties-doc:
    cargo run -p brul-style-gen --bin properties-doc

generate-types-doc:
    cargo run -p brul-lang-gen --bin types-doc

generate-builtins-doc:
    cargo run -p brul-lang-gen --bin builtins-doc

generate-codegen:
    cargo run -p brul-codegen --bin emit -- --fixtures

update-brul:
    cargo install --path crates/brul-codegen --bin cargo-brul --force

transparent: transparent-software

transparent-software:
    $env:BRUL_EXAMPLE_BACKEND = 'software'; cargo run -p transparency

transparent-gpu:
    $env:BRUL_EXAMPLE_BACKEND = 'gpu'; cargo run -p transparency

aurora: aurora-gpu

aurora-software:
    $env:BRUL_EXAMPLE_BACKEND = 'software'; cargo run -p aurora

aurora-gpu:
    $env:BRUL_EXAMPLE_BACKEND = 'gpu'; cargo run -p aurora

webview:
    cargo run -p webview

check: check-linux
    pnpm run format:check
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo nextest run --workspace
    # NOTE: nextest не запускает доктесты — их прогоняет cargo test
    cargo test --workspace --doc

check-linux:
    if ($IsWindows) { $env:RUSTC_WRAPPER = ''; $env:CC_x86_64_unknown_linux_gnu = 'clang --target=x86_64-unknown-linux-gnu' }; cargo clippy --workspace --all-targets --target x86_64-unknown-linux-gnu -- -D warnings

cov:
    cargo llvm-cov --workspace --lcov --output-path {{target_dir}}/lcov.info --include-build-script

debtmap:
    cargo run -p brul-debt -q -- debtmap --target-dir {{target_dir}}

mutants base="main":
    cargo run -p brul-debt -q -- mutants --base {{base}} --target-dir {{target_dir}}

debt base="main":
    cargo run -p brul-debt -q -- all --base {{base}} --target-dir {{target_dir}}
