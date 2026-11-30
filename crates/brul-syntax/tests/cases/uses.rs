use brul_syntax::script;
use brul_syntax::uses::{Resource, Service, ServiceKind, Use, parse};

#[test]
fn use_parses_name_and_path() {
    let block = parse(r#"import BrowserItem from "./browser_item";"#).unwrap();
    assert_eq!(
        block.uses,
        vec![Use {
            name: "BrowserItem".to_owned(),
            path: "./browser_item".to_owned(),
        }]
    );
    assert!(block.resources.is_empty());
}

#[test]
fn service_parses_keyword_and_path() {
    let block = parse(r#"use @palette from "brul:palette";"#).unwrap();
    assert_eq!(
        block.services,
        vec![Service {
            kind: ServiceKind::Palette,
            path: "brul:palette".to_owned(),
        }]
    );
    assert!(block.uses.is_empty());
    assert!(block.resources.is_empty());
}

#[test]
fn resource_parses_name_and_path() {
    let block = parse(r#"resource check from "./assets/check.png";"#).unwrap();
    assert_eq!(
        block.resources,
        vec![Resource {
            name: "check".to_owned(),
            path: "./assets/check.png".to_owned(),
        }]
    );
    assert!(block.uses.is_empty());
}

#[test]
fn use_items_parse_in_order_and_skip_comments() {
    let source = r#"
        // components used by the markup
        import BrowserItem from "./browser_item";

        import Footer from "./footer";
    "#;
    let block = parse(source).unwrap();
    assert_eq!(
        block
            .uses
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["BrowserItem", "Footer"]
    );
}

#[test]
fn imports_and_resources_parse_in_one_block() {
    let source = r#"
        import Badge from "./badge";
        resource check from "./check.png";
        resource cross from "./cross.png";
    "#;
    let block = parse(source).unwrap();
    assert_eq!(
        block
            .uses
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Badge"]
    );
    assert_eq!(
        block
            .resources
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["check", "cross"]
    );
}

#[test]
fn empty_block_has_no_use_items() {
    let block = parse("").unwrap();
    assert!(block.uses.is_empty());
    assert!(block.resources.is_empty());
}

#[test]
fn script_block_does_not_parse_use_items() {
    assert!(script::parse(r#"import A from "./a";"#).is_err());
}
