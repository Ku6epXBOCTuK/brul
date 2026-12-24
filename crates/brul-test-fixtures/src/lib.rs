use std::path::{Path, PathBuf};

pub const TINT_PNG: &[u8] = include_bytes!("../fixtures/tint.png");

pub fn tint_png_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("tint.png")
}
