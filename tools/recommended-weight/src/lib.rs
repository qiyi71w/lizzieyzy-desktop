//! The recommended-weight update the weekly workflow runs (`.github/workflows/recommended-weight.yml`).
//!
//! It compares katagotraining's strongest network with the catalog's recommended weight (the
//! model `defaultModelId` names). When they differ it downloads the network, checks it and returns
//! the updated catalog text and the pull request body; any failed check is an error and nothing
//! is produced. The input rules are the app's own: [`r::parse_official_strongest`] binds the
//! download URL to the network name, [`Catalog::from_json`] validates the updated catalog,
//! [`r::download`] checks the file's size and SHA-256 against the API, and
//! [`r::read_weight_model_name`] reads its model header.
use lizzie_core::resources::{self as r, Catalog};
use serde_json::Value;
use std::{io::Read, path::Path, sync::atomic::AtomicBool};

/// The catalog the workflow updates, relative to the repository root.
pub const CATALOG_PATH: &str = "crates/lizzie-core/resources/catalog.json";
/// The largest metadata response (API JSON, networks page) read.
const METADATA_LIMIT: u64 = 4 * 1024 * 1024;
/// The largest network accepted; katagotraining's largest networks are well below it.
pub const MODEL_SIZE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
/// What a pull request body shows when the networks list has no Elo for a network.
const UNKNOWN: &str = "未知";
/// The largest pull request body written, in bytes; GitHub refuses a body over 65536 characters.
pub const PR_BODY_LIMIT: usize = 60_000;
/// The longest pull request title GitHub accepts, in characters. The title is also the commit
/// message, so it is checked here, before the workflow pushes.
pub const PR_TITLE_LIMIT: usize = 256;

#[derive(Debug)]
pub enum Outcome {
    /// The recommended weight already is the strongest network.
    Unchanged {
        model: String,
    },
    Updated(Update),
}
#[derive(Debug)]
pub struct Update {
    pub old_model: String,
    pub new_model: String,
    /// The whole catalog file with only the recommended weight's fields changed.
    pub catalog_json: String,
    pub title: String,
    pub body: String,
}

/// The fields of the recommended weight one update replaces, in the catalog's spelling.
const UPDATED_FIELDS: [&str; 8] = [
    "fileName",
    "downloadUrl",
    "publishedAt",
    "sizeBytes",
    "sha256",
    "architecture",
    "displayFamily",
    "minimumKataGoVersion",
];

