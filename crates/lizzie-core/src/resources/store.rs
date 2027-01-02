//! Java `KataGoExperimentalBackendInstaller.installArchive`, secure extraction and weight import.
//! Every replacement is prepared beside its destination before an installed directory is moved.
use super::{
    check_cancel, invalid, is_runtime_license, read_weight_model_name, sha256_file, should_extract_runtime_dll,
    verify_file, Asset, Catalog, ExperimentalBackend, ResourceError, ResourceResult, RuntimePackage,
};
use crate::storage::folder::{CONFIGS, DOWNLOADS, ENGINES, HUMAN_SL_MODELS, QUICK_MODELS, RUNTIME, WEIGHTS};
use crate::storage::location::{make_below, make_one, Folder};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_STAGE: AtomicU64 = AtomicU64::new(1);
pub(crate) fn sibling_path(target: &Path, purpose: &str) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(
        "{name}.{purpose}-{}-{}",
        std::process::id(),
        NEXT_STAGE.fetch_add(1, Ordering::Relaxed)
    ))
}
fn epoch_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
struct Staging(PathBuf);
impl Staging {
    fn new(folder: &Folder, target: &Path) -> ResourceResult<Self> {
        let parent = target.parent().ok_or_else(|| invalid("Invalid resource destination"))?;
        folder.make_dir(parent)?;
        loop {
            let path = sibling_path(target, "installing");
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub enum ResourceSource {
    Download,
    Import,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceReceipt {
    pub asset_id: String,
    pub version: String,
    pub archive_sha256: String,
    pub executable_sha256: String,
    pub executable: String,
    pub executable_size: u64,
    pub source: ResourceSource,
    pub installed_at: u64,
    pub experimental_backend: Option<ExperimentalBackend>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPackage {
    pub directory: PathBuf,
    pub executable: PathBuf,
    pub receipt: ResourceReceipt,
    pub usable: bool,
}
impl InstalledPackage {
    pub fn is_current(&self, asset: &Asset) -> bool {
        self.usable
            && self.receipt.asset_id == asset.id
            && self.receipt.archive_sha256.eq_ignore_ascii_case(&asset.sha256)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeightReceipt {
    pub sha256: String,
    pub size: u64,
    pub modified_nanos: u128,
    pub catalog_model_id: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InstalledWeight {
    pub path: PathBuf,
    pub size: u64,
    pub model_name: Option<String>,
    pub catalog_model_id: Option<String>,
    pub sha256: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceInventory {
    pub packages: Vec<InstalledPackage>,
    pub weights: Vec<InstalledWeight>,
    pub gtp_config: Option<PathBuf>,
    pub analysis_config: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct ResourceStore {
    folder: Folder,
}
/// Java `uniqueWeightTarget`: preserve .bin.gz/.txt.gz and append _1, _2, ... .
fn unique_human_sl_target(directory: &Path, name: &str) -> PathBuf {
    let (stem, extension) = name.split_at(name.len() - 7);
    let mut target = directory.join(name);
    let mut index = 0_u64;
    while target.exists() {
        index += 1;
        target = directory.join(format!("{stem}_{index}{extension}"));
    }
    target
}

impl ResourceStore {
    /// The store in `resources_dir`, which is made when something comes into it; nothing outside
    /// this root is scanned. The program's own is [`Self::of`].
    pub fn new(resources_dir: impl Into<PathBuf>) -> Self {
        Self::of(Folder { path: resources_dir.into(), ..Folder::default() })
    }
    /// The store in the 引擎与棋谱文件夹 `folder` (`Storage::folder`).
    pub fn of(folder: Folder) -> Self {
        Self { folder }
    }
    pub fn root(&self) -> &Path {
        &self.folder.path
    }
    /// The folder it is in, for whoever makes files there.
    pub fn folder(&self) -> &Folder {
        &self.folder
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.folder.path.join(DOWNLOADS)
    }
    pub fn weights_dir(&self) -> PathBuf {
        self.folder.path.join(WEIGHTS)
    }
    pub fn human_sl_models_dir(&self) -> PathBuf {
        self.folder.path.join(HUMAN_SL_MODELS)
    }
    pub fn runtime_dir(&self) -> PathBuf {
        self.folder.path.join(RUNTIME).join("nvidia")
    }
    pub fn runtime_downloads_dir(&self) -> PathBuf {
        self.runtime_dir().join("downloads")
    }
    pub fn gtp_config(&self) -> PathBuf {
        self.folder.path.join(CONFIGS).join("gtp.cfg")
    }
    pub fn analysis_config(&self) -> PathBuf {
        self.folder.path.join(CONFIGS).join("analysis.cfg")
    }
    /// 快速曲线轻量模型 (Java `quick-analysis-models/`), apart from the weights list.
    pub fn quick_models_dir(&self) -> PathBuf {
        self.folder.path.join(QUICK_MODELS)
    }
    pub fn package_dir(&self, asset: &Asset, backend: Option<ExperimentalBackend>) -> ResourceResult<PathBuf> {
        safe_id(&asset.id)?;
        super::validate_sha256(&asset.sha256)?;
        let digest = asset.sha256[..12].to_ascii_lowercase();
        if let Some(backend) = backend {
            if backend.asset_id() != asset.id {
                return Err(invalid("Experimental backend does not match package"));
            }
            Ok(self
                .folder
                .path
                .join(ENGINES)
                .join(format!("{}-{digest}", backend.install_dir())))
        } else {
            Ok(self.folder.path.join(ENGINES).join(format!("{}-{digest}", asset.id)))
        }
    }
    /// The catalog identity and both archive checks are validated before extraction or replacement.
    pub fn install_package(
        &self,
        catalog: &Catalog,
        asset_id: &str,
        archive: &Path,
        source: ResourceSource,
        backend: Option<ExperimentalBackend>,
        cancel: &AtomicBool,
    ) -> ResourceResult<InstalledPackage> {
        let asset = catalog.asset(asset_id)?;
        check_cancel(cancel)?;
        verify_file(archive, Some(asset.size_bytes), Some(&asset.sha256))?;
        self.install_verified_package(asset, archive, source, backend, cancel)
    }
    fn install_verified_package(
        &self,
        asset: &Asset,
        archive: &Path,
        source: ResourceSource,
        backend: Option<ExperimentalBackend>,
        cancel: &AtomicBool,
    ) -> ResourceResult<InstalledPackage> {
        check_cancel(cancel)?;
        let target = self.package_dir(asset, backend)?;
        let stage = Staging::new(&self.folder, &target)?;
        extract_package(archive, &stage.0, cancel)?;
        for required in &asset.required_files {
            let path = stage.0.join(required);
            let present = if required.ends_with('/') {
                path.is_dir()
            } else {
                path.is_file()
            };
            if !present {
                return Err(invalid(format!("Package lacks {required}")));
            }
        }
        let executable = stage.0.join(&asset.executable);
        let executable_digest = verify_file(
            &executable,
            Some(asset.executable_size_bytes),
            Some(&asset.executable_sha256),
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let permissions = fs::metadata(&executable)?.permissions().mode();
            fs::set_permissions(&executable, fs::Permissions::from_mode(permissions | 0o111))?;
        }
        let relative = executable
            .strip_prefix(&stage.0)
            .map_err(|_| invalid("Executable outside staging"))?
            .to_string_lossy()
            .into_owned();
        let receipt = ResourceReceipt {
            asset_id: asset.id.clone(),
            version: asset.version.clone(),
            archive_sha256: asset.sha256.clone(),
            executable_sha256: executable_digest,
            executable: relative.clone(),
            executable_size: fs::metadata(&executable)?.len(),
            source,
            installed_at: epoch_millis(),
            experimental_backend: backend,
        };
        write_json(&stage.0.join("resource.json"), &receipt)?;
        // Prepare missing configuration copies before touching the installed package. Only a
        // regular file there is the user's config; anything else stays and fails the install.
        let config_stage = Staging::new(&self.folder, &self.folder.path.join(CONFIGS))?;
        let mut pending_configs = Vec::new();
        for (file, destination) in [
            ("default_gtp.cfg", self.gtp_config()),
            ("analysis_example.cfg", self.analysis_config()),
        ] {
            if !config_present(&destination)? {
                let source = stage.0.join(file);
                if !source.is_file() {
                    return Err(invalid(format!("Package lacks {file}")));
                }
                let staged = config_stage.0.join(destination.file_name().expect("config name"));
                let file = copy_file(&source, &staged, cancel)?;
                let undo = ConfigUndo {
                    path: destination,
                    created: same_file::Handle::from_file(file).ok(),
                    // macOS cannot reliably exclude writers without a file-lease entitlement.
                    digest: if cfg!(any(target_os = "linux", windows)) { sha256_file(&staged).ok() } else { None },
                };
                pending_configs.push((staged, undo));
            }
        }
        check_cancel(cancel)?;
        let backup = move_aside(&target)?;
        if let Err(error) = fs::rename(&stage.0, &target) {
            restore(&target, backup.as_deref())?;
            return Err(error.into());
        }
        let mut written_configs = Vec::new();
        let finish = (|| -> ResourceResult<()> {
            self.folder.make_dir(&self.folder.path.join(CONFIGS))?;
            for (staged, mut undo) in pending_configs {
                let destination = &undo.path;
                check_cancel(cancel)?;
                // Created only where nothing is ([`place_new`]), preserving even a concurrent user edit.
                // A place taken by something that is gone again when looked at is tried again;
                // one that keeps coming and going fails the install like any other obstacle.
                let mut attempts = 0;
                loop {
                    match place_tracking(&staged, destination, Some(cancel), Some(&mut undo.created)) {
                        Ok(()) => {
                            #[cfg(test)]
                            if let Some(hook) = package_rollback::PLACED.get() {
                                hook(destination, cancel);
                            }
                            written_configs.push(undo);
                            break;
                        }
                        Err(ResourceError::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            if config_present(destination)? {
                                break;
                            }
                            attempts += 1;
                            if attempts == 3 {
                                return Err(ResourceError::ConfigBlocked(destination.clone()));
                            }
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            check_cancel(cancel)?;
            Ok(())
        })();
        if let Err(error) = finish {
            let mut names: Vec<_> = written_configs.into_iter().filter_map(ConfigUndo::rollback).collect();
            let error = match error {
                ResourceError::KeptConfigs { cause, names: more } => {
                    names.extend(more);
                    *cause
                }
                other => other,
            };
            restore(&target, backup.as_deref())?;
            return Err(if names.is_empty() {
                error
            } else {
                ResourceError::KeptConfigs { cause: Box::new(error), names }
            });
        }
        if let Some(backup) = backup {
            let _ = fs::remove_dir_all(backup);
        }
        Ok(InstalledPackage {
            directory: target.clone(),
            executable: target.join(relative),
            receipt,
            usable: true,
        })
    }
    /// A mismatched archive cannot alter engines, configs or receipts.
    pub fn import_package(
        &self,
        catalog: &Catalog,
        platform: &str,
        archive: &Path,
        backend: Option<ExperimentalBackend>,
        cancel: &AtomicBool,
    ) -> ResourceResult<InstalledPackage> {
        check_cancel(cancel)?;
        let metadata = fs::metadata(archive)?;
        if !metadata.is_file() {
            return Err(ResourceError::ImportMismatch);
        }
        let size = metadata.len();
        let candidates: Vec<&Asset> = catalog
            .assets_for_platform(platform)
            .filter(|a| a.size_bytes == size)
            .collect();
        if candidates.is_empty() {
            return Err(ResourceError::ImportMismatch);
        }
        let digest = sha256_file(archive)?;
        let asset = candidates
            .into_iter()
            .find(|a| a.sha256.eq_ignore_ascii_case(&digest))
            .ok_or(ResourceError::ImportMismatch)?;
        self.install_verified_package(asset, archive, ResourceSource::Import, backend, cancel)
    }
    /// Config files are user-owned after creation. Repair is create-if-missing only.
    pub fn repair_analysis_config(&self) -> ResourceResult<PathBuf> {
        let target = self.analysis_config();
        if target.is_file() {
            return Ok(target);
        }
        // Java AnalysisEngineCommandHelper.ensureAnalysisConfig requires a GTP config.
        if !self.gtp_config().is_file() {
            return Err(invalid("GTP config is missing"));
        }
        let template = self.analysis_template()?;
        self.folder.make_dir(&self.folder.path.join(CONFIGS))?;
        create_file_once(&target, &template)?;
        Ok(target)
    }
    /// What a missing `analysis.cfg` starts from: Java copies its bundled template
    /// (AnalysisEngineCommandHelper.ensureAnalysisConfig); here a usable package's
    /// `analysis_example.cfg` takes precedence over the embedded one.
    pub(crate) fn analysis_template(&self) -> ResourceResult<Vec<u8>> {
        let packages = self.inventory()?.packages;
        let source = packages
            .iter()
            .filter(|p| p.usable)
            .find_map(|p| find_named(&p.directory, "analysis_example.cfg").ok().flatten());
        Ok(match source {
            Some(source) => fs::read(source)?,
            None => ANALYSIS_EXAMPLE.to_vec(),
        })
    }
    /// A Java copy has already shown the target. Never silently choose a different name,
    /// or replace an orphan receipt that belongs to an earlier weight.
    pub(crate) fn add_weight(&self, catalog: &Catalog, staged: &Path, target: &Path, digest: String) -> ResourceResult<PathBuf> {
        let receipt = weight_receipt_path(target);
        place_new(staged, target, None)?;
        let result = (|| -> ResourceResult<()> {
            let record = Self::weight_digest(catalog, target, digest)?;
            let bytes = serde_json::to_vec_pretty(&record)?;
            let mut out = OpenOptions::new().write(true).create_new(true).open(&receipt)?;
            if let Err(e) = out.write_all(&bytes).and_then(|_| out.sync_all()) {
                drop(out);
                let _ = fs::remove_file(&receipt);
                return Err(e.into());
            }
            Ok(())
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(target);
            return Err(error);
        }
        Ok(receipt)
    }
    pub fn import_weight(
        &self,
        catalog: &Catalog,
        source: &Path,
        cancel: &AtomicBool,
    ) -> ResourceResult<InstalledWeight> {
        check_cancel(cancel)?;
        let meta = fs::metadata(source)?;
        let name = source
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(ResourceError::UnsupportedWeight)?;
        let extension = weight_extension_len(name)
            .filter(|_| meta.is_file())
            .ok_or(ResourceError::UnsupportedWeight)?;
        let directory = self.weights_dir();
        self.folder.make_dir(&directory)?;
        let target = unique_weight_target(&directory, name, extension);
        let staged = sibling_path(&target, "importing");
        let result = (|| -> ResourceResult<InstalledWeight> {
            copy_file(source, &staged, cancel)?;
            let digest = sha256_file(&staged)?;
            check_cancel(cancel)?;
            // The workbench serializes imports; creating only where nothing is also makes
            // collisions non-destructive.
            place_new(&staged, &target, Some(cancel))?;
            let receipt = match self.record_weight_digest(catalog, &target, digest) {
                Ok(receipt) => receipt,
                Err(error) => {
                    let _ = fs::remove_file(&target);
                    return Err(error);
                }
            };
            weight_entry(&target, Some(receipt))
        })();
        let _ = fs::remove_file(staged);
        result
    }
    /// Validate the original identity before choosing a collision-free HumanSL target.
    pub fn import_human_sl_model(
        &self,
        model: &super::Model,
        source: &Path,
        cancel: &AtomicBool,
    ) -> ResourceResult<PathBuf> {
        check_cancel(cancel)?;
        let name = source.file_name().and_then(|n| n.to_str())
            .ok_or_else(|| invalid("AutoSetup.importHumanSlModelInvalid"))?;
        let meta = fs::metadata(source)?;
        if !meta.is_file() || !supported_human_sl_model(name) {
            return Err(invalid("AutoSetup.importHumanSlModelInvalid"));
        }
        let official = name.eq_ignore_ascii_case(&model.file_name);
        let directory = self.human_sl_models_dir();
        self.folder.make_dir(&directory)?;
        let target = unique_human_sl_target(&directory, name);
        let staged = sibling_path(&target, "importing");
        let result = (|| {
            copy_file(source, &staged, cancel)?;
            if official {
                verify_file(&staged, Some(model.size_bytes), Some(&model.sha256))
                    .map_err(|_| invalid("AutoSetup.humanSlModelChecksumFailed"))?;
            } else if fs::metadata(&staged)?.len() <= 1024 * 1024 {
                return Err(invalid("AutoSetup.importHumanSlModelInvalid"));
            }
            check_cancel(cancel)?;
            place_new(&staged, &target, Some(cancel))?;
            Ok(target)
        })();
        let _ = fs::remove_file(staged);
        result
    }
    /// Call once after a verified download, passing its known digest to avoid hashing twice.
    pub fn register_weight(
        &self,
        catalog: &Catalog,
        downloaded: &super::Downloaded,
    ) -> ResourceResult<InstalledWeight> {
        let canonical = fs::canonicalize(&downloaded.path)?;
        if canonical.parent() != Some(fs::canonicalize(self.weights_dir())?.as_path())
            || !supported_weight(&canonical.file_name().unwrap_or_default().to_string_lossy())
        {
            return Err(invalid("Weight is outside resource weights directory"));
        }
        if fs::metadata(&canonical)?.len() != downloaded.size {
            return Err(invalid("Downloaded weight changed before registration"));
        }
        let receipt = self.record_weight_digest(catalog, &canonical, downloaded.sha256.clone())?;
        weight_entry(&canonical, Some(receipt))
    }
    fn record_weight_digest(&self, catalog: &Catalog, path: &Path, digest: String) -> ResourceResult<WeightReceipt> {
        let receipt = Self::weight_digest(catalog, path, digest)?;
        write_json(&weight_receipt_path(path), &receipt)?;
        Ok(receipt)
    }
    fn weight_digest(catalog: &Catalog, path: &Path, digest: String) -> ResourceResult<WeightReceipt> {
        let meta = fs::metadata(path)?;
        let catalog_model_id = catalog
            .models
            .values()
            .find(|m| m.size_bytes == meta.len() && m.sha256.eq_ignore_ascii_case(&digest))
            .map(|m| m.id.clone());
        let receipt = WeightReceipt {
            sha256: digest,
            size: meta.len(),
            modified_nanos: modified_nanos(&meta),
            catalog_model_id,
        };
        Ok(receipt)
    }
    /// Inventory never hashes large weights. A receipt is trusted only for unchanged size/mtime.
    pub fn inventory(&self) -> ResourceResult<ResourceInventory> {
        let mut inventory = ResourceInventory::default();
        let engines = self.folder.path.join(ENGINES);
        for directory in read_dirs(&engines)? {
            if !fs::symlink_metadata(&directory)?.is_dir()
                || directory.file_name().is_some_and(|n| n.to_string_lossy().contains('.'))
            {
                continue;
            }
            let Ok(bytes) = fs::read(directory.join("resource.json")) else {
                continue;
            };
            let Ok(receipt) = serde_json::from_slice::<ResourceReceipt>(&bytes) else {
                continue;
            };
            if safe_relative(&receipt.executable).is_err() {
                continue;
            }
            let executable = directory.join(&receipt.executable);
            let usable =
                fs::symlink_metadata(&executable).is_ok_and(|m| m.is_file() && m.len() == receipt.executable_size);
            inventory.packages.push(InstalledPackage {
                directory,
                executable,
                receipt,
                usable,
            });
        }
        for path in read_dirs(&self.weights_dir())? {
            if !supported_weight(&path.file_name().unwrap_or_default().to_string_lossy())
                || !fs::symlink_metadata(&path)?.is_file()
            {
                continue;
            }
            let receipt = fs::read(weight_receipt_path(&path))
                .ok()
                .and_then(|b| serde_json::from_slice::<WeightReceipt>(&b).ok());
            inventory.weights.push(weight_entry(&path, receipt)?);
        }
        inventory.packages.sort_by(|a, b| a.directory.cmp(&b.directory));
        inventory.weights.sort_by(|a, b| a.path.cmp(&b.path));
        inventory.gtp_config = self.gtp_config().is_file().then(|| self.gtp_config());
        inventory.analysis_config = self.analysis_config().is_file().then(|| self.analysis_config());
        Ok(inventory)
    }
    pub fn runtime_cache_size(&self) -> ResourceResult<u64> {
        directory_size(&self.runtime_downloads_dir())
    }
    pub fn clean_runtime_cache(&self, include_partial: bool) -> ResourceResult<u64> {
        clean_cache(&self.runtime_downloads_dir(), include_partial)
    }
    /// All component archives are verified before any runtime is changed. DLLs and licenses
    /// are staged together; downloads stay in the old directory until the atomic swap succeeds.
    pub fn install_nvidia_runtime(
        &self,
        packages: &[(RuntimePackage, PathBuf)],
        cancel: &AtomicBool,
    ) -> ResourceResult<()> {
        if packages.is_empty() {
            return Err(invalid("No NVIDIA runtime packages selected"));
        }
        for (package, path) in packages {
            check_cancel(cancel)?;
            safe_id(&package.key)?;
            verify_file(path, Some(package.size), Some(&package.sha256))?;
        }
        let target = self.runtime_dir();
        let stage = Staging::new(&self.folder, &target)?;
        if target.exists() {
            copy_tree(&target, &stage.0, Some("downloads"), cancel)?;
        }
        for (package, path) in packages {
            check_cancel(cancel)?;
            let mut zip = zip::ZipArchive::new(File::open(path)?)?;
            for index in 0..zip.len() {
                check_cancel(cancel)?;
                let mut entry = zip.by_index(index)?;
                let relative = safe_relative(entry.name())?;
                if entry.is_dir() {
                    continue;
                }
                reject_link(entry.unix_mode())?;
                let name = relative
                    .file_name()
                    .ok_or_else(|| invalid("Invalid runtime archive path"))?
                    .to_string_lossy();
                let destination = if should_extract_runtime_dll(&package.key, &name) {
                    Some(stage.0.join(name.as_ref()))
                } else if is_runtime_license(entry.name()) {
                    Some(stage.0.join("licenses").join(format!("{}-{name}", package.key)))
                } else {
                    None
                };
                if let Some(destination) = destination {
                    make_below(&stage.0, destination.parent().expect("runtime parent"))?;
                    let mut file = File::create(&destination)?;
                    copy_stream(&mut entry, &mut file, cancel)?;
                    file.sync_all()?;
                }
            }
        }
        let manifest: Vec<&RuntimePackage> = packages.iter().map(|(p, _)| p).collect();
        write_json(&stage.0.join("runtime.json"), &manifest)?;
        check_cancel(cancel)?;
        let backup = move_aside(&target)?;
        if let Err(error) = fs::rename(&stage.0, &target) {
            restore(&target, backup.as_deref())?;
            return Err(error.into());
        }
        if let Some(backup) = &backup {
            let cache = backup.join("downloads");
            if cache.exists() {
                if let Err(error) = fs::rename(&cache, target.join("downloads")) {
                    restore(&target, Some(backup))?;
                    return Err(error.into());
                }
            }
        }
        if let Some(backup) = backup {
            let _ = fs::remove_dir_all(backup);
        }
        Ok(())
    }
}
fn safe_id(id: &str) -> ResourceResult<()> {
    if super::matches_pattern("^[A-Za-z0-9][A-Za-z0-9_-]*$", id) {
        Ok(())
    } else {
        Err(invalid("Unsafe resource id"))
    }
}
/// Cross-platform zip-slip guard: backslashes and Windows drive prefixes matter on Unix too.
fn safe_relative(name: &str) -> ResourceResult<PathBuf> {
    let normalized = name.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || normalized.contains([':', '\0']) {
        return Err(invalid("Unsafe archive path"));
    }
    let path = PathBuf::from(normalized);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(invalid("Archive attempts to escape installation directory"));
    }
    Ok(path)
}
fn reject_link(mode: Option<u32>) -> ResourceResult<()> {
    if mode.is_some_and(|m| m & 0o170000 == 0o120000) {
        Err(invalid("Archive symlinks are not allowed"))
    } else {
        Ok(())
    }
}
fn extract_package(archive: &Path, directory: &Path, cancel: &AtomicBool) -> ResourceResult<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    let mut seen = std::collections::BTreeSet::new();
    for index in 0..zip.len() {
        check_cancel(cancel)?;
        let mut entry = zip.by_index(index)?;
        let relative = safe_relative(entry.name())?;
        reject_link(entry.unix_mode())?;
        let target = directory.join(&relative);
        if entry.is_dir() {
            make_below(directory, &target)?;
            continue;
        }
        // Reject ambiguous case-colliding paths as well as duplicate executable entries.
        if !seen.insert(relative.to_string_lossy().to_lowercase()) {
            return Err(invalid("Archive has duplicate paths"));
        }
        make_below(directory, target.parent().expect("extraction parent"))?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(&target)?;
        copy_stream(&mut entry, &mut file, cancel)?;
        file.sync_all()?;
    }
    Ok(())
}
fn find_named(directory: &Path, name: &str) -> ResourceResult<Option<PathBuf>> {
    let mut found = None;
    for path in read_dirs(directory)? {
        let meta = fs::symlink_metadata(&path)?;
        let candidate = if meta.is_dir() {
            find_named(&path, name)?
        } else if meta.is_file() && path.file_name().is_some_and(|n| n == name) {
            Some(path)
        } else {
            None
        };
        if let Some(candidate) = candidate {
            if found.is_some() {
                return Err(invalid(format!("Package has multiple {name} files")));
            }
            found = Some(candidate);
        }
    }
    Ok(found)
}
fn read_dirs(directory: &Path) -> ResourceResult<Vec<PathBuf>> {
    match fs::read_dir(directory) {
        Ok(entries) => entries.map(|e| e.map(|e| e.path()).map_err(Into::into)).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}
fn move_aside(target: &Path) -> ResourceResult<Option<PathBuf>> {
    if target.exists() {
        let backup = sibling_path(target, "backup");
        fs::rename(target, &backup)?;
        Ok(Some(backup))
    } else {
        Ok(None)
    }
}
fn restore(target: &Path, backup: Option<&Path>) -> ResourceResult<()> {
    if target.exists() {
        fs::remove_dir_all(target)?;
    }
    if let Some(backup) = backup {
        fs::rename(backup, target)?;
    }
    Ok(())
}
fn copy_stream(source: &mut impl Read, destination: &mut impl Write, cancel: &AtomicBool) -> ResourceResult<()> {
    let mut buffer = [0; 64 * 1024];
    loop {
        check_cancel(cancel)?;
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        destination.write_all(&buffer[..n])?;
    }
    check_cancel(cancel)
}
fn copy_file(source: &Path, destination: &Path, cancel: &AtomicBool) -> ResourceResult<File> {
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new().create_new(true).write(true).open(destination)?;
    copy_stream(&mut input, &mut output, cancel)?;
    output.sync_all()?;
    Ok(output)
}

/// Pin the actual file before publication. In particular, a copy has its own identity,
/// and a hard link shares edits with the staging file, so neither path is a snapshot.
struct ConfigUndo {
    path: PathBuf,
    created: Option<same_file::Handle>,
    digest: Option<String>,
}
impl ConfigUndo {
    fn unchanged(&self, path: &Path) -> bool {
        let (Some(created), Some(digest)) = (&self.created, &self.digest) else { return false };
        fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
            && same_file::Handle::from_path(path).is_ok_and(|current| &current == created)
            && sha256_file(path).is_ok_and(|actual| &actual == digest)
    }

    fn remove_if_idle(&mut self, held: &Path) -> bool {
        // A writer that opened the public file can still change it after the rename. Hand the
        // identity pin from our own writable handle to a read handle before excluding writers.
        if !fs::symlink_metadata(held).is_ok_and(|m| m.is_file()) {
            return false;
        }
        let Ok(pin) = same_file::Handle::from_path(held) else { return false };
        if self.created.as_ref() != Some(&pin) {
            return false;
        }
        self.created = Some(pin);
        let Ok(guard) = exclude_config_writers(held).and_then(same_file::Handle::from_file) else { return false };
        self.created.as_ref() == Some(&guard) && self.unchanged(held) && fs::remove_file(held).is_ok()
    }

    fn rollback(mut self) -> Option<String> {
        let path = std::mem::take(&mut self.path);
        let path = &path;
        let name = path.file_name().expect("config name");
        let kept = || Some(name.to_string_lossy().into_owned());
        if !self.unchanged(path) {
            return match fs::symlink_metadata(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                _ => kept(),
            };
        }
        // Never unlink the public name after checking it. Take the entry atomically into a
        // private directory on its own volume, then verify what actually moved. Disable
        // recursive cleanup: a replacement must survive even if its name is taken again.
        let Ok(dir) = tempfile::Builder::new().prefix(".rollback-").tempdir_in(path.parent().unwrap()) else {
            return kept();
        };
        let dir = dir.keep();
        let held = dir.join(name);
        #[cfg(test)]
        if let Some(hook) = package_rollback::BEFORE_MOVE.get() {
            hook(path);
        }
        let result = match rename_no_replace(path, &held) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => kept(),
            Ok(()) if self.remove_if_idle(&held) => {
                fs::symlink_metadata(path).ok().and_then(|_| kept())
            }
            Ok(()) if rename_no_replace(&held, path).is_ok() => kept(),
            Ok(()) => Some(held.strip_prefix(path.parent().unwrap()).unwrap().to_string_lossy().into_owned()),
        };
        let _ = fs::remove_dir(dir);
        result
    }
}

// A read lease fails even for a writer in this process. A cooperating lock (flock) would
// miss ordinary editors. Keep the lease through the last content check and unlink.
#[cfg(target_os = "linux")]
fn exclude_config_writers(path: &Path) -> std::io::Result<File> {
    use std::os::fd::AsRawFd;
    let file = File::open(path)?;
    let fd = file.as_raw_fd();
    // F_SETSIG from Linux asm-generic/fcntl.h (x86-64 and arm64). Use the normally ignored
    // SIGURG instead of fatal SIGIO on a lease break. No process-wide signal handler.
    const F_SETSIG: libc::c_int = 10;
    // SAFETY: fd remains open and each command takes an integer argument.
    unsafe {
        if libc::fcntl(fd, F_SETSIG, libc::SIGURG) == -1
            || libc::fcntl(fd, libc::F_SETLEASE, libc::F_RDLCK) == -1
            || libc::fcntl(fd, libc::F_SETOWN, 0) == -1
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(file)
}
#[cfg(windows)]
fn exclude_config_writers(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
    OpenOptions::new().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE).open(path)
}
#[cfg(not(any(target_os = "linux", windows)))]
fn exclude_config_writers(_: &Path) -> std::io::Result<File> {
    Err(std::io::ErrorKind::Unsupported.into())
}


fn copy_tree(source: &Path, destination: &Path, skip: Option<&str>, cancel: &AtomicBool) -> ResourceResult<()> {
    make_one(destination)?;
    for path in read_dirs(source)? {
        check_cancel(cancel)?;
        let name = path.file_name().ok_or_else(|| invalid("Invalid tree path"))?;
        if skip.is_some_and(|skip| name == skip) {
            continue;
        }
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_symlink() {
            return Err(invalid("Resource tree contains a symlink"));
        }
        let target = destination.join(name);
        if meta.is_dir() {
            copy_tree(&path, &target, None, cancel)?;
        } else if meta.is_file() {
            copy_file(&path, &target, cancel)?;
        }
    }
    Ok(())
}
fn write_json(path: &Path, value: &impl Serialize) -> ResourceResult<()> {
    atomic_write(path, &serde_json::to_vec_pretty(value)?)
}
/// Writes `path` in a folder that exists.
fn atomic_write(path: &Path, bytes: &[u8]) -> ResourceResult<()> {
    let staged = sibling_path(path, "writing");
    let result = (|| -> ResourceResult<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&staged)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        super::download::replace_file(&staged, path)
    })();
    let _ = fs::remove_file(staged);
    result
}
/// KataGo's `analysis_example.cfg`, for an `analysis.cfg` that is missing.
pub const ANALYSIS_EXAMPLE: &[u8] = include_bytes!("analysis_example.cfg");

/// Writes `path`, in a folder that exists, unless it exists (config files belong to the user once
/// created).
pub fn create_file_once(path: &Path, bytes: &[u8]) -> ResourceResult<()> {
    let staged = sibling_path(path, "writing");
    let result = (|| -> ResourceResult<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&staged)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        match place_new(&staged, path, None) {
            Ok(()) => Ok(()),
            Err(ResourceError::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    })();
    let _ = fs::remove_file(staged);
    result
}
/// Whether a config file is at `path`: a regular file is (the user's from then on), nothing there
/// is not, and anything else there (a folder, a link, even one to a file) is
/// [`ResourceError::ConfigBlocked`].
fn config_present(path: &Path) -> ResourceResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => Ok(true),
        Ok(_) => Err(ResourceError::ConfigBlocked(path.into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
/// Puts the finished file `staged` at `target` unless something is there (then an `AlreadyExists`
/// I/O error, with nothing changed): as a hard link, or, where the drive has none (exFAT, FAT), as
/// a copy with its permissions and modified time, stopped once `cancel` is set
/// ([`ResourceError::Cancelled`]); a copy that stops or fails is removed. The copy is written whole
/// in the target folder's [`SCRATCH`] folder, made durable, and only then given the target's name
/// by a rename that never replaces, so a process that ends mid-copy leaves no partial file at
/// `target`. Where the file system cannot rename without replacing, the copy is made at `target`
/// itself, as before.
pub(crate) fn place_new(staged: &Path, target: &Path, cancel: Option<&AtomicBool>) -> ResourceResult<()> {
    place_tracking(staged, target, cancel, None)
}
fn place_tracking(
    staged: &Path,
    target: &Path,
    cancel: Option<&AtomicBool>,
    mut identity: Option<&mut Option<same_file::Handle>>,
) -> ResourceResult<()> {
    match hard_link(staged, target) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {}
        result => return Ok(result?),
    }
    if fs::symlink_metadata(target).is_ok() {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into());
    }
    let dir = target.parent().ok_or_else(|| invalid("No resource parent directory"))?;
    let (temp, output) = scratch_file(dir)?;
    let copy = identity.as_ref().and_then(|_| same_file::Handle::from_file(output.try_clone().ok()?).ok());
    let placed = copy_to(staged, output, &temp, cancel).and_then(|()| match rename_no_replace(&temp, target) {
        Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
            fs::remove_file(&temp)?;
            copy_whole(staged, target, cancel, identity.take())
        }
        other => {
            other?;
            if let Some(slot) = identity {
                *slot = copy;
            }
            Ok(())
        }
    });
    if placed.is_err() {
        let _ = fs::remove_file(&temp);
    }
    // Removed once no other copy is under way in it.
    let _ = fs::remove_dir(dir.join(SCRATCH));
    placed
}
/// The folder, in a folder files are put into place in, where [`place_new`] writes their copies
/// before they get their names: nothing is ever put into place in it, and no inventory lists it.
/// Each copy is a file named `<process>-<n>` ([`scratch_name`]).
const SCRATCH: &str = ".lizzieyzy-placing";
/// Whether `name` is that of a copy [`place_new`] writes in the [`SCRATCH`] folder, and of which
/// process: `<process>-<n>`, both numbers.
fn scratch_name(name: &str) -> Option<&str> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.split_once('-').filter(|(process, n)| digits(process) && digits(n)).map(|(process, _)| process)
}
/// A new file in the [`SCRATCH`] folder of `dir`, for a copy under way. The copies other processes
/// left there are removed first (files of the copies' names only; nothing else there is touched);
/// one left under the very name this process takes (by an ended process whose number it now has:
/// this process never gave that name out) is removed too.
fn scratch_file(dir: &Path) -> ResourceResult<(PathBuf, File)> {
    let scratch = dir.join(SCRATCH);
    let own = std::process::id().to_string();
    let path = scratch.join(format!("{own}-{}", NEXT_STAGE.fetch_add(1, Ordering::Relaxed)));
    for _ in 0..8 {
        match fs::create_dir(&scratch) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
            _ => {}
        }
        match fs::symlink_metadata(&scratch) {
            Ok(meta) if meta.is_dir() => {}
            // Removed meanwhile by a copy that found it empty.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Ok(_) => return Err(invalid(format!("{} is not a folder", scratch.display()))),
            Err(e) => return Err(e.into()),
        }
        for entry in fs::read_dir(&scratch).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let left = scratch_name(&name.to_string_lossy()).is_some_and(|process| process != own);
            if left && entry.file_type().is_ok_and(|t| t.is_file()) {
                let _ = fs::remove_file(entry.path());
            }
        }
        // Nothing else of this process is under the name it was just given.
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(std::io::Error::other(format!("no copy could be started in {}", scratch.display())).into())
}
/// Copies the file `from` to `to`, where nothing may be ([`copy_to`]).
fn copy_whole(from: &Path, to: &Path, cancel: Option<&AtomicBool>, identity: Option<&mut Option<same_file::Handle>>) -> ResourceResult<()> {
    let mut output = OpenOptions::new().write(true).create_new(true).open(to)?;
    if let Some(slot) = identity {
        // This volume cannot isolate the public name for rollback. Preserve even an
        // interrupted direct copy when we cannot prove what is there now.
        if let Err(error) = write_copy(from, &mut output, cancel) {
            return Err(ResourceError::KeptConfigs {
                cause: Box::new(error),
                names: vec![to.file_name().unwrap().to_string_lossy().into_owned()],
            });
        }
        *slot = same_file::Handle::from_file(output).ok();
        Ok(())
    } else {
        copy_to(from, output, to, cancel)
    }
}
/// Copies the file `from` into `output`, the new file `to`, with its permissions and modified
/// time, on disk when done; stopped once `cancel` is set. A copy that stops or fails is removed.
fn copy_to(from: &Path, mut output: File, to: &Path, cancel: Option<&AtomicBool>) -> ResourceResult<()> {
    let copied = write_copy(from, &mut output, cancel);
    if copied.is_err() {
        drop(output);
        let _ = fs::remove_file(to);
    }
    copied
}
fn write_copy(from: &Path, output: &mut File, cancel: Option<&AtomicBool>) -> ResourceResult<()> {
    let mut input = File::open(from)?;
    let meta = input.metadata()?;
    match cancel {
        Some(cancel) => copy_placing(&mut input, output, cancel)?,
        None => {
            std::io::copy(&mut input, output)?;
        }
    }
    output.set_permissions(meta.permissions())?;
    if let Ok(modified) = meta.modified() {
        output.set_modified(modified)?;
    }
    output.sync_all()?;
    Ok(())
}
/// [`copy_stream`], except where a unit test stops it once the first chunk is written.
fn copy_placing(input: &mut File, output: &mut File, cancel: &AtomicBool) -> ResourceResult<()> {
    #[cfg(test)]
    if placing_without_hard_links::STOP_AFTER_FIRST_CHUNK.with(std::cell::Cell::get) {
        return copy_stream(input, &mut placing_without_hard_links::StopAfterFirstWrite { inner: output, cancel }, cancel);
    }
    copy_stream(input, output, cancel)
}
/// Renames `from` to `to` unless something is at `to` (then `AlreadyExists`); `Unsupported` where
/// the system or the file system cannot rename without replacing.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let (from, to) = (
        std::ffi::CString::new(from.as_os_str().as_bytes())?,
        std::ffi::CString::new(to.as_os_str().as_bytes())?,
    );
    // SAFETY: both are NUL-terminated paths that live through the call.
    let done = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(no_replace_failure(std::io::Error::last_os_error()))
    }
}
#[cfg(target_os = "macos")]
fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let (from, to) = (
        std::ffi::CString::new(from.as_os_str().as_bytes())?,
        std::ffi::CString::new(to.as_os_str().as_bytes())?,
    );
    // SAFETY: both are NUL-terminated paths that live through the call.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(no_replace_failure(std::io::Error::last_os_error()))
    }
}
#[cfg(windows)]
fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
    // A full path from a drive goes in the `\\?\` form, which has no length limit.
    let wide = |path: &Path| -> Vec<u16> {
        use std::path::{Component, Prefix};
        let mut long = std::ffi::OsString::from(r"\\?\");
        let mut whole = true;
        for component in path.components() {
            match component {
                Component::Prefix(prefix) if matches!(prefix.kind(), Prefix::Disk(_)) => long.push(prefix.as_os_str()),
                Component::RootDir => {}
                Component::Normal(name) => {
                    long.push(r"\");
                    long.push(name);
                }
                _ => whole = false,
            }
        }
        let path = if whole && path.is_absolute() { long.as_os_str() } else { path.as_os_str() };
        path.encode_wide().chain(Some(0)).collect()
    };
    // Without MOVEFILE_REPLACE_EXISTING: a file at `to` fails it with ERROR_ALREADY_EXISTS or
    // ERROR_FILE_EXISTS, both `AlreadyExists`.
    // SAFETY: both are NUL-terminated wide strings that live through the call.
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
        Ok(())
    } else {
        Err(no_replace_failure(std::io::Error::last_os_error()))
    }
}
/// The system's errors by which a rename that never replaces says the system or the file system
/// cannot do it (the copy is then made at its target, [`place_new`]).
#[cfg(any(target_os = "linux", target_os = "android"))]
const NO_REPLACE_UNSUPPORTED: &[i32] = &[libc::EINVAL, libc::ENOSYS, libc::EOPNOTSUPP];
#[cfg(target_os = "macos")]
const NO_REPLACE_UNSUPPORTED: &[i32] = &[libc::EINVAL, libc::ENOTSUP];
#[cfg(windows)]
const NO_REPLACE_UNSUPPORTED: &[i32] = &[
    windows_sys::Win32::Foundation::ERROR_NOT_SUPPORTED as i32,
    windows_sys::Win32::Foundation::ERROR_INVALID_FUNCTION as i32,
];
/// `e` from a rename that never replaces: [`NO_REPLACE_UNSUPPORTED`] becomes `Unsupported`; any
/// other error (a file at the target, access refused) stays as it is.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos", windows))]
fn no_replace_failure(e: std::io::Error) -> std::io::Error {
    match e.raw_os_error() {
        Some(code) if NO_REPLACE_UNSUPPORTED.contains(&code) => std::io::ErrorKind::Unsupported.into(),
        _ => e,
    }
}
#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", windows)))]
fn rename_no_replace(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}
fn modified_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}
/// Weight files: KataGo's `.bin.gz`/`.txt.gz` and KataGomo's `.onnx`, by name only.
const WEIGHT_EXTENSIONS: [&str; 3] = [".bin.gz", ".txt.gz", ".onnx"];
/// The byte length of `name`'s weight extension, matched without case.
pub(crate) fn weight_extension_len(name: &str) -> Option<usize> {
    let name = name.to_ascii_lowercase();
    WEIGHT_EXTENSIONS.iter().find(|ext| name.ends_with(*ext)).map(|ext| ext.len())
}
fn supported_weight(name: &str) -> bool {
    weight_extension_len(name).is_some()
}
/// HumanSL models are KataGo weights only.
fn supported_human_sl_model(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".bin.gz") || name.ends_with(".txt.gz")
}
/// `name` keeps its weight extension (`extension` bytes long); a taken name gets `-1`, `-2`, ... .
fn unique_weight_target(directory: &Path, name: &str, extension: usize) -> PathBuf {
    let target = directory.join(name);
    if !target.exists() {
        return target;
    }
    let (stem, suffix) = name.split_at(name.len() - extension);
    for index in 1..1000 {
        let path = directory.join(format!("{stem}-{index}{suffix}"));
        if !path.exists() {
            return path;
        }
    }
    directory.join(format!(
        "{stem}-{}-{}{suffix}",
        epoch_millis(),
        NEXT_STAGE.fetch_add(1, Ordering::Relaxed)
    ))
}
pub(crate) fn weight_receipt_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.resource.json",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}
/// The receipt `bytes` of a weight whose file is the same and now tells the modified time `now`
/// instead of `before` (nanoseconds); `None` when it was for another file or needs no change.
pub(crate) fn weight_receipt_at(bytes: &[u8], size: u64, before: u64, now: u64) -> Option<Vec<u8>> {
    let mut receipt: WeightReceipt = serde_json::from_slice(bytes).ok()?;
    let valid = receipt.size == size && receipt.modified_nanos == u128::from(before) && before != now;
    receipt.modified_nanos = now.into();
    valid.then(|| serde_json::to_vec_pretty(&receipt).ok()).flatten()
}
fn weight_entry(path: &Path, receipt: Option<WeightReceipt>) -> ResourceResult<InstalledWeight> {
    let meta = fs::metadata(path)?;
    let receipt = receipt.filter(|r| r.size == meta.len() && r.modified_nanos == modified_nanos(&meta));
    Ok(InstalledWeight {
        path: path.into(),
        size: meta.len(),
        model_name: read_weight_model_name(path),
        catalog_model_id: receipt.as_ref().and_then(|r| r.catalog_model_id.clone()),
        sha256: receipt.map(|r| r.sha256),
    })
}
fn directory_size(directory: &Path) -> ResourceResult<u64> {
    let mut total: u64 = 0;
    for path in read_dirs(directory)? {
        let meta = fs::symlink_metadata(&path)?;
        total = total.saturating_add(if meta.is_dir() {
            directory_size(&path)?
        } else if meta.is_file() {
            meta.len()
        } else {
            0
        });
    }
    Ok(total)
}
fn clean_cache(directory: &Path, include_partial: bool) -> ResourceResult<u64> {
    let mut freed: u64 = 0;
    for path in read_dirs(directory)? {
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            freed = freed.saturating_add(clean_cache(&path, include_partial)?);
            let _ = fs::remove_dir(&path);
        } else if include_partial || !path.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".part")) {
            fs::remove_file(&path)?;
            if meta.is_file() {
                freed = freed.saturating_add(meta.len());
            }
        }
    }
    Ok(freed)
}

