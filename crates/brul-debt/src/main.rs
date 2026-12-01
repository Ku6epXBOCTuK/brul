use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use brul_debt::{
    DebtmapConfig, MutantsConfig, Status, StepReport, Summary, render_summary_markdown,
    run_debtmap, run_mutants, write_summary,
};

#[derive(Parser)]
#[command(name = "brul-debt", version, about = "Debt gate runner for BRUL")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Debtmap {
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        output_dir: Option<PathBuf>,
    },
    Mutants {
        #[arg(long, default_value = "main")]
        base: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        output_dir: Option<PathBuf>,
    },
    All {
        #[arg(long, default_value = "main")]
        base: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        output_dir: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("brul-debt: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> brul_debt::Result<ExitCode> {
    let (target_dir, output_dir, steps) = match cli.command {
        Command::Debtmap {
            target_dir: td,
            output_dir: od,
        } => {
            let target_dir = resolve_target_dir(td)?;
            let output_dir = resolve_output_dir(od, &target_dir);
            let steps = vec![run_debtmap(&DebtmapConfig {
                target_dir: target_dir.clone(),
                output_dir: output_dir.clone(),
            })?];
            (target_dir, output_dir, steps)
        }
        Command::Mutants {
            base,
            target_dir: td,
            output_dir: od,
        } => {
            let target_dir = resolve_target_dir(td)?;
            let output_dir = resolve_output_dir(od, &target_dir);
            let steps = vec![run_mutants(&MutantsConfig {
                target_dir: target_dir.clone(),
                output_dir: output_dir.clone(),
                base,
            })?];
            (target_dir, output_dir, steps)
        }
        Command::All {
            base,
            target_dir: td,
            output_dir: od,
        } => {
            let target_dir = resolve_target_dir(td)?;
            let output_dir = resolve_output_dir(od, &target_dir);
            let debtmap = run_debtmap(&DebtmapConfig {
                target_dir: target_dir.clone(),
                output_dir: output_dir.clone(),
            })?;
            let mutants = match run_mutants(&MutantsConfig {
                target_dir: target_dir.clone(),
                output_dir: output_dir.clone(),
                base,
            }) {
                Ok(report) => report,
                Err(err) => StepReport {
                    mode: brul_debt::Mode::Mutants,
                    status: Status::Failed,
                    detail: err.to_string(),
                    artifacts: Vec::new(),
                },
            };
            (target_dir, output_dir, vec![debtmap, mutants])
        }
    };

    let summary = Summary::from_steps(steps);
    let json_path = output_dir.join("summary.json");
    let md_path = output_dir.join("summary.md");
    write_summary(&json_path, &summary)?;
    std::fs::write(&md_path, render_summary_markdown(&summary)).map_err(|err| {
        brul_debt::Error::new(format!(
            "failed to write summary {}: {err}",
            md_path.display()
        ))
    })?;
    print!("{}", render_summary_markdown(&summary));
    println!("Summary: {}", json_path.display());
    let _ = target_dir;
    if summary.ok {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

fn resolve_target_dir(target_dir: Option<PathBuf>) -> brul_debt::Result<PathBuf> {
    match target_dir {
        Some(dir) => Ok(dir),
        None => brul_debt::target_dir(),
    }
}

fn resolve_output_dir(output_dir: Option<PathBuf>, target_dir: &std::path::Path) -> PathBuf {
    output_dir.unwrap_or_else(|| target_dir.join("debt"))
}
