//! The KataGo release check the weekly workflow runs (`.github/workflows/katago-release.yml`).
//!
//! It reads `lightvector/KataGo`'s latest release and, for every catalog package from the official
//! releases that is older than it, looks for the one release asset of the same platform, backend
//! and variant ([`Variant`]). Each asset found is downloaded and checked against the release's size
//! and digest, its executable is read from the zip (nothing downloaded is run), and the updated
//! entry is installed into a scratch store by the app's own installer. Only then are the entry's
//! file name, size, SHA-256, executable size and SHA-256, required files, version, release tag,
//! source tag and source commit replaced; every other field and byte of the catalog stays as it
//! was. A package with no such asset, with several, or one the app would not install keeps its
//! entry and is listed in the pull request body with the reason. Failed downloads and digests,
//! and anything that would leave an invalid catalog, fail the run instead.
use lizzie_core::resources::{self as r, Asset, AssetOrigin, Catalog, ResourceSource, ResourceStore};
use recommended_weight::{check_body_size, fetch_text, markdown_text, replace_fields, PR_TITLE_LIMIT};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{self, File},
    io,
    path::Path,
    sync::atomic::AtomicBool,
};

/// The release API the check reads.
pub const LATEST_URL: &str = "https://api.github.com/repos/lightvector/KataGo/releases/latest";
/// Followed by a tag: the commit the tag points at (asked for as a bare SHA).
pub const COMMIT_URL: &str = "https://api.github.com/repos/lightvector/KataGo/commits/";
/// Followed by `<tag>/<file name>`: an asset's download, as the app builds it from the catalog.
pub const DOWNLOAD_URL: &str = "https://github.com/lightvector/KataGo/releases/download/";
/// The largest package accepted; KataGo's largest (ROCm) packages are well below it.
pub const PACKAGE_SIZE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// The fields of a package entry one update replaces, in the catalog's spelling.
const UPDATED_FIELDS: [&str; 10] = [
    "assetName",
    "sizeBytes",
    "sha256",
    "executableSizeBytes",
    "executableSha256",
    "requiredFiles",
    "version",
    "releaseTag",
    "sourceTag",
    "sourceCommit",
];

#[derive(Debug)]
pub enum Outcome {
    /// No official package is older than the latest release.
    Current {
        tag: String,
    },
    /// Official packages are older, but none of them could be updated.
    NothingUpdated {
        tag: String,
        kept: Vec<Kept>,
    },
    Updated(Update),
}
/// A package entry left as it was, and why.
#[derive(Debug)]
pub struct Kept {
    pub id: String,
    pub reason: String,
}
#[derive(Debug)]
pub struct Update {
    pub tag: String,
    /// The ids of the updated entries.
    pub updated: Vec<String>,
    pub kept: Vec<Kept>,
    /// The whole catalog file with only the updated entries' fields changed.
    pub catalog_json: String,
    pub title: String,
    pub body: String,
}

/// What tells the packages of one release apart: platform, backend (`eigen`, `opencl`, `cuda`,
/// `tensorrt`, `directml`, `openvino`, `rocm`), the AVX2 build of Eigen, the CUDA version, the
/// cuDNN and TensorRT major versions and the GPU architecture of ROCm builds. Library versions
/// that may change between releases (cuDNN and TensorRT minor versions, ROCm, ONNX Runtime,
/// OpenVINO) are not part of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub platform: String,
    pub backend: &'static str,
    pub avx2: bool,
    pub cuda: Option<String>,
    pub cudnn_major: Option<String>,
    pub tensorrt_major: Option<String>,
    pub gpu: Option<String>,
}
/// An official package file name read: its variant and the library versions it names.
#[derive(Debug)]
pub struct PackageName {
    pub variant: Variant,
    pub libraries: BTreeMap<&'static str, String>,
}

