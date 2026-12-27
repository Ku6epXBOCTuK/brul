//! Controlled engine logging via `log` and `tracing-subscriber`.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

#[cfg(debug_assertions)]
use std::io;
#[cfg(debug_assertions)]
use std::sync::{Mutex, Once};
#[cfg(debug_assertions)]
use tracing_subscriber::layer::SubscriberExt;
#[cfg(debug_assertions)]
use tracing_subscriber::util::SubscriberInitExt;
#[cfg(debug_assertions)]
use tracing_subscriber::{EnvFilter, fmt};

#[cfg(debug_assertions)]
static INIT: Once = Once::new();

/// Enables file logging; `BRUL_LOG` sets the filter, `BRUL_LOG_FILE` the path.
///
/// By default the filter is `brul=info` and the file is `~/.config/brul/<exe>.log`;
/// it is appended to, so a hang stays in it after a restart. An explicit `BRUL_LOG`
/// also writes events to stderr. Does nothing in release builds.
pub fn init() {
    #[cfg(debug_assertions)]
    init_debug();
}

#[cfg(debug_assertions)]
fn init_debug() {
    INIT.call_once(|| {
        let explicit = std::env::var_os("BRUL_LOG").filter(|value| !value.is_empty());
        let filter = EnvFilter::new(
            explicit
                .as_ref()
                .map(|value| normalize_filter(&value.to_string_lossy()))
                .unwrap_or_else(|| "brul=info".to_owned()),
        );
        let stem = binary_stem();
        let path = std::env::var_os("BRUL_LOG_FILE")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| default_path(&stem));
        let file = match open(&path) {
            Ok(file) => file,
            Err(err) => {
                eprintln!("brul: failed to open log file {}: {err}", path.display());
                return;
            }
        };
        let file = fmt::layer().with_writer(Mutex::new(file)).with_ansi(false);
        let stderr = explicit
            .is_some()
            .then(|| fmt::layer().with_writer(io::stderr).with_ansi(false));
        if let Err(err) = tracing_subscriber::registry()
            .with(filter)
            .with(file)
            .with(stderr)
            .try_init()
        {
            eprintln!("brul: failed to install log subscriber: {err}");
        }
    });
}

#[cfg(debug_assertions)]
fn normalize_filter(value: &str) -> String {
    let trimmed = value.trim();
    let level = trimmed.to_ascii_lowercase();
    if matches!(
        level.as_str(),
        "error" | "warn" | "info" | "debug" | "trace" | "off"
    ) {
        format!("brul={level}")
    } else {
        trimmed.to_owned()
    }
}

pub fn binary_stem() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "brul".to_owned())
}

#[cfg(debug_assertions)]
fn default_path(stem: &str) -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    log_path_for(home, stem)
}

#[cfg(debug_assertions)]
fn log_path_for(home: Option<PathBuf>, stem: &str) -> PathBuf {
    match home {
        Some(home) => home
            .join(".config")
            .join("brul")
            .join(format!("{stem}.log")),
        None => PathBuf::from(format!("{stem}.log")),
    }
}