/// Checks katagotraining's strongest network against the catalog text `catalog_json`. The network
/// file is downloaded into `work_dir`. An error says which check failed.
pub fn check(catalog_json: &str, fetch: &dyn r::Fetch, work_dir: &Path) -> Result<Outcome, String> {
    let catalog = Catalog::from_json(catalog_json).map_err(|e| format!("当前 catalog 无效：{e}"))?;
    let old = catalog.model(&catalog.default_model_id).map_err(|e| e.to_string())?;
    let strongest = fetch_text(fetch, r::STRONGEST_URL)
        .and_then(|body| r::parse_official_strongest(&body))
        .map_err(|e| format!("最强网络接口：{e}"))?;
    let name = strongest.name.clone();
    let file_name = format!("{name}.bin.gz");
    if file_name == old.file_name {
        return Ok(Outcome::Unchanged { model: name });
    }

    // The API's Transformer mark (`kata1-tf<n>-`) and the app's classifier must agree, or the
    // catalog would record the wrong architecture and KataGo version.
    let transformer = r::is_transformer_weight(&file_name);
    if strongest.transformer != transformer {
        return Err(format!("{name} 的架构无法确定：名称标记与 Transformer 判断不一致"));
    }
    if !is_calendar_date(&strongest.published_at) {
        return Err(format!(
            "最强网络接口的创建日期 {} 不是有效日期",
            strongest.published_at
        ));
    }

    // Transformer networks need KataGo 1.17.0; every catalog package must run the new network.
    let lowest = lowest_package_version(&catalog)?;
    let compatibility = r::weight_compatibility(&file_name, Some(&lowest.1));
    let minimum_version = compatibility.minimum_version.unwrap_or_default();
    if !compatibility.compatible {
        return Err(format!(
            "{name} 需要 KataGo {minimum_version}，高于 catalog 中引擎包的最低版本 {}（{}）",
            lowest.1, lowest.0
        ));
    }

    let size = strongest
        .size_bytes
        .filter(|n| *n <= MODEL_SIZE_LIMIT)
        .ok_or_else(|| format!("最强网络接口给出的大小超过 {MODEL_SIZE_LIMIT} 字节上限"))?;
    // The one katagotraining address the network service names: weights never go through the
    // GitHub download accelerator, and there is no other address to fall back to.
    let spec = r::DownloadSpec {
        urls: vec![strongest.download_url.clone()],
        file_name: file_name.clone(),
        size: Some(size),
        sha256: strongest.sha256.clone(),
    };
    let downloaded = r::download(fetch, work_dir, &spec, &AtomicBool::new(false), |_| {}, |_, _| {})
        .map_err(|e| format!("下载或校验 {file_name} 失败：{e}"))?;
    match r::read_weight_model_name(&downloaded.path) {
        Some(header) if header == name => {}
        Some(header) => return Err(format!("文件头模型名 {header} 与文件名 {file_name} 不一致")),
        None => return Err(format!("读不出 {file_name} 的文件头模型名")),
    }

    let values: [Value; 8] = [
        file_name.clone().into(),
        strongest.download_url.clone().into(),
        strongest.published_at.clone().into(),
        downloaded.size.into(),
        downloaded.sha256.clone().into(),
        if transformer { "transformer" } else { "residual" }.into(),
        display_family(&name)?.into(),
        minimum_version.into(),
    ];
    let fields: Vec<(&str, Value)> = UPDATED_FIELDS.into_iter().zip(values).collect();
    let catalog_text = replace_fields(catalog_json, &["models", &catalog.default_model_id], &fields)?;
    let updated = Catalog::from_json(&catalog_text).map_err(|e| format!("更新后的 catalog 无效：{e}"))?;
    let new = updated.model(&updated.default_model_id).map_err(|e| e.to_string())?;

    // The networks list only adds Elo to the body; without it the body says 未知.
    let list = fetch_text(fetch, r::NETWORKS_URL)
        .and_then(|html| r::parse_official_weight_table(&html))
        .unwrap_or_default();
    // Only a plain rating (`14637.2 ± 16.0 - (4,338 games)`) is shown; other text is 未知.
    let elo = |model: &str| {
        list.iter()
            .find(|w| w.name == model && is_plain_elo(&w.elo))
            .map_or(UNKNOWN, |w| w.elo.as_str())
            .to_string()
    };
    let body = pr_body(
        &catalog.default_model_id,
        old,
        new,
        &[elo(old.model_name()), elo(&name)],
        &lowest,
    );
    check_body_size(&body)?;
    let title = format!("chore(catalog): 推荐权重更新为 {name}");
    let length = title.chars().count();
    if length > PR_TITLE_LIMIT {
        return Err(format!("PR 标题 {length} 个字符，超过 {PR_TITLE_LIMIT} 个字符上限"));
    }
    Ok(Outcome::Updated(Update {
        old_model: old.model_name().into(),
        new_model: name.clone(),
        catalog_json: catalog_text,
        title,
        body,
    }))
}

/// A metadata response's text (at most 4 MiB), bounded like the app's reads of the same pages.
pub fn fetch_text(fetch: &dyn r::Fetch, url: &str) -> r::ResourceResult<String> {
    let response = fetch.get(url, None)?;
    if !(200..300).contains(&response.status) {
        return Err(r::ResourceError::Http(response.status));
    }
    let mut body = String::new();
    response.body.take(METADATA_LIMIT + 1).read_to_string(&mut body)?;
    if body.len() as u64 > METADATA_LIMIT {
        return Err(r::ResourceError::Invalid("Remote metadata too large".into()));
    }
    Ok(body)
}