/// [`fs::hard_link`], except where a unit test makes its thread's drive one without hard links.
pub(crate) fn hard_link(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if placing_without_hard_links::NO_HARD_LINKS.with(std::cell::Cell::get) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    fs::hard_link(from, to)
}

#[cfg(all(test, any(target_os = "linux", target_os = "android", target_os = "macos", windows)))]
mod renaming_without_replacing {
    use super::*;
    use std::io::{Error, ErrorKind};

    /// The system's "not done" error codes on this system: unsupported, a file at the target (two
    /// codes on Windows), access refused.
    #[cfg(unix)]
    const CODES: ([i32; 2], [i32; 1], i32) = ([libc::EINVAL, libc::ENOSYS], [libc::EEXIST], libc::EACCES);
    #[cfg(windows)]
    const CODES: ([i32; 2], [i32; 2], i32) = {
        use windows_sys::Win32::Foundation::*;
        ([ERROR_NOT_SUPPORTED as i32, ERROR_INVALID_FUNCTION as i32], [ERROR_ALREADY_EXISTS as i32, ERROR_FILE_EXISTS as i32], ERROR_ACCESS_DENIED as i32)
    };

    /// Where the system or the drive cannot rename without replacing, placing falls back to
    /// copying at the target; a file at the target is `AlreadyExists`; refused access fails.
    #[test]
    fn only_an_unsupported_rename_falls_back() {
        let (unsupported, exists, denied) = CODES;
        for code in unsupported {
            assert_eq!(no_replace_failure(Error::from_raw_os_error(code)).kind(), ErrorKind::Unsupported, "{code}");
        }
        for code in exists {
            assert_eq!(no_replace_failure(Error::from_raw_os_error(code)).kind(), ErrorKind::AlreadyExists, "{code}");
        }
        let refused = no_replace_failure(Error::from_raw_os_error(denied));
        assert_eq!((refused.kind(), refused.raw_os_error()), (ErrorKind::PermissionDenied, Some(denied)));
    }
}

