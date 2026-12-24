fn main() {
    // Listing the commands here means each one must be granted in capabilities/.
    let commands = &["discover", "connect", "connect_demo", "disconnect", "set_param"];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    if let Err(error) =
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
    {
        println!("cargo::error={error:#}");
    }
}