/// Reads an official package name, `katago-<tag>-<parts>-<platform>.zip` (for example
/// `katago-v1.18.2-cuda12.1-cudnn9.8.0-linux-x64.zip`); `None` for any other name, including the
/// `+bs50` builds and a part this reader does not know.
pub fn parse_package_name(name: &str, tag: &str) -> Option<PackageName> {
    let rest = name.strip_prefix(&format!("katago-{tag}-"))?.strip_suffix(".zip")?;
    let (parts, platform) = ["windows-x64", "linux-x64"]
        .into_iter()
        .find_map(|p| Some((rest.strip_suffix(&format!("-{p}"))?, p)))?;
    let mut backends = BTreeSet::new();
    let mut libraries = BTreeMap::new();
    let (mut avx2, mut cuda, mut cudnn_major, mut tensorrt_major, mut gpu) = (false, None, None, None, None);
    for part in parts.split('-') {
        let numbered = |prefix: &str| part.strip_prefix(prefix).filter(|v| is_dotted_number(v));
        let major = |v: &str| v.split('.').next().map(str::to_string);
        let once = |slot: &Option<String>, value: Option<String>| slot.is_none().then_some(value).flatten();
        if part == "eigen" {
            backends.insert("eigen");
        } else if part == "eigenavx2" {
            backends.insert("eigen");
            avx2 = true;
        } else if part == "opencl" {
            backends.insert("opencl");
        } else if part == "directml" {
            backends.insert("directml");
        } else if part == "onnx" {
        } else if part == "openvino" {
            backends.insert("openvino");
        } else if let Some(v) = numbered("onnx") {
            libraries.insert("ONNX Runtime", v.to_string());
        } else if let Some(v) = numbered("openvino") {
            backends.insert("openvino");
            libraries.insert("OpenVINO", v.to_string());
        } else if let Some(v) = numbered("cudnn") {
            cudnn_major = Some(once(&cudnn_major, major(v))?);
            libraries.insert("cuDNN", v.to_string());
        } else if let Some(v) = numbered("cuda") {
            cuda = Some(once(&cuda, Some(v.to_string()))?);
        } else if let Some(v) = numbered("trt") {
            backends.insert("tensorrt");
            tensorrt_major = Some(once(&tensorrt_major, major(v))?);
            libraries.insert("TensorRT", v.to_string());
        } else if let Some(v) = numbered("rocm") {
            backends.insert("rocm");
            libraries.insert("ROCm", v.to_string());
        } else if part.len() > 3
            && part[..3].eq_ignore_ascii_case("gfx")
            && part.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            gpu = Some(once(&gpu, Some(part.to_ascii_lowercase()))?);
        } else {
            return None;
        }
    }
    let backend = match backends.len() {
        0 if cuda.is_some() => "cuda",
        1 => backends.pop_first()?,
        _ => return None,
    };
    Some(PackageName {
        variant: Variant {
            platform: platform.into(),
            backend,
            avx2,
            cuda,
            cudnn_major,
            tensorrt_major,
            gpu,
        },
        libraries,
    })
}
fn is_dotted_number(text: &str) -> bool {
    text.split('.')
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// The three numbers of an `X.Y.Z` version.
fn version_parts(version: &str) -> Option<[&str; 3]> {
    let parts: Vec<&str> = version.split('.').collect();
    let parts: [&str; 3] = parts.try_into().ok()?;
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .then_some(parts)
}
/// Orders two `X.Y.Z` versions by their numbers, however many digits they have.
fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (version_parts(a)?, version_parts(b)?);
    Some(
        a.iter()
            .zip(b)
            .map(|(x, y)| {
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                x.len().cmp(&y.len()).then_with(|| x.cmp(y))
            })
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal),
    )
}

