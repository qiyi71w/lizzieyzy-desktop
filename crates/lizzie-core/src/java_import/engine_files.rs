//! The import's choice to copy the Java engine files: the engine programs, weights and engine
//! configs that imported engines (and a customized local 精析 command) use from the Java work
//! directory or the given Java program folder (the two roots) come into this product's resources
//! directory, so the engines keep working once the Java program is gone. Where a file really is,
//! links and `..` resolved, decides whether it is in the roots (themselves taken as they really
//! are): files outside them, also through a link in them, keep their paths and are not copied;
//! the Java files are only read.
//!
//! - Program (the command's program, or the file of `-jar`): the folder holding it is copied
//!   whole to `java-import/engines/<folder name>-<short hash of its path>/`, once for all engines
//!   using it. A program right in one of the roots brings only itself and the libraries beside
//!   it, not the whole Java folder. Copied engines are external KataGo engines here: the 引擎包
//!   list, its updates and repairs only know the packages under `engines/`.
//! - Config (`-config`): one with the content Java ships ([`JAVA_GTP_CONFIGS`],
//!   [`JAVA_ANALYSIS_CONFIGS`]) is replaced by this product's config for the same use, which is
//!   created when missing (and never written over afterwards); any other is copied to
//!   `java-import/configs/<engine id>/` (an id that is no plain file name is hashed), configs of
//!   one name there getting `-2`, `-3`, … before their extension.
//! - Weight (`-model` and the other model options): one with the SHA-256 of a catalog model is
//!   this product's copy of that model (copied in under the model's file name when missing); any
//!   other comes into `weights/` as 导入自定义权重 brings it (unless a weight there has its
//!   SHA-256). A file inside a copied program folder is used from the copy. Paths that lead to
//!   one file are that one file: it is copied once and every command names the one copy.
//!
//! [`survey`] notes, while reading, which files of each engine are in the roots. [`plan`] says
//! what copying takes against the resources directory and the Java files as they are; a config
//! is classified by its content then. [`CopyPlan::stage`] copies off the workbench into a new
//! staging folder of the resources directory, with progress and cancellation, and checks that
//! the files the plan does not copy (a shipped config, a weight this product has) still have the
//! content it was classified by. [`Staged::commit`] takes the resources directory's import lock,
//! checks that the files of this product the plan uses are still there, and moves the files into
//! place as part of the import's one change. Dropping a [`Staged`] removes the staging folder;
//! dropping a [`Committed`] before [`Committed::keep`] takes everything back, and only then lets
//! another import (of this or another process) put its files in place, so no import can come to
//! use files a later rollback removes.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use sha2::{Digest, Sha256};

use super::{JavaSource, MappedEngine};
use crate::engine::gtp::split_command;
use crate::resources::{Catalog, ResourceError, ResourceResult, ResourceStore};

/// SHA-256 (of the text with LF line endings) of the GTP config Java ships as
/// `engines/katago/configs/gtp.cfg`: `default_gtp.cfg` of the KataGo packages of the Java release
/// `next-2026-10-01.1` (`katago-source-47aadc08518b-*.zip`, KataGo v1.18.2, the same file in every
/// platform's package; Java B2 `scripts/prepare_katago_source_assets.py` installs it as gtp.cfg).
const JAVA_GTP_CONFIGS: [&str; 1] = ["96e484242c1d4010a11efd6c15291bbc6c682faea5e37f9b25c0f5dcab498d39"];
/// The same for the analysis configs Java ships: `analysis_example.cfg` of those packages
/// (`engines/katago/configs/analysis.cfg`), and Java B2's
/// `src/main/resources/katago/analysis_example.cfg`, which `AnalysisEngineCommandHelper` copies
/// next to the GTP config when `analysis.cfg` is missing.
const JAVA_ANALYSIS_CONFIGS: [&str; 2] = [
    "44d3782d8802697f9d0aaf3f2c2cb8bbabed1f6796ed0858a32868cccae34889",
    "aeab5a694460a1c74018f6fb55b8b8eaa7573ed175ef67ab3a924b21d4d2dd3c",
];
/// Larger files are no engine config Java ships.
const CONFIG_LIMIT: u64 = 1 << 20;
/// The folder of the resources directory holding what Java imports copy.
const IMPORT_DIR: &str = "java-import";
/// The file in [`IMPORT_DIR`] an import holds locked while it puts its files in place.
const LOCK_FILE: &str = ".lock";
/// Shared libraries an engine program right in a Java root loads from beside it.
const LIBRARY_ENDINGS: [&str; 3] = [".dll", ".dylib", ".so"];
/// Options whose value is a weight file (`FILE_PATH_OPTIONS`).
const WEIGHT_OPTIONS: [&str; 4] = ["model", "human-model", "analysis-model", "evaluation-model"];

/// The index [`EngineFiles`] and [`Committed`] give the customized local 精析 command
/// (`ui.analysis-engine-command`), besides the Java indexes of the engines.
pub const ANALYSIS_COMMAND: usize = usize::MAX;
/// The id the 精析 command's changed configs are kept under (`java-import/configs/<id>/`).
pub const ANALYSIS_COMMAND_ID: &str = "analysis-command";

static NEXT_STAGE: AtomicU64 = AtomicU64::new(1);

/// What an engine config Java ships is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Gtp,
    Analysis,
}

