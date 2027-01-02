//! Failures before the main window exists. Tauri creates the configured window before `setup`
//! runs, so without this a missing system web view (the WebView2 Runtime on Windows) would end a
//! windowless release build with no message and no log line.

use crate::logging::record_crash;
use lizzie_core::diagnostics::journal::Crash;
use std::path::{Path, PathBuf};

use lizzie_core::storage::place::Surroundings;
use lizzie_core::storage::portable::ExistingData;
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};

pub enum Failure {
    /// The Microsoft Edge WebView2 Runtime cannot be found.
    #[cfg(windows)]
    MissingWebView(String),
    /// The system gives no location for the configuration root: Windows does not name Roaming
    /// while it is redirected to a network location that cannot be reached. With the location
    /// the configuration root would have there, when the system names it without checking it.
    #[cfg_attr(not(windows), allow(dead_code))]
    ConfigFolderUnavailable(Option<PathBuf>),
    /// Any other error while creating the application or its window.
    Other(String),
}

/// The storage roots of the running identity ([`StorageRoots::resolve`]): the program folder's
/// `user-data/` when the portable marker is next to this program, otherwise the user's folders
/// Tauri's path API also uses; resolved before the application exists, for the crash log. With
/// them, when this is a portable program's first start, the installed program's data it may copy
/// ([`ExistingData::find`]); when the portable folder cannot be prepared for that question, the
/// failure is reported and the program ends. On Windows, when the system names no Roaming folder,
/// the configuration folder cannot be reached: that is reported and the program ends, without a
/// crash log, whose location is not known yet. `None` when the system names no other such folder.
///
/// The last part are the folders the 引擎与棋谱文件夹 cannot be put in.
pub fn storage_roots(identifier: &str) -> Option<(StorageRoots, Option<ExistingData>, Surroundings)> {
    let local_data = dirs::data_local_dir()?;
    let config = match dirs::config_dir() {
        Some(config) => config,
        #[cfg(windows)]
        None => {
            report(
                None,
                &Failure::ConfigFolderUnavailable(roaming_unverified().map(|roaming| roaming.join(identifier))),
            );
            std::process::exit(1);
        }
        #[cfg(not(windows))]
        None => return None,
    };
    let system = SystemDirs {
        config,
        cache: dirs::cache_dir().unwrap_or_else(|| local_data.clone()),
        local_data,
    };
    let platform = Platform::current();
    let program = std::env::current_exe().ok();
    let program = program.as_deref().and_then(Path::parent);
    let roots = StorageRoots::resolve(platform, identifier, &system, program);
    let installed = StorageRoots::installed(platform, identifier, &system);
    let around = Surroundings {
        // On macOS the program is the whole bundle.
        program: program.map(|dir| {
            dir.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).unwrap_or(dir).to_path_buf()
        }),
        system: vec![system.config, system.local_data, system.cache],
    };
    match ExistingData::find(&roots, &installed, platform) {
        Ok(existing) => Some((roots, existing, around)),
        Err(e) => {
            report(None, &Failure::Other(format!("{} ({e})", roots.config.display())));
            std::process::exit(1);
        }
    }
}

/// The storage roots for the uninstaller's commands ([`crate::uninstall`]): as [`storage_roots`]
/// has them, but nothing is asked, reported or made. A Roaming folder that cannot be reached is
/// named all the same, so that what is in it is told as not deleted.
pub fn uninstall_roots(identifier: &str) -> Option<StorageRoots> {
    let local_data = dirs::data_local_dir()?;
    let config = dirs::config_dir();
    #[cfg(windows)]
    let config = config.or_else(roaming_unverified);
    let system = SystemDirs {
        config: config?,
        cache: dirs::cache_dir().unwrap_or_else(|| local_data.clone()),
        local_data,
    };
    let program = std::env::current_exe().ok();
    Some(StorageRoots::resolve(Platform::current(), identifier, &system, program.as_deref().and_then(Path::parent)))
}

/// Where Windows has Roaming, without checking that the folder can be reached
/// (`KF_FLAG_DONT_VERIFY`; `dirs` checks, and names nothing while the folder is unreachable).
#[cfg(windows)]
fn roaming_unverified() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_RoamingAppData, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};
    // SAFETY: the returned string is read once, then freed as the function requires.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DONT_VERIFY, None).ok()?;
        let folder = PathBuf::from(std::ffi::OsString::from_wide(path.as_wide()));
        CoTaskMemFree(Some(path.0 as *const _));
        Some(folder)
    }
}