struct Release {
    tag: String,
    version: String,
    name: String,
    published_at: String,
    assets: Vec<ReleaseAsset>,
}
struct ReleaseAsset {
    name: String,
    size: u64,
    /// The release's `sha256:` digest, when it gives one.
    sha256: Option<String>,
}
fn parse_release(text: &str) -> Result<Release, String> {
    let json: Value = serde_json::from_str(text).map_err(|e| format!("无法读取最新 release：{e}"))?;
    let tag = json["tag_name"].as_str().ok_or("最新 release 缺少 tag_name")?;
    let version = tag
        .strip_prefix('v')
        .filter(|v| version_parts(v).is_some())
        .ok_or_else(|| format!("最新 release 的 tag {tag} 不是 vX.Y.Z"))?;
    if json["draft"] != false || json["prerelease"] != false {
        return Err(format!("最新 release {tag} 是草稿或预发布"));
    }
    let mut assets = Vec::new();
    for asset in json["assets"].as_array().ok_or("最新 release 缺少 assets")? {
        if asset["state"] != "uploaded" {
            continue;
        }
        let (Some(name), Some(size)) = (asset["name"].as_str(), asset["size"].as_u64()) else {
            return Err("最新 release 的资产缺少名称或大小".into());
        };
        let sha256 = asset["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(str::to_ascii_lowercase);
        assets.push(ReleaseAsset {
            name: name.into(),
            size,
            sha256,
        });
    }
    Ok(Release {
        tag: tag.into(),
        version: version.into(),
        name: json["name"].as_str().unwrap_or_default().into(),
        published_at: json["published_at"].as_str().unwrap_or_default().into(),
        assets,
    })
}

/// An updated entry and what the pull request body says about it.
struct Change<'a> {
    old: &'a Asset,
    new: Asset,
    /// Library versions in the file name that changed, as `name old → new`.
    libraries: Vec<String>,
}

