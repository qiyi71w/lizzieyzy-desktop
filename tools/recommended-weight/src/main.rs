//! `recommended-weight --catalog <file> --work-dir <dir> --body <file> [--recorded <dir>]`
//!
//! Checks katagotraining's strongest network against the catalog's recommended weight. Unchanged:
//! exits 0 and writes nothing. Changed and every check passed: writes `changed=true`, `model` and
//! `title` to `$GITHUB_OUTPUT` when it is set, then the pull request body to `--body`, then the
//! updated catalog over `--catalog`. Any failure exits 1 without writing the body or the catalog,
//! including a failure to write `$GITHUB_OUTPUT`: the workflow publishes only on `changed=true`.
//! The outcome or the failure reason goes to `$GITHUB_STEP_SUMMARY` when it is set; a failure to
//! write it is reported on stderr and leaves the exit status as it is.
//!
//! `--recorded <dir>` answers from recorded files instead of the network: `strongest.json` for
//! the strongest-network API, `networks.html` for the networks page (optional) and the network
//! file under its own name for its official download URL.
//!
//! `recommended-weight select-pr --prs <file> --branch <name> --base <name> --repository
//! <owner/name> [--head-oid <sha>]` prints the number of the pull request the workflow updates
//! (see [`select_pull_request`]) or nothing when it should open one; exits 1 when the choice is
//! unsafe. `tools/recommended-weight/publish.sh` runs it.
use lizzie_core::resources as r;
use recommended_weight::{check, markdown_text, select_pull_request, Outcome};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("select-pr") {
        args.next();
        return select_pr(args);
    }
    let args = match Args::parse(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(summary) => {
            println!("{summary}");
            write_summary(&format!("{summary}\n"));
            ExitCode::SUCCESS
        }
        Err(reason) => {
            eprintln!("推荐权重更新失败：{reason}");
            write_summary(&format!(
                "推荐权重更新失败：{}\n\n未生成 PR 内容。\n",
                markdown_text(&reason)
            ));
            ExitCode::FAILURE
        }
    }
}

fn select_pr(mut args: impl Iterator<Item = String>) -> ExitCode {
    let usage = "usage: recommended-weight select-pr --prs <file> --branch <name> --base <name> --repository <owner/name> [--head-oid <sha>]";
    let (mut prs, mut branch, mut base, mut repository, mut head) = (None, None, None, None, None);
    while let Some(flag) = args.next() {
        let slot = match flag.as_str() {
            "--prs" => &mut prs,
            "--branch" => &mut branch,
            "--base" => &mut base,
            "--repository" => &mut repository,
            "--head-oid" => &mut head,
            _ => {
                eprintln!("{usage}");
                return ExitCode::from(2);
            }
        };
        *slot = args.next();
        if slot.is_none() {
            eprintln!("{usage}");
            return ExitCode::from(2);
        }
    }
    let (Some(prs), Some(branch), Some(base), Some(repository)) = (prs, branch, base, repository) else {
        eprintln!("{usage}");
        return ExitCode::from(2);
    };
    let chosen = fs::read_to_string(&prs)
        .map_err(|e| format!("读取 PR 列表失败：{e}"))
        .and_then(|json| select_pull_request(&json, &branch, &base, &repository, head.as_deref()));
    match chosen {
        Ok(number) => {
            if let Some(number) = number {
                println!("{number}");
            }
            ExitCode::SUCCESS
        }
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

struct Args {
    catalog: PathBuf,
    work_dir: PathBuf,
    body: PathBuf,
    recorded: Option<PathBuf>,
}
impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let usage = "usage: recommended-weight --catalog <file> --work-dir <dir> --body <file> [--recorded <dir>]";
        let (mut catalog, mut work_dir, mut body, mut recorded) = (None, None, None, None);
        while let Some(flag) = args.next() {
            let slot = match flag.as_str() {
                "--catalog" => &mut catalog,
                "--work-dir" => &mut work_dir,
                "--body" => &mut body,
                "--recorded" => &mut recorded,
                _ => return Err(usage.into()),
            };
            *slot = Some(PathBuf::from(args.next().ok_or(usage)?));
        }
        Ok(Self {
            catalog: catalog.ok_or(usage)?,
            work_dir: work_dir.ok_or(usage)?,
            body: body.ok_or(usage)?,
            recorded,
        })
    }
}