#[cfg(test)]
mod placing_without_hard_links {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        /// This thread's files are put into place as on a drive without hard links (exFAT, FAT).
        pub(super) static NO_HARD_LINKS: Cell<bool> = const { Cell::new(false) };
        /// This thread's copies into place are stopped once their first chunk is written.
        pub(super) static STOP_AFTER_FIRST_CHUNK: Cell<bool> = const { Cell::new(false) };
    }

    /// Sets the stop once something is written through it.
    pub(super) struct StopAfterFirstWrite<'a, W> {
        pub inner: W,
        pub cancel: &'a AtomicBool,
    }

    impl<W: Write> Write for StopAfterFirstWrite<'_, W> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let written = self.inner.write(bytes)?;
            self.cancel.store(true, Ordering::Relaxed);
            Ok(written)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.inner.flush()
        }
    }

    fn without_hard_links<T>(run: impl FnOnce() -> T) -> T {
        NO_HARD_LINKS.with(|c| c.set(true));
        let out = run();
        NO_HARD_LINKS.with(|c| c.set(false));
        out
    }

    /// Every file under `dir`, relative to it, with its length.
    fn files(dir: &Path) -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(next) = stack.pop() {
            let Ok(entries) = fs::read_dir(&next) else { continue };
            for entry in entries.flatten() {
                let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
                if meta.is_dir() {
                    stack.push(entry.path());
                } else {
                    out.push((entry.path().strip_prefix(dir).unwrap().to_path_buf(), meta.len()));
                }
            }
        }
        out.sort();
        out
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// The process ends while a weight is copied into place: what it leaves under the weights
    /// folder (taken at an instant of the copy, as a crash would leave it) is not offered as a
    /// weight when the store is opened again. The copy that runs to its end leaves the whole file.
    #[test]
    fn a_weight_copy_cut_off_midway_is_not_offered() {
        let temp = tempfile::tempdir().unwrap();
        let store = ResourceStore::new(temp.path().join("resources"));
        fs::create_dir_all(store.weights_dir()).unwrap();
        let staged = temp.path().join("big.bin.gz");
        let bytes: Vec<u8> = (0..256u32 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
        fs::write(&staged, &bytes).unwrap();
        let target = store.weights_dir().join("big.bin.gz");
        let (placed, cut) = std::thread::scope(|s| {
            let place = s.spawn(|| without_hard_links(|| place_new(&staged, &target, None)));
            let mut cut = None;
            while cut.is_none() && !place.is_finished() {
                cut = files(&store.weights_dir()).into_iter().find(|(_, len)| *len < bytes.len() as u64);
            }
            (place.join().unwrap(), cut)
        });
        placed.unwrap();
        assert!(fs::read(&target).unwrap() == bytes, "the finished copy is whole");
        let (name, len) = cut.expect("the copy was seen under way");

        let reopened = ResourceStore::new(temp.path().join("after a crash"));
        let left = reopened.weights_dir().join(&name);
        fs::create_dir_all(left.parent().unwrap()).unwrap();
        fs::write(&left, &bytes[..len as usize]).unwrap();
        let weights = reopened.inventory().unwrap().weights;
        assert!(weights.is_empty(), "{name:?} ({len} bytes) is offered: {weights:?}");
    }

    /// Putting a file into place never removes a file already there, whatever its name (a Java
    /// weight kept under its own name can look like a copy under way, `model.placing-0-1`).
    #[test]
    fn files_in_place_are_never_removed_by_placing_another() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("weights");
        fs::create_dir_all(&dir).unwrap();
        let published = ["model.placing-0-1", "a.bin.gz.placing-12-1", "b.cfg.placing-99999999-3", "a.bin.gz"];
        for name in published {
            fs::write(dir.join(name), name).unwrap();
        }
        let staged = temp.path().join("new.bin.gz");
        fs::write(&staged, b"new weight").unwrap();

        without_hard_links(|| place_new(&staged, &dir.join("new.bin.gz"), None)).unwrap();

        for name in published {
            assert_eq!(fs::read(dir.join(name)).unwrap(), name.as_bytes(), "{name}");
        }
        assert_eq!(fs::read(dir.join("new.bin.gz")).unwrap(), b"new weight");
        assert_eq!(files(&dir).len(), published.len() + 1, "{:?}", files(&dir));
    }

    /// Generating configs where the drive has no hard links never removes a file that was there:
    /// not in a folder named like the scratch folder (this one's name or the earlier `.placing`)
    /// beside the config, nor in such a folder the config itself goes into.
    #[test]
    fn placing_beside_or_inside_a_folder_named_like_the_scratch_folder_removes_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("engine");
        let theirs = [".placing/12-1", ".placing/notes.txt", ".lizzieyzy-placing/notes.txt", ".lizzieyzy-placing/12-x", ".lizzieyzy-placing/sub/12-1"];
        for name in theirs {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, name).unwrap();
        }
        let configs = ["analysis.cfg", ".placing/analysis.cfg", ".lizzieyzy-placing/analysis.cfg"];

        without_hard_links(|| configs.iter().try_for_each(|name| create_file_once(&dir.join(name), name.as_bytes()))).unwrap();

        for name in theirs.iter().chain(&configs) {
            assert_eq!(fs::read(dir.join(name)).unwrap(), name.as_bytes(), "{name}");
        }
        assert_eq!(files(&dir).len(), theirs.len() + configs.len(), "{:?}", files(&dir));
    }

    /// A copy under way that an ended process left behind under the very name this process is
    /// about to use (its process number reused) is no `analysis.cfg`: repairing the missing
    /// config still creates it from the template.
    #[test]
    fn a_copy_left_under_the_name_about_to_be_used_does_not_count_as_the_config() {
        let temp = tempfile::tempdir().unwrap();
        let store = ResourceStore::new(temp.path().join("resources"));
        let configs = store.gtp_config().parent().unwrap().to_path_buf();
        fs::create_dir_all(configs.join(SCRATCH)).unwrap();
        fs::write(store.gtp_config(), b"# gtp").unwrap();
        let (pid, next) = (std::process::id(), NEXT_STAGE.load(Ordering::Relaxed));
        for n in next..next + 64 {
            fs::write(configs.join(format!("analysis.cfg.placing-{pid}-{n}")), b"left").unwrap();
            fs::write(configs.join(SCRATCH).join(format!("{pid}-{n}")), b"left").unwrap();
        }

        let repaired = without_hard_links(|| store.repair_analysis_config()).unwrap();

        assert_eq!(repaired, store.analysis_config());
        assert_eq!(fs::read(&repaired).unwrap(), ANALYSIS_EXAMPLE);
    }

    #[cfg(unix)]
    #[test]
    fn java_copy_without_hard_links_rolls_back_an_implicit_shared_config() {
        use crate::java_import::{self, engine_files, JavaSource};
        let temp = tempfile::tempdir().unwrap();
        let java = temp.path().join("java");
        fs::create_dir_all(java.join("bin")).unwrap();
        fs::write(java.join("bin/katago"), b"engine").unwrap();
        fs::write(java.join("gtp.cfg"), b"source").unwrap();
        std::os::unix::fs::symlink("../gtp.cfg", java.join("bin/default.cfg")).unwrap();
        fs::write(java.join("config.txt"), br#"{"leelaz":{"engine-settings-list":[{"name":"Test","command":"bin/katago gtp -config gtp.cfg"}]}}"#).unwrap();
        let store = ResourceStore::new(temp.path().join("resources"));
        let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
        let catalog = Catalog::embedded().unwrap();
        let plan = engine_files::plan(&candidate.engine_files, &[(0, "test".into())], &store, &catalog).unwrap();
        let staged = plan.stage(&AtomicBool::new(false), |_, _| {}).unwrap();
        assert!(without_hard_links(|| staged.commit(&store, &catalog)).is_err());
        assert!(!store.root().join("java-import").exists());
        assert_eq!(fs::read(java.join("bin/default.cfg")).unwrap(), b"source");
    }

    #[test]
    fn java_copy_without_hard_links_keeps_the_existing_config_and_records_the_weight() {
        use crate::java_import::{self, engine_files, JavaSource};
        let temp = tempfile::tempdir().unwrap();
        let java = temp.path().join("java");
        fs::create_dir_all(java.join("bin")).unwrap();
        fs::write(java.join("bin/katago"), b"engine").unwrap();
        fs::write(java.join("net.bin.gz"), b"weight").unwrap();
        fs::write(java.join("gtp.cfg"), b"source").unwrap();
        fs::write(java.join("config.txt"), br#"{"leelaz":{"engine-settings-list":[{"name":"Test","command":"bin/katago gtp -model net.bin.gz -config gtp.cfg"}]}}"#).unwrap();
        let store = ResourceStore::new(temp.path().join("resources"));
        let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
        let profile = &candidate.mapped.engines.as_ref().unwrap()[0].profile;
        let catalog = Catalog::embedded().unwrap();
        let plan = engine_files::plan(&candidate.engine_files, &[(0, profile.id.clone())], &store, &catalog).unwrap();
        let staged = plan.stage(&AtomicBool::new(false), |_, _| {}).unwrap();
        store.folder().make_dir(&store.folder().path.join(CONFIGS)).unwrap();
        create_file_once(&store.gtp_config(), b"existing").unwrap();
        let copied = without_hard_links(|| staged.commit(&store, &catalog)).unwrap();
        let command = copied.rewrite(0, &profile.command).unwrap();
        copied.keep();
        let tokens = crate::engine::gtp::split_command(&command);
        assert_eq!(fs::read(&tokens[0]).unwrap(), b"engine");
        assert_eq!(fs::read(&tokens[3]).unwrap(), b"weight");
        assert_eq!(fs::read(&tokens[5]).unwrap(), b"source");
        assert_eq!(fs::read(store.gtp_config()).unwrap(), b"existing");
        assert_eq!(store.inventory().unwrap().weights[0].sha256, Some(sha256_file(Path::new(&tokens[3])).unwrap()));
    }

    /// Where the drive has no hard links, an imported weight or HumanSL model is copied into
    /// place; stopping the import once that copy has begun ends it stopped, with nothing left:
    /// neither at its destination nor a copy under way.
    #[test]
    fn stopping_an_import_while_it_is_copied_into_place_leaves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let catalog = crate::resources::Catalog::embedded().unwrap();
        let store = ResourceStore::new(temp.path().join("resources"));
        let human = catalog.model("humansl-b18c384nbt-v0").unwrap();
        let bytes: Vec<u8> = (0..1_200_000u32).map(|i| (i % 251) as u8).collect();
        for weight in [true, false] {
            let (name, folder) = if weight { ("big.onnx", store.weights_dir()) } else { ("big human.bin.gz", store.human_sl_models_dir()) };
            let source = temp.path().join(name);
            fs::write(&source, &bytes).unwrap();
            let destination = folder.join(name);
            let cancel = AtomicBool::new(false);
            STOP_AFTER_FIRST_CHUNK.with(|c| c.set(true));
            let result = without_hard_links(|| {
                if weight {
                    store.import_weight(&catalog, &source, &cancel).map(|_| ())
                } else {
                    store.import_human_sl_model(human, &source, &cancel).map(|_| ())
                }
            });
            STOP_AFTER_FIRST_CHUNK.with(|c| c.set(false));
            assert!(matches!(result, Err(ResourceError::Cancelled)), "{name}: {result:?}");
            assert!(!destination.exists(), "{name}");
            assert!(names(&folder).is_empty(), "{name}: {:?}", files(&folder));
        }
        assert!(store.inventory().unwrap().weights.is_empty());
    }
}