#[derive(Clone, Debug, PartialEq)]
enum Role {
    /// The engine program (or its `-jar` file); `whole` unless its folder is one of the roots.
    Program { whole: bool },
    /// A weight, with its SHA-256 when its size is a catalog model's (hashed while reading, off
    /// the workbench; the staging checks it again).
    Weight { digest: Option<String> },
    /// An engine config.
    Config,
}

#[derive(Clone, Debug, PartialEq)]
struct JavaFile {
    /// Where the file really is.
    path: PathBuf,
    /// The paths the command names it by.
    names: Vec<PathBuf>,
    role: Role,
}

/// The two roots: where they really are, and (to tell from a link's target alone that it leads
/// out of them) also as given.
#[derive(Clone, Debug, Default, PartialEq)]
struct Roots {
    real: Vec<PathBuf>,
    named: Vec<PathBuf>,
}

impl Roots {
    fn new(given: &[&Path]) -> Roots {
        let real: Vec<PathBuf> = given.iter().filter_map(|r| fs::canonicalize(r).ok()).collect();
        let mut named: Vec<PathBuf> = real.iter().map(|r| lexical(r)).chain(given.iter().map(|r| lexical(r))).collect();
        named.dedup();
        Roots { real, named }
    }

    /// Where the file `path` names really is, with its metadata, when that is in the roots.
    fn file(&self, path: &Path) -> Option<(PathBuf, fs::Metadata)> {
        let real = fs::canonicalize(path).ok()?;
        if !self.real.iter().any(|r| real.starts_with(r)) {
            return None;
        }
        let meta = fs::metadata(&real).ok().filter(fs::Metadata::is_file)?;
        Some((real, meta))
    }

    /// The same for the link `link`; a target that does not even name a place in the roots is
    /// not looked at.
    fn link(&self, link: &Path) -> Option<(PathBuf, fs::Metadata)> {
        let target = lexical(&link.parent()?.join(fs::read_link(link).ok()?));
        if !self.named.iter().any(|r| target.starts_with(r)) {
            return None;
        }
        self.file(link)
    }
}

/// `path` with `.` and `..` taken as written and Windows' verbatim prefixes (`\\?\C:`,
/// `\\?\UNC\…`) in their plain form, to compare paths without reading the disk.
fn lexical(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => match p.kind() {
                Prefix::VerbatimDisk(d) => out.push(format!("{}:", d as char)),
                Prefix::VerbatimUNC(server, share) => {
                    let mut plain = std::ffi::OsString::from(r"\\");
                    plain.push(server);
                    plain.push(r"\");
                    plain.push(share);
                    out.push(plain);
                }
                _ => out.push(c),
            },
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            _ => out.push(c),
        }
    }
    out
}

/// The files in the Java folders each imported local engine's command names, by Java index, and
/// those of the customized local 精析 command under [`ANALYSIS_COMMAND`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineFiles {
    engines: Vec<(usize, Vec<JavaFile>)>,
    roots: Roots,
}

impl EngineFiles {
    /// Whether the engine of Java index `index` (or [`ANALYSIS_COMMAND`]) uses files in the Java
    /// folders.
    pub fn uses_java_folders(&self, index: usize) -> bool {
        self.engines.iter().any(|(i, _)| *i == index)
    }
}

/// The files each local engine of `engines`, and the local 精析 command `analysis` (given when it
/// is customized and runs here), name in the two roots of `source`. Weights the size of a model
/// of this product's catalog are hashed, to tell later whether they are that model.
pub(super) fn survey(source: &JavaSource, engines: &[MappedEngine], analysis: Option<&str>) -> EngineFiles {
    let given: Vec<&Path> = [Some(source.config_dir.as_path()), source.program_dir.as_deref()].into_iter().flatten().collect();
    let roots = Roots::new(&given);
    let catalog = Catalog::embedded().ok();
    let commands = engines
        .iter()
        .filter(|m| m.profile.ssh.is_none() && m.profile.cloud.is_none())
        .map(|m| (m.java_index, m.profile.command.as_str()))
        .chain(analysis.map(|c| (ANALYSIS_COMMAND, c)));
    let mut out = Vec::new();
    for (index, command) in commands {
        let files = command_files(command, &roots, catalog.as_ref());
        if !files.is_empty() {
            out.push((index, files));
        }
    }
    EngineFiles { engines: out, roots }
}

/// The files in `roots` the command `command` names: its program, the file of `-jar`, configs and
/// weights, each once however many paths name it.
fn command_files(command: &str, roots: &Roots, catalog: Option<&Catalog>) -> Vec<JavaFile> {
    let tokens = split_command(command.trim());
    let mut files: Vec<JavaFile> = Vec::new();
    // The program (no option), then every option's value.
    let named = tokens.first().map(|p| (None, p)).into_iter().chain(tokens.windows(2).filter_map(|w| Some((Some(w[0].strip_prefix('-')?.trim_start_matches('-')), &w[1]))));
    for (option, name) in named {
        let name = Path::new(name);
        let program = match option {
            None | Some("jar") => true,
            Some(o) if o == "config" || WEIGHT_OPTIONS.contains(&o) => false,
            Some(_) => continue,
        };
        if !name.is_absolute() {
            continue;
        }
        let Some((path, _)) = roots.file(name) else { continue };
        if let Some(file) = files.iter_mut().find(|f| f.path == path) {
            if !file.names.iter().any(|n| n == name) {
                file.names.push(name.to_path_buf());
            }
            continue;
        }
        let role = if program {
            Role::Program { whole: !roots.real.iter().any(|r| path.parent() == Some(r.as_path())) }
        } else if option == Some("config") {
            Role::Config
        } else {
            Role::Weight { digest: catalog.and_then(|c| model_digest(c, &path, None)) }
        };
        files.push(JavaFile { path, names: vec![name.to_path_buf()], role });
    }
    files
}