/// Whether `date` is a real `YYYY-MM-DD` calendar date.
fn is_calendar_date(date: &str) -> bool {
    let parts: Vec<&str> = date.split('-').collect();
    let [year, month, day] = parts[..] else { return false };
    let number = |text: &str, len: usize| {
        (text.len() == len && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
    };
    let (Some(year), Some(month), Some(day)) = (number(year, 4), number(month, 2), number(day, 2)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

/// Whether `elo` is a short plain rating as the networks list writes it: a number, optionally its
/// uncertainty and game count (`14637.2 ± 16.0 - (4,338 games)`).
fn is_plain_elo(elo: &str) -> bool {
    static PLAIN: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| {
        fancy_regex::Regex::new(
            r"^[+-]?[0-9]{1,6}(?:\.[0-9]{1,3})?(?: ± [0-9]{1,5}(?:\.[0-9]{1,3})?)?(?: - \([0-9][0-9,]{0,12} games\))?$",
        )
        .expect("Elo pattern")
    });
    PLAIN.is_match(elo).unwrap_or(false)
}

/// Refuses a pull request body of [`PR_BODY_LIMIT`] bytes or more.
pub fn check_body_size(body: &str) -> Result<(), String> {
    if body.len() >= PR_BODY_LIMIT {
        return Err(format!("PR 正文 {} 字节，超过 {PR_BODY_LIMIT} 字节上限", body.len()));
    }
    Ok(())
}

/// The open pull request the workflow updates, from the REST list `GET
/// /repos/{repository}/pulls?state=open&head={owner}:{branch}&base={base}`: the one whose head is
/// the branch `branch` of `repository` itself (never a fork's branch of the same name) and whose
/// base is `base` in `repository`. With `head_oid`, its head must be that commit, the one just
/// pushed. `None` when there is none, so a new pull request is opened.
pub fn select_pull_request(
    prs_json: &str,
    branch: &str,
    base: &str,
    repository: &str,
    head_oid: Option<&str>,
) -> Result<Option<u64>, String> {
    let prs: Vec<Value> = serde_json::from_str(prs_json).map_err(|e| format!("无法读取 PR 列表：{e}"))?;
    let in_repository = |side: &Value| {
        side["repo"]["full_name"]
            .as_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(repository))
    };
    let own: Vec<&Value> = prs
        .iter()
        .filter(|pr| {
            in_repository(&pr["head"])
                && pr["head"]["ref"] == branch
                && in_repository(&pr["base"])
                && pr["base"]["ref"] == base
        })
        .collect();
    let pr = match own[..] {
        [] => return Ok(None),
        [pr] => pr,
        _ => return Err(format!("本仓库有 {} 个 {branch} → {base} 的 PR", own.len())),
    };
    let number = pr["number"].as_u64().ok_or("PR 列表缺少编号")?;
    if let Some(head_oid) = head_oid.filter(|oid| pr["head"]["sha"] != *oid) {
        return Err(format!("PR #{number} 的 head 不是刚推送的提交 {head_oid}"));
    }
    Ok(Some(number))
}

/// The catalog package with the lowest KataGo version: its id and version.
fn lowest_package_version(catalog: &Catalog) -> Result<(String, String), String> {
    let mut lowest: Option<((u32, u32, u32), &str, &str)> = None;
    for (id, asset) in &catalog.assets {
        let mut parts = asset.version.split('.').map(|p| p.parse::<u32>().ok());
        let version = match (
            parts.next().flatten(),
            parts.next().flatten(),
            parts.next().flatten(),
            parts.next(),
        ) {
            (Some(a), Some(b), Some(c), None) => (a, b, c),
            _ => return Err(format!("引擎包 {id} 的版本 {} 不是 x.y.z", asset.version)),
        };
        if lowest.is_none_or(|(v, ..)| version < v) {
            lowest = Some((version, id, &asset.version));
        }
    }
    lowest
        .map(|(_, id, version)| (id.to_string(), version.to_string()))
        .ok_or_else(|| "catalog 没有引擎包".to_string())
}

/// The family shown for a network, as the catalog writes it: `kata1-tf3-b11c768-…` is `11B`.
fn display_family(name: &str) -> Result<String, String> {
    let rest = name.strip_prefix("kata1-").unwrap_or(name);
    let rest = match rest.split_once('-') {
        Some((tf, rest)) if tf.len() > 2 && tf.starts_with("tf") && tf[2..].bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => rest,
    };
    let blocks: String = rest
        .strip_prefix('b')
        .unwrap_or("")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if blocks.is_empty() {
        return Err(format!("无法从 {name} 读出网络块数"));
    }
    Ok(format!("{blocks}B"))
}

/// `text` with the fields `fields` of the JSON object at `path` (object keys from the root)
/// replaced by their values, every other byte unchanged. A non-empty array or object value is
/// written pretty-printed at the indentation of the line its field starts on, as the catalog is.
/// The result must parse to the original document with exactly those fields changed.
pub fn replace_fields(text: &str, path: &[&str], fields: &[(&str, Value)]) -> Result<String, String> {
    let location = path.join("/");
    let shape = || format!("catalog 结构无法定位 {location}");
    let mut at = skip_space(text, 0);
    for key in path {
        let object = members(text, at).ok_or_else(shape)?;
        at = object.iter().find(|m| m.key == *key).ok_or_else(shape)?.value.0;
    }
    let object = members(text, at).ok_or_else(shape)?;
    let mut spans = Vec::new();
    for (key, value) in fields {
        let field = object
            .iter()
            .find(|m| m.key == *key)
            .ok_or_else(|| format!("{location} 缺少字段 {key}"))?;
        spans.push((field.value, encode_at(text, field.value.0, value)?));
    }
    spans.sort_by_key(|(span, _)| std::cmp::Reverse(span.0));
    let mut out = text.to_string();
    for ((start, end), value) in spans {
        out.replace_range(start..end, &value);
    }

    let mut expected: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let pointer: String = path
        .iter()
        .map(|key| format!("/{}", key.replace('~', "~0").replace('/', "~1")))
        .collect();
    let entry = expected
        .pointer_mut(&pointer)
        .and_then(Value::as_object_mut)
        .ok_or_else(shape)?;
    for (key, value) in fields {
        entry.insert((*key).into(), value.clone());
    }
    let actual: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    if actual != expected {
        return Err(format!("更新 catalog 时改动了 {location} 中这些字段以外的内容"));
    }
    Ok(out)
}

/// `value` as JSON for the position `at` of `text`: a nested value's later lines are indented like
/// the line `at` is on.
fn encode_at(text: &str, at: usize, value: &Value) -> Result<String, String> {
    if !value.is_array() && !value.is_object() {
        return serde_json::to_string(value).map_err(|e| e.to_string());
    }
    let line = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..at];
    let indent = &line[..line.len() - line.trim_start().len()];
    let pretty = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    Ok(pretty.replace('\n', &format!("\n{indent}")))
}

