#[path = "tests/support/fixture.rs"]
mod fixture_support;

const SYNTAX_ONLY: &[&str] = &[
    "a_component_file_resolves_its_imports",
    "emits_a_mixed_fragment_root",
    "emits_an_anchor_inside_each",
    "emits_each_else_for_an_empty_collection",
    "emits_each_inside_a_slot_fill",
    "emits_each_structure",
    "emits_names_in_first_appearance_order",
    "emits_nested_each_scopes_with_shadowing",
    "generates_a_component_file_without_a_window",
];

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    brul_lang_gen::generate(brul_lang_gen::Output::Markers, &out_dir);
    brul_lang_gen::generate(brul_lang_gen::Output::HostDispatch, &out_dir);

    println!("cargo:rustc-check-cfg=cfg(brul_alloc_count)");
    let fixtures = root.join("tests/fixtures/display_brul");
    fs::write(
        out_dir.join("allocations.rs"),
        brul_codegen::emit::allocations(),
    )
    .expect("allocations");

    let mut cases: Vec<_> = fs::read_dir(&fixtures)
        .expect("display fixtures")
        .map(|entry| entry.expect("display fixture").path())
        .filter(|path| path.join("window.brul").is_file())
        .collect();
    cases.sort();
    for case in cases {
        let input = case.join("window.brul");
        println!("cargo:rerun-if-changed={}", input.display());
        let capabilities = brul_codegen::Capabilities::default();
        let module =
            brul_codegen::generate_with(&input, &capabilities).expect("display fixture generation");
        for source in &module.sources {
            println!("cargo:rerun-if-changed={}", source.display());
        }
        let name = case
            .file_name()
            .and_then(|name| name.to_str())
            .expect("display fixture name");
        fs::write(out_dir.join(format!("display_{name}.rs")), module.flat())
            .expect("display module");
    }

    let codegen = root.join("crates/brul-codegen/tests/fixtures/codegen");
    let cases = codegen.join("cases.txt");
    println!("cargo:rerun-if-changed={}", cases.display());
    let mut registered = String::new();
    for name in fs::read_to_string(&cases)
        .expect("codegen cases")
        .lines()
        .filter(|name| !name.is_empty())
    {
        let case = fixture_support::fixture(&codegen, name);
        println!("cargo:rerun-if-changed={}", case.display());
        let module = fixture_support::module(&codegen, name).expect("codegen fixture generation");
        for source in &module.sources {
            println!("cargo:rerun-if-changed={}", source.display());
        }
        let code = module.flat();
        if SYNTAX_ONLY.contains(&name) {
            registered.push_str(&format!("syntax_case!({name});\n"));
        } else {
            let kind = if code.contains("pub fn windows()") {
                "window"
            } else {
                "component"
            };
            registered.push_str(&format!("codegen_case!({name}, {kind});\n"));
        }
        let resources = out_dir.join("resources");
        fs::create_dir_all(&resources).expect("codegen resources");
        for resource in &module.resources {
            println!("cargo:rerun-if-changed={}", resource.path.display());
            fs::copy(&resource.path, resources.join(&resource.name)).expect("codegen resource");
        }
        fs::write(out_dir.join(format!("codegen_{name}.rs")), code).expect("codegen module");
    }
    fs::write(out_dir.join("codegen_cases.rs"), registered).expect("codegen cases");
}
