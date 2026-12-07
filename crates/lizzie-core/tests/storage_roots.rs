//! 存储根目录: where a normal installation keeps each kind of file on Windows, Linux and macOS.

use std::path::{Path, PathBuf};

use lizzie_core::settings::Storage;
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};
use lizzie_core::{appearance, stone_sound};

const ID: &str = "cn.lizzieyzy.desktop";

fn system(config: &str, local_data: &str, cache: &str) -> SystemDirs {
    SystemDirs {
        config: config.into(),
        local_data: local_data.into(),
        cache: cache.into(),
    }
}

/// The files of the configuration root, as their owners name them.
fn config_files(storage: &Storage) -> Vec<PathBuf> {
    vec![
        storage.config_file.clone(),
        storage.persist_file.clone(),
        storage.opening_libraries_file(),
        storage.credentials_dir(),
        storage.ssh_known_hosts_file(),
        appearance::themes_dir(storage),
        stone_sound::sounds_dir(storage),
    ]
}

/// The files of the local data root.
fn local_files(storage: &Storage) -> Vec<PathBuf> {
    vec![
        storage.logs_dir.clone(),
        storage.resources_dir.clone(),
        storage.save_dir.clone(),
        storage.readboard_java_dir.clone(),
        storage.data_dir.join("chatgpt"),
        storage.data_dir.join("MyGames"),
    ]
}

/// Every file lies in the root it belongs to, and the configuration root's inventory, which
/// decides what the `0.1.0` move leaves in place, names exactly the configuration files.
fn assert_owned(roots: &StorageRoots) {
    let storage = roots.storage();
    assert_eq!(storage.config_dir, roots.config);
    assert_eq!(storage.data_dir, roots.local_data);
    assert_eq!(storage.resources_dir, roots.resources);
    let entry = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    };
    for path in config_files(&storage) {
        assert!(
            Storage::in_config_root(&entry(&path, &roots.config)),
            "{}",
            path.display()
        );
    }
    for path in local_files(&storage) {
        assert!(
            !Storage::in_config_root(&entry(&path, &roots.local_data)),
            "{}",
            path.display()
        );
    }
    assert!(Storage::in_config_root("hidden-themes.json"));
    assert!(Storage::in_config_root("config.json.unreadable-backup.1"));
    assert!(Storage::in_config_root("persist.json.unreadable-backup"));
}

#[test]
fn windows_keeps_settings_in_roaming_and_local_data_in_local() {
    let (roaming, local) = (r"C:\Users\u\AppData\Roaming", r"C:\Users\u\AppData\Local");
    let roots = StorageRoots::installed(Platform::Windows, ID, &system(roaming, local, local));
    let (roaming, local) = (Path::new(roaming).join(ID), Path::new(local).join(ID));
    assert_eq!(roots.config, roaming);
    assert_eq!(roots.local_data, local);
    assert_eq!(roots.resources, local.join("resources"));
    // As before: Tauri's application cache folder and WebView2's default data folder.
    assert_eq!(roots.update_cache, local.join("updates"));
    assert_eq!(roots.webview_data, Some(local.clone()));
    // 0.1.0 kept everything in Roaming.
    assert_eq!(roots.previous, Some(roaming.clone()));
    let storage = roots.storage();
    assert_eq!(storage.config_file, roaming.join("config.json"));
    assert_eq!(storage.credentials_dir(), roaming.join("secure-credentials"));
    assert_eq!(storage.logs_dir, local.join("logs"));
    assert_eq!(storage.save_dir, local.join("save"));
    assert_owned(&roots);
}

#[test]
fn linux_locations_are_unchanged() {
    let roots = StorageRoots::installed(
        Platform::Linux,
        ID,
        &system("/home/u/.config", "/home/u/.local/share", "/home/u/.cache"),
    );
    // Before: settings in Tauri's configuration folder, everything else in its data folder
    // (`$XDG_DATA_HOME`, the same folder as the local data folder on Linux).
    let before = Storage::in_dirs(
        &Path::new("/home/u/.config").join(ID),
        &Path::new("/home/u/.local/share").join(ID),
    );
    let storage = roots.storage();
    assert_eq!(storage.config_file, before.config_file);
    assert_eq!(storage.persist_file, before.persist_file);
    assert_eq!(storage.logs_dir, before.logs_dir);
    assert_eq!(storage.resources_dir, before.resources_dir);
    assert_eq!(storage.save_dir, before.save_dir);
    assert_eq!(storage.readboard_java_dir, before.readboard_java_dir);
    assert_eq!(roots.update_cache, Path::new("/home/u/.cache").join(ID).join("updates"));
    assert_eq!(roots.webview_data, Some(Path::new("/home/u/.local/share").join(ID)));
    assert_eq!(roots.previous, None);
    assert_owned(&roots);
}

#[test]
fn macos_locations_are_unchanged() {
    let support = "/Users/u/Library/Application Support";
    let roots = StorageRoots::installed(
        Platform::MacOs,
        ID,
        &system(support, support, "/Users/u/Library/Caches"),
    );
    let before = Storage::in_dirs(&Path::new(support).join(ID), &Path::new(support).join(ID));
    let storage = roots.storage();
    assert_eq!(storage.config_file, before.config_file);
    assert_eq!(storage.persist_file, before.persist_file);
    assert_eq!(storage.logs_dir, before.logs_dir);
    assert_eq!(storage.resources_dir, before.resources_dir);
    assert_eq!(storage.save_dir, before.save_dir);
    assert_eq!(
        roots.update_cache,
        Path::new("/Users/u/Library/Caches").join(ID).join("updates")
    );
    // WKWebView keeps its data per application by itself.
    assert_eq!(roots.webview_data, None);
    assert_eq!(roots.previous, None);
    assert_owned(&roots);
}
