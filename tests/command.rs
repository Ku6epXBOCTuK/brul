use brul::{Error, Fields, Host, Object, Value, command, host};

#[derive(Debug, PartialEq)]
enum Action {
    Hide,
    Show,
}

impl TryFrom<&Value> for Action {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        match value.as_text() {
            Some("hide") => Ok(Self::Hide),
            Some("show") => Ok(Self::Show),
            _ => Err(Error::conversion("'hide' or 'show'", value)),
        }
    }
}

#[derive(Debug, PartialEq)]
struct Draft {
    name: String,
    port: usize,
}

impl TryFrom<&Value> for Draft {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        let mut fields = Fields::new(value)?;
        Ok(Self {
            name: fields.take("name")?,
            port: fields.take("port")?,
        })
    }
}

struct TestHost {
    calls: usize,
}

#[command]
fn act(
    host: &mut TestHost,
    action: Action,
    draft: Draft,
    label: &str,
    ratio: f64,
    flag: bool,
) -> Result<Value, Error> {
    host.calls += 1;
    let action = match action {
        Action::Hide => "hide",
        Action::Show => "show",
    };
    Ok(Value::from(format!(
        "{action} {} {} {label} {ratio} {flag}",
        draft.name, draft.port
    )))
}

#[command]
fn typed(host: &mut TestHost, count: i32) -> Result<Value, Error> {
    host.calls += 1;
    Ok(Value::from(count.to_string()))
}

#[command]
fn plain(host: &mut TestHost, value: String) -> Value {
    host.calls += 1;
    Value::from(value)
}

#[command]
fn echo(host: &mut TestHost, value: &str) -> Result<&'static str, Error> {
    host.calls += 1;
    if value.is_empty() {
        Ok("empty")
    } else {
        Ok("echo")
    }
}

host! { TestHost: act, typed, plain, echo }

fn draft(port: Option<Value>) -> Value {
    let mut object = Object::builder().field("name", Value::from("garden"));
    if let Some(port) = port {
        object = object.field("port", port);
    }
    Value::Object(object.into())
}

fn arguments(action: Value, port: Option<Value>) -> Vec<Value> {
    vec![
        action,
        draft(port),
        Value::from("tag"),
        Value::from(2.5),
        Value::from(true),
    ]
}

fn call(arguments: &[Value]) -> Result<Value, Error> {
    TestHost { calls: 0 }.call("act", arguments)
}

#[test]
fn typed_arguments_reach_the_command() {
    let value = call(&arguments(Value::from("hide"), Some(Value::from(8080.0)))).expect("command");

    assert_eq!(
        value,
        Value::from("hide garden 8080 tag 2.5 true".to_owned())
    );
}

#[test]
fn an_enum_argument_takes_its_script_value() {
    let value = call(&arguments(Value::from("show"), Some(Value::from(1.0)))).expect("command");

    assert!(matches!(value, Value::String(text) if text.starts_with("show garden 1 ")));
}

#[test]
fn a_wrong_argument_names_the_command() {
    assert_eq!(
        call(&arguments(Value::from(1.0), Some(Value::from(1.0)))),
        Err(Error::Argument {
            name: "act",
            expected: "'hide' or 'show'",
            found: "Number",
        })
    );
}

#[test]
fn a_missing_field_names_the_field() {
    assert_eq!(
        call(&arguments(Value::from("hide"), None)),
        Err(Error::MissingField("port".to_owned()))
    );
}

#[test]
fn the_generated_host_lists_its_commands() {
    assert_eq!(
        TestHost { calls: 0 }.commands(),
        vec!["act", "typed", "plain", "echo"]
    );
}

#[test]
fn a_script_call_to_the_command_resolves() {
    let program = brul_syntax::script::parse(
        "let outcome: Object = act(\"hide\", { name: \"garden\", port: 1 });",
    )
    .expect("script");

    brul_syntax::script::validate(&program, &TestHost { calls: 0 }.commands())
        .expect("the command is known");
}

#[test]
fn a_short_argument_list_is_an_arity_error() {
    assert_eq!(
        call(&arguments(Value::from("hide"), None)[..2]),
        Err(Error::Arity {
            name: "act".to_owned(),
            expected: "the declared number of",
        })
    );
}

#[test]
fn an_annotated_command_keeps_its_typed_rust_signature() {
    let mut host = TestHost { calls: 0 };
    let value = act(
        &mut host,
        Action::Hide,
        Draft {
            name: "garden".to_owned(),
            port: 8080,
        },
        "tag",
        2.5,
        true,
    )
    .expect("command");

    assert_eq!(
        value,
        Value::from("hide garden 8080 tag 2.5 true".to_owned())
    );
    assert_eq!(host.calls, 1);
}

#[test]
fn an_integer_command_is_checked_on_the_dynamic_path() {
    let mut host = TestHost { calls: 0 };
    assert_eq!(
        host.call("typed", &[Value::from(3.0)]).expect("command"),
        Value::from("3".to_owned())
    );
    assert_eq!(
        host.call("typed", &[Value::from(3.5)]),
        Err(Error::Argument {
            name: "typed",
            expected: "a 32-bit integer",
            found: "Number",
        })
    );
}

#[test]
fn a_command_without_a_result_output_is_wrapped_by_the_adapter() {
    let mut host = TestHost { calls: 0 };
    assert_eq!(
        host.call("plain", &[Value::from("hi")]).expect("command"),
        Value::from("hi".to_owned())
    );
    assert_eq!(
        plain(&mut host, "direct".to_owned()),
        Value::from("direct".to_owned())
    );
}

#[test]
fn a_borrowed_result_is_owned_by_the_adapter() {
    let mut host = TestHost { calls: 0 };
    assert_eq!(
        host.call("echo", &[Value::from("hi")]).expect("command"),
        Value::from("echo".to_owned())
    );
    assert_eq!(echo(&mut host, "direct"), Ok("echo"));
}
