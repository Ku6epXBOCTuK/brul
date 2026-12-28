use std::path::Path;

use brul::{Component, CoreError};
use manual_video::{capture::Scene, scene::VideoScene, view};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Err(error) = require_gpu_backend(&args) {
        eprintln!("manual_video: {error}");
        std::process::exit(1);
    }
    if let Some(dir) = capture_dir(&args) {
        if let Err(error) = brul_app_test::run::<Scene>(Some(Path::new(dir))) {
            eprintln!("manual_video: {error}");
            std::process::exit(1);
        }
        return;
    }
    brul::Example::new(vec![view::window()], live_seeds)
        .backend(brul::Backend::Gpu)
        .run();
}

fn live_seeds(component: &mut Component) -> Result<(), CoreError> {
    view::seeds(component, &VideoScene::default())
}

fn require_gpu_backend(args: &[String]) -> Result<(), String> {
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--backend" {
            let value = args.next().ok_or("--backend needs a value")?;
            let backend = value
                .parse::<brul::Backend>()
                .map_err(|_| format!("unknown backend: {value}"))?;
            if backend != brul::Backend::Gpu {
                return Err(format!("backend {value} is not supported; use gpu"));
            }
        }
    }
    Ok(())
}

fn capture_dir(args: &[String]) -> Option<&str> {
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--capture" {
            return args.next().map(String::as_str);
        }
        if let Some(dir) = arg.strip_prefix("--capture=") {
            return Some(dir);
        }
    }
    None
}
