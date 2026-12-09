//! Java `KataGoExperimentalBackendInstaller.installArchive`, secure extraction and weight import.
//! Every replacement is prepared beside its destination before an installed directory is moved.
use super::{
    check_cancel, invalid, is_runtime_license, read_weight_model_name, sha256_file, should_extract_runtime_dll,
    verify_file, Asset, Catalog, ExperimentalBackend, ResourceError, ResourceResult, RuntimePackage,
};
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
    fn new(target: &Path) -> ResourceResult<Self> {
        let parent = target.parent().ok_or_else(|| invalid("Invalid resource destination"))?;
        fs::create_dir_all(parent)?;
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
    root: PathBuf,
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
    /// Pass `Storage::resources_dir`; nothing outside this root is scanned.
    pub fn new(resources_dir: impl Into<PathBuf>) -> Self {
        Self {
            root: resources_dir.into(),
        }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("downloads")
    }
    pub fn weights_dir(&self) -> PathBuf {
        self.root.join("weights")
    }
    pub fn human_sl_models_dir(&self) -> PathBuf {
        self.root.join("human-sl-models")
    }
    pub fn runtime_dir(&self) -> PathBuf {
        self.root.join("runtime/nvidia")
    }
    pub fn runtime_downloads_dir(&self) -> PathBuf {
        self.runtime_dir().join("downloads")
    }
    pub fn gtp_config(&self) -> PathBuf {
        self.root.join("configs/gtp.cfg")
    }
    pub fn analysis_config(&self) -> PathBuf {
        self.root.join("configs/analysis.cfg")
    }
    /// 快速曲线轻量模型 (Java `quick-analysis-models/`), apart from the weights list.
    pub fn quick_models_dir(&self) -> PathBuf {
        self.root.join("quick-analysis-models")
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
                .root
                .join("engines")
                .join(format!("{}-{digest}", backend.install_dir())))
        } else {
            Ok(self.root.join("engines").join(format!("{}-{digest}", asset.id)))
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
        let stage = Staging::new(&target)?;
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
        let config_stage = Staging::new(&self.root.join("configs"))?;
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
                copy_file(&source, &staged, cancel)?;
                pending_configs.push((staged, destination));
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
            fs::create_dir_all(self.root.join("configs"))?;
            for (staged, destination) in &pending_configs {
                check_cancel(cancel)?;
                // Created only where nothing is ([`place_new`]), preserving even a concurrent user edit.
                // A place taken by something that is gone again when looked at is tried again;
                // one that keeps coming and going fails the install like any other obstacle.
                let mut attempts = 0;
                loop {
                    match place_new(staged, destination, Some(cancel)) {
                        Ok(()) => {
                            written_configs.push(destination.clone());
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
            for config in written_configs {
                let _ = fs::remove_file(config);
            }
            restore(&target, backup.as_deref())?;
            return Err(error);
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
        create_file_once(&target, &self.analysis_template()?)?;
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
    /// Puts the verified file `staged` (SHA-256 `digest`) into the weights folder as `name`, as
    /// 导入自定义权重 does ([`Self::import_weight`]: a taken name gets a number), and records it.
    /// Returns the weight, its receipt file and the bytes that receipt file had before (a receipt
    /// left without its weight), for the caller to take back.
    pub(crate) fn add_weight(&self, catalog: &Catalog, staged: &Path, name: &str, digest: String) -> ResourceResult<(PathBuf, PathBuf, Option<Vec<u8>>)> {
        let extension = weight_extension_len(name).ok_or(ResourceError::UnsupportedWeight)?;
        let directory = self.weights_dir();
        fs::create_dir_all(&directory)?;
        let target = unique_weight_target(&directory, name, extension);
        let receipt = weight_receipt_path(&target);
        let earlier = fs::read(&receipt).ok();
        place_new(staged, &target, None)?;
        if let Err(error) = self.record_weight_digest(catalog, &target, digest) {
            let _ = fs::remove_file(&target);
            return Err(error);
        }
        Ok((target, receipt, earlier))
    }
    /// Puts the verified HumanSL model `staged` into the HumanSL folder as `name` (a taken name
    /// gets `_1`, `_2`, … as [`Self::import_human_sl_model`] does).
    pub(crate) fn add_human_sl_model(&self, staged: &Path, name: &str) -> ResourceResult<PathBuf> {
        let directory = self.human_sl_models_dir();
        fs::create_dir_all(&directory)?;
        let target = unique_human_sl_target(&directory, name);
        place_new(staged, &target, None)?;
        Ok(target)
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
        fs::create_dir_all(&directory)?;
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
        fs::create_dir_all(&directory)?;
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
        write_json(&weight_receipt_path(path), &receipt)?;
        Ok(receipt)
    }
    /// Inventory never hashes large weights. A receipt is trusted only for unchanged size/mtime.
    pub fn inventory(&self) -> ResourceResult<ResourceInventory> {
        let mut inventory = ResourceInventory::default();
        let engines = self.root.join("engines");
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
        let stage = Staging::new(&target)?;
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
                    fs::create_dir_all(destination.parent().expect("runtime parent"))?;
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
            fs::create_dir_all(&target)?;
            continue;
        }
        // Reject ambiguous case-colliding paths as well as duplicate executable entries.
        if !seen.insert(relative.to_string_lossy().to_lowercase()) {
            return Err(invalid("Archive has duplicate paths"));
        }
        fs::create_dir_all(target.parent().expect("extraction parent"))?;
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
fn copy_file(source: &Path, destination: &Path, cancel: &AtomicBool) -> ResourceResult<()> {
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new().create_new(true).write(true).open(destination)?;
    copy_stream(&mut input, &mut output, cancel)?;
    output.sync_all()?;
    Ok(())
}
fn copy_tree(source: &Path, destination: &Path, skip: Option<&str>, cancel: &AtomicBool) -> ResourceResult<()> {
    fs::create_dir_all(destination)?;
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
fn atomic_write(path: &Path, bytes: &[u8]) -> ResourceResult<()> {
    fs::create_dir_all(path.parent().ok_or_else(|| invalid("No resource parent directory"))?)?;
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

/// Writes `path` unless it exists (config files belong to the user once created).
pub fn create_file_once(path: &Path, bytes: &[u8]) -> ResourceResult<()> {
    fs::create_dir_all(path.parent().ok_or_else(|| invalid("No resource parent directory"))?)?;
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
/// under a name of its own ([`PLACING`], which no inventory offers), made durable, and only then
/// given the target's name by a rename that never replaces, so a process that ends mid-copy leaves
/// no partial file at `target`. Where the file system cannot rename without replacing, the copy is
/// made at `target` itself, as before. What an ended process left under such names in the target's
/// folder is removed.
pub(crate) fn place_new(staged: &Path, target: &Path, cancel: Option<&AtomicBool>) -> ResourceResult<()> {
    match fs::hard_link(staged, target) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {}
        result => return Ok(result?),
    }
    if fs::symlink_metadata(target).is_ok() {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into());
    }
    if let Some(dir) = target.parent() {
        remove_left_placings(dir);
    }
    let temp = sibling_path(target, PLACING);
    let placed = copy_whole(staged, &temp, cancel).and_then(|()| match rename_no_replace(&temp, target) {
        Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
            fs::remove_file(&temp)?;
            copy_whole(staged, target, cancel)
        }
        other => Ok(other?),
    });
    if placed.is_err() {
        let _ = fs::remove_file(&temp);
    }
    placed
}
/// What the name of a copy being put into place has after its target's ([`place_new`]).
const PLACING: &str = "placing";
/// Whether `name` is that of a copy [`place_new`] was putting into place in another process (one
/// that ended before finishing it): `<target>.placing-<process>-<n>`.
fn left_placing(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.rsplit_once(&format!(".{PLACING}-"))
        .and_then(|(target, rest)| (!target.is_empty()).then_some(rest))
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(process, n)| digits(process) && digits(n) && process != std::process::id().to_string())
}
/// Removes from `dir` the copies [`left_placing`] names; one that cannot be removed stays.
fn remove_left_placings(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if left_placing(&entry.file_name().to_string_lossy()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}
/// Copies the file `from` to `to`, where nothing may be, with its permissions and modified time,
/// on disk when done; stopped once `cancel` is set. A copy that stops or fails is removed.
fn copy_whole(from: &Path, to: &Path, cancel: Option<&AtomicBool>) -> ResourceResult<()> {
    let mut input = File::open(from)?;
    let meta = input.metadata()?;
    let mut output = OpenOptions::new().write(true).create_new(true).open(to)?;
    let copied = (|| -> ResourceResult<()> {
        match cancel {
            Some(cancel) => copy_stream(&mut input, &mut output, cancel)?,
            None => {
                std::io::copy(&mut input, &mut output)?;
            }
        }
        output.set_permissions(meta.permissions())?;
        if let Ok(modified) = meta.modified() {
            output.set_modified(modified)?;
        }
        output.sync_all()?;
        Ok(())
    })();
    if copied.is_err() {
        drop(output);
        let _ = fs::remove_file(to);
    }
    copied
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
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => Err(std::io::ErrorKind::Unsupported.into()),
        _ => Err(e),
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
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::EINVAL | libc::ENOTSUP) => Err(std::io::ErrorKind::Unsupported.into()),
        _ => Err(e),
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
        Err(std::io::Error::last_os_error())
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
fn weight_extension_len(name: &str) -> Option<usize> {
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
fn weight_receipt_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.resource.json",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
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

#[cfg(all(test, target_os = "linux"))]
mod placing_without_hard_links {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    /// A folder on another file system than `dir`'s, where a file staged in it cannot be hard
    /// linked into `dir` (as on an exFAT drive) and is copied instead.
    fn elsewhere(dir: &Path) -> tempfile::TempDir {
        let device = |p: &Path| fs::metadata(p).unwrap().dev();
        let place = [Path::new("/dev/shm"), Path::new(env!("CARGO_MANIFEST_DIR"))]
            .into_iter()
            .find(|p| p.is_dir() && device(p) != device(dir))
            .expect("a file system other than the temporary folder's");
        tempfile::tempdir_in(place).unwrap()
    }

    /// The process ends while a weight is copied into place: what it leaves in the weights folder
    /// (taken at an instant of the copy, as a crash would leave it) is not offered as a weight when
    /// the store is opened again. The copy that runs to its end leaves the whole file.
    #[test]
    fn a_weight_copy_cut_off_midway_is_not_offered() {
        let temp = tempfile::tempdir().unwrap();
        let other = elsewhere(temp.path());
        let store = ResourceStore::new(temp.path().join("resources"));
        fs::create_dir_all(store.weights_dir()).unwrap();
        let staged = other.path().join("big.bin.gz");
        let bytes: Vec<u8> = (0..256u32 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
        fs::write(&staged, &bytes).unwrap();
        let target = store.weights_dir().join("big.bin.gz");
        let (placed, cut) = std::thread::scope(|s| {
            let place = s.spawn(|| place_new(&staged, &target, None));
            let mut cut = None;
            while cut.is_none() && !place.is_finished() {
                cut = fs::read_dir(store.weights_dir()).unwrap().flatten().find_map(|entry| {
                    let len = entry.metadata().ok()?.len();
                    (len < bytes.len() as u64).then(|| (entry.file_name(), len))
                });
            }
            (place.join().unwrap(), cut)
        });
        placed.unwrap();
        assert!(fs::read(&target).unwrap() == bytes, "the finished copy is whole");
        let (name, len) = cut.expect("the copy was seen under way");

        let reopened = ResourceStore::new(temp.path().join("after a crash"));
        fs::create_dir_all(reopened.weights_dir()).unwrap();
        fs::write(reopened.weights_dir().join(&name), &bytes[..len as usize]).unwrap();
        let weights = reopened.inventory().unwrap().weights;
        assert!(weights.is_empty(), "{name:?} ({len} bytes) is offered: {weights:?}");
    }

    /// A copy an ended process left on the way into place is removed when the next file is copied
    /// into that folder; files merely named like one (another purpose, no process number, this
    /// process's own) are kept.
    #[test]
    fn copies_an_ended_process_left_are_removed_and_nothing_else() {
        let temp = tempfile::tempdir().unwrap();
        let other = elsewhere(temp.path());
        let dir = temp.path().join("weights");
        fs::create_dir_all(&dir).unwrap();
        let own = format!("c.bin.gz.placing-{}-7", std::process::id());
        let kept = ["a.bin.gz.placing-x-1", "a.bin.gz.importing-12-1", ".placing-12-1", "a.bin.gz.placing-12", own.as_str(), "a.bin.gz"];
        for name in kept.iter().chain(&["a.bin.gz.placing-12-1", "b.cfg.placing-99999999-3"]) {
            fs::write(dir.join(name), b"left").unwrap();
        }
        let staged = other.path().join("new.bin.gz");
        fs::write(&staged, b"new weight").unwrap();

        place_new(&staged, &dir.join("new.bin.gz"), None).unwrap();

        let mut left: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut expected: Vec<_> = kept.iter().chain(&["new.bin.gz"]).map(|n| n.to_string()).collect();
        expected.sort();
        assert_eq!(left, expected);
        assert_eq!(fs::read(dir.join("new.bin.gz")).unwrap(), b"new weight");
    }
}
