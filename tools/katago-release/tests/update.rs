//! The check as the workflow runs it: the binary on a recorded release (`fixtures/release.json`,
//! the v1.18.1 answer of the latest-release API with only the fields the check reads) and small
//! stand-in packages built from the catalog's own entries.
use lizzie_core::resources::Catalog;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::PathBuf, process::Command, sync::LazyLock};
use tempfile::TempDir;

const EMBEDDED: &str = include_str!("../../../crates/lizzie-core/resources/catalog.json");
const RELEASE: &str = include_str!("fixtures/release.json");
/// The recorded release and the commit its tag points at.
const TAG: &str = "v1.18.1";
const COMMIT: &str = "92ee95c0a4b25fec214da00951ab69e97e207729";
/// The release the stand-in catalog's official packages come from.
const OLD_TAG: &str = "v1.18.0";
const OLD_COMMIT: &str = "1111111111111111111111111111111111111111";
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

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}
fn sha256(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

/// The embedded catalog with every official package moved to `OLD_TAG`, so the recorded release
/// is newer than all of them and the cases do not depend on the catalog's current versions.
fn catalog() -> &'static str {
    static CATALOG: LazyLock<String> = LazyLock::new(|| {
        let mut json = json(EMBEDDED);
        for asset in json["assets"].as_object_mut().unwrap().values_mut() {
            if asset["origin"] != "official-release" {
                continue;
            }
            let old = asset["sourceTag"].as_str().unwrap().to_string();
            asset["assetName"] = asset["assetName"].as_str().unwrap().replace(&old, OLD_TAG).into();
            asset["version"] = OLD_TAG[1..].into();
            asset["releaseTag"] = OLD_TAG.into();
            asset["sourceTag"] = OLD_TAG.into();
            asset["sourceCommit"] = OLD_COMMIT.into();
        }
        let text = serde_json::to_string_pretty(&json).unwrap();
        Catalog::from_json(&text).expect("the stand-in catalog is valid");
        text
    });
    &CATALOG
}
/// The official entries of [`catalog`] by id.
fn official() -> BTreeMap<String, Value> {
    json(catalog())["assets"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, a)| a["origin"] == "official-release")
        .map(|(id, a)| (id.clone(), a.clone()))
        .collect()
}
/// The release file name of the same package in the recorded release.
fn new_name(entry: &Value) -> String {
    entry["assetName"].as_str().unwrap().replace(OLD_TAG, TAG)
}