/// Checks the latest KataGo release against the catalog text `catalog_json`. Packages are
/// downloaded into `work_dir`, one at a time, and removed once read. An error says which check
/// failed.
pub fn check(catalog_json: &str, fetch: &dyn r::Fetch, work_dir: &Path) -> Result<Outcome, String> {
    let catalog = Catalog::from_json(catalog_json).map_err(|e| format!("当前 catalog 无效：{e}"))?;
    let release = fetch_text(fetch, LATEST_URL)
        .map_err(|e| format!("最新 release 接口：{e}"))
        .and_then(|text| parse_release(&text))?;
    let tag = release.tag.as_str();

    let mut kept = Vec::new();
    let mut older = Vec::new();
    // Release assets that belong to some entry; the others are listed for the maintainer.
    let mut claimed = BTreeSet::new();
    for asset in catalog.assets.values() {
        if asset.origin != AssetOrigin::OfficialRelease {
            continue;
        }
        match compare_versions(&asset.version, &release.version) {
            Some(Ordering::Less) => older.push(asset),
            Some(_) => {
                claimed.insert(asset.asset_name.as_str());
            }
            None => kept.push(Kept {
                id: asset.id.clone(),
                reason: format!("版本 {} 不是 X.Y.Z", asset.version),
            }),
        }
    }
    if older.is_empty() && kept.is_empty() {
        return Ok(Outcome::Current { tag: tag.into() });
    }

    let offered: Vec<(&ReleaseAsset, Option<PackageName>)> = release
        .assets
        .iter()
        .filter(|a| !a.name.contains("+bs50"))
        .map(|a| (a, parse_package_name(&a.name, tag)))
        .collect();
    let mut commit: Option<String> = None;
    let mut changes = Vec::new();
    for old in older {
        let keep = |reason: String| Kept {
            id: old.id.clone(),
            reason,
        };
        let Some(current) = parse_package_name(&old.asset_name, &old.source_tag)
            .filter(|n| n.variant.platform == old.platform && n.variant.backend == old.backend)
        else {
            kept.push(keep(format!(
                "无法从文件名 {} 读出与条目一致的平台、后端与变体",
                old.asset_name
            )));
            continue;
        };
        let matches: Vec<&(&ReleaseAsset, Option<PackageName>)> = offered
            .iter()
            .filter(|(_, n)| n.as_ref().is_some_and(|n| n.variant == current.variant))
            .collect();
        claimed.extend(matches.iter().map(|(a, _)| a.name.as_str()));
        let (offer, name) = match matches[..] {
            [] => {
                kept.push(keep(format!("{tag} 没有同一平台、后端与变体的资产")));
                continue;
            }
            [(offer, Some(name))] => (*offer, name),
            _ => {
                let names: Vec<&str> = matches.iter().map(|(a, _)| a.name.as_str()).collect();
                kept.push(keep(format!(
                    "{tag} 有 {} 个同一平台、后端与变体的资产：{}",
                    names.len(),
                    names.join("、")
                )));
                continue;
            }
        };
        if commit.is_none() {
            commit = Some(fetch_commit(fetch, tag)?);
        }
        let commit = commit.as_deref().expect("fetched above");
        match updated_entry(&catalog, old, offer, &release, commit, fetch, work_dir)? {
            Ok(new) => changes.push(Change {
                old,
                new,
                libraries: current
                    .libraries
                    .iter()
                    .filter_map(|(library, was)| {
                        let now = name.libraries.get(library)?;
                        (now != was).then(|| format!("{library} {was} → {now}"))
                    })
                    .collect(),
            }),
            Err(reason) => kept.push(keep(reason)),
        }
    }
    kept.sort_by(|a, b| a.id.cmp(&b.id));
    if changes.is_empty() {
        return Ok(Outcome::NothingUpdated { tag: tag.into(), kept });
    }

    let mut text = catalog_json.to_string();
    for change in &changes {
        let new = &change.new;
        let values: [Value; 10] = [
            new.asset_name.clone().into(),
            new.size_bytes.into(),
            new.sha256.clone().into(),
            new.executable_size_bytes.into(),
            new.executable_sha256.clone().into(),
            new.required_files.clone().into(),
            new.version.clone().into(),
            new.release_tag.clone().into(),
            new.source_tag.clone().into(),
            new.source_commit.clone().into(),
        ];
        let fields: Vec<(&str, Value)> = UPDATED_FIELDS.into_iter().zip(values).collect();
        text = replace_fields(&text, &["assets", &new.id], &fields)?;
    }
    let updated = Catalog::from_json(&text).map_err(|e| format!("更新后的 catalog 无效：{e}"))?;
    if changes.iter().any(|c| updated.assets.get(&c.new.id) != Some(&c.new)) {
        return Err("更新后的 catalog 与计算出的条目不一致".into());
    }

    let unclaimed: Vec<&str> = offered
        .iter()
        .map(|(a, _)| a.name.as_str())
        .filter(|name| !claimed.contains(name))
        .collect();
    let project_builds: Vec<&str> = catalog
        .assets
        .values()
        .filter(|a| a.origin == AssetOrigin::ProjectBuild)
        .map(|a| a.id.as_str())
        .collect();
    let body = pr_body(&release, &changes, &kept, &unclaimed, &project_builds);
    check_body_size(&body)?;
    let title = pr_title(tag)?;
    Ok(Outcome::Updated(Update {
        tag: tag.into(),
        updated: changes.iter().map(|c| c.new.id.clone()).collect(),
        kept,
        catalog_json: text,
        title,
        body,
    }))
}

/// The pull request title, also the commit message. A tag only bounded by its digits could make it
/// longer than GitHub accepts, so it is checked before the workflow pushes.
fn pr_title(tag: &str) -> Result<String, String> {
    let title = format!("chore(catalog): KataGo 引擎包更新到 {tag}");
    let length = title.chars().count();
    if length > PR_TITLE_LIMIT {
        return Err(format!("PR 标题 {length} 个字符，超过 {PR_TITLE_LIMIT} 个字符上限"));
    }
    Ok(title)
}

/// The commit `tag` points at.
fn fetch_commit(fetch: &dyn r::Fetch, tag: &str) -> Result<String, String> {
    let text =
        fetch_text(fetch, &format!("{COMMIT_URL}{tag}")).map_err(|e| format!("读取 {tag} 的源码提交失败：{e}"))?;
    let sha = text.trim();
    if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(format!("{tag} 的源码提交不是 40 位小写十六进制 SHA"));
    }
    Ok(sha.into())
}

