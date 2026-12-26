fn main() {
    // Application commands are otherwise callable from every local webview.
    // Generate explicit permissions and grant them only to the main capability.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_snapshot",
            "start_engine",
            "stop_engine",
            "tune_engine",
            "save_settings",
            "get_launch_at_login",
            "set_launch_at_login",
            "get_language",
            "set_language",
        ]),
    ))
    .expect("TairaDPI permission manifest could not be generated");
}
