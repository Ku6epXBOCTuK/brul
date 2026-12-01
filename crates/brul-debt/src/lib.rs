use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Crap,
    Mutants,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Passed,
    Failed,
    Skipped,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Passed => f.write_str("passed"),
            Self::Failed => f.write_str("failed"),
            Self::Skipped => f.write_str("skipped"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StepReport {
    pub mode: Mode,
    pub status: Status,
    pub detail: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub ok: bool,
    pub steps: Vec<StepReport>,
}

impl Summary {
    pub fn from_steps(steps: Vec<StepReport>) -> Self {
        let ok = steps.iter().all(|step| step.status != Status::Failed);
        Self { ok, steps }
    }
}

#[derive(Debug)]
pub struct Error {
    message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct CrapConfig {
    pub target_dir: PathBuf,
    pub output_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct MutantsConfig {
    pub target_dir: PathBuf,
    pub output_dir: PathBuf,
    pub base: String,
}

pub fn run_crap(config: &CrapConfig) -> Result<StepReport> {
    fs::create_dir_all(&config.output_dir).map_err(|err| {
        Error::new(format!(
            "failed to create output dir {}: {err}",
            config.output_dir.display()
        ))
    })?;

    let lcov = config.target_dir.join("lcov.info");
    let cov_status = Command::new("cargo")
        .args(["llvm-cov", "--workspace", "--lcov", "--output-path"])
        .arg(&lcov)
        .arg("--include-build-script")
        .status()
        .map_err(|err| Error::new(format!("failed to run cargo llvm-cov: {err}")))?;
    if !cov_status.success() {
        return Ok(StepReport {
            mode: Mode::Crap,
            status: Status::Failed,
            detail: format!("cargo llvm-cov failed with {cov_status}"),
            artifacts: existing_artifacts([lcov.as_path()]),
        });
    }

    let json_report = config.output_dir.join("crap.json");
    let md_report = config.output_dir.join("crap.md");
    let json_status = cargo_crap(&lcov, &json_report, "json", true)?;
    let md_status = cargo_crap(&lcov, &md_report, "markdown", false)?;
    if !md_status.success() {
        return Ok(StepReport {
            mode: Mode::Crap,
            status: Status::Failed,
            detail: format!("cargo crap markdown report failed with {md_status}"),
            artifacts: existing_artifacts([
                lcov.as_path(),
                json_report.as_path(),
                md_report.as_path(),
            ]),
        });
    }

    let status = if json_status.success() {
        Status::Passed
    } else {
        Status::Failed
    };
    let detail = if json_status.success() {
        "CRAP gate passed".to_string()
    } else {
        format!("CRAP gate failed with {json_status}")
    };
    Ok(StepReport {
        mode: Mode::Crap,
        status,
        detail,
        artifacts: existing_artifacts([lcov.as_path(), json_report.as_path(), md_report.as_path()]),
    })
}

fn cargo_crap(
    lcov: &Path,
    output: &Path,
    format: &str,
    fail_above: bool,
) -> Result<std::process::ExitStatus> {
    let mut cmd = Command::new("cargo");
    cmd.args(["crap", "--lcov"]).arg(lcov).args(["--workspace"]);
    if fail_above {
        cmd.arg("--fail-above");
    }
    cmd.args(["--format"])
        .arg(format)
        .arg("--output")
        .arg(output)
        .status()
        .map_err(|err| Error::new(format!("failed to run cargo crap: {err}")))
}

pub fn run_mutants(config: &MutantsConfig) -> Result<StepReport> {
    fs::create_dir_all(&config.output_dir).map_err(|err| {
        Error::new(format!(
            "failed to create output dir {}: {err}",
            config.output_dir.display()
        ))
    })?;

    let diff = config.target_dir.join("phase.diff");
    let diff_status = Command::new("git")
        .args(["diff", "--relative"])
        .arg(format!("{}...HEAD", config.base))
        .arg("--")
        .output()
        .map_err(|err| Error::new(format!("failed to run git diff: {err}")))?;
    if !diff_status.status.success() {
        let stderr = String::from_utf8_lossy(&diff_status.stderr);
        return Err(Error::new(format!(
            "git diff against {} failed: {}",
            config.base,
            stderr.trim()
        )));
    }
    fs::write(&diff, &diff_status.stdout)
        .map_err(|err| Error::new(format!("failed to write diff {}: {err}", diff.display())))?;
    if diff_status.stdout.is_empty() {
        return Err(Error::new(format!(
            "mutants: empty diff against {}",
            config.base
        )));
    }

    let status = Command::new("cargo")
        .args(["mutants", "--workspace", "--in-diff"])
        .arg(&diff)
        .arg("--output")
        .arg(&config.target_dir)
        .status()
        .map_err(|err| Error::new(format!("failed to run cargo mutants: {err}")))?;
    let mutants_out = config.target_dir.join("mutants.out");
    let ok = status.success();
    Ok(StepReport {
        mode: Mode::Mutants,
        status: if ok { Status::Passed } else { Status::Failed },
        detail: if ok {
            format!("mutants passed for diff against {}", config.base)
        } else {
            format!(
                "mutants failed with {status} for diff against {}",
                config.base
            )
        },
        artifacts: existing_artifacts([diff.as_path(), mutants_out.as_path()]),
    })
}

pub fn target_dir() -> Result<PathBuf> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|err| Error::new(format!("failed to run cargo metadata: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::new(format!(
            "cargo metadata failed: {}",
            stderr.trim()
        )));
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| Error::new(format!("failed to parse cargo metadata: {err}")))?;
    let dir = value
        .get("target_directory")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| Error::new("cargo metadata missing target_directory"))?;
    Ok(PathBuf::from(dir))
}