/// What the config `bytes` are for when they are the content of one Java ships: compared with
/// LF line endings, as a checkout or an editor on Windows may have written CRLF.
fn shipped_purpose(bytes: &[u8]) -> Option<Purpose> {
    let digest = format!("{:x}", Sha256::digest(normalized(bytes)));
    if JAVA_GTP_CONFIGS.contains(&digest.as_str()) {
        Some(Purpose::Gtp)
    } else if JAVA_ANALYSIS_CONFIGS.contains(&digest.as_str()) {
        Some(Purpose::Analysis)
    } else {
        None
    }
}

/// The config at `path` with what it is for when it is one Java ships; a config that cannot be
/// read is taken as changed.
fn shipped_config(path: &Path) -> Option<(Purpose, Vec<u8>)> {
    let bytes = config_bytes(path)?;
    Some((shipped_purpose(&bytes)?, bytes))
}

fn config_bytes(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > CONFIG_LIMIT {
        return None;
    }
    fs::read(path).ok()
}

fn normalized(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            continue;
        }
        out.push(*b);
    }
    out
}

/// The SHA-256 of the weight at `path` when its size is that of a model of `catalog` (only then
/// is it hashed), unless `known` already holds it.
fn model_digest(catalog: &Catalog, path: &Path, known: Option<&String>) -> Option<String> {
    let size = fs::metadata(path).ok()?.len();
    if !catalog.models.values().any(|m| m.size_bytes == size) {
        return None;
    }
    known.cloned().or_else(|| crate::resources::sha256_file(path).ok())
}

/// The folder name an engine id gets under `java-import/configs/`: the id when it is a plain file
/// name on every system, else a hash of it (an id from Java's settings may hold anything). A name
/// `taken` by another engine's folder of this import, compared without letter case (one folder on
/// Windows and macOS), gives way to the id's hash, then to a hash of that, until one is free.
fn config_dir_name(id: &str, taken: impl Fn(&str) -> bool) -> String {
    let hash = |s: &str| format!("{:x}", Sha256::digest(s.as_bytes()))[..16].to_string();
    let lower = id.to_ascii_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&lower.as_str())
        || (lower.len() == 4 && (lower.starts_with("com") || lower.starts_with("lpt")) && lower.as_bytes()[3].is_ascii_digit());
    let plain = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let mut name = if plain && !device { id.to_string() } else { hash(id) };
    if taken(&name) {
        name = hash(id);
    }
    while taken(&name) {
        name = hash(&name);
    }
    name
}

/// A program folder to copy: its files (relative path, size, modified time) as they are now.
#[derive(Debug)]
struct FolderCopy {
    source: PathBuf,
    target: PathBuf,
    files: Vec<(PathBuf, u64, Option<std::time::SystemTime>)>,
    /// The target already holds these files (an earlier import copied them): nothing to copy.
    reuse: bool,
}

#[derive(Debug)]
enum WeightTarget {
    /// This product's weight of the same SHA-256 (`digest`): a catalog model or an earlier copy.
    Use { path: PathBuf, digest: String },
    /// The catalog model `model`, missing here: copied in under its file name.
    Catalog { model: String },
    /// Any other weight.
    Custom,
}

#[derive(Debug)]
struct WeightCopy {
    source: PathBuf,
    size: u64,
    target: WeightTarget,
}

#[derive(Debug)]
enum ConfigTarget {
    /// This product's config for the same use as the shipped config `purpose`.
    Use { path: PathBuf, purpose: Purpose },
    /// This product's config for the same use, created from `bytes` when the import is applied.
    Prepare { path: PathBuf, purpose: Purpose, bytes: Vec<u8> },
    /// Copied into `dir` (`java-import/configs/<engine id>/`) as `name`; `reuse` when it holds
    /// it already.
    Copy { dir: PathBuf, name: String, reuse: bool },
}

#[derive(Debug)]
struct ConfigCopy {
    engine: usize,
    source: PathBuf,
    size: u64,
    target: ConfigTarget,
}

/// What copying the Java files of some imported engines takes now.
#[derive(Debug)]
pub struct CopyPlan {
    root: PathBuf,
    engines: Vec<usize>,
    folders: Vec<FolderCopy>,
    weights: Vec<WeightCopy>,
    configs: Vec<ConfigCopy>,
    /// Each path the engines name a file by, with where that file really is.
    names: Vec<(PathBuf, PathBuf)>,
    /// The bytes staging copies or writes.
    pub bytes: u64,
}

impl CopyPlan {
    /// Whether no engine has files to copy.
    pub fn is_empty(&self) -> bool {
        self.engines.is_empty()
    }
}