#[cfg(debug_assertions)]
fn open(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use tracing_subscriber::Layer;
    use tracing_subscriber::filter::LevelFilter;
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    fn temp_path() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time after the epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("brul-log-{}-{stamp}.log", std::process::id()))
    }

    fn file_subscriber(level: LevelFilter, file: File) -> impl tracing::Subscriber + Send + Sync {
        tracing_subscriber::registry().with(
            fmt::layer()
                .with_writer(Mutex::new(file))
                .with_ansi(false)
                .with_filter(level),
        )
    }

    fn child(extra_env: &[(&str, &str)], remove: &[&str]) -> std::process::Output {
        const CHILD: &str = "BRUL_TEST_LOG_CHILD";
        let mut command =
            std::process::Command::new(std::env::current_exe().expect("test executable"));
        command
            .args([
                "--exact",
                "logging::tests::stderr_layer_follows_explicit_filter",
                "--nocapture",
            ])
            .env(CHILD, "1");
        for key in remove {
            command.env_remove(key);
        }
        for (key, value) in extra_env {
            command.env(key, value);
        }
        command.output().expect("child process")
    }

    #[test]
    fn bare_level_directives_target_brul() {
        assert_eq!(normalize_filter("DEBUG"), "brul=debug");
        assert_eq!(normalize_filter(" off "), "brul=off");
        assert_eq!(
            normalize_filter("brul_gui=trace,brul=info"),
            "brul_gui=trace,brul=info"
        );
    }

    #[test]
    fn the_log_lives_in_the_engine_directory() {
        let home = PathBuf::from("C:\\Users\\tester");
        assert_eq!(
            log_path_for(Some(home.clone()), "sample"),
            home.join(".config").join("brul").join("sample.log")
        );
        assert_eq!(log_path_for(None, "sample"), PathBuf::from("sample.log"));
    }

    #[test]
    fn a_file_layer_writes_events_at_its_level() {
        let path = temp_path();
        let subscriber =
            file_subscriber(LevelFilter::DEBUG, File::create(&path).expect("log file"));
        tracing::subscriber::with_default(subscriber, || {
            tracing::debug!("a debug line");
            tracing::info!("an info line");
        });

        let text = fs::read_to_string(&path).expect("written log");
        let _ = fs::remove_file(&path);
        assert!(text.contains("a debug line"));
        assert!(text.contains("an info line"));
    }

    #[test]
    fn a_file_layer_drops_events_below_its_level() {
        let path = temp_path();
        let subscriber = file_subscriber(LevelFilter::WARN, File::create(&path).expect("log file"));
        tracing::subscriber::with_default(subscriber, || {
            tracing::debug!("a debug line");
            tracing::warn!("a warning line");
        });

        let text = fs::read_to_string(&path).expect("written log");
        let _ = fs::remove_file(&path);
        assert!(!text.contains("a debug line"));
        assert!(text.contains("a warning line"));
    }

    #[test]
    fn bad_log_path_reports_to_stderr() {
        const CHILD: &str = "BRUL_TEST_BAD_LOG_CHILD";
        if std::env::var_os(CHILD).is_some() {
            init();
            return;
        }

        let dir = std::env::temp_dir().join(format!(
            "brul-bad-log-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("dir");
        let blocker = dir.join("not_a_dir");
        fs::write(&blocker, "").expect("blocker");
        let bad_path = blocker.join("app.log");

        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "logging::tests::bad_log_path_reports_to_stderr",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("BRUL_LOG_FILE", &bad_path)
            .output()
            .expect("child process");

        let _ = fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("failed to open log file"),
            "stderr: {stderr}"
        );
        assert!(
            stderr.contains(&*bad_path.to_string_lossy()),
            "stderr: {stderr}"
        );
    }

    #[test]
    fn stderr_layer_follows_explicit_filter() {
        if std::env::var_os("BRUL_TEST_LOG_CHILD").is_some() {
            init();
            log::info!("a visible info line");
            return;
        }

        let path = temp_path();
        let path_str = path.to_string_lossy().into_owned();
        let explicit = child(&[("BRUL_LOG", "debug"), ("BRUL_LOG_FILE", &path_str)], &[]);
        let default = child(&[("BRUL_LOG_FILE", &path_str)], &["BRUL_LOG"]);

        let file_text = fs::read_to_string(&path).expect("written log");
        let _ = fs::remove_file(&path);
        let explicit_stderr = String::from_utf8_lossy(&explicit.stderr);
        let default_stderr = String::from_utf8_lossy(&default.stderr);

        assert!(
            explicit_stderr.contains("a visible info line"),
            "{explicit_stderr}"
        );
        assert!(
            !default_stderr.contains("a visible info line"),
            "{default_stderr}"
        );
        assert!(file_text.contains("a visible info line"), "{file_text}");
    }
}
