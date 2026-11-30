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

#[test]
fn a_property_outside_the_widget_catalog_is_rejected() {
    let source = r#"
<markup>
window Probe (title: "probe") {
    Container (source: "not a container property") { }
}
</markup>
"#;
    let error = emit::module(source).expect_err("unknown property");
    assert!(
        error.to_string().contains("has no property 'source'"),
        "unexpected error: {error}"
    );
}

#[test]
fn a_property_set_twice_is_rejected() {
    let source = r#"
<markup>
window Probe (title: "probe") {
    Container (checked: true, checked: false) { }
}
</markup>
"#;
    let error = emit::module(source).expect_err("duplicate property");
    assert!(
        error
            .to_string()
            .contains("property 'checked' is set twice"),
        "unexpected error: {error}"
    );
}

#[test]
fn view_events_remain_component_events() {
    let source = r#"
<script>
function finished(): Void { }
</script>
<markup>
window Probe (title: "probe") {
    Video (source: "clip.gif", on ended: finished)
}
</markup>
"#;
    let generated = emit::module(source).expect("module");
    assert!(
        generated.contains("name: \"ended\""),
        "view event is not a component event: {generated}"
    );
}
