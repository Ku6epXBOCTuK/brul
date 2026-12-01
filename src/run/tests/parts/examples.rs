use super::*;

#[test]
fn a_missing_env_value_keeps_the_default_backend() {
    assert_eq!(
        backend_override(Err(VarError::NotPresent)).expect("env"),
        None
    );
}

#[test]
fn a_named_backend_reaches_every_window() {
    let backend = backend_override(Ok("gpu".to_owned())).expect("backend");
    let mut windows = defs();
    apply_backend(&mut windows, backend);
    assert!(
        windows
            .iter()
            .all(|window| window.config.settings.backend == Backend::Gpu)
    );
}

#[test]
fn no_backend_leaves_the_windows_as_they_are() {
    let mut windows = defs();
    apply_backend(&mut windows, None);
    assert!(
        windows
            .iter()
            .all(|window| window.config.settings.backend == Backend::default())
    );
}

#[test]
fn an_unknown_backend_name_is_an_error() {
    assert!(backend_override(Ok("bogus".to_owned())).is_err());
}

#[test]
fn a_non_unicode_env_value_is_an_error() {
    assert!(backend_override(Err(VarError::NotUnicode("bogus".into()))).is_err());
}