/// `old` updated to the release asset `offer`: `Ok(Err(reason))` when the package cannot replace
/// it, `Err` when the run has to stop (download, digest or disk).
fn updated_entry(
    catalog: &Catalog,
    old: &Asset,
    offer: &ReleaseAsset,
    release: &Release,
    commit: &str,
    fetch: &dyn r::Fetch,
    work_dir: &Path,
) -> Result<Result<Asset, String>, String> {
    if offer.size > PACKAGE_SIZE_LIMIT {
        return Err(format!(
            "{} 的大小 {} 字节超过 {PACKAGE_SIZE_LIMIT} 字节上限",
            offer.name, offer.size
        ));
    }
    // The release asset's own GitHub address only: this maintainer tool has no user settings, so
    // no accelerator, and the one address's failure is the error reported.
    let spec = r::DownloadSpec {
        urls: vec![format!("{DOWNLOAD_URL}{}/{}", release.tag, offer.name)],
        file_name: offer.name.clone(),
        size: Some(offer.size),
        sha256: offer.sha256.clone(),
    };
    let downloaded = r::download(fetch, work_dir, &spec, &AtomicBool::new(false), |_| {}, |_, _| {})
        .map_err(|e| format!("下载或校验 {} 失败：{e}", offer.name))?;
    let store = work_dir.join("install-check");
    let entry = (|| -> Result<Asset, String> {
        let package = read_package(&downloaded.path, &old.executable)?;
        let mut new = old.clone();
        new.asset_name.clone_from(&offer.name);
        new.size_bytes = downloaded.size;
        new.sha256.clone_from(&downloaded.sha256);
        new.executable_size_bytes = package.executable_size;
        new.executable_sha256 = package.executable_sha256.clone();
        new.required_files = required_files(&old.required_files, &package, &old.executable, &old.platform)?;
        new.version.clone_from(&release.version);
        new.release_tag.clone_from(&release.tag);
        new.source_tag.clone_from(&release.tag);
        new.source_commit = commit.into();
        let mut trial = catalog.clone();
        trial.assets.insert(new.id.clone(), new.clone());
        trial.validate().map_err(|e| format!("更新后的条目无效：{e}"))?;
        ResourceStore::new(&store)
            .install_package(
                &trial,
                &new.id,
                &downloaded.path,
                ResourceSource::Download,
                None,
                &AtomicBool::new(false),
            )
            .map_err(|e| format!("应用的安装校验未通过：{e}"))?;
        Ok(new)
    })();
    let removed = fs::remove_file(&downloaded.path).and_then(|()| match fs::remove_dir_all(&store) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    });
    removed.map_err(|e| format!("清理 {} 的下载与安装校验目录失败：{e}", offer.name))?;
    Ok(entry)
}

/// What the check reads from a package zip.
struct Package {
    executable_size: u64,
    executable_sha256: String,
    /// The top-level entries in archive order: files by name, directories as `name/`.
    entries: Vec<String>,
}
/// Reads the package at `path`, hashing the executable `executable` at its root.
fn read_package(path: &Path, executable: &str) -> Result<Package, String> {
    let unreadable = |e: &dyn std::fmt::Display| format!("无法读取包：{e}");
    let mut zip = zip::ZipArchive::new(File::open(path).map_err(|e| unreadable(&e))?).map_err(|e| unreadable(&e))?;
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    let mut digest = None;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| unreadable(&e))?;
        let name = entry.name().replace('\\', "/");
        // A name that would leave the installation directory is not listed; the installer check
        // refuses the package.
        let (first, rest) = name.split_once('/').unwrap_or((&name, ""));
        if !matches!(first, "" | "." | "..") && !first.contains(':') {
            let top = if rest.is_empty() && !entry.is_dir() {
                first.to_string()
            } else {
                format!("{first}/")
            };
            if seen.insert(top.clone()) {
                entries.push(top);
            }
        }
        if name == executable && !entry.is_dir() {
            let mut hasher = Sha256::new();
            let size = io::copy(&mut entry, &mut hasher).map_err(|e| unreadable(&e))?;
            digest = Some((size, format!("{:x}", hasher.finalize())));
        }
    }
    let (executable_size, executable_sha256) = digest.ok_or_else(|| format!("包的根目录没有 {executable}"))?;
    Ok(Package {
        executable_size,
        executable_sha256,
        entries,
    })
}