#[cfg(test)]
mod package_rollback {
    use super::*;
    type Hook = fn(&Path, &AtomicBool);
    thread_local! {
        pub(super) static PLACED: std::cell::Cell<Option<Hook>> = const { std::cell::Cell::new(None) };
        pub(super) static BEFORE_MOVE: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
    }
    fn package(root: &Path, engine: &[u8]) -> (Catalog, PathBuf) {
        let archive = root.join("engine.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        for (name, data) in [("katago", engine), ("default_gtp.cfg", b"gtp"), ("analysis_example.cfg", b"analysis")] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        let mut catalog = Catalog::embedded().unwrap();
        let asset = catalog.assets.get_mut("linux-cpu").unwrap();
        asset.sha256 = sha256_file(&archive).unwrap();
        asset.size_bytes = fs::metadata(&archive).unwrap().len();
        asset.executable_sha256 = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(engine));
        asset.executable_size_bytes = engine.len() as u64;
        (catalog, archive)
    }
    #[test]
    fn failed_install_preserves_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let store = ResourceStore::new(dir.path().join("resources"));
        let (catalog, archive) = package(dir.path(), b"engine");
        PLACED.set(Some(|gtp, _| {
            fs::remove_file(gtp).unwrap();
            fs::write(gtp, b"mine").unwrap();
            fs::create_dir(gtp.with_file_name("analysis.cfg")).unwrap();
        }));
        let result = store.install_package(&catalog, "linux-cpu", &archive, ResourceSource::Import, None, &AtomicBool::new(false));
        assert!(result.unwrap_err().to_string().contains("analysis.cfg"));
        assert!(store.inventory().unwrap().packages.is_empty());
        assert_eq!(fs::read(store.gtp_config()).unwrap(), b"mine");
    }

    #[test]
    fn rollback_keeps_files_still_open_for_writing() {
        thread_local! {
            static WRITER: std::cell::RefCell<Option<File>> = const { std::cell::RefCell::new(None) };
        }
        for copy in [false, true] {
            placing_without_hard_links::NO_HARD_LINKS.set(copy);
            for cancel in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let store = ResourceStore::new(dir.path().join("resources"));
                let (catalog, archive) = package(dir.path(), b"engine");
                let install = || store.install_package(&catalog, "linux-cpu", &archive, ResourceSource::Import, None, &AtomicBool::new(false));
                let old = install().unwrap();
                // Only the original directory has this file, even when the archive is identical.
                let marker = old.directory.join("local.txt");
                fs::write(&marker, b"original installation").unwrap();
                let receipt = old.directory.join("resource.json");
                let original = fs::read(&receipt).unwrap();
                fs::remove_file(store.gtp_config()).unwrap();
                fs::remove_file(store.analysis_config()).unwrap();
                let (path, hook): (_, Hook) = if cancel {
                    (store.analysis_config(), |path, stop| {
                        if path.ends_with("analysis.cfg") {
                            WRITER.set(Some(OpenOptions::new().append(true).open(path).unwrap()));
                            stop.store(true, Ordering::Relaxed);
                        }
                    })
                } else {
                    (store.gtp_config(), |path, _| {
                        WRITER.set(Some(OpenOptions::new().append(true).open(path).unwrap()));
                        fs::create_dir(path.with_file_name("analysis.cfg")).unwrap();
                    })
                };
                PLACED.set(Some(hook));
                let result = install();
                PLACED.set(None);
                // Even an edit that lands after the last content check must remain accessible.
                let mut writer = WRITER.take().unwrap();
                writer.write_all(b"my edit").unwrap();
                writer.sync_all().unwrap();
                assert!(fs::read(&path).unwrap().ends_with(b"my edit"));
                assert_eq!(same_file::Handle::from_file(writer).unwrap(), same_file::Handle::from_path(&path).unwrap());
                let ResourceError::KeptConfigs { cause, names } = result.unwrap_err() else { panic!("missing rollback report") };
                if cancel {
                    assert!(matches!(*cause, ResourceError::Cancelled));
                    if cfg!(any(target_os = "linux", windows)) {
                        assert_eq!(names, ["analysis.cfg"]);
                        assert!(!store.gtp_config().exists());
                    } else {
                        assert_eq!(names, ["gtp.cfg", "analysis.cfg"]);
                        assert_eq!(fs::read(store.gtp_config()).unwrap(), b"gtp");
                    }
                } else {
                    assert!(matches!(*cause, ResourceError::ConfigBlocked(_)));
                    assert_eq!(names, ["gtp.cfg"]);
                }
                assert_eq!(fs::read(&receipt).unwrap(), original);
                assert_eq!(fs::read(&marker).unwrap(), b"original installation");
                assert_eq!(fs::read(old.executable).unwrap(), b"engine");
                let inventory = store.inventory().unwrap();
                assert_eq!(inventory.packages.len(), 1);
                assert!(inventory.packages[0].usable);
            }
            placing_without_hard_links::NO_HARD_LINKS.set(false);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keeps_new_configs_and_reuses_them_on_retry() {
        for copy in [false, true] {
            placing_without_hard_links::NO_HARD_LINKS.set(copy);
            for cancel in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let store = ResourceStore::new(dir.path().join("resources"));
                let (catalog, archive) = package(dir.path(), b"engine");
                let install = || store.install_package(&catalog, "linux-cpu", &archive, ResourceSource::Import, None, &AtomicBool::new(false));
                let gtp = store.gtp_config();
                let analysis = store.analysis_config();
                let hook: Hook = if cancel {
                    |path, stop| {
                        if path.ends_with("analysis.cfg") {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                } else {
                    |path, _| fs::create_dir(path.with_file_name("analysis.cfg")).unwrap()
                };
                PLACED.set(Some(hook));
                let result = install();
                PLACED.set(None);
                let ResourceError::KeptConfigs { cause, names } = result.unwrap_err() else { panic!("missing rollback report") };
                assert!(store.inventory().unwrap().packages.is_empty());
                assert_eq!(fs::read(&gtp).unwrap(), b"gtp");
                if cancel {
                    assert!(matches!(*cause, ResourceError::Cancelled));
                    assert_eq!(names, ["gtp.cfg", "analysis.cfg"]);
                    assert_eq!(fs::read(&analysis).unwrap(), b"analysis");
                } else {
                    assert!(matches!(*cause, ResourceError::ConfigBlocked(_)));
                    assert_eq!(names, ["gtp.cfg"]);
                    fs::remove_dir(&analysis).unwrap();
                }
                fs::write(&gtp, b"mine").unwrap();
                install().unwrap();
                assert_eq!(fs::read(&gtp).unwrap(), b"mine");
                assert_eq!(fs::read(&analysis).unwrap(), b"analysis");
            }
            placing_without_hard_links::NO_HARD_LINKS.set(false);
        }
    }

    #[test]
    fn cancelled_upgrade_checks_each_file_and_restores_the_receipt() {
        for copy in [false, true] {
            for name in ["gtp.cfg", "analysis.cfg"] {
                for change in ["edit", "replace", "late", "both", "unknown", "existing", "none"] {
                    let dir = tempfile::tempdir().unwrap();
                    let store = ResourceStore::new(dir.path().join("resources"));
                    let install = |bytes: &[u8]| {
                        let (catalog, archive) = package(dir.path(), bytes);
                        store.install_package(&catalog, "linux-cpu", &archive, ResourceSource::Download, None, &AtomicBool::new(false))
                    };
                    let old = install(b"original").unwrap();
                    let receipt = old.directory.join("resource.json");
                    let original = fs::read(&receipt).unwrap();
                    let selected = store.gtp_config().with_file_name(name);
                    let other = if name == "gtp.cfg" { store.analysis_config() } else { store.gtp_config() };
                    fs::remove_file(&other).unwrap();
                    if change == "existing" {
                        fs::write(&selected, b"mine").unwrap();
                    } else {
                        fs::remove_file(&selected).unwrap();
                    }
                    placing_without_hard_links::NO_HARD_LINKS.set(copy);
                    CASE.set((name, change));
                    PLACED.set(Some(|path, stop| {
                        let (name, change) = CASE.get();
                        if path.ends_with(name) || change == "both" {
                            match change {
                                "replace" => replace(path),
                                "edit" | "both" => fs::write(path, b"mine").unwrap(),
                                "unknown" => {
                                    fs::remove_file(path).unwrap();
                                    fs::create_dir(path).unwrap();
                                }
                                _ => {}
                            }
                        }
                        if path.ends_with("analysis.cfg") || change == "existing" {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }));
                    BEFORE_MOVE.set(Some(|path| {
                        let (name, change) = CASE.get();
                        if change == "late" && path.ends_with(name) {
                            replace(path);
                        }
                    }));
                    let err = install(b"replacement").unwrap_err();
                    PLACED.set(None);
                    BEFORE_MOVE.set(None);
                    let (cause, names) = match err {
                        ResourceError::KeptConfigs { cause, names } => (*cause, names),
                        err => (err, vec![]),
                    };
                    assert!(matches!(cause, ResourceError::Cancelled));
                    assert_eq!(fs::read(&receipt).unwrap(), original);
                    assert_eq!(fs::read(&old.executable).unwrap(), b"original");
                    assert!(store.inventory().unwrap().packages[0].usable);
                    if !cfg!(any(target_os = "linux", windows)) {
                        if change == "existing" {
                            assert_eq!(names, [other.file_name().unwrap().to_str().unwrap()]);
                        } else {
                            assert_eq!(names, ["gtp.cfg", "analysis.cfg"]);
                        }
                        assert!(other.is_file());
                    } else if change == "both" {
                        assert_eq!(names, ["gtp.cfg", "analysis.cfg"]);
                        assert_eq!(fs::read(&other).unwrap(), b"mine");
                    } else {
                        assert!(!other.exists());
                        if matches!(change, "existing" | "none") {
                            assert!(names.is_empty());
                        } else {
                            assert_eq!(names, [name]);
                        }
                    }
                    if change == "unknown" {
                        assert!(selected.is_dir());
                        fs::remove_dir(&selected).unwrap();
                    } else if change == "none" || (change == "late" && !cfg!(any(target_os = "linux", windows))) {
                        assert_eq!(selected.exists(), !cfg!(any(target_os = "linux", windows)));
                    } else if matches!(change, "late" | "replace") {
                        let witness = selected.with_extension("witness");
                        assert!(same_file::is_same_file(&witness, &selected).unwrap());
                        assert_eq!(fs::read(&selected).unwrap(), fs::read(witness).unwrap());
                    } else {
                        assert_eq!(fs::read(&selected).unwrap(), b"mine");
                    }
                    let kept = fs::read(&selected).ok();
                    let new = install(b"replacement").unwrap();
                    assert_eq!(fs::read(new.executable).unwrap(), b"replacement");
                    if let Some(bytes) = kept {
                        assert_eq!(fs::read(&selected).unwrap(), bytes);
                    }
                    assert!(selected.is_file() && other.is_file());
                    placing_without_hard_links::NO_HARD_LINKS.set(false);
                }
            }
        }
    }

    thread_local! {
        static CASE: std::cell::Cell<(&'static str, &'static str)> = const { std::cell::Cell::new(("", "")) };
    }

    fn replace(path: &Path) {
        let bytes = fs::read(path).unwrap();
        fs::remove_file(path).unwrap();
        fs::write(path, bytes).unwrap();
        fs::hard_link(path, path.with_extension("witness")).unwrap();
    }
}
