//! 存储根目录: where a normal installation keeps each kind of file on Windows, Linux and macOS,
//! and where the portable program keeps it.

use std::path::{Path, PathBuf};

use lizzie_core::settings::Storage;
use lizzie_core::storage::{portable, Platform, StorageRoots, SystemDirs};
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
        storage.data_dir.join(lizzie_core::storage::arrangement::JOURNAL),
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
    for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        for path in config_files(&storage) {
            assert!(
                Storage::in_config_root(&entry(&path, &roots.config), platform),
                "{}",
                path.display()
            );
        }
        for path in local_files(&storage) {
            assert!(
                !Storage::in_config_root(&entry(&path, &roots.local_data), platform),
                "{}",
                path.display()
            );
        }
        // A normal installation keeps its credential storage with the configuration.
        if roots.credentials.starts_with(&roots.config) {
            assert!(Storage::in_config_root(&entry(&roots.credentials, &roots.config), platform));
        }
        assert!(Storage::in_config_root("hidden-themes.json", platform));
        assert!(Storage::in_config_root("config.json.unreadable-backup.1", platform));
        assert!(Storage::in_config_root("persist.json.unreadable-backup", platform));
    }
}

/// Windows and macOS name files without regard to case, Linux exactly: an entry of the
/// configuration root named in another case is configuration on the first two only, and no other
/// name becomes configuration on any of them.
#[test]
fn configuration_names_compare_as_the_system_compares_file_names() {
    let variants = ["Themes", "SOUNDS", "Config.Json", "PERSIST.JSON.unreadable-backup", "Secure-Credentials", "SSH-Known-Hosts.json"];
    for platform in [Platform::Windows, Platform::MacOs] {
        for name in variants {
            assert!(Storage::in_config_root(name, platform), "{platform:?} {name}");
        }
        assert!(platform.same_name("Secure-Credentials", "secure-credentials"));
    }
    for name in variants {
        assert!(!Storage::in_config_root(name, Platform::Linux), "{name}");
    }
    assert!(!Platform::Linux.same_name("Secure-Credentials", "secure-credentials"));
    for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        for name in ["Theme", "themes2", "config.jsonx", "config.json-old", "logs", "Logs", "resources", "save", ""] {
            assert!(!Storage::in_config_root(name, platform), "{platform:?} {name}");
        }
        assert!(!platform.same_name("themes", "themes "));
    }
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
    assert_eq!(roots.credentials, roaming.join("secure-credentials"));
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

/// A program folder with the portable marker.
fn portable_folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(portable::MARKER), b"").unwrap();
    folder
}

#[test]
fn the_portable_marker_puts_everything_in_user_data_but_the_credentials() {
    let (roaming, local) = (r"C:\Users\u\AppData\Roaming", r"C:\Users\u\AppData\Local");
    let windows = system(roaming, local, local);
    let folder = portable_folder();
    let roots = StorageRoots::resolve(Platform::Windows, ID, &windows, Some(folder.path()));
    let user_data = folder.path().join("user-data");
    assert_eq!(roots.config, user_data);
    assert_eq!(roots.local_data, user_data);
    assert_eq!(roots.resources, user_data.join("resources"));
    assert_eq!(roots.update_cache, user_data.join("updates"));
    assert_eq!(roots.webview_data, Some(user_data.clone()));
    // DPAPI entries belong to this computer and user: they stay in the system folder.
    assert_eq!(roots.credentials, Path::new(roaming).join(ID).join("secure-credentials"));
    assert_eq!(
        roots.credentials,
        StorageRoots::installed(Platform::Windows, ID, &windows).credentials
    );
    // Nothing to move from version 0.1.0.
    assert_eq!(roots.previous, None);
    let storage = roots.storage();
    assert_eq!(storage.config_file, user_data.join("config.json"));
    assert_eq!(storage.persist_file, user_data.join("persist.json"));
    assert_eq!(storage.logs_dir, user_data.join("logs"));
    assert_eq!(storage.save_dir, user_data.join("save"));
    assert_eq!(storage.ssh_known_hosts_file(), user_data.join("ssh-known-hosts.json"));
    assert_eq!(appearance::themes_dir(&storage), user_data.join("themes"));
    assert_owned(&roots);

    // Linux and macOS: the same folder; WKWebView keeps its own data on macOS.
    let linux = system("/home/u/.config", "/home/u/.local/share", "/home/u/.cache");
    let roots = StorageRoots::resolve(Platform::Linux, ID, &linux, Some(folder.path()));
    assert_eq!((roots.config.clone(), roots.local_data.clone()), (user_data.clone(), user_data.clone()));
    assert_eq!(roots.webview_data, Some(user_data.clone()));
    let support = "/Users/u/Library/Application Support";
    let mac = system(support, support, "/Users/u/Library/Caches");
    let roots = StorageRoots::resolve(Platform::MacOs, ID, &mac, Some(folder.path()));
    assert_eq!(roots.config, user_data);
    assert_eq!(roots.webview_data, None);
}

#[test]
fn without_the_marker_the_roots_are_those_of_an_installation() {
    let (roaming, local) = (r"C:\Users\u\AppData\Roaming", r"C:\Users\u\AppData\Local");
    let system = system(roaming, local, local);
    let installed = StorageRoots::installed(Platform::Windows, ID, &system);
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(StorageRoots::resolve(Platform::Windows, ID, &system, Some(folder.path())), installed);
    assert_eq!(StorageRoots::resolve(Platform::Windows, ID, &system, None), installed);
    // Java's portable marker does not make this program portable.
    std::fs::write(folder.path().join(".lizzie-portable"), b"").unwrap();
    assert_eq!(StorageRoots::resolve(Platform::Windows, ID, &system, Some(folder.path())), installed);
    // A folder of that name is not the marker either.
    std::fs::create_dir(folder.path().join(portable::MARKER)).unwrap();
    assert_eq!(StorageRoots::resolve(Platform::Windows, ID, &system, Some(folder.path())), installed);
}