/// A package's files: path in the zip and content.
type Files = Vec<(String, Vec<u8>)>;
/// A change to a package's files.
type Edit = fn(&mut Files);
/// The root library every stand-in Windows package adds, as a new release adds one. No KataGo
/// package ships it, so no entry lists it, whatever an earlier run of the workflow already added.
const NEW_LIBRARY: &str = "katago-test-new-library.dll";
/// A stand-in package for `entry` named `name`: every file and directory the entry requires, a
/// README, a certificate bundle and, on Windows, [`NEW_LIBRARY`]. `edit` changes the file list
/// first.
fn package(entry: &Value, name: &str, edit: impl FnOnce(&mut Files)) -> Vec<u8> {
    let mut files: Files = Vec::new();
    for required in entry["requiredFiles"].as_array().unwrap() {
        let required = required.as_str().unwrap();
        let path = if required.ends_with('/') {
            format!("{required}library/data.dat")
        } else {
            required.to_string()
        };
        files.push((path, format!("{name}/{required}").into_bytes()));
    }
    files.push(("README.txt".into(), b"KataGo".to_vec()));
    files.push(("cacert.pem".into(), b"certificates".to_vec()));
    if entry["platform"] == "windows-x64" {
        files.push((NEW_LIBRARY.into(), b"library".to_vec()));
    }
    edit(&mut files);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (path, data) in files {
        zip.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
/// The executable `package` puts into `name`.
fn executable(entry: &Value, name: &str) -> Vec<u8> {
    format!("{name}/{}", entry["executable"].as_str().unwrap()).into_bytes()
}

struct Run {
    dir: TempDir,
    release: Value,
}
struct Ran {
    success: bool,
    stderr: String,
    catalog: String,
    body: Option<String>,
    output: String,
    summary: String,
}
impl Run {
    /// A run on [`catalog`] and the recorded release, with a stand-in package for every official
    /// entry recorded under the name of its asset in the release.
    fn new() -> Self {
        let mut run = Self::empty(json(RELEASE));
        for entry in official().values() {
            let name = new_name(entry);
            run.add(&name, &package(entry, &name, |_| {}));
        }
        run
    }
    /// A run on [`catalog`] and `release`, with nothing recorded to download.
    fn empty(release: Value) -> Self {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("recorded")).unwrap();
        fs::write(dir.path().join("catalog.json"), catalog()).unwrap();
        fs::write(dir.path().join("recorded/commit.txt"), format!("{COMMIT}\n")).unwrap();
        Self { dir, release }
    }
    fn asset(&mut self, name: &str) -> &mut Value {
        self.release["assets"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["name"] == name)
            .unwrap_or_else(|| panic!("{name} is in the recorded release"))
    }
    /// Records `data` as the release asset `name` (added to the release when it has no such
    /// asset), with the release's size and digest set to its own.
    fn add(&mut self, name: &str, data: &[u8]) {
        if !self.release["assets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["name"] == name)
        {
            self.release["assets"].as_array_mut().unwrap().push(serde_json::json!({
                "name": name, "content_type": "application/x-zip-compressed", "state": "uploaded",
            }));
        }
        let asset = self.asset(name);
        asset["size"] = data.len().into();
        asset["digest"] = format!("sha256:{}", sha256(data)).into();
        fs::write(self.dir.path().join("recorded").join(name), data).unwrap();
    }
    fn remove(&mut self, name: &str) {
        self.release["assets"]
            .as_array_mut()
            .unwrap()
            .retain(|a| a["name"] != name);
    }
    fn run(&self) -> Ran {
        let path = |name: &str| self.dir.path().join(name);
        fs::write(path("recorded/release.json"), self.release.to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_katago-release"))
            .arg("--catalog")
            .arg(path("catalog.json"))
            .arg("--work-dir")
            .arg(path("work"))
            .arg("--body")
            .arg(path("body.md"))
            .arg("--recorded")
            .arg(path("recorded"))
            .env("GITHUB_OUTPUT", path("output"))
            .env("GITHUB_STEP_SUMMARY", path("summary"))
            .output()
            .unwrap();
        let read = |p: PathBuf| fs::read_to_string(p).unwrap_or_default();
        Ran {
            success: out.status.success(),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            catalog: read(path("catalog.json")),
            body: fs::read_to_string(path("body.md")).ok(),
            output: read(path("output")),
            summary: read(path("summary")),
        }
    }
}
impl Ran {
    fn updated(&self) -> Value {
        assert!(self.success, "{}\n{}", self.stderr, self.summary);
        Catalog::from_json(&self.catalog).expect("the updated catalog passes catalog validation");
        json(&self.catalog)
    }
    fn body(&self) -> &str {
        self.body.as_deref().expect("a pull request body")
    }
    /// A successful run that wrote nothing for the pull request.
    fn assert_nothing_written(&self) {
        assert!(self.success, "{}\n{}", self.stderr, self.summary);
        assert_eq!(self.catalog, catalog());
        assert_eq!(self.body, None);
        assert_eq!(self.output, "");
    }
    /// A failed run that wrote nothing for the pull request; the summary says why.
    fn assert_refused(&self, reason: &str) {
        assert!(!self.success, "{}", self.summary);
        assert_eq!(self.catalog, catalog());
        assert_eq!(self.body, None);
        assert_eq!(self.output, "");
        assert!(self.summary.contains("KataGo 新版本检测失败"), "{}", self.summary);
        assert!(self.stderr.contains(reason), "{reason}: {}", self.stderr);
    }
}

/// `entry` with its updated fields as the package `name` the stand-in `data` gives.
fn expected_entry(entry: &Value, name: &str, data: &[u8]) -> Value {
    let mut expected = entry.clone();
    let exe = executable(entry, name);
    // The new library is appended once, after the entry's own list.
    let mut required: Vec<Value> = entry["requiredFiles"].as_array().unwrap().clone();
    if entry["platform"] == "windows-x64" {
        required.push(NEW_LIBRARY.into());
    }
    let values: [Value; 10] = [
        name.into(),
        data.len().into(),
        sha256(data).into(),
        exe.len().into(),
        sha256(&exe).into(),
        required.into(),
        TAG[1..].into(),
        TAG.into(),
        TAG.into(),
        COMMIT.into(),
    ];
    for (field, value) in UPDATED_FIELDS.into_iter().zip(values) {
        expected[field] = value;
    }
    expected
}

/// `text` (a [`catalog`] layout) written the way a person may: spacing around a colon, an escaped
/// character in an entry the run updates but in a field it does not, a key on the same line as its
/// brace, and a final newline. None of it is on a line whose field the run updates.
fn noncanonical(text: &str) -> String {
    let mut text = text.to_string();
    for (from, to) in [
        ("\"schemaVersion\": 3", "\"schemaVersion\" :3"),
        ("\"cudnn\": \"9.8.0\"", "\"cudnn\":\"9\\u002e8.0\""),
        ("\"macos-arm64\": {", "\"macos-arm64\":{"),
    ] {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    text + "\n"
}

#[test]
fn every_official_package_takes_the_fields_of_its_own_asset_and_nothing_else_changes() {
    let run = Run::new();
    fs::write(run.dir.path().join("catalog.json"), noncanonical(catalog())).unwrap();
    let result = run.run();
    let updated = result.updated();

    let mut expected = json(catalog());
    for (id, entry) in official() {
        let name = new_name(&entry);
        let data = fs::read(run.dir.path().join("recorded").join(&name)).unwrap();
        expected["assets"][&id] = expected_entry(&entry, &name, &data);
    }
    // Every other entry, model and field is as before, and every byte outside the updated values
    // is the file's own, written as it was.
    assert_eq!(updated, expected);
    assert_eq!(result.catalog, noncanonical(&serde_json::to_string_pretty(&expected).unwrap()));

    // Each package matched its own platform, backend and variant among similar names.
    let names: Vec<(&str, &str)> = [
        ("windows-cpu-avx2", "katago-v1.18.1-eigenavx2-windows-x64.zip"),
        ("windows-cpu", "katago-v1.18.1-eigen-windows-x64.zip"),
        ("linux-nvidia-cu121", "katago-v1.18.1-cuda12.1-cudnn9.8.0-linux-x64.zip"),
        ("windows-nvidia", "katago-v1.18.1-cuda12.8-cudnn9.8.0-windows-x64.zip"),
        ("windows-tensorrt", "katago-v1.18.1-trt10.9.0-cuda12.8-windows-x64.zip"),
        (
            "windows-openvino",
            "katago-v1.18.1-onnx-openvino2026.2.1-windows-x64.zip",
        ),
        (
            "windows-rocm-gfx1151",
            "katago-v1.18.1-rocm7.13-gfx1151-windows-x64.zip",
        ),
        (
            "windows-rocm-gfx120x",
            "katago-v1.18.1-rocm7.13-gfx120X-windows-x64.zip",
        ),
    ]
    .into();
    for (id, name) in names {
        assert_eq!(updated["assets"][id]["assetName"], name, "{id}");
    }
    // The project's macOS builds and the models are untouched.
    let before = json(catalog());
    for id in ["macos-arm64", "macos-amd64"] {
        assert_eq!(updated["assets"][id], before["assets"][id]);
    }
    assert_eq!(updated["models"], before["models"]);

    assert_eq!(
        result.output,
        format!("changed=true\ntag={TAG}\ntitle=chore(catalog): KataGo 引擎包更新到 {TAG}\n")
    );
    let body = result.body();
    for text in [
        COMMIT,
        "https://github.com/lightvector/KataGo/releases/tag/v1.18.1",
        "Better Benchmark\\/Genconfig\\, Minor bugfixes",
        "| `windows-cpu-avx2` | katago\\-v1\\.18\\.0\\-eigenavx2\\-windows\\-x64\\.zip | katago\\-v1\\.18\\.1\\-eigenavx2\\-windows\\-x64\\.zip |",
        "- `windows-nvidia`：新增 katago\\-test\\-new\\-library\\.dll\n",
        "- [ ] 各后端版本检查",
        "  - [ ] `windows-rocm-gfx120x`（windows\\-x64\\, rocm\\, gfx120x）",
        "  - [ ] `linux-nvidia-cu121`（linux\\-x64\\, cuda\\, CUDA 12\\.1\\, cuDNN 9）",
        "- [ ] macOS Metal 包另行构建：先将 `.github/workflows/katago-macos.yml` 中的 `KATAGO_TAG` 更新为 v1.18.1，再运行该工作流并核对产物标签为 v1.18.1，发布后更新 `macos-amd64`、`macos-arm64` 条目（本工作流不改这些条目）。",
        "cargo test -p lizzie-core --test resources",
        // Assets no entry takes are listed: Linux ROCm, other CUDA and cuDNN versions.
        "- katago\\-v1\\.18\\.1\\-rocm7\\.14\\.0\\-linux\\-x64\\.zip\n",
        "- katago\\-v1\\.18\\.1\\-cuda12\\.1\\-cudnn8\\.9\\.7\\-linux\\-x64\\.zip\n",
    ] {
        assert!(body.contains(text), "{text}\n{body}");
    }
    assert!(!body.contains(&format!("以 {TAG} 构建")), "{body}");
    assert!(!body.contains("bs50.zip"), "{body}");
    assert!(body.contains("## 未更新的条目\n\n无。\n"), "{body}");
    // The work directory holds no package once read.
    let left: Vec<_> = fs::read_dir(run.dir.path().join("work")).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_package_with_no_asset_or_several_keeps_its_entry_and_is_listed() {
    let mut run = Run::new();
    run.remove("katago-v1.18.1-eigen-windows-x64.zip");
    // A second cuDNN 9 build of CUDA 12.1 for Linux: which one is meant is unclear.
    let entry = &official()["linux-nvidia-cu121"];
    let second = "katago-v1.18.1-cuda12.1-cudnn9.10.0-linux-x64.zip";
    run.add(second, &package(entry, second, |_| {}));
    // Windows CUDA 12.8 now built with cuDNN 9.10.0: still the one asset of its variant.
    let entry = &official()["windows-nvidia"];
    let cudnn = "katago-v1.18.1-cuda12.8-cudnn9.10.0-windows-x64.zip";
    run.remove("katago-v1.18.1-cuda12.8-cudnn9.8.0-windows-x64.zip");
    run.add(cudnn, &package(entry, cudnn, |_| {}));
    let result = run.run();
    let updated = result.updated();

    let before = json(catalog());
    for id in ["windows-cpu", "linux-nvidia-cu121"] {
        assert_eq!(updated["assets"][id], before["assets"][id], "{id}");
    }
    assert_eq!(
        updated["assets"]["windows-cpu-avx2"]["assetName"],
        "katago-v1.18.1-eigenavx2-windows-x64.zip"
    );
    assert_eq!(updated["assets"]["windows-nvidia"]["assetName"], cudnn);
    // The library version in the name changed; the entry's own cuDNN field is left as it was.
    assert_eq!(updated["assets"]["windows-nvidia"]["cudnn"], "9.8.0");

    let body = result.body();
    for text in [
        "- `windows-cpu`：v1\\.18\\.1 没有同一平台、后端与变体的资产\n",
        "- `linux-nvidia-cu121`：v1\\.18\\.1 有 2 个同一平台、后端与变体的资产：\
         katago\\-v1\\.18\\.1\\-cuda12\\.1\\-cudnn9\\.8\\.0\\-linux\\-x64\\.zip、\
         katago\\-v1\\.18\\.1\\-cuda12\\.1\\-cudnn9\\.10\\.0\\-linux\\-x64\\.zip\n",
        "- `windows-nvidia`：cuDNN 9\\.8\\.0 → 9\\.10\\.0\n",
    ] {
        assert!(body.contains(text), "{text}\n{body}");
    }
    assert!(result.summary.contains("`linux-nvidia-cu121`"), "{}", result.summary);
}

#[test]
fn a_package_the_app_would_not_install_keeps_its_entry_and_is_listed() {
    let mut run = Run::new();
    let entries = official();
    let broken: [(&str, Edit); 4] = [
        ("windows-opencl", |files| files.retain(|(p, _)| p != "default_gtp.cfg")),
        ("linux-opencl", |files| files.retain(|(p, _)| p != "katago")),
        // An entry that would land outside the installation directory.
        ("windows-directml", |files| {
            files.push(("../outside.dll".into(), b"x".to_vec()))
        }),
        // The executable inside a folder instead of at the root.
        ("linux-cpu", |files| {
            for (path, _) in files.iter_mut().filter(|(p, _)| p == "katago") {
                *path = "bin/katago".into();
            }
        }),
    ];
    for (id, edit) in broken {
        let name = new_name(&entries[id]);
        run.add(&name, &package(&entries[id], &name, edit));
    }
    let result = run.run();
    let updated = result.updated();
    let before = json(catalog());
    for id in ["windows-opencl", "linux-opencl", "windows-directml", "linux-cpu"] {
        assert_eq!(updated["assets"][id], before["assets"][id], "{id}");
    }
    assert_eq!(updated["assets"]["windows-cpu"]["releaseTag"], TAG);
    let body = result.body();
    for text in [
        "- `windows-opencl`：包的根目录没有 default\\_gtp\\.cfg\n",
        "- `linux-opencl`：包的根目录没有 katago\n",
        "- `linux-cpu`：包的根目录没有 katago\n",
        "- `windows-directml`：应用的安装校验未通过",
    ] {
        assert!(body.contains(text), "{text}\n{body}");
    }
}

#[test]
fn text_from_the_release_is_escaped_in_the_body() {
    let mut run = Run::new();
    run.release["name"] = "[x](https://e.example) <img src=x> @someone | `code`\n# heading".into();
    run.release["published_at"] = "**2026**".into();
    // A release asset whose name no entry takes is listed as it is named.
    run.release["assets"].as_array_mut().unwrap().push(serde_json::json!({
        "name": "katago-v1.18.1-[evil](https://e.example)-linux-x64.zip",
        "state": "uploaded", "size": 1, "digest": null,
    }));
    let result = run.run();
    result.updated();
    let body = result.body();
    assert!(
        body.contains(
            "- Release：\\[x\\]\\(https\\:\\/\\/e\\.example\\) \\<img src\\=x\\> \\@someone \\| \\`code\\` \\# heading（发布于 \\*\\*2026\\*\\*）"
        ),
        "{body}"
    );
    assert!(
        body.contains("- katago\\-v1\\.18\\.1\\-\\[evil\\]\\(https\\:\\/\\/e\\.example\\)\\-linux\\-x64\\.zip\n"),
        "{body}"
    );
    for raw in ["[x](", " <img", "[evil](", "\n# heading"] {
        assert!(!body.contains(raw), "{raw}\n{body}");
    }
}

#[test]
fn a_body_over_the_limit_is_refused_before_anything_is_written() {
    let mut run = Run::new();
    run.release["name"] = "a".repeat(60_000).into();
    run.run().assert_refused("超过 60000 字节上限");
}

#[test]
fn a_title_over_256_characters_is_refused_before_any_download() {
    // "chore(catalog): KataGo 引擎包更新到 " is 30 characters. The last number of these tags, too
    // long for any integer type, still makes them newer than the packages' 1.18.0.
    let run = |digits: usize| {
        let tag = format!("v1.18.{}", "1".repeat(digits));
        let mut release = json(RELEASE);
        release["tag_name"] = tag.clone().into();
        let name = format!("katago-{tag}-eigen-windows-x64.zip");
        release["assets"] = serde_json::json!([{ "name": name, "state": "uploaded", "size": 1, "digest": null }]);
        (Run::empty(release).run(), name)
    };
    let (result, _) = run(221);
    result.assert_refused("PR 标题 257 个字符，超过 256 个字符上限");
    // 256 characters pass the title and go on to the download (none is recorded).
    let (result, name) = run(220);
    result.assert_refused(&format!("下载或校验 {name} 失败"));
}

#[test]
fn a_release_is_newer_by_its_numbers_not_their_text() {
    // The packages are at 1.18.0; the release has no assets, so a newer one updates nothing.
    for (tag, newer) in [
        ("v1.9.0", false),
        ("v1.17.99", false),
        ("v1.018.000", false),
        ("v1.100.0", true),
        ("v1.18.1", true),
        ("v1.18.100000000000000000000", true),
    ] {
        let mut release = json(RELEASE);
        release["tag_name"] = tag.into();
        release["assets"] = Value::Array(Vec::new());
        let result = Run::empty(release).run();
        result.assert_nothing_written();
        let summary = if newer { "没有可更新的条目" } else { "无需更新" };
        assert!(result.summary.contains(summary), "{tag}: {}", result.summary);
    }
}

#[test]
fn packages_as_new_as_the_release_change_nothing_and_download_nothing() {
    // The embedded catalog has every official package at v1.18.1 or newer; nothing is recorded
    // to download.
    let run = Run::empty(json(RELEASE));
    fs::write(run.dir.path().join("catalog.json"), EMBEDDED).unwrap();
    let result = run.run();
    assert!(result.success, "{}", result.stderr);
    assert_eq!(result.catalog, EMBEDDED);
    assert_eq!(result.body, None);
    assert_eq!(result.output, "");
    assert!(result.summary.contains("无需更新"), "{}", result.summary);
}

#[test]
fn older_packages_without_any_asset_write_nothing_and_are_summarised() {
    let mut release = json(RELEASE);
    release["assets"] = Value::Array(Vec::new());
    let result = Run::empty(release).run();
    result.assert_nothing_written();
    assert!(result.summary.contains("没有可更新的条目"), "{}", result.summary);
    assert!(
        result
            .summary
            .contains("- `windows-rocm-gfx103x`：v1\\.18\\.1 没有同一平台、后端与变体的资产"),
        "{}",
        result.summary
    );
}

#[test]
fn a_package_other_than_the_release_digest_or_size_fails_the_run() {
    let mut run = Run::new();
    let name = new_name(&official()["windows-cpu"]);
    run.asset(&name)["digest"] = format!("sha256:{}", "0".repeat(64)).into();
    run.run()
        .assert_refused("下载或校验 katago-v1.18.1-eigen-windows-x64.zip 失败");

    let mut run = Run::new();
    let size = run.asset(&name)["size"].as_u64().unwrap();
    run.asset(&name)["size"] = (size + 1).into();
    run.run()
        .assert_refused("下载或校验 katago-v1.18.1-eigen-windows-x64.zip 失败");
}

#[test]
fn a_release_that_cannot_be_trusted_fails_the_run() {
    for (field, value, reason) in [
        ("tag_name", Value::from("v1.18"), "不是 vX.Y.Z"),
        ("prerelease", Value::from(true), "是草稿或预发布"),
    ] {
        let mut run = Run::new();
        run.release[field] = value;
        run.run().assert_refused(reason);
    }
    let run = Run::new();
    fs::write(run.dir.path().join("recorded/commit.txt"), "not a commit").unwrap();
    run.run().assert_refused("不是 40 位小写十六进制 SHA");
    let run = Run::new();
    fs::remove_file(run.dir.path().join("recorded/commit.txt")).unwrap();
    run.run().assert_refused("读取 v1.18.1 的源码提交失败");
}
