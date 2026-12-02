//! The update as the workflow runs it: the binary on recorded katagotraining responses
//! (`fixtures/strongest.json` and `fixtures/networks.html`, recorded from the live site) and
//! small stand-in network files.
use lizzie_core::resources::Catalog;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf, process::Command, sync::LazyLock};
use tempfile::TempDir;

const EMBEDDED: &str = include_str!("../../../crates/lizzie-core/resources/catalog.json");
const STRONGEST: &str = include_str!("fixtures/strongest.json");
const NETWORKS: &str = include_str!("fixtures/networks.html");
const MODELS: &str = "https://media.katagotraining.org/uploaded/networks/models/kata1/";
/// The recorded strongest network.
const NEW: &str = "kata1-tf3-b11c768-s12382M-d6533M";
/// The network before it, the catalog's recommended weight in these cases.
const OLD: &str = "kata1-tf3-b11c768-s12002M-d6304M";
const OLD_SHA256: &str = "4a6312e80faadee7b7dd28689a2e87a1efb4640c10132f16290da7a17b4c6d9e";
const B18: &str = "kata1-b18c384nbt-s9996604416-d4316597426";

/// The embedded catalog with its recommended weight (`b11-flagship`) set to `OLD`, so the cases do
/// not depend on the network the weekly update last made it.
fn catalog() -> &'static str {
    static CATALOG: LazyLock<String> = LazyLock::new(|| {
        let mut json: Value = serde_json::from_str(EMBEDDED).unwrap();
        assert_eq!(json["defaultModelId"], "b11-flagship");
        let model = &mut json["models"]["b11-flagship"];
        model["fileName"] = format!("{OLD}.bin.gz").into();
        model["downloadUrl"] = format!("{MODELS}{OLD}.bin.gz").into();
        model["publishedAt"] = "2026-09-25".into();
        model["sizeBytes"] = 262017809.into();
        model["sha256"] = OLD_SHA256.into();
        model["architecture"] = "transformer".into();
        model["displayFamily"] = "11B".into();
        model["minimumKataGoVersion"] = "1.17.0".into();
        let text = serde_json::to_string_pretty(&json).unwrap();
        Catalog::from_json(&text).expect("the stand-in catalog is valid");
        text
    });
    &CATALOG
}

struct Run {
    dir: TempDir,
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
    /// A run whose catalog is `catalog` and whose recorded API answers `strongest`.
    fn new(catalog: &str, strongest: &Value) -> Self {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("recorded")).unwrap();
        fs::write(dir.path().join("catalog.json"), catalog).unwrap();
        fs::write(dir.path().join("recorded/strongest.json"), strongest.to_string()).unwrap();
        fs::write(dir.path().join("recorded/networks.html"), NETWORKS).unwrap();
        Self { dir }
    }
    fn recorded(&self, file: &str) -> PathBuf {
        self.dir.path().join("recorded").join(file)
    }
    fn run(&self) -> Ran {
        let path = |name: &str| self.dir.path().join(name);
        let out = Command::new(env!("CARGO_BIN_EXE_recommended-weight"))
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
    /// A failed run that produced no pull request content: the catalog is as it was, there is no
    /// body and no output for the pull request step; the summary says why.
    fn assert_refused(&self, catalog: &str, reason: &str) {
        assert!(!self.success, "{}", self.summary);
        assert_eq!(self.catalog, catalog);
        assert_eq!(self.body, None);
        assert_eq!(self.output, "");
        assert!(self.summary.contains("推荐权重更新失败"), "{}", self.summary);
        assert!(self.stderr.contains(reason), "{reason}: {}", self.stderr);
    }
}