/// The plan for the engines `engines` (Java index, or [`ANALYSIS_COMMAND`], and engine id) of
/// `files`, against the resources directory of `store` and the Java files as they are now.
pub fn plan(files: &EngineFiles, engines: &[(usize, String)], store: &ResourceStore, catalog: &Catalog) -> std::io::Result<CopyPlan> {
    let root = store.root().to_path_buf();
    let chosen: Vec<(&usize, &Vec<JavaFile>, &String)> = files
        .engines
        .iter()
        .filter_map(|(i, f)| engines.iter().find(|(e, _)| e == i).map(|(_, id)| (i, f, id)))
        .collect();
    let names = chosen.iter().flat_map(|(_, files, _)| files.iter()).flat_map(|f| f.names.iter().map(|n| (n.clone(), f.path.clone()))).collect();
    let mut plan = CopyPlan { root: root.clone(), engines: Vec::new(), folders: Vec::new(), weights: Vec::new(), configs: Vec::new(), names, bytes: 0 };
    // Program folders first: a weight inside one is used from the copy. A folder that is one of
    // the roots brings the programs of every engine there and the libraries beside them.
    let mut sources: Vec<(PathBuf, Option<Vec<PathBuf>>)> = Vec::new();
    for (_, files, _) in &chosen {
        for f in files.iter() {
            let Role::Program { whole } = f.role else { continue };
            let source = f.path.parent().expect("an absolute program path has a folder").to_path_buf();
            match sources.iter_mut().find(|(s, _)| *s == source) {
                Some((_, Some(programs))) if !programs.contains(&f.path) => programs.push(f.path.clone()),
                Some(_) => {}
                None => sources.push((source, (!whole).then(|| vec![f.path.clone()]))),
            }
        }
    }
    for (source, programs) in sources {
        let listed = folder_files(&source, programs.as_deref(), &files.roots)?;
        let name = source.file_name().map_or_else(|| "engine".into(), |n| n.to_string_lossy().into_owned());
        let hash = format!("{:x}", Sha256::digest(source.to_string_lossy().as_bytes()));
        let target = root.join(IMPORT_DIR).join("engines").join(format!("{name}-{}", &hash[..8]));
        let reuse = folder_files(&target, None, &Roots::default()).is_ok_and(|there| there == listed);
        if !reuse {
            plan.bytes += listed.iter().map(|(_, size, _)| size).sum::<u64>();
        }
        plan.folders.push(FolderCopy { source, target, files: listed, reuse });
    }
    let in_folder = |plan: &CopyPlan, path: &Path| plan.folders.iter().any(|c| c.files.iter().any(|(rel, _, _)| c.source.join(rel) == path));
    let inventory = store.inventory().map_err(std::io::Error::other)?;
    let mut prepared: Vec<Purpose> = Vec::new();
    // Each engine's config folder name (all ASCII), by engine.
    let mut config_dirs: Vec<(usize, String)> = Vec::new();
    for (index, files, id) in &chosen {
        plan.engines.push(**index);
        for f in files.iter() {
            match &f.role {
                Role::Program { .. } => {}
                Role::Weight { digest } => {
                    if in_folder(&plan, &f.path) || plan.weights.iter().any(|w| w.source == f.path) {
                        continue;
                    }
                    let size = fs::metadata(&f.path)?.len();
                    let digest = model_digest(catalog, &f.path, digest.as_ref());
                    let model = digest.as_ref().and_then(|d| catalog.models.values().find(|m| m.size_bytes == size && m.sha256.eq_ignore_ascii_case(d)));
                    // A weight here of the same size and SHA-256 (an earlier import copied it) is
                    // used rather than copied again; only then is the Java file hashed now.
                    let same = || {
                        let sized: Vec<_> = inventory.weights.iter().filter(|w| w.size == size && w.sha256.is_some()).collect();
                        if sized.is_empty() {
                            return None;
                        }
                        let digest = digest.clone().or_else(|| crate::resources::sha256_file(&f.path).ok())?;
                        let path = sized.into_iter().find(|w| w.sha256.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&digest)))?.path.clone();
                        Some(WeightTarget::Use { path, digest })
                    };
                    let target = match model {
                        Some(m) => match product_model(store, &inventory.weights, m) {
                            Some(path) => WeightTarget::Use { path, digest: m.sha256.clone() },
                            None => WeightTarget::Catalog { model: m.id.clone() },
                        },
                        None => same().unwrap_or(WeightTarget::Custom),
                    };
                    if !matches!(target, WeightTarget::Use { .. }) {
                        plan.bytes += size;
                    }
                    plan.weights.push(WeightCopy { source: f.path.clone(), size, target });
                }
                Role::Config => {
                    let size = fs::metadata(&f.path)?.len();
                    let target = match shipped_config(&f.path) {
                        Some((purpose, bytes)) => {
                            let path = match purpose { Purpose::Gtp => store.gtp_config(), Purpose::Analysis => store.analysis_config() };
                            if path.is_file() || prepared.contains(&purpose) {
                                ConfigTarget::Use { path, purpose }
                            } else {
                                prepared.push(purpose);
                                let bytes = match purpose {
                                    Purpose::Gtp => bytes,
                                    Purpose::Analysis => store.analysis_template().map_err(std::io::Error::other)?,
                                };
                                plan.bytes += bytes.len() as u64;
                                ConfigTarget::Prepare { path, purpose, bytes }
                            }
                        }
                        None => {
                            let name = match config_dirs.iter().find(|(e, _)| e == *index) {
                                Some((_, name)) => name.clone(),
                                None => {
                                    let name = config_dir_name(id, |n| config_dirs.iter().any(|(_, t)| t.eq_ignore_ascii_case(n)));
                                    config_dirs.push((**index, name.clone()));
                                    name
                                }
                            };
                            let dir = root.join(IMPORT_DIR).join("configs").join(name);
                            let name = unique_config_name(&plan.configs, &dir, &f.path);
                            ConfigTarget::Copy { dir, name, reuse: false }
                        }
                    };
                    plan.configs.push(ConfigCopy { engine: **index, source: f.path.clone(), size, target });
                }
            }
        }
    }
    // An engine's changed configs are one folder: kept when it holds them all, else copied whole.
    let copies = |plan: &CopyPlan, dir: &Path| -> Vec<(PathBuf, String, u64)> {
        plan.configs.iter().filter_map(|c| match &c.target {
            ConfigTarget::Copy { dir: d, name, .. } if d == dir => Some((c.source.clone(), name.clone(), c.size)),
            _ => None,
        }).collect()
    };
    let dirs: Vec<PathBuf> = plan.configs.iter().filter_map(|c| match &c.target { ConfigTarget::Copy { dir, .. } => Some(dir.clone()), _ => None }).collect();
    for dir in dirs.iter().enumerate().filter(|(i, d)| !dirs[..*i].contains(d)).map(|(_, d)| d) {
        let files = copies(&plan, dir);
        let reuse = files.iter().all(|(source, name, _)| same_bytes(&dir.join(name), source));
        if !reuse {
            plan.bytes += files.iter().map(|(_, _, size)| size).sum::<u64>();
        }
        for c in plan.configs.iter_mut() {
            if let ConfigTarget::Copy { dir: d, reuse: r, .. } = &mut c.target {
                if d == dir { *r = reuse; }
            }
        }
    }
    Ok(plan)
}