/// The required files of a package: the entries `old` listed that the package still has, in their
/// order, then the executable, both configuration files the app copies, every top-level library
/// (`.dll` on Windows, `.so` on Linux) and every top-level directory, in archive order.
fn required_files(old: &[String], package: &Package, executable: &str, platform: &str) -> Result<Vec<String>, String> {
    let has = |name: &str| package.entries.iter().any(|e| e == name);
    for needed in ["default_gtp.cfg", "analysis_example.cfg"] {
        if !has(needed) {
            return Err(format!("包的根目录没有 {needed}"));
        }
    }
    let library = |name: &str| {
        if platform == "windows-x64" {
            name.to_ascii_lowercase().ends_with(".dll")
        } else {
            name.ends_with(".so") || name.contains(".so.")
        }
    };
    let mut files: Vec<String> = old.iter().filter(|f| has(f)).cloned().collect();
    let needed = [executable, "default_gtp.cfg", "analysis_example.cfg"].map(String::from);
    let found = package
        .entries
        .iter()
        .filter(|e| e.ends_with('/') || library(e))
        .cloned();
    for name in needed.into_iter().chain(found) {
        if !files.contains(&name) {
            files.push(name);
        }
    }
    Ok(files)
}

/// The variant as the to-do list shows it, for example `windows-x64, cuda, CUDA 12.8, cuDNN 9`.
fn describe(variant: &Variant) -> String {
    let mut parts = vec![variant.platform.clone(), variant.backend.to_string()];
    if variant.avx2 {
        parts.push("AVX2".into());
    }
    if let Some(cuda) = &variant.cuda {
        parts.push(format!("CUDA {cuda}"));
    }
    if let Some(major) = &variant.cudnn_major {
        parts.push(format!("cuDNN {major}"));
    }
    if let Some(major) = &variant.tensorrt_major {
        parts.push(format!("TensorRT {major}"));
    }
    if let Some(gpu) = &variant.gpu {
        parts.push(gpu.clone());
    }
    parts.join(", ")
}

