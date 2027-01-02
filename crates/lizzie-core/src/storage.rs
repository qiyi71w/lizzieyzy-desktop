//! 存储根目录: the one place that says where this program keeps its files.
//!
//! [`StorageRoots`] gives the configuration root (the settings and what belongs with them, see
//! [`Storage::in_config_root`]), the local data root (everything else: logs, saves, the resources
//! directory, …), the resources directory (引擎与棋谱文件夹, its content in [`folder`]), the update
//! download cache, the WebView data directory,
//! the credential storage's own folder and the trusted SSH host keys that protect those
//! credentials. [`Storage`] places each kind of file in them. A normal
//! installation takes the roots from the user's system folders ([`StorageRoots::installed`]); a
//! program folder with the portable marker keeps its configuration root, local data root,
//! resources directory, update cache and WebView data in its `user-data/` folder
//! ([`StorageRoots::resolve`], [`portable`]), while the credential storage and the trusted SSH host
//! keys stay in the installed program's configuration folder. The roots are plain values, so a
//! caller can also give its own.

pub mod arrangement;
pub mod disk;
pub mod folder;
pub mod games;
pub mod location;
pub mod migration;
pub mod moving;
pub mod place;
pub mod portable;
pub mod process_lock;
pub mod uninstall;

use std::path::{Path, PathBuf};

use crate::engine::ssh::KnownHosts;
use crate::settings::Storage;
use location::FolderPlace;

/// The desktop system the roots are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

impl Platform {
    /// The system this program was built for.
    pub const fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }

    /// Whether `a` and `b` name the same entry of a folder on this system. Windows and macOS
    /// compare file names without regard to case (letter by letter, each as its simple uppercase,
    /// as NTFS and APFS do); Linux compares them exactly. The question whether an entry is one of
    /// the program's own names goes by this rule ([`Storage::in_config_root`]).
    pub fn same_name(self, a: &str, b: &str) -> bool {
        match self {
            Platform::Linux => a == b,
            Platform::Windows | Platform::MacOs => a.chars().map(upper).eq(b.chars().map(upper)),
        }
    }

    /// Whether the file name `name` begins with `prefix`, by the rule of [`Platform::same_name`].
    pub fn name_starts_with(self, name: &str, prefix: &str) -> bool {
        match self {
            Platform::Linux => name.starts_with(prefix),
            Platform::Windows | Platform::MacOs => {
                let mut name = name.chars().map(upper);
                prefix.chars().map(upper).all(|c| name.next() == Some(c))
            }
        }
    }
}

/// `c` as the file systems that ignore case compare it: its uppercase when that is one letter.
fn upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// The user's folders as the system names them, without the application identifier: the folders
/// Tauri's `app_config_dir`, `app_local_data_dir` and `app_cache_dir` add the identifier to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemDirs {
    /// Windows `%APPDATA%` (Roaming), macOS `~/Library/Application Support`, Linux
    /// `$XDG_CONFIG_HOME` (`~/.config`).
    pub config: PathBuf,
    /// Windows `%LOCALAPPDATA%`, macOS `~/Library/Application Support`, Linux `$XDG_DATA_HOME`
    /// (`~/.local/share`).
    pub local_data: PathBuf,
    /// Windows `%LOCALAPPDATA%`, macOS `~/Library/Caches`, Linux `$XDG_CACHE_HOME`
    /// (`~/.cache`).
    pub cache: PathBuf,
}

/// Where this program keeps its files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageRoots {
    /// 配置根: on Windows it roams with the user's profile.
    pub config: PathBuf,
    /// 本机数据根: large and machine-specific files stay on this computer.
    pub local_data: PathBuf,
    /// 引擎与棋谱文件夹: engines, weights, models and automatically saved games ([`folder`]). The
    /// default one until [`StorageRoots::with_location`] gives the one in use.
    pub resources: PathBuf,
    /// How that folder's location is decided.
    pub place: FolderPlace,
    /// Where a downloaded program update waits until it is installed.
    pub update_cache: PathBuf,
    /// The web views' own data (WebView2, WebKitGTK); `None` leaves it to the system web view
    /// (WKWebView on macOS keeps it per application by itself).
    pub webview_data: Option<PathBuf>,
    /// The credential storage's own files (Windows DPAPI entries; macOS and Linux keep the
    /// secrets in the keychain and the Secret Service). Always in the identity's system
    /// configuration folder: DPAPI entries can only be read on the computer and by the user that
    /// wrote them, so they never move with a portable folder.
    pub credentials: PathBuf,
    /// The SSH host keys the user trusted (`ssh-known-hosts.json`). They guard the passwords in
    /// the credential storage, so they are kept with it: in the identity's system configuration
    /// folder, the installed program's file, which the portable program uses too.
    pub known_hosts: PathBuf,
    /// The folder of version 0.1.0, which kept everything in the configuration root, whose local
    /// data [`migration`] moves to the local data root: a normal installation on Windows only.
    pub previous: Option<PathBuf>,
}