/// The name the config `source` gets in `dir`: its own, or with `-2`, `-3`, … before its
/// extension when another config there has it. Names that differ only by letter case count as
/// the same, since they are one file on Windows and macOS.
fn unique_config_name(configs: &[ConfigCopy], dir: &Path, source: &Path) -> String {
    let taken = |name: &str| {
        let name = name.to_lowercase();
        configs.iter().any(|c| matches!(&c.target, ConfigTarget::Copy { dir: d, name: n, .. } if d == dir && n.to_lowercase() == name))
    };
    let file = source.file_name().expect("a config file has a name").to_string_lossy().into_owned();
    let stem = source.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let extension = source.extension().map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    let mut name = file;
    let mut k = 1;
    while taken(&name) {
        k += 1;
        name = format!("{stem}-{k}{extension}");
    }
    name
}

/// Whether the files `a` and `b` both exist with the same bytes.
fn same_bytes(a: &Path, b: &Path) -> bool {
    fs::read(a).ok().zip(fs::read(b).ok()).is_some_and(|(a, b)| a == b)
}

/// This product's copy of the catalog model `m`: a weight recorded as it, or the HumanSL model.
fn product_model(store: &ResourceStore, weights: &[crate::resources::InstalledWeight], m: &crate::resources::Model) -> Option<PathBuf> {
    if !m.analysis {
        let path = store.human_sl_models_dir().join(&m.file_name);
        return path.is_file().then_some(path);
    }
    weights.iter().find(|w| w.catalog_model_id.as_deref() == Some(m.id.as_str())).map(|w| w.path.clone())
}

/// The files of `folder` (relative path, size, modified time), sorted: every file below it, or
/// with `only` those programs and the libraries beside them. Linked folders are not followed; a
/// linked file is listed only when it really is a file in `roots`.
fn folder_files(folder: &Path, only: Option<&[PathBuf]>, roots: &Roots) -> std::io::Result<Vec<(PathBuf, u64, Option<std::time::SystemTime>)>> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for entry in fs::read_dir(folder.join(&rel))? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            let child = rel.join(&name);
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if only.is_none() {
                    stack.push(child);
                }
                continue;
            }
            let meta = if kind.is_symlink() {
                let Some((_, meta)) = roots.link(&path) else { continue };
                meta
            } else {
                let Ok(meta) = fs::metadata(&path) else { continue };
                meta
            };
            if !meta.is_file() {
                continue;
            }
            if let Some(programs) = only {
                let lower = name.to_string_lossy().to_lowercase();
                let library = LIBRARY_ENDINGS.iter().any(|e| lower.ends_with(e) || lower.contains(&format!("{e}.")));
                if !programs.contains(&path) && !library {
                    continue;
                }
            }
            out.push((child, meta.len(), meta.modified().ok()));
        }
    }
    out.sort();
    Ok(out)
}

/// The refusal when a file the plan was made from is not as it was: nothing was put in place.
fn changed() -> ResourceError {
    ResourceError::Invalid("the engine files changed since the import was previewed; preview it again".into())
}

/// The copies made in the staging folder; dropping it removes them.
#[derive(Debug)]
pub struct Staged {
    plan: CopyPlan,
    dir: PathBuf,
    /// The folders above `dir` the staging created, outermost first.
    made: Vec<PathBuf>,
    /// SHA-256 of each staged weight, by its index in the plan.
    digests: Vec<Option<String>>,
}

impl Drop for Staged {
    fn drop(&mut self) {
        // Empty once committed: `commit` takes the folder over.
        if !self.dir.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.dir);
        }
        remove_empty(&self.made);
    }
}

/// Creates `dir` with its missing parents; the folders it created, outermost first.
fn make_dirs(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let missing: Vec<PathBuf> = dir.ancestors().take_while(|d| !d.exists()).map(Path::to_path_buf).collect();
    fs::create_dir_all(dir)?;
    Ok(missing.into_iter().rev().collect())
}

/// Removes the folders `made` (outermost first) that are empty, innermost first.
fn remove_empty(made: &[PathBuf]) {
    for dir in made.iter().rev() {
        let _ = fs::remove_dir(dir);
    }
}