/// The recorded API answer, with `name` as the strongest network at its official URL.
fn strongest(name: &str, data: &[u8]) -> Value {
    let mut json: Value = serde_json::from_str(STRONGEST).unwrap();
    json["name"] = name.into();
    json["model_file"] = format!("{MODELS}{name}.bin.gz").into();
    json["model_file_bytes"] = data.len().into();
    json["model_file_sha256"] = format!("{:x}", Sha256::digest(data)).into();
    json
}
/// A small gzip network file whose model header is `header`.
fn network(header: &str) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(format!("{header}\n17\n22\n19\n20.0\n20.0\ntrunk\n11\n768\n").as_bytes())
        .unwrap();
    gz.write_all(&[7; 4096]).unwrap();
    gz.finish().unwrap()
}
/// A run where `name` is the strongest network and its file's header is `header`.
fn run_with(catalog: &str, name: &str, header: &str) -> (Run, Vec<u8>) {
    let data = network(header);
    let run = Run::new(catalog, &strongest(name, &data));
    fs::write(run.recorded(&format!("{name}.bin.gz")), &data).unwrap();
    (run, data)
}
/// [`catalog`] with every package at KataGo `version`.
fn catalog_with_packages_at(version: &str) -> String {
    let mut json: Value = serde_json::from_str(catalog()).unwrap();
    for asset in json["assets"].as_object_mut().unwrap().values_mut() {
        let old = asset["sourceTag"].as_str().unwrap().to_string();
        let name = asset["assetName"]
            .as_str()
            .unwrap()
            .replace(&old, &format!("v{version}"));
        let tag = asset["releaseTag"]
            .as_str()
            .unwrap()
            .replace(&old, &format!("v{version}"));
        asset["version"] = version.into();
        asset["sourceTag"] = format!("v{version}").into();
        asset["releaseTag"] = tag.into();
        asset["assetName"] = name.into();
    }
    let text = serde_json::to_string_pretty(&json).unwrap();
    Catalog::from_json(&text).expect("the stand-in catalog is valid");
    text
}
fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn the_same_network_leaves_everything_unchanged() {
    // Nothing is downloaded: the recorded directory has no network file.
    let run = Run::new(catalog(), &strongest(OLD, b"unused"));
    let result = run.run();
    assert!(result.success, "{}", result.stderr);
    assert_eq!(result.catalog, catalog());
    assert_eq!(result.body, None);
    assert_eq!(result.output, "");
    assert!(result.summary.contains("无需更新"), "{}", result.summary);
    assert!(!run.dir.path().join("work").join(format!("{OLD}.bin.gz")).exists());
}

#[test]
fn a_new_network_updates_only_the_recommended_weight_and_writes_the_pull_request() {
    let (run, data) = run_with(catalog(), NEW, NEW);
    let result = run.run();
    assert!(result.success, "{}", result.stderr);

    let updated = Catalog::from_json(&result.catalog).expect("the updated catalog passes catalog validation");
    let model = updated.model(&updated.default_model_id).unwrap();
    assert_eq!(updated.default_model_id, "b11-flagship");
    assert_eq!(model.file_name, format!("{NEW}.bin.gz"));
    assert_eq!(model.download_url, format!("{MODELS}{NEW}.bin.gz"));
    assert_eq!(model.published_at, "2026-11-01");
    assert_eq!(model.size_bytes, data.len() as u64);
    assert_eq!(model.sha256, format!("{:x}", Sha256::digest(&data)));
    assert_eq!(model.architecture, "transformer");
    assert_eq!(model.display_family, "11B");
    assert_eq!(model.minimum_kata_go_version, "1.17.0");
    // Every other value is as before, and so is the text outside the changed values.
    let mut expected = json(catalog());
    let entry = &mut expected["models"]["b11-flagship"];
    entry["fileName"] = model.file_name.clone().into();
    entry["downloadUrl"] = model.download_url.clone().into();
    entry["publishedAt"] = model.published_at.clone().into();
    entry["sizeBytes"] = model.size_bytes.into();
    entry["sha256"] = model.sha256.clone().into();
    assert_eq!(json(&result.catalog), expected);
    let changed = catalog()
        .lines()
        .zip(result.catalog.lines())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        (catalog().lines().count(), changed),
        (result.catalog.lines().count(), 5)
    );

    let body = result.body.expect("a pull request body");
    for text in [
        "kata1\\-tf3\\-b11c768\\-s12382M\\-d6533M\\.bin\\.gz",
        "kata1\\-tf3\\-b11c768\\-s12002M\\-d6304M\\.bin\\.gz",
        "14637\\.2 ± 16\\.0 \\- \\(4\\,338 games\\)",
        "14596\\.7 ± 14\\.3 \\- \\(5\\,450 games\\)",
        &model.sha256,
        "4a6312e80faadee7b7dd28689a2e87a1efb4640c10132f16290da7a17b4c6d9e",
        "https://katagotraining.org/api/networks/get_strongest/",
        "https://katagotraining.org/networks/",
        "cargo test -p lizzie-core --test resources",
        "head SHA",
        "GITHUB_TOKEN",
    ] {
        assert!(body.contains(text), "{text}\n{body}");
    }
    assert_eq!(
        result.output,
        format!("changed=true\nmodel={NEW}\ntitle=chore(catalog): 推荐权重更新为 {NEW}\n")
    );
    assert!(result.summary.contains("已生成"), "{}", result.summary);
}