/// The summary of a successful run.
fn run(args: &Args) -> Result<String, String> {
    let catalog = fs::read_to_string(&args.catalog).map_err(|e| format!("读取 catalog 失败：{e}"))?;
    let outcome = match &args.recorded {
        Some(dir) => check(&catalog, &Recorded(dir.clone()), &args.work_dir)?,
        None => check(&catalog, &Http::new()?, &args.work_dir)?,
    };
    let update = match outcome {
        Outcome::Unchanged { model } => {
            return Ok(format!(
                "推荐权重已是 katagotraining 的最强网络 {}，无需更新。",
                markdown_text(&model)
            ));
        }
        Outcome::Updated(update) => update,
    };
    // The outputs come first: the workflow publishes only on `changed=true`, so failing to hand
    // them over fails the run before any content is written. The names passed the
    // strongest-network name pattern, so they are single-line.
    append_env_file(
        "GITHUB_OUTPUT",
        &format!("changed=true\nmodel={}\ntitle={}\n", update.new_model, update.title),
    )
    .map_err(|e| format!("写入 GITHUB_OUTPUT 失败：{e}"))?;
    fs::write(&args.body, &update.body).map_err(|e| format!("写入 PR 正文失败：{e}"))?;
    fs::write(&args.catalog, &update.catalog_json).map_err(|e| format!("写入 catalog 失败：{e}"))?;
    Ok(format!(
        "推荐权重：{} → {}，已生成 catalog 更新与 PR 正文。",
        markdown_text(&update.old_model),
        markdown_text(&update.new_model)
    ))
}

/// Appends `text` to the file the environment variable `variable` names; nothing when it is unset.
fn append_env_file(variable: &str, text: &str) -> std::io::Result<()> {
    let Some(path) = std::env::var_os(variable) else {
        return Ok(());
    };
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// The step summary only shows the outcome the exit status and stderr already give, so failing to
/// write it is reported and does not change the exit status.
fn write_summary(text: &str) {
    if let Err(e) = append_env_file("GITHUB_STEP_SUMMARY", text) {
        eprintln!("写入 GITHUB_STEP_SUMMARY 失败：{e}");
    }
}

/// katagotraining over HTTPS, without redirects: the API, the networks page and the media host
/// answer directly. Every request asks for the whole resource; the download restarts a partial
/// file from the beginning.
struct Http(reqwest::blocking::Client);
impl Http {
    fn new() -> Result<Self, String> {
        reqwest::blocking::Client::builder()
            .user_agent(concat!(
                "lizzieyzy-desktop-recommended-weight/",
                env!("CARGO_PKG_VERSION")
            ))
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(30 * 60))
            .build()
            .map(Self)
            .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))
    }
}
impl r::Fetch for Http {
    fn get(&self, url: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let response = self
            .0
            .get(url)
            .send()
            .map_err(|e| r::ResourceError::Invalid(e.without_url().to_string()))?;
        let status = response.status().as_u16();
        Ok(r::FetchResponse {
            status,
            total_length: None,
            content_type: None,
            content_range: None,
            body: Box::new(response.take(recommended_weight::MODEL_SIZE_LIMIT + 1)),
        })
    }
}

/// Recorded responses in a directory (see the module documentation), each whole.
struct Recorded(PathBuf);
impl r::Fetch for Recorded {
    fn get(&self, url: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let file = match url {
            r::STRONGEST_URL => "strongest.json",
            r::NETWORKS_URL => "networks.html",
            _ => url
                .strip_prefix(r::OFFICIAL_MODEL_PREFIX)
                .filter(|name| !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.'))
                .ok_or(r::ResourceError::Http(404))?,
        };
        let path: &Path = &self.0.join(file);
        if !path.is_file() {
            return Err(r::ResourceError::Http(404));
        }
        Ok(r::FetchResponse {
            status: 200,
            total_length: None,
            content_type: None,
            content_range: None,
            body: Box::new(File::open(path)?),
        })
    }
}
