//! Java cloud credentials for an explicit import. On Windows the preview probes Java's credential
//! folders read-only to offer only what exists, dropping every value it reads; a secret is copied
//! only for a kind the user chose. Elsewhere the system keychain stays unread until that choice.
//! Java's stores are never written.
use std::path::PathBuf;
use std::sync::Arc;
use lizzie_core::api::{ApiError, ErrorKind, ImportReason, ImportReportView, ImportStatus};
use lizzie_core::cloud::CloudSettings;
use lizzie_core::java_import::{self, Candidate, CloudImportCredentials, JavaSource, WindowsCredentialEnv};
use tauri::{AppHandle, Manager};
use crate::cloud::{Adapter, CloudImportSettlement, CloudImportStage};
use crate::secrets::Store;

/// Java's 智子 credential folders for `source`, in Java's order. On Windows they are files in
/// folders ([`java_import::windows_cloud_credential_dirs`]); elsewhere the system keychain, which
/// the folder does not address.
fn credential_dirs(source: &JavaSource) -> Vec<PathBuf> {
    if cfg!(windows) {
        let var = |k: &str| std::env::var_os(k).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
        java_import::windows_cloud_credential_dirs(source, &WindowsCredentialEnv {
            app_data: var("APPDATA"), home: var("USERPROFILE"), public: var("PUBLIC"), program_data: var("PROGRAMDATA"),
        })
    } else {
        vec![source.config_dir.join("secure-credentials")]
    }
}

/// The one lookup preview and import share: Java's credential store in `dirs`, then the legacy
/// value in Java's `config.txt` (`RemoteComputeConfig.loadSecret`). Nothing is written.
fn lookup(store: &Store, dirs: &[PathBuf], source: &JavaSource, identifier: &str, password: bool) -> Option<String> {
    store.read_java_cloud_secret(dirs, identifier, password)
        .or_else(|| java_import::read_java_cloud_secret(&source.config_dir, password))
}

/// The preview's half of [`lookup`], a read-only probe on Windows: withdraws the token or
/// password the import could not find, and notes whether the program folder could still find
/// it. The value found is dropped at once and never enters the preview.
fn discover(store: &Store, dirs: &[PathBuf], candidate: &mut Candidate) {
    let Some(offered) = candidate.cloud_credentials.clone() else { return };
    for (password, offered_kind) in [(false, offered.token), (true, offered.password)] {
        if offered_kind && lookup(store, dirs, &candidate.source, &offered.identifier, password).is_none() {
            candidate.set_cloud_credential_unavailable(password);
        }
    }
    candidate.note_windows_credential_folders();
}

/// Windows preview: offers only the 智子 credentials the import's [`lookup`] finds. Other systems
/// keep their keychain unread until the user chooses the copy.
pub fn discover_java_credentials(app: &AppHandle, candidate: &mut Candidate) {
    if cfg!(windows) {
        let dirs = credential_dirs(&candidate.source);
        discover(app.state::<Arc<Adapter>>().store(), &dirs, candidate);
    }
}

pub struct Staged {
    pub stage: CloudImportStage,
    token_requested: bool,
    password_requested: bool,
    token_found: bool,
    password_found: bool,
}

impl Staged {
    pub fn authenticated(&self) -> bool { self.token_found }
}

/// Reads the chosen kinds through [`lookup`] and stages them into this program's store.
pub fn stage(adapter: &Adapter, plan: Option<(JavaSource, CloudSettings, CloudImportCredentials)>,
    token: bool, password: bool) -> Result<Option<Staged>, ApiError> {
    let Some((source, settings, offered)) = plan else { return Ok(None) };
    let dirs = credential_dirs(&source);
    stage_from(adapter, &dirs, source, settings, offered, token, password)
}

fn stage_from(adapter: &Adapter, dirs: &[PathBuf], source: JavaSource, mut settings: CloudSettings,
    offered: CloudImportCredentials, token: bool, password: bool) -> Result<Option<Staged>, ApiError> {
    let read = |password| lookup(adapter.store(), dirs, &source, &offered.identifier, password);
    let token_requested = token && offered.token;
    let password_requested = password && offered.password;
    let token = token_requested.then(|| read(false)).flatten();
    let password = password_requested.then(|| read(true)).flatten();
    let token_found = token.is_some();
    let password_found = password.is_some();
    settings.remember_token = token_found;
    settings.remember_password = password_found;
    let stage = adapter.stage_import(&settings, token, password)
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
    Ok(Some(Staged { stage, token_requested, password_requested, token_found, password_found }))
}

