use std::fs;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("../../docs/lang/widget-catalog.md");
    fs::write(&path, brul_lang_gen::widget_catalog_doc()).expect("cannot write widget-catalog.md");
}
