mod common;

use brul_syntax::markup::{Widget, parse_file as parse_markup};
use brul_syntax::script::parse as parse_script;
use brul_syntax::style::parse_file as parse_style;
use brul_syntax::uses::parse as parse_use;
use common::Kind;

const MARKUP: &str = include_str!("../../../docs/lang/markup.md");
const STYLE: &str = include_str!("../../../docs/lang/style.md");
const SCRIPT: &str = include_str!("../../../docs/lang/script.md");
const USE: &str = include_str!("../../../docs/lang/use.md");
const LOCK: &str = include_str!("fixtures/spec_examples.lock");

const WIDGETS_HEADING: &str = "## Built-in MVP widgets";
const EXPRESSION: &str = "expression";

#[test]
fn markup_examples_parse() {
    common::assert_document_examples_parse(MARKUP, "brul", parse_markup, |example, file| {
        assert!(
            file.declaration.is_some(),
            "example at line {} has no declarations",
            example.line
        );
    });
}

#[test]
fn markup_rejected_examples_fail() {
    common::assert_document_examples_invalid(MARKUP, "brul", parse_markup);
}

#[test]
fn markup_opt_out_and_invalid_markers_are_honored() {
    common::assert_markers_are_honored(
        "brul",
        "this is not markup at all",
        "component { }",
        "component A { }",
        parse_markup,
    );
}

#[test]
fn markup_widget_table_matches_the_catalog() {
    let mut listed = Vec::new();
    let mut inside = false;
    for line in MARKUP.lines() {
        if line.starts_with("## ") {
            inside = line.starts_with(WIDGETS_HEADING);
            continue;
        }
        if !inside || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line
            .split('|')
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect();
        let [names, children, ..] = cells.as_slice() else {
            continue;
        };
        for name in names.split('`').skip(1).step_by(2) {
            let Ok(widget) = name.parse::<Widget>() else {
                panic!("markup.md lists widget `{name}`, which the catalog lacks");
            };
            assert_eq!(
                widget.is_leaf(),
                *children == EXPRESSION,
                "markup.md and `Widget::is_leaf` disagree about `{name}`"
            );
            listed.push(widget.to_string());
        }
    }
    let mut expected: Vec<String> = Widget::ALL.iter().map(ToString::to_string).collect();
    expected.sort_unstable();
    listed.sort_unstable();
    assert_eq!(
        listed, expected,
        "markup.md and the catalog list different widgets"
    );
}

#[test]
fn style_examples_parse() {
    common::assert_document_examples_parse(STYLE, "css", parse_style, |example, sheet| {
        assert!(
            !sheet.rules.is_empty() || !sheet.themes.is_empty(),
            "example at line {} is empty",
            example.line
        );
    });
}

#[test]
fn style_rejected_examples_fail() {
    common::assert_document_examples_invalid(STYLE, "css", parse_style);
}

#[test]
fn style_opt_out_and_invalid_markers_are_honored() {
    common::assert_markers_are_honored(
        "css",
        "this is not style at all",
        ".a { width 4px; }",
        ".a { width: 4px; }",
        parse_style,
    );
}

#[test]
fn script_examples_parse() {
    common::assert_document_examples_parse(SCRIPT, "script", parse_script, |example, program| {
        assert!(
            !program.statements.is_empty() || !program.functions.is_empty(),
            "example at line {} is empty",
            example.line
        );
    });
    let ignored = common::examples(SCRIPT, "script")
        .iter()
        .filter(|example| example.kind == Kind::Ignore)
        .count();
    assert_eq!(
        ignored, 4,
        "expected annotated and markup examples to be ignored"
    );
}

#[test]
fn script_rejected_examples_fail() {
    common::assert_document_examples_invalid(SCRIPT, "script", parse_script);
}

#[test]
fn script_opt_out_and_invalid_markers_are_honored() {
    common::assert_markers_are_honored(
        "script",
        "this is not script at all",
        "let = 1;",
        "let value: Number = 1;",
        parse_script,
    );
}

#[test]
fn use_examples_parse() {
    common::assert_document_examples_parse(USE, "use", parse_use, |example, block| {
        assert!(
            !block.uses.is_empty() || !block.resources.is_empty() || !block.services.is_empty(),
            "example at line {} is empty",
            example.line
        );
    });
}

#[test]
fn use_rejected_examples_fail() {
    common::assert_document_examples_invalid(USE, "use", parse_use);
}

#[test]
fn use_opt_out_and_invalid_markers_are_honored() {
    common::assert_markers_are_honored(
        "use",
        "this is not a use block",
        "import A from",
        "import A from \"./a\";",
        parse_use,
    );
}

fn hash(kind: Kind, body: &str, error: Option<&str>) -> u64 {
    let mut bytes = kind
        .name()
        .bytes()
        .chain([0])
        .chain(body.bytes())
        .collect::<Vec<_>>();
    if let Some(error) = error {
        bytes.push(0);
        bytes.extend(error.bytes());
    }
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn frozen() -> Vec<String> {
    let documents = [
        ("markup.md", MARKUP, "brul"),
        ("style.md", STYLE, "css"),
        ("script.md", SCRIPT, "script"),
        ("use.md", USE, "use"),
    ];
    let mut out = Vec::new();
    for (file, document, language) in documents {
        for example in common::examples(document, language) {
            out.push(format!(
                "{file} {} {:016x}",
                example.kind.name(),
                hash(example.kind, &example.body, example.error.as_deref())
            ));
        }
    }
    out
}

#[test]
fn spec_examples_are_frozen() {
    let actual = frozen();
    let expected: Vec<String> = LOCK
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    assert!(
        expected == actual,
        "spec examples changed; update crates/brul-syntax/tests/fixtures/spec_examples.lock:\n{}",
        actual.join("\n")
    );
}
