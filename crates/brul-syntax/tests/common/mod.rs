use std::fmt::{Debug, Display};

pub const EXAMPLES_HEADING: &str = "## Test examples";
pub const ERROR_PREFIX: &str = "Error: ";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Parse,
    Ignore,
    Invalid,
    Other,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Ignore => "ignore",
            Self::Invalid => "invalid",
            Self::Other => "other",
        }
    }
}

pub struct Example {
    pub kind: Kind,
    pub line: usize,
    pub body: String,
    pub error: Option<String>,
}

pub fn examples(document: &str, language: &str) -> Vec<Example> {
    let mut out: Vec<Example> = Vec::new();
    let mut in_examples = false;
    let mut kind = Kind::Other;
    let mut line = 0;
    let mut body = String::new();
    let mut want_error = false;
    for (index, text) in document.lines().enumerate() {
        let number = index + 1;
        if !in_examples {
            if text.starts_with(EXAMPLES_HEADING) {
                in_examples = true;
            }
            continue;
        }
        if text.starts_with("## ") {
            break;
        }
        if want_error {
            if text.trim().is_empty() {
                continue;
            }
            if let Some(error) = text.trim().strip_prefix(ERROR_PREFIX)
                && let Some(example) = out.last_mut()
            {
                example.error = Some(error.trim().to_owned());
            }
            want_error = false;
        }
        if kind == Kind::Other {
            if let Some(info) = text.strip_prefix("```") {
                let mut parts = info.trim().splitn(2, ',');
                if parts.next() == Some(language) {
                    kind = match parts.next() {
                        None => Kind::Parse,
                        Some("ignore") => Kind::Ignore,
                        Some("invalid") => Kind::Invalid,
                        _ => Kind::Other,
                    };
                    line = number;
                    body.clear();
                }
            }
            continue;
        }
        if text.starts_with("```") {
            out.push(Example {
                kind,
                line,
                body: body.clone(),
                error: None,
            });
            want_error = kind == Kind::Invalid;
            kind = Kind::Other;
            continue;
        }
        body.push_str(text);
        body.push('\n');
    }
    out
}

pub fn assert_document_examples_parse<T, E, F, C>(
    document: &str,
    language: &str,
    parse: F,
    check: C,
) where
    F: Fn(&str) -> Result<T, E>,
    E: Debug + Display,
    C: Fn(&Example, &T),
{
    let examples = examples(document, language);
    let parsed: Vec<&Example> = examples
        .iter()
        .filter(|example| example.kind == Kind::Parse)
        .collect();
    assert!(
        !parsed.is_empty(),
        "no '{language}' examples under {EXAMPLES_HEADING}"
    );
    for example in parsed {
        let value = parse(&example.body)
            .unwrap_or_else(|error| panic!("example at line {}: {error}", example.line));
        check(example, &value);
    }
}

pub fn assert_document_examples_invalid<T, E, F>(document: &str, language: &str, parse: F)
where
    F: Fn(&str) -> Result<T, E>,
    E: Debug + Display,
{
    let examples = examples(document, language);
    let examples: Vec<&Example> = examples
        .iter()
        .filter(|example| example.kind == Kind::Invalid)
        .collect();
    assert!(
        !examples.is_empty(),
        "no '{language},invalid' examples under {EXAMPLES_HEADING}"
    );
    for example in examples {
        let expected = example.error.as_ref().unwrap_or_else(|| {
            panic!(
                "invalid example at line {} has no '{ERROR_PREFIX}' annotation",
                example.line
            )
        });
        let error = parse(&example.body)
            .err()
            .unwrap_or_else(|| panic!("invalid example at line {} was accepted", example.line));
        assert!(
            error.to_string().contains(expected),
            "invalid example at line {}: expected message containing {expected}, got {error}",
            example.line
        );
    }
}

pub fn assert_markers_are_honored<T, E, F>(
    language: &str,
    ignore_body: &str,
    invalid_body: &str,
    parse_body: &str,
    parse: F,
) where
    F: Fn(&str) -> Result<T, E>,
{
    let document = format!(
        "{EXAMPLES_HEADING}\n\n\
         ```{language},ignore\n\
         {ignore_body}\n\
         ```\n\n\
         ```{language},invalid\n\
         {invalid_body}\n\
         ```\n\n\
         ```{language}\n\
         {parse_body}\n\
         ```\n"
    );
    let examples = examples(&document, language);
    assert_eq!(examples.len(), 3);
    assert_eq!(examples[0].kind, Kind::Ignore);
    assert_eq!(examples[1].kind, Kind::Invalid);
    assert_eq!(examples[2].kind, Kind::Parse);
    assert!(parse(&examples[1].body).is_err());
    assert!(parse(&examples[2].body).is_ok());
}
