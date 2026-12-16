fn main() {
    // The 弈客 page's only bridge command (`plugin:yike-page|report`); granted to the remote
    // 弈客 page by capabilities/yike-page.json. No app manifest: app commands stay local-only.
    let attributes = tauri_build::Attributes::new()
        .plugin("yike-page", tauri_build::InlinedPlugin::new().commands(&["report"]))
        .windows_attributes(windows_attributes());
    if let Err(error) = tauri_build::try_build(attributes) {
        println!("{error:#}");
        std::process::exit(1);
    }
}

/// With MSVC the Windows application manifest, tauri-build's own (Common Controls 6, which the
/// native dialogs need), is embedded by the linker into every target it links, the test binaries
/// too: tauri-build's resource reaches the program alone, and Windows cannot load a test binary
/// without it (STATUS_ENTRYPOINT_NOT_FOUND). `/MANIFESTUAC:NO` keeps the linker from adding
/// anything of its own.
fn windows_attributes() -> tauri_build::WindowsAttributes {
    let var = |name| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" {
        return tauri_build::WindowsAttributes::new();
    }
    let manifest = std::path::Path::new(&var("OUT_DIR")).join("app.manifest");
    std::fs::write(&manifest, APP_MANIFEST).expect("writing the application manifest");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    println!("cargo:rustc-link-arg=/MANIFESTUAC:NO");
    tauri_build::WindowsAttributes::new_without_app_manifest()
}

/// tauri-build's default (`WindowsAttributes::new`).
const APP_MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity
        type="win32"
        name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0"
        processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df"
        language="*"
      />
    </dependentAssembly>
  </dependency>
</assembly>
"#;