struct Member {
    key: String,
    /// The value's byte range in the text.
    value: (usize, usize),
}
fn skip_space(text: &str, mut at: usize) -> usize {
    while text.as_bytes().get(at).is_some_and(|b| b.is_ascii_whitespace()) {
        at += 1;
    }
    at
}
/// The end of the JSON value starting at `at`.
fn value_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    match bytes.get(at)? {
        b'"' => {
            let mut i = at + 1;
            loop {
                match bytes.get(i)? {
                    b'\\' => i += 2,
                    b'"' => return Some(i + 1),
                    _ => i += 1,
                }
            }
        }
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut i = at;
            loop {
                match bytes.get(i)? {
                    b'"' => {
                        i = value_end(text, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        _ => {
            let len = bytes[at..]
                .iter()
                .position(|b| matches!(b, b',' | b'}' | b']') || b.is_ascii_whitespace())
                .unwrap_or(bytes.len() - at);
            (len > 0).then_some(at + len)
        }
    }
}
/// The members of the JSON object starting at `at`.
fn members(text: &str, at: usize) -> Option<Vec<Member>> {
    if text.as_bytes().get(at) != Some(&b'{') {
        return None;
    }
    let mut out = Vec::new();
    let mut i = skip_space(text, at + 1);
    if text.as_bytes().get(i) == Some(&b'}') {
        return Some(out);
    }
    loop {
        let key_end = value_end(text, i)?;
        let key: String = serde_json::from_str(text.get(i..key_end)?).ok()?;
        i = skip_space(text, key_end);
        if text.as_bytes().get(i) != Some(&b':') {
            return None;
        }
        let start = skip_space(text, i + 1);
        let end = value_end(text, start)?;
        out.push(Member {
            key,
            value: (start, end),
        });
        i = skip_space(text, end);
        match text.as_bytes().get(i)? {
            b',' => i = skip_space(text, i + 1),
            b'}' => return Some(out),
            _ => return None,
        }
    }
}

/// External text as literal Markdown: control characters become spaces and ASCII punctuation is
/// backslash-escaped, so no link, image, HTML, mention, emphasis or table cell can come from it.
pub fn markdown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push(' ');
        } else {
            if c.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}

fn pr_body(model_id: &str, old: &r::Model, new: &r::Model, elo: &[String; 2], lowest: &(String, String)) -> String {
    let rows: [(&str, String, String); 9] = [
        ("文件名", old.file_name.clone(), new.file_name.clone()),
        ("Elo", elo[0].clone(), elo[1].clone()),
        ("架构", old.architecture.clone(), new.architecture.clone()),
        ("显示族", old.display_family.clone(), new.display_family.clone()),
        (
            "最低 KataGo 版本",
            old.minimum_kata_go_version.clone(),
            new.minimum_kata_go_version.clone(),
        ),
        ("发布日期", old.published_at.clone(), new.published_at.clone()),
        ("大小（字节）", old.size_bytes.to_string(), new.size_bytes.to_string()),
        ("SHA-256", old.sha256.clone(), new.sha256.clone()),
        ("下载地址", old.download_url.clone(), new.download_url.clone()),
    ];
    let mut body = format!(
        "katagotraining 的最强网络已变化。本 PR 由「推荐权重更新」工作流生成，只更新 catalog \
         推荐权重（`defaultModelId` 所指条目 {}）的文件名、下载地址、发布日期、大小、SHA-256、\
         架构、显示族与最低 KataGo 版本。\n\n| | 旧模型 | 新模型 |\n|---|---|---|\n",
        markdown_text(model_id)
    );
    for (label, old, new) in rows {
        body.push_str(&format!(
            "| {label} | {} | {} |\n",
            markdown_text(&old),
            markdown_text(&new)
        ));
    }
    let minimum = if new.minimum_kata_go_version.is_empty() {
        "无额外要求（非 Transformer）".to_string()
    } else {
        markdown_text(&new.minimum_kata_go_version)
    };
    body.push_str(&format!(
        "\n## 来源\n\n\
         - 最强网络接口：{}\n\
         - 网络列表（Elo 取同名条目，取不到写「{UNKNOWN}」）：{}\n\n\
         ## 校验\n\n\
         - 下载地址是该文件名在 `{}` 下的固定形式，文件名通过 catalog 名称校验。\n\
         - 下载文件的大小与 SHA-256 与接口给出的值一致（见上表）。\n\
         - 文件头模型名与文件名一致：{}。\n\
         - 新模型最低 KataGo 版本：{minimum}；catalog 中引擎包的最低版本：{}（{}）。\n\
         - 更新后的 catalog 通过应用自身的 catalog 加载校验。\n\n\
         ## 维护者检查\n\n\
         由 `GITHUB_TOKEN` 创建或更新的 PR，其 `pull_request` 工作流运行要有写权限的维护者批准后才执行；\
         本仓库目前没有 PR 上的 catalog 检查工作流。合入前请检出本 PR 的 head，运行\n\n\
         ```sh\ncargo test -p lizzie-core --test resources\n```\n\n\
         并在本 PR 上记录 head SHA 与结果。\n",
        r::STRONGEST_URL,
        r::NETWORKS_URL,
        r::OFFICIAL_MODEL_PREFIX,
        markdown_text(new.model_name()),
        markdown_text(&lowest.1),
        markdown_text(&lowest.0),
    ));
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The body is the only output whose size external data could grow; a body at the limit fails
    /// the check step, before the workflow pushes anything.
    #[test]
    fn a_body_at_the_size_limit_is_refused() {
        assert!(check_body_size(&"a".repeat(PR_BODY_LIMIT - 1)).is_ok());
        let error = check_body_size(&"a".repeat(PR_BODY_LIMIT)).unwrap_err();
        assert!(error.contains("超过 60000 字节上限"), "{error}");
    }

    #[test]
    fn only_real_dates_and_plain_ratings_pass() {
        for date in ["2026-11-01", "2024-02-29", "2000-02-29"] {
            assert!(is_calendar_date(date), "{date}");
        }
        for date in [
            "2026-13-45",
            "2026-02-29",
            "1900-02-29",
            "2026-04-31",
            "2026-00-10",
            "26-11-01",
            "2026-11-01x",
        ] {
            assert!(!is_calendar_date(date), "{date}");
        }
        for elo in ["14637.2 ± 16.0 - (4,338 games)", "+1234 ± 5", "0.0", "-12"] {
            assert!(is_plain_elo(elo), "{elo}");
        }
        for elo in [
            "",
            "[x](https://e.example)",
            "14637.2 ± 16.0 - (4,338 games) <b>",
            &"1".repeat(70),
            "1e9",
        ] {
            assert!(!is_plain_elo(elo), "{elo}");
        }
    }
}
