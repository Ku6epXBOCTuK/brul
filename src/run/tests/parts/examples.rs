use super::*;

use crate::effect::{EffectDef, EffectPhase, Effects};

const EFFECT: EffectDef = EffectDef {
    name: "test",
    shader: "",
    animated: false,
    phase: EffectPhase::Overlay,
    slots: 0,
    fields: &[],
};

#[test]
fn a_missing_flag_keeps_the_declared_backend() {
    assert_eq!(
        backend_flag(["--capture", "state: view"]).expect("args"),
        None
    );
}

#[test]
fn a_flag_reaches_every_window_without_effects() {
    let backend = backend_flag(["--backend", "gpu"]).expect("flag");
    let mut windows = defs();
    apply_backend(&mut windows, backend).expect("apply");
    assert!(
        windows
            .iter()
            .all(|window| window.config.settings.backend == Backend::Gpu)
    );
}

#[test]
fn no_backend_leaves_the_windows_as_they_are() {
    let mut windows = defs();
    apply_backend(&mut windows, None).expect("apply");
    assert!(
        windows
            .iter()
            .all(|window| window.config.settings.backend == Backend::default())
    );
}

#[test]
fn an_unknown_backend_name_is_an_error() {
    assert!(backend_flag(["--backend", "bogus"]).is_err());
}

#[test]
fn a_flag_without_a_value_is_an_error() {
    assert!(backend_flag(["--backend"]).is_err());
}

#[test]
fn effects_reject_the_software_flag() {
    let mut windows = defs();
    for window in &mut windows {
        window.config.effects = Effects::new(&[EFFECT]);
    }
    let error = apply_backend(&mut windows, Some(Backend::Software)).expect_err("conflict");
    assert!(matches!(
        error,
        RunError::BackendConflict {
            requested: Backend::Software,
            ..
        }
    ));
    assert!(error.to_string().contains("--backend gpu"));
}

#[test]
fn a_raw_window_definition_rejects_a_widget_tree() {
    let error = RawWindowDef::try_from(defs().remove(0))
        .err()
        .expect("tree definition");
    assert!(matches!(error, RunError::TreeExpected("First")));
}