/// Creates a new staging folder in `parent` (with its missing parents, returned outermost first):
/// a name in use is never taken, as whatever is there is not this import's.
fn new_staging(parent: &Path) -> std::io::Result<(PathBuf, Vec<PathBuf>)> {
    let made = make_dirs(parent)?;
    loop {
        let dir = parent.join(format!(".staging-{}-{}", std::process::id(), NEXT_STAGE.fetch_add(1, Ordering::Relaxed)));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((dir, made)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                remove_empty(&made);
                return Err(e);
            }
        }
    }
}

/// The SHA-256 of the file at `path`, read until `cancel` is set.
fn hash_file(path: &Path, cancel: &AtomicBool) -> ResourceResult<String> {
    let mut input = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        crate::resources::check_cancel(cancel)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            return Ok(format!("{:x}", hasher.finalize()));
        }
        hasher.update(&buffer[..n]);
    }
}

impl CopyPlan {
    /// Copies what the plan needs into a new staging folder of the resources directory, calling
    /// `progress(done, total)` as bytes are written; stops with [`ResourceError::Cancelled`] once
    /// `cancel` is set. A shipped config or a weight this product has that the plan does not copy
    /// must still have the content it was classified by. On any failure nothing is left there.
    pub fn stage(self, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> ResourceResult<Staged> {
        let (dir, made) = new_staging(&self.root.join(IMPORT_DIR))?;
        let total = self.bytes;
        let mut staged = Staged { digests: Vec::new(), plan: self, dir, made };
        let mut done = 0u64;
        let mut tick = |n: u64| {
            done += n;
            progress(done, total);
        };
        for (i, folder) in staged.plan.folders.iter().enumerate().filter(|(_, f)| !f.reuse) {
            for (rel, _, _) in &folder.files {
                let target = staged.dir.join("engines").join(i.to_string()).join(rel);
                fs::create_dir_all(target.parent().expect("a staged file has a folder"))?;
                copy(&folder.source.join(rel), &target, cancel, &mut tick, None)?;
            }
        }
        let mut digests = Vec::new();
        for (i, weight) in staged.plan.weights.iter().enumerate() {
            if let WeightTarget::Use { digest, .. } = &weight.target {
                if !hash_file(&weight.source, cancel)?.eq_ignore_ascii_case(digest) {
                    return Err(changed());
                }
                digests.push(None);
                continue;
            }
            let target = staged.dir.join("weights").join(i.to_string());
            fs::create_dir_all(target.parent().expect("weights folder"))?;
            let mut hasher = Sha256::new();
            copy(&weight.source, &target, cancel, &mut tick, Some(&mut hasher))?;
            digests.push(Some(format!("{:x}", hasher.finalize())));
        }
        staged.digests = digests;
        for (i, config) in staged.plan.configs.iter().enumerate() {
            let target = staged.dir.join("configs").join(i.to_string());
            match &config.target {
                ConfigTarget::Use { purpose, .. } | ConfigTarget::Prepare { purpose, .. }
                    if shipped_config(&config.source).map(|(p, _)| p) != Some(*purpose) =>
                {
                    return Err(changed());
                }
                ConfigTarget::Use { .. } | ConfigTarget::Copy { reuse: true, .. } => {}
                ConfigTarget::Prepare { bytes, .. } => {
                    crate::resources::check_cancel(cancel)?;
                    fs::create_dir_all(target.parent().expect("configs folder"))?;
                    fs::write(&target, bytes)?;
                    tick(bytes.len() as u64);
                }
                ConfigTarget::Copy { .. } => {
                    fs::create_dir_all(target.parent().expect("configs folder"))?;
                    copy(&config.source, &target, cancel, &mut tick, None)?;
                }
            }
        }
        Ok(staged)
    }
}

/// Copies `source` to the new file `target` with its permissions and modified time, counting
/// the bytes and feeding `hasher`.
fn copy(source: &Path, target: &Path, cancel: &AtomicBool, tick: &mut impl FnMut(u64), mut hasher: Option<&mut Sha256>) -> ResourceResult<()> {
    let mut input = fs::File::open(source)?;
    let meta = input.metadata()?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(target)?;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        crate::resources::check_cancel(cancel)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
        if let Some(h) = hasher.as_deref_mut() {
            h.update(&buffer[..n]);
        }
        tick(n as u64);
    }
    output.set_permissions(meta.permissions())?;
    if let Ok(modified) = meta.modified() {
        output.set_modified(modified)?;
    }
    output.sync_all()?;
    Ok(())
}

/// The resources directory's import lock ([`LOCK_FILE`]), held by one import at a time, in any
/// process, from putting its files in place until it keeps or takes them back. The holder
/// removes the file before letting go, so a lock taken on a file that is no longer there is no
/// lock: such a taker refuses as when the lock is held.
#[derive(Debug)]
struct ImportLock {
    path: PathBuf,
    _file: fs::File,
}

impl ImportLock {
    fn take(dir: &Path) -> ResourceResult<Self> {
        let busy = || ResourceError::Invalid("another import is putting engine files in place; try again".into());
        let path = dir.join(LOCK_FILE);
        let file = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Err(busy()),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        if !same_file(&file, &path) {
            return Err(busy());
        }
        Ok(Self { path, _file: file })
    }
}