#[test]
fn elo_is_unknown_without_the_networks_list() {
    let (run, _) = run_with(catalog(), NEW, NEW);
    fs::remove_file(run.recorded("networks.html")).unwrap();
    let result = run.run();
    assert!(result.success, "{}", result.stderr);
    let body = result.body.unwrap();
    assert!(body.contains("| Elo | 未知 | 未知 |"), "{body}");
}

#[test]
fn listing_text_other_than_a_plain_rating_is_unknown() {
    // The page's own markup is dropped by the list parser; text written with entities is not.
    for elo in [
        "&lt;img src=x onerror=alert(1)&gt; [x](https://evil.example) @maintainer | `cmd` ![i](x)\n# head".to_string(),
        format!("14637.2 ± 16.0 - (4,338 games) {}", "x".repeat(200_000)),
        "1".repeat(80_000),
    ] {
        let (run, _) = run_with(catalog(), NEW, NEW);
        fs::write(
            run.recorded("networks.html"),
            NETWORKS.replace("14637.2 ± 16.0 - (4,338 games)", &elo),
        )
        .unwrap();
        let result = run.run();
        assert!(result.success, "{}", result.stderr);
        let body = result.body.unwrap();
        let row = body.lines().find(|l| l.starts_with("| Elo |")).unwrap();
        assert_eq!(row, "| Elo | 14596\\.7 ± 14\\.3 \\- \\(5\\,450 games\\) | 未知 |");
        assert!(body.len() < 8_000, "{}", body.len());
    }
}

#[test]
fn a_creation_date_that_is_no_calendar_date_is_refused() {
    for (date, reason) in [
        ("2026-13-45T00:00:00Z", "不是有效日期"),
        ("2026-02-29T00:00:00Z", "不是有效日期"),
        ("٢٠٢٦-١١-٠١T00:00:00Z", "lacks creation date"),
    ] {
        let (run, data) = run_with(catalog(), NEW, NEW);
        let mut answer = strongest(NEW, &data);
        answer["created_at"] = date.into();
        fs::write(run.recorded("strongest.json"), answer.to_string()).unwrap();
        run.run().assert_refused(catalog(), reason);
    }
}

#[test]
fn a_network_whose_transformer_marks_disagree_is_refused() {
    // The API name marks a Transformer generation the app's classifier does not know, and a
    // `tflrs` network without the mark.
    for name in [
        "kata1-tf4-b11c768-s12382M-d6533M",
        "kata1-b10c384nbttflrs-s1000M-d1000M",
    ] {
        let (run, _) = run_with(catalog(), name, name);
        run.run().assert_refused(catalog(), "名称标记与 Transformer 判断不一致");
    }
}

