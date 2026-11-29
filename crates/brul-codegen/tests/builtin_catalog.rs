use brul_codegen::emit;

const SOURCE: &str = r#"
<markup>
window Probe (title: "probe") {
    Container (
        checked: true,
        selected: true,
        disabled: true,
        visible: true,
        x: 1,
        y: 2,
        class: "probe"
    ) { }
}
</markup>
"#;

#[test]
fn every_bound_builtin_property_reaches_the_emitted_binding() {
    let generated = emit::module(SOURCE).expect("module");
    for target in [
        "Checked", "Selected", "Disabled", "Visible", "Offset", "Class",
    ] {
        assert!(
            generated.contains(&format!("brul::BindingTarget::{target}")),
            "generated code has no binding for {target}"
        );
    }
}