impl Drop for ImportLock {
    fn drop(&mut self) {
        // Removed while still held; the lock goes with the file handle.
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether `path` still names the open file `file`.
#[cfg(unix)]
fn same_file(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Whether `path` still names the open file `file`: on Windows a removed file that is still open
/// cannot be opened or read through its path until every handle is closed.
#[cfg(not(unix))]
fn same_file(_: &fs::File, path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

/// One step of putting staged files in place, and how to take it back.
#[derive(Debug)]
enum Undo {
    Remove(PathBuf),
    RemoveFolder(PathBuf),
    /// A folder created for the files, removed when empty.
    RemoveEmpty(PathBuf),
    /// `from` was moved aside to `aside`.
    PutBack { aside: PathBuf, from: PathBuf },
    /// The file at `path` had `bytes` before it was written over.
    Restore { path: PathBuf, bytes: Vec<u8> },
}

/// Creates `dir` with its missing parents, to be removed again on undo.
fn make_dirs_undone(dir: &Path, undo: &mut Vec<Undo>) -> std::io::Result<()> {
    undo.extend(make_dirs(dir)?.into_iter().map(Undo::RemoveEmpty));
    Ok(())
}

/// The copied files in place. Dropping it before [`Self::keep`] removes them and puts back what
/// they replaced.
#[derive(Debug)]
pub struct Committed {
    staging: PathBuf,
    /// The folders above the staging folder its staging created, outermost first.
    made: Vec<PathBuf>,
    undo: Vec<Undo>,
    /// Held until the files are kept or taken back.
    lock: Option<ImportLock>,
    engines: Vec<usize>,
    /// Source path → path here, for every engine (folders and weights).
    shared: Vec<(PathBuf, PathBuf)>,
    /// (engine, config source) → path here.
    configs: Vec<(usize, PathBuf, PathBuf)>,
    /// Each path the engines name a file by → where that file really is.
    names: Vec<(PathBuf, PathBuf)>,
}

impl Staged {
    /// The bytes staged.
    pub fn bytes(&self) -> u64 {
        self.plan.bytes
    }

    /// Moves the staged files into place under the import lock: folders replace the earlier copy
    /// of the same folder, weights and configs are added (an existing config of this product is
    /// never written over). Refused, with nothing changed, while another import holds the lock or
    /// when a file of this product the plan uses is no longer as the plan found it.
    pub fn commit(mut self, store: &ResourceStore, catalog: &Catalog) -> ResourceResult<Committed> {
        let lock = ImportLock::take(&self.plan.root.join(IMPORT_DIR))?;
        let staging = std::mem::take(&mut self.dir);
        let made = std::mem::take(&mut self.made);
        let mut done = Committed {
            staging: staging.clone(),
            made,
            undo: Vec::new(),
            lock: Some(lock),
            engines: self.plan.engines.clone(),
            shared: Vec::new(),
            configs: Vec::new(),
            names: std::mem::take(&mut self.plan.names),
        };
        // What the plan uses of this product is still there (an import that put it in place may
        // have taken it back since); a config this plan prepares for another engine is put in
        // place below.
        let prepares = |path: &Path| self.plan.configs.iter().any(|c| matches!(&c.target, ConfigTarget::Prepare { path: p, .. } if p == path));
        let kept = self.plan.folders.iter().filter(|f| f.reuse).all(|f| folder_files(&f.target, None, &Roots::default()).is_ok_and(|there| there == f.files))
            && self.plan.weights.iter().all(|w| !matches!(&w.target, WeightTarget::Use { path, .. } if !path.is_file()))
            && self.plan.configs.iter().all(|c| match &c.target {
                ConfigTarget::Use { path, .. } => path.is_file() || prepares(path),
                ConfigTarget::Copy { dir, name, reuse: true } => same_bytes(&dir.join(name), &c.source),
                _ => true,
            });
        if !kept {
            return Err(changed());
        }
        for (i, folder) in self.plan.folders.iter().enumerate() {
            if !folder.reuse {
                replace(&staging.join("engines").join(i.to_string()), &folder.target, &staging.join(format!("replaced-engine-{i}")), &mut done.undo)?;
            }
            for (rel, _, _) in &folder.files {
                done.shared.push((folder.source.join(rel), folder.target.join(rel)));
            }
        }
        let inventory = store.inventory()?;
        for (i, weight) in self.plan.weights.iter().enumerate() {
            let staged = staging.join("weights").join(i.to_string());
            let name = weight.source.file_name().expect("a weight has a name").to_string_lossy().into_owned();
            let digest = self.digests.get(i).cloned().flatten();
            let path = match (&weight.target, digest) {
                (WeightTarget::Use { path, .. }, _) => path.clone(),
                (WeightTarget::Catalog { model }, Some(digest)) if catalog.models.get(model).is_some_and(|m| m.sha256.eq_ignore_ascii_case(&digest)) => {
                    let m = &catalog.models[model];
                    if m.analysis {
                        add_weight(store, catalog, &staged, &m.file_name, digest, &mut done.undo)?
                    } else {
                        make_dirs_undone(&store.human_sl_models_dir(), &mut done.undo)?;
                        let path = store.add_human_sl_model(&staged, &m.file_name)?;
                        done.undo.push(Undo::Remove(path.clone()));
                        path
                    }
                }
                (_, Some(digest)) => match inventory.weights.iter().find(|w| w.sha256.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&digest)) && w.size == weight.size) {
                    Some(same) => same.path.clone(),
                    None => add_weight(store, catalog, &staged, &name, digest, &mut done.undo)?,
                },
                (_, None) => return Err(ResourceError::Invalid("weight not staged".into())),
            };
            done.shared.push((weight.source.clone(), path));
        }
        // An engine's changed configs go together into its folder, which then replaces any earlier one.
        let mut folders: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (i, config) in self.plan.configs.iter().enumerate() {
            let staged = staging.join("configs").join(i.to_string());
            let path = match &config.target {
                ConfigTarget::Use { path, .. } => path.clone(),
                ConfigTarget::Prepare { path, .. } => {
                    make_dirs_undone(path.parent().expect("configs folder"), &mut done.undo)?;
                    // Created once: a config that appeared meanwhile is this product's and stays;
                    // anything else there (a folder, a link leading nowhere) is no config to use.
                    match crate::resources::place_new(&staged, path, None) {
                        Ok(()) => done.undo.push(Undo::Remove(path.clone())),
                        Err(ResourceError::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists && path.is_file() => {}
                        Err(e) => return Err(e),
                    }
                    path.clone()
                }
                ConfigTarget::Copy { dir, name, reuse } => {
                    if !reuse {
                        let k = folders.iter().position(|(d, _)| d == dir).unwrap_or_else(|| {
                            folders.push((dir.clone(), staging.join(format!("config-folder-{}", folders.len()))));
                            folders.len() - 1
                        });
                        fs::create_dir_all(&folders[k].1)?;
                        fs::rename(&staged, folders[k].1.join(name))?;
                    }
                    dir.join(name)
                }
            };
            done.configs.push((config.engine, config.source.clone(), path));
        }
        for (k, (dir, folder)) in folders.iter().enumerate() {
            replace(folder, dir, &staging.join(format!("replaced-config-{k}")), &mut done.undo)?;
        }
        Ok(done)
    }
}

impl Drop for Committed {
    fn drop(&mut self) {
        for undo in self.undo.drain(..).rev() {
            let _ = match undo {
                Undo::Remove(path) => fs::remove_file(path),
                Undo::RemoveFolder(path) => fs::remove_dir_all(path),
                Undo::RemoveEmpty(path) => fs::remove_dir(path),
                Undo::PutBack { aside, from } => fs::rename(aside, from),
                Undo::Restore { path, bytes } => fs::write(path, bytes),
            };
        }
        let _ = fs::remove_dir_all(&self.staging);
        // Let go only once everything is kept or taken back; then the folders made for it go
        // when empty (the lock file is no longer in them).
        drop(self.lock.take());
        remove_empty(&self.made);
    }
}

impl Committed {
    /// Keeps the files in place.
    pub fn keep(mut self) {
        self.undo.clear();
    }

    /// Whether the files of the engine of Java index `index` (or [`ANALYSIS_COMMAND`]) were
    /// copied.
    pub fn copied(&self, index: usize) -> bool {
        self.engines.contains(&index)
    }

    /// The command of the engine of Java index `index` (or the 精析 command, [`ANALYSIS_COMMAND`])
    /// using the copies, if it changes. A value the survey did not take for a file of the command
    /// (another option's file, such as Leela Zero's `-w`) is matched by where it really is.
    pub fn rewrite(&self, index: usize, command: &str) -> Option<String> {
        if !self.copied(index) {
            return None;
        }
        crate::engine::command_line::replace_values(command, |value| {
            let named = Path::new(value);
            let path = match self.names.iter().find(|(n, _)| n == named) {
                Some((_, real)) => real.clone(),
                None if named.is_absolute() => fs::canonicalize(named).ok()?,
                None => return None,
            };
            self.configs
                .iter()
                .find(|(e, source, _)| *e == index && *source == path)
                .map(|(_, _, here)| here)
                .or_else(|| self.shared.iter().find(|(source, _)| *source == path).map(|(_, here)| here))
                .map(|here| here.to_string_lossy().into_owned())
        })
    }
}

/// Moves the folder `staged` to `target`, moving an existing `target` to `aside` first.
fn replace(staged: &Path, target: &Path, aside: &Path, undo: &mut Vec<Undo>) -> ResourceResult<()> {
    make_dirs_undone(target.parent().expect("a target folder has a parent"), undo)?;
    if target.symlink_metadata().is_ok() {
        fs::rename(target, aside)?;
        undo.push(Undo::PutBack { aside: aside.to_path_buf(), from: target.to_path_buf() });
    }
    fs::rename(staged, target)?;
    undo.push(Undo::RemoveFolder(target.to_path_buf()));
    Ok(())
}

/// Adds a staged weight to the weights folder ([`ResourceStore::add_weight`]); a file without a
/// weight's extension goes to `java-import/weights/<digest>/` instead, where it is not listed.
fn add_weight(store: &ResourceStore, catalog: &Catalog, staged: &Path, name: &str, digest: String, undo: &mut Vec<Undo>) -> ResourceResult<PathBuf> {
    make_dirs_undone(&store.weights_dir(), undo)?;
    match store.add_weight(catalog, staged, name, digest.clone()) {
        Ok((path, receipt, earlier)) => {
            undo.push(Undo::Remove(path.clone()));
            // A receipt left there without its weight is put back as it was, not removed.
            undo.push(match earlier {
                Some(bytes) => Undo::Restore { path: receipt, bytes },
                None => Undo::Remove(receipt),
            });
            Ok(path)
        }
        Err(ResourceError::UnsupportedWeight) => {
            let path = store.root().join(IMPORT_DIR).join("weights").join(&digest[..12]).join(name);
            if !path.is_file() {
                make_dirs_undone(path.parent().expect("weight folder"), undo)?;
                crate::resources::place_new(staged, &path, None)?;
                undo.push(Undo::Remove(path.clone()));
            }
            Ok(path)
        }
        Err(e) => Err(e),
    }
}