pub fn settle(adapter: &Adapter, staged: Staged, keep: bool, report: Option<&mut ImportReportView>) -> Result<(), ApiError> {
    let CloudImportSettlement { reply, rollback_failed } = adapter.settle_import(staged.stage, keep);
    if let Some(report) = report.filter(|_| keep) {
        for (key, requested, found, stored) in [
            ("credential:cloud-token", staged.token_requested, staged.token_found, reply.state.token_stored_securely),
            ("credential:cloud-password", staged.password_requested, staged.password_found, reply.state.password_stored_securely),
        ] {
            if !requested { continue; }
            if let Some(item) = report.items.iter_mut().find(|i| i.key == key) {
                item.status = if found { ImportStatus::Imported } else { ImportStatus::Incompatible };
                item.reason = if !found { Some(ImportReason::Unreadable) } else if !stored { Some(ImportReason::SessionOnly) } else { None };
                item.detail = Some(if !found { "credential unavailable" } else if stored { "system credential store" } else { "session only; credential store unavailable" }.into());
            }
        }
    }
    if rollback_failed {
        return Err(ApiError::new(ErrorKind::Io, "Cloud credential rollback could not confirm every native-store value."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lizzie_core::engine::ssh::KnownHosts;
    use serde_json::json;
    use std::path::Path;

    const ACCOUNT: &str = "User@Example.invalid";

    /// An isolated Java work directory that remembered both 智子 credentials, and an isolated
    /// `APPDATA` and user folder.
    struct Java {
        temp: tempfile::TempDir,
        source: JavaSource,
        env: WindowsCredentialEnv,
    }
    impl Java {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let work = temp.path().join("java");
            std::fs::create_dir_all(&work).unwrap();
            std::fs::write(work.join("config.txt"), json!({ "leelaz": { "remote-compute": {
                "provider": "zhizi", "zhizi-identifier": ACCOUNT,
                "remember-zhizi-token": true, "remember-zhizi-password": true,
            } } }).to_string()).unwrap();
            let env = WindowsCredentialEnv {
                app_data: temp.path().join("Roaming").to_string_lossy().into_owned(),
                home: temp.path().join("home").to_string_lossy().into_owned(),
                ..Default::default()
            };
            Java { source: JavaSource::new(&work, None), env, temp }
        }
        fn system(&self) -> PathBuf {
            self.temp.path().join("Roaming").join("LizzieYzy Next").join("secure-credentials")
        }
        fn legacy(&self) -> PathBuf {
            self.source.config_dir.join("secure-credentials")
        }
        /// The preview's offers, then the import of every offered kind through the production
        /// `stage` and `settle`: what reaches this program's store and the import report.
        fn preview_and_import(&self) -> ((bool, bool), (Option<String>, Option<String>)) {
            let product = self.temp.path().join("product-store");
            let known_hosts = Arc::new(KnownHosts::new(self.temp.path().join("known-hosts.json")));
            let adapter = Adapter::new(Store::files("cn.lizzieyzy.desktop", &product), known_hosts);
            let dirs = java_import::windows_cloud_credential_dirs(&self.source, &self.env);
            let mut candidate = java_import::read(&self.source).unwrap();
            discover(adapter.store(), &dirs, &mut candidate);
            let offered = candidate.cloud_credentials.clone().unwrap();
            for (key, kind) in [("credential:cloud-token", offered.token), ("credential:cloud-password", offered.password)] {
                assert_eq!(candidate.items.iter().any(|item| item.key == key), kind, "{key}");
            }
            let shown = format!("{candidate:?}");
            assert!(!shown.contains("TOKEN-") && !shown.contains("PASSWORD-"), "no secret in the preview");
            let settings = candidate.mapped.cloud.clone().unwrap();
            let staged = stage_from(&adapter, &dirs, self.source.clone(), settings, offered.clone(), true, true)
                .unwrap().unwrap();
            let mut report = ImportReportView {
                config_file: String::new(), items: candidate.items.clone(), engines: Vec::new(),
                analysis_java_files: lizzie_core::api::JavaEngineFiles::Elsewhere,
                analysis_files: Vec::new(),
                restart_required: false, recovery: Vec::new(),
            };
            settle(&adapter, staged, true, Some(&mut report)).unwrap();
            for (key, kind) in [("credential:cloud-token", offered.token), ("credential:cloud-password", offered.password)] {
                if let Some(item) = report.items.iter().find(|item| item.key == key) {
                    assert_eq!((kind, item.status, item.reason), (true, ImportStatus::Imported, None), "{key}");
                }
            }
            assert!(!format!("{report:?}").contains("TOKEN-"), "no secret in the report");
            let copied = |kind| std::fs::read_to_string(Store::test_file(&product, kind, ACCOUNT)).ok();
            ((offered.token, offered.password), (copied("account-token"), copied("password")))
        }
    }
    fn put(dir: &Path, kind: &str, secret: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(Store::test_file(dir, kind, ACCOUNT), secret).unwrap();
    }
    fn put_both(dir: &Path, token: &str, password: &str) {
        put(dir, "account-token", token);
        put(dir, "password", password);
    }
    fn snapshot(dirs: &[PathBuf]) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files: Vec<_> = dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten()
            .map(|e| (e.path(), std::fs::read(e.path()).unwrap())).collect();
        files.sort();
        files
    }
    fn found(token: &str, password: &str) -> ((bool, bool), (Option<String>, Option<String>)) {
        ((true, true), (Some(token.into()), Some(password.into())))
    }

    #[test]
    fn credentials_only_in_the_system_folder_are_offered_and_imported() {
        let java = Java::new();
        put_both(&java.system(), "TOKEN-SYSTEM", "PASSWORD-SYSTEM");
        let before = snapshot(&[java.system()]);
        assert_eq!(java.preview_and_import(), found("TOKEN-SYSTEM", "PASSWORD-SYSTEM"));
        assert_eq!(snapshot(&[java.system()]), before, "Java's store is only read");
    }

    #[test]
    fn credentials_only_in_the_work_directory_are_offered_and_imported() {
        let java = Java::new();
        put_both(&java.legacy(), "TOKEN-LEGACY", "PASSWORD-LEGACY");
        let before = snapshot(&[java.legacy()]);
        assert_eq!(java.preview_and_import(), found("TOKEN-LEGACY", "PASSWORD-LEGACY"));
        assert_eq!(snapshot(&[java.legacy()]), before, "Java's store is only read");
        assert!(!java.system().exists(), "nothing is migrated into Java's system folder");
    }

    #[test]
    fn the_system_folder_wins_over_the_work_directory() {
        let java = Java::new();
        put_both(&java.system(), "TOKEN-SYSTEM", "PASSWORD-SYSTEM");
        put_both(&java.legacy(), "TOKEN-LEGACY", "PASSWORD-LEGACY");
        let before = snapshot(&[java.system(), java.legacy()]);
        assert_eq!(java.preview_and_import(), found("TOKEN-SYSTEM", "PASSWORD-SYSTEM"));
        assert_eq!(snapshot(&[java.system(), java.legacy()]), before);
    }

    #[test]
    fn a_remembered_credential_found_nowhere_is_not_offered() {
        let java = Java::new();
        put(&java.legacy(), "account-token", "TOKEN-LEGACY");
        assert_eq!(java.preview_and_import(), ((true, false), (Some("TOKEN-LEGACY".into()), None)));
    }

    #[test]
    fn without_appdata_the_system_folder_is_under_the_user_folder() {
        let mut java = Java::new();
        java.env.app_data = " \t".into();
        java.env.home = format!("  {} ", java.env.home);
        let roaming = java.temp.path().join("home").join("AppData").join("Roaming");
        put_both(&roaming.join("LizzieYzy Next").join("secure-credentials"), "TOKEN-HOME", "PASSWORD-HOME");
        assert_eq!(java.preview_and_import(), found("TOKEN-HOME", "PASSWORD-HOME"));
    }

    #[test]
    fn a_padded_appdata_is_trimmed_as_java_trims_it() {
        let mut java = Java::new();
        java.env.app_data = format!("  {}\t ", java.env.app_data);
        put_both(&java.system(), "TOKEN-SYSTEM", "PASSWORD-SYSTEM");
        put_both(&java.legacy(), "TOKEN-LEGACY", "PASSWORD-LEGACY");
        assert_eq!(java.preview_and_import(), found("TOKEN-SYSTEM", "PASSWORD-SYSTEM"));
    }

    #[test]
    fn a_trailing_no_break_space_stays_in_appdata_as_in_java() {
        let mut java = Java::new();
        // Java's `String.trim` removes only characters up to U+0020; U+00A0 is part of the name.
        let roaming = java.temp.path().join("Roaming\u{a0}");
        java.env.app_data = format!(" {}", roaming.to_string_lossy());
        put_both(&roaming.join("LizzieYzy Next").join("secure-credentials"), "TOKEN-SYSTEM", "PASSWORD-SYSTEM");
        put_both(&java.legacy(), "TOKEN-LEGACY", "PASSWORD-LEGACY");
        assert_eq!(java.preview_and_import(), found("TOKEN-SYSTEM", "PASSWORD-SYSTEM"));
    }

    #[test]
    fn a_portable_package_adds_the_folders_java_migrated_from_in_java_order() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("packages").join("current");
        let sibling = temp.path().join("packages").join("older");
        let home = temp.path().join("home");
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(root.join(".lizzie-portable"), "").unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(sibling.join("PROJECT_INFO.txt"), "").unwrap();
        let credentials = [
            root.join("user-data"), root.clone(), sibling.join("user-data"), sibling.clone(),
            home.join(".lizzieyzy-next"),
        ].map(|dir| dir.join("secure-credentials"));
        for dir in &credentials { std::fs::create_dir_all(dir).unwrap(); }
        let env = WindowsCredentialEnv {
            app_data: temp.path().join("Roaming").to_string_lossy().into_owned(),
            home: home.to_string_lossy().into_owned(),
            public: "  ".into(),
            ..Default::default()
        };
        let source = JavaSource::new(&root.join("user-data"), Some(&root.join("app")));
        let mut expected = vec![temp.path().join("Roaming").join("LizzieYzy Next").join("secure-credentials")];
        expected.extend(credentials);
        assert_eq!(java_import::windows_cloud_credential_dirs(&source, &env), expected);
    }

    /// Whether the Windows preview asks for the program folder to find a remembered credential.
    fn asks_for_the_program_folder(java: &Java) -> bool {
        let adapter = Adapter::new(
            Store::files("cn.lizzieyzy.desktop", &java.temp.path().join("product-store")),
            Arc::new(KnownHosts::new(java.temp.path().join("known-hosts.json"))),
        );
        let dirs = java_import::windows_cloud_credential_dirs(&java.source, &java.env);
        let mut candidate = java_import::read(&java.source).unwrap();
        discover(adapter.store(), &dirs, &mut candidate);
        candidate.program_dir_for_credentials
    }

    /// Java started with its work directory outside its portable package: the credentials left
    /// in the package are found only once the program folder is given, in the preview and in
    /// the import alike, and the system folder still wins. The preview asks for the program
    /// folder while a remembered credential is not found.
    #[test]
    fn the_program_folder_adds_a_portable_package_for_a_work_directory_outside_it() {
        let mut java = Java::new();
        let package = java.temp.path().join("portable");
        std::fs::create_dir_all(package.join("app")).unwrap();
        std::fs::write(package.join(".lizzie-portable"), "").unwrap();
        let portable = package.join("secure-credentials");
        put_both(&portable, "TOKEN-PORTABLE", "PASSWORD-PORTABLE");
        let before = snapshot(&[portable.clone()]);
        assert_eq!(java.preview_and_import(), ((false, false), (None, None)));
        assert!(asks_for_the_program_folder(&java));

        java.source = JavaSource::new(&java.source.config_dir.clone(), Some(&package.join("app")));
        assert_eq!(java.preview_and_import(), found("TOKEN-PORTABLE", "PASSWORD-PORTABLE"));
        assert!(!asks_for_the_program_folder(&java), "found: nothing left to ask for");
        assert_eq!(snapshot(&[portable.clone()]), before, "Java's store is only read");
        assert!(!java.system().exists(), "nothing is migrated into Java's system folder");

        put_both(&java.system(), "TOKEN-SYSTEM", "PASSWORD-SYSTEM");
        assert_eq!(java.preview_and_import(), found("TOKEN-SYSTEM", "PASSWORD-SYSTEM"));
        assert_eq!(snapshot(&[portable]), before);
        java.source = JavaSource::new(&java.source.config_dir.clone(), None);
        assert!(!asks_for_the_program_folder(&java), "found in the system folder");
    }

    #[test]
    fn a_java_that_remembered_no_credential_is_not_asked_for_its_program_folder() {
        let java = Java::new();
        std::fs::write(java.source.config_dir.join("config.txt"), json!({ "leelaz": { "remote-compute": {
            "provider": "zhizi", "zhizi-identifier": ACCOUNT,
        } } }).to_string()).unwrap();
        assert!(!asks_for_the_program_folder(&java));
    }
}
