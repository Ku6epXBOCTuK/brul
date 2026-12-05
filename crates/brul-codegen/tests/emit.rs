#[path = "../../../tests/support/fixture.rs"]
mod support;

use std::path::{Path, PathBuf};

use brul_codegen::emit;
use brul_codegen::{Capabilities, generate as generate_module, generate_with};
use brul_syntax::error::Error as SyntaxError;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/codegen")
        .join(name)
}

fn generate(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codegen");
    Ok(support::module(&base, name)?.flat().to_owned())
}

#[test]
fn discovers_capabilities_for_explicit_generation() {
    let dir = fixture("emits_an_attachment_on_an_element");
    let input = dir.join("input.brul");
    let capabilities = Capabilities::from_entry(&input, &dir).expect("capabilities");
    assert!(capabilities.commands.is_empty());
    assert!(capabilities.specs.contains_key("custom_editor"));
    assert!(capabilities.specs.contains_key("keyboard"));
    assert!(capabilities.specs.contains_key("pointer"));
    assert!(capabilities.specs.contains_key("scroll"));
    assert!(capabilities.specs.contains_key("Video"));
    assert!(capabilities.specs.contains_key("WebView"));
    assert!(capabilities.specs.contains_key("Canvas"));
    let module = generate_with(&input, &capabilities).expect("generated module");
    assert!(
        module
            .flat()
            .contains("crate::__BRUL_ATTACH_CUSTOM_EDITOR.apply")
    );
}

#[test]
fn rejects_a_foreign_attach_in_an_application() {
    let dir = fixture("rejects_a_foreign_attach");
    let error = match generate_with(&dir.join("input.brul"), &Capabilities::default()) {
        Ok(_) => panic!("a foreign attach must be rejected"),
        Err(error) => error,
    };
    assert!(
        error
            .to_string()
            .contains("unknown attachment 'canvas_editor'")
    );
}

#[test]
fn discovers_capabilities_for_an_entry_inside_src() {
    let dir = fixture("discovers_capabilities_from_a_src_entry");
    let input = dir.join("src/window.brul");
    let capabilities = Capabilities::from_entry(&input, &dir).expect("capabilities");
    assert!(capabilities.specs.contains_key("custom_editor"));
    let module = generate_module(&input, &dir).expect("generated module");
    assert!(
        module
            .flat()
            .contains("crate::__BRUL_ATTACH_CUSTOM_EDITOR.apply")
    );
}

macro_rules! errors {
    ($($name:ident),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                let error = generate(stringify!($name)).expect_err("generation error");
                let error = error
                    .downcast_ref::<SyntaxError>()
                    .expect("generation error type");
                let expected = include_str!(concat!(
                    "fixtures/codegen/", stringify!($name), "/error.txt"
                ));
                assert_eq!(error.message(), expected.trim_end());
            }
        )+
    };
}

errors! {
    a_component_and_a_window_cannot_share_one_file,
    an_imported_component_cannot_declare_a_theme,
    an_override_of_a_component_that_is_not_imported_is_an_error,
    an_override_of_an_unknown_class_is_an_error,
    an_unknown_theme_key_in_an_imported_component_names_the_file,
    rejects_a_focusable_that_is_not_a_literal,
    rejects_an_unknown_attachment,
    rejects_a_handler_that_ignores_the_event_arguments,
    rejects_a_non_function_input_handler,
    rejects_a_slot_outside_a_component,
    rejects_a_window_handler_that_ignores_the_key,
    rejects_a_window_used_as_a_component,
    rejects_assignment_to_local_constant_at_build,
    rejects_a_noop_key_event,
    rejects_broken_resources,
    rejects_broken_resources_2,
    rejects_broken_resources_3,
    rejects_a_class_on_a_component,
    rejects_a_slot_at_the_window_root,
    rejects_a_structure_at_the_window_root,
    rejects_a_use_on_a_component,
    rejects_an_anchor_on_a_fragment,
    rejects_component_children,
    rejects_component_events,
    rejects_component_events_2,
    rejects_component_properties,
    rejects_component_properties_2,
    rejects_invalid_events,
    rejects_invalid_events_2,
    rejects_invalid_events_3,
    rejects_invalid_events_4,
    rejects_invalid_events_5,
    rejects_invalid_returns_at_build,
    rejects_invalid_returns_at_build_2,
    rejects_invalid_returns_at_build_3,
    rejects_malformed_slot_fills,
    rejects_malformed_slot_fills_2,
    rejects_malformed_slot_fills_3,
    rejects_malformed_slot_fills_4,
    rejects_old_theme_command_name_at_build,
    rejects_two_windows_with_the_same_name,
    rejects_undefined_script_variable_at_build,
    rejects_unknown_host_command_at_build,
    rejects_unknown_parameter,
    rejects_unknown_anchor_target,
    rejects_a_class_as_anchor_target,
    rejects_duplicate_anchor_name,
    rejects_anchor_with_offset,
    rejects_widget_children,
    rejects_widget_event,
    rejects_widget_property,
    rejects_wrong_host_argument_type_at_build,
    rejects_wrong_script_argument_type_at_build,
    themes_that_share_a_variant_are_an_error,
}

