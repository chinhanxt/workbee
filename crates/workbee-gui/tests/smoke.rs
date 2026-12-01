#[test]
fn version_matches_workspace() {
    assert_eq!(workbee_gui::app_version(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn init_logging_is_safe_and_idempotent() {
    workbee_gui::init_logging();
    workbee_gui::init_logging();
}