impl StorageRoots {
    /// The roots of the program in `program_folder` (`None` when it is unknown): with the portable
    /// marker there ([`portable::MARKER`]), the program folder's `user-data/`
    /// ([`StorageRoots::portable`]); otherwise a normal installation ([`StorageRoots::installed`]).
    pub fn resolve(platform: Platform, identifier: &str, system: &SystemDirs, program_folder: Option<&Path>) -> StorageRoots {
        match program_folder.filter(|folder| portable::is_marked(folder)) {
            Some(folder) => StorageRoots::portable(platform, identifier, system, folder),
            None => StorageRoots::installed(platform, identifier, system),
        }
    }

    /// A normal installation of the application `identifier`: the configuration root is Tauri's
    /// application configuration folder and the local data root its local application data
    /// folder; the update cache stays in the application cache folder and the WebView data where
    /// Tauri puts it by default. On Linux and macOS these are where earlier versions kept the same
    /// files; on Windows the local data root moved from Roaming to Local.
    pub fn installed(platform: Platform, identifier: &str, system: &SystemDirs) -> StorageRoots {
        let config = system.config.join(identifier);
        let local_data = system.local_data.join(identifier);
        StorageRoots {
            resources: Storage::in_dirs(&config, &local_data).resources_dir,
            place: FolderPlace::Default,
            update_cache: system.cache.join(identifier).join("updates"),
            webview_data: (platform != Platform::MacOs).then(|| local_data.clone()),
            credentials: config.join("secure-credentials"),
            known_hosts: Storage::in_dirs(&config, &local_data).ssh_known_hosts_file(),
            previous: (platform == Platform::Windows).then(|| config.clone()),
            config,
            local_data,
        }
    }

    /// The portable program in `program_folder`: the configuration root and the local data root
    /// are both its `user-data/` folder ([`portable::USER_DATA`]), which also holds the update
    /// cache and the WebView data. The credentials and the trusted SSH host keys stay where the
    /// installed program of `identifier` keeps them, and there is no version 0.1.0 folder to move.
    pub fn portable(platform: Platform, identifier: &str, system: &SystemDirs, program_folder: &Path) -> StorageRoots {
        let user_data = program_folder.join(portable::USER_DATA);
        let installed = StorageRoots::installed(platform, identifier, system);
        StorageRoots {
            resources: Storage::in_dirs(&user_data, &user_data).resources_dir,
            place: FolderPlace::Portable,
            update_cache: user_data.join("updates"),
            webview_data: (platform != Platform::MacOs).then(|| user_data.clone()),
            credentials: installed.credentials,
            known_hosts: installed.known_hosts,
            previous: None,
            config: user_data.clone(),
            local_data: user_data,
        }
    }

    /// The default 引擎与棋谱文件夹, wherever the one in use is.
    pub fn default_resources(&self) -> PathBuf {
        self.storage().default_resources()
    }

    /// These roots with the 引擎与棋谱文件夹 at `location` ([`location::locate`]).
    pub fn with_location(self, location: &location::Location) -> StorageRoots {
        StorageRoots {
            resources: location.folder.clone(),
            place: location.place,
            ..self
        }
    }

    /// The program's files in these roots.
    pub fn storage(&self) -> Storage {
        Storage {
            resources_dir: self.resources.clone(),
            folder_place: self.place,
            ..Storage::in_dirs(&self.config, &self.local_data)
        }
    }

    /// The trusted SSH host keys ([`StorageRoots::known_hosts`]). The keys that earlier versions
    /// trusted in this configuration root's own `ssh-known-hosts.json` (a portable `user-data/`
    /// one) are taken in first ([`KnownHosts::take_in`]); the error says why that file stays as
    /// it is.
    pub fn trusted_host_keys(&self) -> (KnownHosts, std::io::Result<()>) {
        let hosts = KnownHosts::new(self.known_hosts.clone());
        let earlier = self.storage().ssh_known_hosts_file();
        let taken = if earlier == self.known_hosts { Ok(()) } else { hosts.take_in(&earlier) };
        (hosts, taken)
    }
}

/// Whether `a` and `b` name one folder, under the same name or two (a link, a junction, a drive
/// mapped twice): compared by what they are on disk, not by their names. A folder that does not
/// exist is no other one; another failure to look one up is returned.
pub(crate) fn same_folder(a: &Path, b: &Path) -> std::io::Result<bool> {
    match same_file::is_same_file(a, b) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        result => result,
    }
}

/// The file in `folder` that a setting `value` means when the value names a copy the program
/// keeps by its content (`<sha256>.<extension>`, as with the custom pictures and stone sounds) in a
/// folder of the same name elsewhere: the configuration root moved with a portable folder, or the
/// settings were copied from the installed program. `None` when the value names another kind of
/// file, already names the one in `folder`, or `folder` does not have it: the value stays as it is.
pub(crate) fn moved_copy(folder: &Path, value: &str) -> Option<String> {
    let path = Path::new(value);
    let name = path.file_name()?;
    let (stem, _) = name.to_str()?.split_once('.')?;
    let content_named = stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !path.is_absolute() || !content_named || path.parent()?.file_name() != folder.file_name() {
        return None;
    }
    let ours = folder.join(name);
    (ours != path && ours.is_file()).then(|| ours.to_string_lossy().into_owned())
}
