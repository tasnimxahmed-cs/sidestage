fn main() {
    // Listing the commands here means each one must be granted in capabilities/.
    let commands = &[
        "discover",
        "connect",
        "connect_demo",
        "disconnect",
        "set_param",
        "unmute_on_close",
        "setlist",
        "save_setlist",
        "remote",
        "set_remote",
        "remote_songs",
        "set_size",
        "show_backups",
        "open_file",
        "capture_file",
        "save_file",
        "close_file",
        "file_values",
        "set_file_param",
        "compare_file",
        "check_file",
        "send_file",
        "stop_sending",
        "strips",
        "edit_strips",
        "save_strip",
        "check_strips",
        "load_strips",
        "recognize_strips",
        "export_strips",
        "import_strips",
        "take_import",
    ];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    if let Err(error) =
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
    {
        println!("cargo::error={error:#}");
    }
}