#[test]
fn a_use_on_a_component_is_reported_at_the_directive() {
    let error = generate("rejects_a_use_on_a_component").expect_err("generation error");
    let error = error
        .downcast_ref::<SyntaxError>()
        .expect("generation error type");
    assert_eq!((error.line(), error.column()), (7, 12));
}

#[test]
fn emits_the_allocation_counter() {
    let module = generate("emits_the_allocation_counter").expect("module");
    let allocations = emit::allocations();
    assert!(module.contains("include!(concat!(env!(\"OUT_DIR\"), \"/allocations.rs\"));"));
    assert!(allocations.contains("#[cfg(brul_alloc_count)]\nmod brul_allocations {"));
    assert!(allocations.contains("#[global_allocator]"));
    assert!(allocations.contains("REALLOCATIONS.fetch_add(1, Ordering::Relaxed);"));
    assert!(
        module.contains("brul::perf::measure(brul_allocations::reset, brul_allocations::report);")
    );
}

#[test]
fn splits_every_component_into_its_own_file() {
    let dir = fixture("splits_every_component_into_its_own_file");
    let module = emit::split_module_file(&dir.join("input.brul")).unwrap();
    assert_eq!(module.files.len(), 1);
    let badge = &module.files[0];
    assert_eq!(badge.name, "bc_badge");
    assert!(badge.source.starts_with("use super::*;\n"));
    assert!(badge.source.contains("pub fn badge_view"));
    assert!(!badge.source.contains("pub fn demo_view("));
    assert!(module.root.contains("pub mod bc_badge {"));
    assert!(module.root.contains("pub use self::bc_badge::*;"));
    assert!(module.root.contains("pub fn demo_view("));
    assert_eq!(
        module.flat(),
        generate("splits_every_component_into_its_own_file").unwrap()
    );
}

#[test]
fn lists_imported_files_outside_the_entry_directory() {
    let dir = fixture("lists_imported_files_outside_the_entry_directory");
    let module = emit::split_module_file(&dir.join("app/window.brul")).unwrap();
    let badge = std::fs::canonicalize(dir.join("shared/badge.brul")).unwrap();
    let entry = std::fs::canonicalize(dir.join("app/window.brul")).unwrap();
    assert!(module.sources.contains(&badge), "{:?}", module.sources);
    assert!(module.sources.contains(&entry), "{:?}", module.sources);
}

#[test]
fn stages_component_and_root_resources_for_out_dir() {
    let root =
        emit::split_module_file(&fixture("emits_resource_and_image_with_tint").join("input.brul"))
            .unwrap();
    assert!(
        root.resources
            .iter()
            .any(|item| item.name == "demo_resource_check" && item.path.is_file()),
        "{:?}",
        root.resources
    );

    let component = emit::split_module_file(
        &fixture("emits_component_resource_with_component_prefix").join("input.brul"),
    )
    .unwrap();
    assert!(
        component
            .resources
            .iter()
            .any(|item| item.name == "badge_resource_check" && item.path.is_file()),
        "{:?}",
        component.resources
    );
}

#[test]
fn resource_without_a_file_path_is_rejected() {
    let source =
        include_str!("fixtures/codegen/resource_without_a_file_path_is_rejected/input.brul");
    let error = emit::module(source).unwrap_err();
    assert!(
        error
            .message()
            .contains("cannot resolve resource './check.png': source has no file path"),
        "{}",
        error.message()
    );
}