#[test]
fn a_residual_network_needs_no_katago_version() {
    let catalog = catalog_with_packages_at("1.16.4");
    let (run, _) = run_with(&catalog, B18, B18);
    let result = run.run();
    assert!(result.success, "{}", result.stderr);
    let updated = Catalog::from_json(&result.catalog).unwrap();
    let model = updated.model(&updated.default_model_id).unwrap();
    assert_eq!(
        (
            model.architecture.as_str(),
            model.display_family.as_str(),
            model.minimum_kata_go_version.as_str()
        ),
        ("residual", "18B", "")
    );
}

#[test]
fn a_transformer_newer_than_the_oldest_package_is_refused() {
    let catalog = catalog_with_packages_at("1.16.4");
    let (run, _) = run_with(&catalog, NEW, NEW);
    run.run()
        .assert_refused(&catalog, "需要 KataGo 1.17.0，高于 catalog 中引擎包的最低版本 1.16.4");
}

#[test]
fn a_download_url_not_bound_to_the_file_name_is_refused() {
    for url in [
        format!("https://evil.example/uploaded/networks/models/kata1/{NEW}.bin.gz"),
        format!("http://media.katagotraining.org/uploaded/networks/models/kata1/{NEW}.bin.gz"),
        format!("https://media.katagotraining.org/uploaded/networks/models_extra/{NEW}.bin.gz"),
        format!("{MODELS}{OLD}.bin.gz"),
        format!("{MODELS}{NEW}.bin.gz?x=1"),
    ] {
        let (run, data) = run_with(catalog(), NEW, NEW);
        let mut answer = strongest(NEW, &data);
        answer["model_file"] = url.into();
        fs::write(run.recorded("strongest.json"), answer.to_string()).unwrap();
        run.run()
            .assert_refused(catalog(), "Untrusted official strongest download URL");
    }
}

#[test]
fn a_network_name_outside_the_catalog_rules_is_refused() {
    for name in [
        "../kata1-tf3-b11c768-s1M-d1M",
        "kata1-tf3-b11c768-s1M-d1M/../../x",
        "kata1-tf3-b11c768-s1M d1M",
        "kata1-b11c768",
        "b11c768h12nbt3tflrs-fson-silu",
        "kata1-tf3-b11c768-s1M-d1M`id`",
        "",
    ] {
        let data = network(name);
        let mut answer = strongest(name, &data);
        answer["model_file"] = format!("{MODELS}{name}.bin.gz").into();
        Run::new(catalog(), &answer)
            .run()
            .assert_refused(catalog(), "Unsupported official strongest network");
    }
}

#[test]
fn a_model_header_other_than_the_file_name_is_refused() {
    for header in [
        "kata1-tf3-b11c768-s12002M-d6304M",
        "b11c768h12nbt3tflrs-fson-silu",
        "KATA1-TF3-B11C768-S12382M-D6533M",
    ] {
        let (run, _) = run_with(catalog(), NEW, header);
        run.run().assert_refused(catalog(), "与文件名");
    }
    // A file without a model header.
    let data = b"not a network".to_vec();
    let run = Run::new(catalog(), &strongest(NEW, &data));
    fs::write(run.recorded(&format!("{NEW}.bin.gz")), &data).unwrap();
    run.run().assert_refused(catalog(), "读不出");
}

#[test]
fn a_file_other_than_the_api_digest_or_size_is_refused() {
    let (run, data) = run_with(catalog(), NEW, NEW);
    let mut answer = strongest(NEW, &data);
    answer["model_file_sha256"] = "0".repeat(64).into();
    fs::write(run.recorded("strongest.json"), answer.to_string()).unwrap();
    run.run().assert_refused(catalog(), "Integrity failure");

    let (run, data) = run_with(catalog(), NEW, NEW);
    let mut answer = strongest(NEW, &data);
    answer["model_file_bytes"] = (data.len() + 1).into();
    fs::write(run.recorded("strongest.json"), answer.to_string()).unwrap();
    run.run().assert_refused(catalog(), "Integrity failure");
}

