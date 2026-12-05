use brul_lang_gen::widget_catalog_doc;

const GENERATED: &str = include_str!("../../../docs/lang/widget-catalog.md");

#[test]
fn widget_catalog_doc_is_up_to_date() {
    assert_eq!(
        widget_catalog_doc(),
        GENERATED,
        "widget-catalog.md is out of date, run `cargo run -p brul-lang-gen --bin widget-catalog-doc`"
    );
}