pub fn write_summary(path: &Path, summary: &Summary) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            Error::new(format!(
                "failed to create summary dir {}: {err}",
                parent.display()
            ))
        })?;
    }
    let json = serde_json::to_vec_pretty(summary)
        .map_err(|err| Error::new(format!("failed to serialize summary: {err}")))?;
    fs::write(path, json)
        .map_err(|err| Error::new(format!("failed to write summary {}: {err}", path.display())))
}

pub fn render_summary_markdown(summary: &Summary) -> String {
    let mut out = String::from("# Debt summary\n\n");
    for step in &summary.steps {
        out.push_str(&format!(
            "- `{}`: `{}` - {}\n",
            mode_name(step.mode),
            step.status,
            step.detail
        ));
        for artifact in &step.artifacts {
            out.push_str(&format!("  - artifact: `{}`\n", artifact.display()));
        }
    }
    out.push_str(&format!(
        "\nResult: **{}**\n",
        if summary.ok { "passed" } else { "failed" }
    ));
    out
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Crap => "crap",
        Mode::Mutants => "mutants",
    }
}

fn existing_artifacts<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Vec<PathBuf> {
    paths
        .into_iter()
        .filter(|path| path.exists())
        .map(Path::to_path_buf)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_fails_when_any_step_fails() {
        let summary = Summary::from_steps(vec![
            StepReport {
                mode: Mode::Crap,
                status: Status::Passed,
                detail: "ok".to_string(),
                artifacts: Vec::new(),
            },
            StepReport {
                mode: Mode::Mutants,
                status: Status::Failed,
                detail: "bad".to_string(),
                artifacts: Vec::new(),
            },
        ]);
        assert!(!summary.ok);
    }

    #[test]
    fn summary_passes_when_no_step_fails() {
        let summary = Summary::from_steps(vec![StepReport {
            mode: Mode::Crap,
            status: Status::Passed,
            detail: "ok".to_string(),
            artifacts: Vec::new(),
        }]);
        assert!(summary.ok);
    }

    #[test]
    fn markdown_renders_status_and_artifacts() {
        let summary = Summary::from_steps(vec![StepReport {
            mode: Mode::Crap,
            status: Status::Passed,
            detail: "CRAP gate passed".to_string(),
            artifacts: vec![PathBuf::from("target/debt/crap.json")],
        }]);
        let md = render_summary_markdown(&summary);
        assert!(md.contains("`crap`: `passed` - CRAP gate passed"));
        assert!(md.contains("target/debt/crap.json"));
        assert!(md.contains("**passed**"));
    }

    #[test]
    fn mutants_rejects_empty_diff() {
        let root =
            std::env::temp_dir().join(format!("brul-debt-empty-diff-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp repo");
        let run = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .args(args)
                .current_dir(&root)
                .status()
                .expect("run git");
            assert!(status.success(), "git {args:?} failed");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "test"]);
        fs::write(root.join("file.txt"), "hello\n").expect("write file");
        run(&["add", "."]);
        run(&["commit", "-qm", "init"]);

        let err = run_mutants(&MutantsConfig {
            target_dir: root.clone(),
            output_dir: root.join("debt"),
            base: "HEAD".to_string(),
        })
        .expect_err("empty diff should fail");
        assert!(err.to_string().contains("empty diff against HEAD"));

        let _ = fs::remove_dir_all(&root);
    }
}