fn pr_body(
    release: &Release,
    changes: &[Change],
    kept: &[Kept],
    unclaimed: &[&str],
    project_builds: &[&str],
) -> String {
    let tag = &release.tag;
    let commit = &changes[0].new.source_commit;
    let mut body = format!(
        "lightvector/KataGo 发布了 {tag}。本草稿 PR 由「KataGo 新版本检测」工作流生成，只更新 catalog 中\
         官方发布引擎包条目的文件名、大小、SHA-256、可执行文件大小与 SHA-256、必需文件列表、版本、\
         release tag、源码 tag 与源码提交，其他字段保持原样。工作流没有运行下载的程序。\n\n\
         - Release：{}（发布于 {}）：https://github.com/lightvector/KataGo/releases/tag/{tag}\n\
         - 源码提交：`{commit}`\n\n\
         ## 已更新的条目\n\n\
         | 条目 | 旧文件 | 新文件 | 大小（字节） | SHA-256 | 可执行文件大小（字节） | 可执行文件 SHA-256 |\n\
         |---|---|---|---|---|---|---|\n",
        markdown_text(&release.name),
        markdown_text(&release.published_at),
    );
    for Change { old, new, .. } in changes {
        body.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} |\n",
            new.id,
            markdown_text(&old.asset_name),
            markdown_text(&new.asset_name),
            new.size_bytes,
            new.sha256,
            new.executable_size_bytes,
            new.executable_sha256,
        ));
    }
    let list = |names: &[String]| names.iter().map(|n| markdown_text(n)).collect::<Vec<_>>().join("、");
    let mut files = String::new();
    for Change { old, new, .. } in changes {
        let added: Vec<String> = new
            .required_files
            .iter()
            .filter(|f| !old.required_files.contains(f))
            .cloned()
            .collect();
        let removed: Vec<String> = old
            .required_files
            .iter()
            .filter(|f| !new.required_files.contains(f))
            .cloned()
            .collect();
        let mut parts = Vec::new();
        if !added.is_empty() {
            parts.push(format!("新增 {}", list(&added)));
        }
        if !removed.is_empty() {
            parts.push(format!("移除 {}", list(&removed)));
        }
        if !parts.is_empty() {
            files.push_str(&format!("- `{}`：{}\n", new.id, parts.join("；")));
        }
    }
    body.push_str("\n### 必需文件变化\n\n");
    body.push_str(if files.is_empty() { "无。\n" } else { &files });
    let libraries: String = changes
        .iter()
        .filter(|c| !c.libraries.is_empty())
        .map(|c| format!("- `{}`：{}\n", c.new.id, markdown_text(&c.libraries.join("；"))))
        .collect();
    body.push_str("\n### 文件名中的依赖库版本变化\n\n");
    body.push_str(if libraries.is_empty() { "无。\n" } else { &libraries });

    body.push_str("\n## 未更新的条目\n\n");
    if kept.is_empty() {
        body.push_str("无。\n");
    }
    for Kept { id, reason } in kept {
        body.push_str(&format!("- `{id}`：{}\n", markdown_text(reason)));
    }
    body.push_str(&format!("\n## {tag} 中没有对应条目的资产\n\n不含 `+bs50` 构建。\n\n"));
    if unclaimed.is_empty() {
        body.push_str("无。\n");
    }
    for name in unclaimed {
        body.push_str(&format!("- {}\n", markdown_text(name)));
    }

    body.push_str(&format!(
        "\n## 待办\n\n\
         - [ ] 各后端版本检查：在对应平台与硬件上从本 PR 的 catalog 安装每个已更新的条目，确认引擎能启动、\
         报告的版本是 {}，分析能出结果：\n",
        release.version
    ));
    for Change { new, .. } in changes {
        let variant = parse_package_name(&new.asset_name, tag).map_or_else(String::new, |n| describe(&n.variant));
        body.push_str(&format!("  - [ ] `{}`（{}）\n", new.id, markdown_text(&variant)));
    }
    let project_builds: Vec<String> = project_builds.iter().map(|id| format!("`{id}`")).collect();
    body.push_str(&format!(
        "- [ ] macOS Metal 包另行构建：用 `.github/workflows/katago-macos.yml` 以 {tag} 构建，\
         发布后更新 {} 条目（本工作流不改这些条目）。\n\
         - [ ] 核对本工作流不改的字段：`licenseTexts` 中带版本的许可链接、`externalLibraries`、`cpuFeatures`、\
         `runtimeRequirement`，以及 `cuda`、`cudnn`、`tensorrt` 与 Windows NVIDIA 运行库的固定版本\
         （见上方依赖库版本变化）。\n\
         - [ ] 处理上方未更新的条目和没有对应条目的资产（如有）。\n\
         - [ ] 由 `GITHUB_TOKEN` 创建或更新的 PR，其 `pull_request` 工作流运行要有写权限的维护者批准后才执行。\
         合入前检出本 PR 的 head，运行 `cargo test -p lizzie-core --test resources`，并在本 PR 上记录 head SHA 与结果。\n",
        project_builds.join("、"),
    ));
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_over_256_characters_is_refused() {
        // The fixed part is 30 characters.
        let tag = |length: usize| format!("v1.1.{}", "1".repeat(length - 5));
        assert_eq!(pr_title(&tag(226)).unwrap().chars().count(), 256);
        let error = pr_title(&tag(227)).unwrap_err();
        assert!(error.contains("257 个字符，超过 256 个字符上限"), "{error}");
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert_eq!(compare_versions("1.18.2", "1.18.10"), Some(Ordering::Less));
        assert_eq!(compare_versions("1.19.0", "1.18.10"), Some(Ordering::Greater));
        assert_eq!(compare_versions("1.018.1", "1.18.1"), Some(Ordering::Equal));
        assert_eq!(compare_versions("1.18", "1.18.0"), None);
    }
}
