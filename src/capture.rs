use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::Value;

#[derive(Debug, thiserror::Error)]
pub enum CapturePlanError {
    #[error("{0} needs a value")]
    MissingValue(&'static str),
    #[error("frame count must be a number: {0}")]
    BadFrames(String),
    #[error("unknown capture option: {0}")]
    Unexpected(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StateTrigger {
    pub(crate) name: String,
    pub(crate) value: Value,
    pub(crate) frames: u32,
}

#[derive(Debug, Default)]
pub(crate) struct CapturePlan {
    pub(crate) assignments: Vec<(String, Value)>,
    pub(crate) states: Vec<StateTrigger>,
    pub(crate) saved: Arc<Mutex<Vec<PathBuf>>>,
    pub(crate) list: bool,
}

impl CapturePlan {
    pub(crate) fn from_args<I, S>(args: I) -> Result<Self, CapturePlanError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut plan = Self::default();
        let mut args = args.into_iter();
        while let Some(argument) = args.next() {
            match argument.as_ref() {
                "--list" => plan.list = true,
                "--set" => {
                    let entry = args.next().ok_or(CapturePlanError::MissingValue("--set"))?;
                    let (name, value) = entry
                        .as_ref()
                        .split_once('=')
                        .ok_or(CapturePlanError::MissingValue("--set name=value"))?;
                    plan.assignments
                        .push((name.trim().to_owned(), parse_value(value.trim())));
                }
                "--capture" => {
                    let spec = args
                        .next()
                        .ok_or(CapturePlanError::MissingValue("--capture"))?;
                    plan.states.push(parse_spec(spec.as_ref())?);
                }
                _ => {}
            }
        }
        Ok(plan)
    }
}

fn parse_value(text: &str) -> Value {
    match text {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => match text.parse::<f64>() {
            Ok(number) => Value::Number(number),
            Err(_) => Value::from(text),
        },
    }
}

fn parse_spec(spec: &str) -> Result<StateTrigger, CapturePlanError> {
    let mut state = None;
    let mut frames = None;
    for entry in spec.split(',') {
        let Some((name, value)) = entry.split_once(':') else {
            return Err(CapturePlanError::Unexpected(entry.trim().to_owned()));
        };
        let (name, value) = (name.trim(), value.trim());
        match name {
            "state" => {
                let (state_name, state_value) = value
                    .split_once('=')
                    .ok_or(CapturePlanError::MissingValue("state name=value"))?;
                state = Some((
                    state_name.trim().to_owned(),
                    parse_value(state_value.trim()),
                ));
            }
            "frames" => {
                frames = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| CapturePlanError::BadFrames(value.to_owned()))?,
                );
            }
            other => return Err(CapturePlanError::Unexpected(other.to_owned())),
        }
    }
    let (name, value) = state.ok_or(CapturePlanError::MissingValue("state"))?;
    Ok(StateTrigger {
        name,
        value,
        frames: frames.ok_or(CapturePlanError::MissingValue("frames"))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_names_the_file_after_the_state() {
        let plan = CapturePlan::from_args([
            "--set",
            "view=calendar",
            "--capture",
            "state: view=calendar, frames: 10",
        ])
        .expect("plan");
        assert_eq!(
            plan.assignments,
            [("view".to_owned(), Value::from("calendar"))]
        );
        assert_eq!(
            plan.states,
            [StateTrigger {
                name: "view".to_owned(),
                value: Value::from("calendar"),
                frames: 10,
            }]
        );
    }

    #[test]
    fn a_state_without_a_value_is_rejected() {
        let error =
            CapturePlan::from_args(["--capture", "state: view, frames: 2"]).expect_err("error");
        assert!(matches!(
            error,
            CapturePlanError::MissingValue("state name=value")
        ));
    }

    #[test]
    fn a_capture_without_frames_is_rejected() {
        let error =
            CapturePlan::from_args(["--capture", "state: view=calendar"]).expect_err("error");
        assert!(matches!(error, CapturePlanError::MissingValue("frames")));
    }

    #[test]
    fn an_event_option_is_rejected() {
        let error =
            CapturePlan::from_args(["--capture", "event: Key, frames: 2"]).expect_err("error");
        assert!(matches!(error, CapturePlanError::Unexpected(_)));
    }
}