/// Only the local Windows dialog receives details needed to fix a startup failure.
pub fn report(logs: Option<&Path>, failure: &Failure) {
    let kind = match failure {
        #[cfg(windows)]
        Failure::MissingWebView(_) => Crash::MissingRuntime,
        Failure::ConfigFolderUnavailable(_) => Crash::ConfigUnavailable,
        Failure::Other(_detail) => Crash::Startup,
    };
    let crash = logs.and_then(|logs| record_crash(logs, kind).ok());
    eprintln!("LizzieYzy Next: {kind:?}");
    #[cfg(not(windows))]
    let _ = crash;
    #[cfg(windows)]
    let text = message(failure, crash.as_deref(), chinese());
    #[cfg(windows)]
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("LizzieYzy Next")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[cfg(windows)]
fn chinese() -> bool {
    sys_locale::get_locale().is_some_and(|l| l.starts_with("zh"))
}

#[cfg(any(windows, test))]
fn message(failure: &Failure, crash: Option<&Path>, chinese: bool) -> String {
    let mut text = match (failure, chinese) {
        #[cfg(windows)]
        (Failure::MissingWebView(e), true) => format!(
            "LizzieYzy Next 无法启动：找不到 Microsoft Edge WebView2 Runtime（{e}）。\n\n\
             请从 Microsoft 官网 https://developer.microsoft.com/microsoft-edge/webview2/ \
             下载安装“常青版（Evergreen）”运行时后再启动。安装版安装程序会自动安装它。"
        ),
        #[cfg(windows)]
        (Failure::MissingWebView(e), false) => format!(
            "LizzieYzy Next cannot start: the Microsoft Edge WebView2 Runtime was not found ({e}).\n\n\
             Install the Evergreen runtime from https://developer.microsoft.com/microsoft-edge/webview2/ \
             and start the program again. The installer version installs it automatically."
        ),
        (Failure::ConfigFolderUnavailable(Some(folder)), true) => format!(
            "LizzieYzy Next 无法启动：无法访问配置文件夹（{}）。\n\n\
             请恢复网络连接或 AppData 文件夹的位置后重新启动。",
            folder.display()
        ),
        (Failure::ConfigFolderUnavailable(Some(folder)), false) => format!(
            "LizzieYzy Next cannot start: the configuration folder cannot be accessed ({}).\n\n\
             Reconnect to the network or restore the location of the AppData folder, and start the program again.",
            folder.display()
        ),
        (Failure::ConfigFolderUnavailable(None), true) => {
            "LizzieYzy Next 无法启动：无法访问配置文件夹，系统给不出它的位置。\n\n\
             请恢复网络连接或 AppData 文件夹的位置后重新启动。"
                .to_owned()
        }
        (Failure::ConfigFolderUnavailable(None), false) => {
            "LizzieYzy Next cannot start: the configuration folder cannot be accessed, \
             and the system does not give its location.\n\n\
             Reconnect to the network or restore the location of the AppData folder, and start the program again."
                .to_owned()
        }
        (Failure::Other(e), true) => format!("LizzieYzy Next 无法启动：{e}"),
        (Failure::Other(e), false) => format!("LizzieYzy Next cannot start: {e}"),
    };
    if let Some(path) = crash {
        text.push_str(&if chinese {
            format!("\n\n错误类别已记录在：{}", path.display())
        } else {
            format!("\n\nError category recorded in: {}", path.display())
        });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreachable_configuration_folder_is_reported_with_its_location_in_both_languages() {
        let folder = PathBuf::from(r"\\files\profiles$\user\AppData\Roaming\cn.lizzieyzy.desktop");
        let failure = Failure::ConfigFolderUnavailable(Some(folder.clone()));
        for chinese in [true, false] {
            let text = message(&failure, None, chinese);
            let start = message(&Failure::Other(String::new()), None, chinese);
            assert!(text.starts_with(&start), "{text}");
            assert!(text.contains(&folder.display().to_string()), "{text}");
        }
        assert_ne!(message(&failure, None, true), message(&failure, None, false));
    }

    #[test]
    fn unreachable_configuration_folder_without_location_names_no_empty_location() {
        let failure = Failure::ConfigFolderUnavailable(None);
        for chinese in [true, false] {
            let text = message(&failure, None, chinese);
            assert!(
                text.starts_with(&message(&Failure::Other(String::new()), None, chinese)),
                "{text}"
            );
            assert!(!text.contains("()") && !text.contains("（）"), "{text}");
        }
        assert_ne!(message(&failure, None, true), message(&failure, None, false));
    }
}