#[test]
fn a_failed_api_or_download_is_refused() {
    // No network file was recorded: the download fails.
    let data = network(NEW);
    Run::new(catalog(), &strongest(NEW, &data))
        .run()
        .assert_refused(catalog(), "HTTP 404");
    let run = Run::new(catalog(), &strongest(NEW, &data));
    fs::write(run.recorded("strongest.json"), "<html>maintenance</html>").unwrap();
    run.run().assert_refused(catalog(), "最强网络接口");
}

const BRANCH: &str = "automation/recommended-weight";
const PUSHED: &str = "1111111111111111111111111111111111111111";
/// One open pull request as `gh pr list --json
/// number,headRefName,baseRefName,headRepositoryOwner,isCrossRepository,headRefOid` lists it.
fn pr(number: u64, owner: &str, cross: bool, head: &str, base: &str, oid: &str) -> Value {
    serde_json::json!({
        "number": number, "headRefName": head, "baseRefName": base, "headRefOid": oid,
        "headRepositoryOwner": {"id": "MDQ6VXNlcjE=", "login": owner}, "isCrossRepository": cross,
    })
}
/// The workflow's `select-pr` on `prs`: whether it succeeded, what it printed and its errors.
fn select(prs: &[Value]) -> (bool, String, String) {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("prs.json");
    fs::write(&file, Value::from(prs.to_vec()).to_string()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_recommended-weight"))
        .arg("select-pr")
        .arg("--prs")
        .arg(&file)
        .args([
            "--branch",
            BRANCH,
            "--base",
            "main",
            "--owner",
            "qiyi71w",
            "--head-oid",
            PUSHED,
        ])
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

#[test]
fn only_this_repositorys_pull_request_from_the_branch_is_updated() {
    let own = pr(7, "qiyi71w", false, BRANCH, "main", PUSHED);
    let fork = pr(
        8,
        "someone",
        true,
        BRANCH,
        "main",
        "2222222222222222222222222222222222222222",
    );
    // A fork's pull request of the same branch name is never chosen: without ours, one is opened.
    assert_eq!(select(std::slice::from_ref(&fork)), (true, String::new(), String::new()));
    assert_eq!(select(&[fork.clone(), own]).1, "7");
    assert_eq!(select(&[]), (true, String::new(), String::new()));
    // Ours to another base, a cross-repository head under our login, a branch that only starts
    // with ours and a head whose owner is gone are not it either.
    for other in [
        pr(9, "qiyi71w", false, BRANCH, "release", PUSHED),
        pr(10, "qiyi71w", true, BRANCH, "main", PUSHED),
        pr(11, "qiyi71w", false, &format!("{BRANCH}-x"), "main", PUSHED),
        serde_json::json!({"number": 12, "headRefName": BRANCH, "baseRefName": "main", "headRefOid": PUSHED,
            "headRepositoryOwner": null, "isCrossRepository": false}),
    ] {
        assert_eq!(
            select(&[other.clone(), fork.clone()]),
            (true, String::new(), String::new()),
            "{other}"
        );
    }
}

#[test]
fn an_unsafe_pull_request_choice_fails() {
    // Our pull request's head is not the commit just pushed.
    let stale = pr(
        7,
        "qiyi71w",
        false,
        BRANCH,
        "main",
        "3333333333333333333333333333333333333333",
    );
    let (ok, out, err) = select(&[stale]);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("不是刚推送的提交"), "{err}");
    // Two of ours: which one is meant is unclear.
    let own = pr(7, "qiyi71w", false, BRANCH, "main", PUSHED);
    let (ok, out, err) = select(&[own, pr(9, "qiyi71w", false, BRANCH, "main", PUSHED)]);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("2 个"), "{err}");
}
