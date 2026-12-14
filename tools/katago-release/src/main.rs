//! `katago-release --catalog <file> --work-dir <dir> --body <file> [--recorded <dir>]`
//!
//! Checks KataGo's latest release against the catalog's official engine packages. Nothing to
//! update: exits 0 and writes nothing; the step summary lists the entries that were kept and why.
//! Entries updated and every check passed: writes `changed=true`, `tag` and `title` to
//! `$GITHUB_OUTPUT` when it is set, then the pull request body to `--body`, then the updated
//! catalog over `--catalog`. Any failure exits 1 without writing the body or the catalog,
//! including a failure to write `$GITHUB_OUTPUT`: the workflow publishes only on `changed=true`.
//! The outcome or the failure reason goes to `$GITHUB_STEP_SUMMARY` when it is set; a failure to
//! write it is reported on stderr and leaves the exit status as it is.
//!
//! `--recorded <dir>` answers from recorded files instead of the network: `release.json` for the
//! latest-release API, `commit.txt` for the tag's commit and each package under its own name for
//! its download URL.
//!
//! The pull request is published by `tools/recommended-weight/publish.sh` with `DRAFT=true`.
use katago_release::{check, Kept, Outcome, COMMIT_URL, DOWNLOAD_URL, LATEST_URL, PACKAGE_SIZE_LIMIT};
use lizzie_core::resources as r;
use recommended_weight::markdown_text;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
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
            eprintln!("KataGo 新版本检测失败：{reason}");
            write_summary(&format!(
                "KataGo 新版本检测失败：{}\n\n未生成 PR 内容。\n",
                markdown_text(&reason)
            ));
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
        let usage = "usage: katago-release --catalog <file> --work-dir <dir> --body <file> [--recorded <dir>]";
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

/// The kept entries as summary lines.
fn kept_lines(kept: &[Kept]) -> String {
    kept.iter()
        .map(|k| format!("\n- `{}`：{}", k.id, markdown_text(&k.reason)))
        .collect()
}

/// The summary of a successful run.
fn run(args: &Args) -> Result<String, String> {
    let catalog = fs::read_to_string(&args.catalog).map_err(|e| format!("读取 catalog 失败：{e}"))?;
    let outcome = match &args.recorded {
        Some(dir) => check(&catalog, &Recorded(dir.clone()), &args.work_dir)?,
        None => check(&catalog, &Http::new()?, &args.work_dir)?,
    };
    let update = match outcome {
        Outcome::Current { tag } => {
            return Ok(format!("官方引擎包已是 KataGo 最新 release {tag}，无需更新。"));
        }
        Outcome::NothingUpdated { tag, kept } => {
            return Ok(format!(
                "KataGo 最新 release {tag} 中没有可更新的条目，未生成 PR 内容。未更新的条目：{}",
                kept_lines(&kept)
            ));
        }
        Outcome::Updated(update) => update,
    };
    // The outputs come first: the workflow publishes only on `changed=true`, so failing to hand
    // them over fails the run before any content is written. The tag passed the vX.Y.Z check, so
    // the values are single-line.
    append_env_file(
        "GITHUB_OUTPUT",
        &format!("changed=true\ntag={}\ntitle={}\n", update.tag, update.title),
    )
    .map_err(|e| format!("写入 GITHUB_OUTPUT 失败：{e}"))?;
    fs::write(&args.body, &update.body).map_err(|e| format!("写入 PR 正文失败：{e}"))?;
    fs::write(&args.catalog, &update.catalog_json).map_err(|e| format!("写入 catalog 失败：{e}"))?;
    let updated: Vec<String> = update.updated.iter().map(|id| format!("`{id}`")).collect();
    let mut summary = format!(
        "KataGo {}：已更新 {}，已生成 catalog 更新与 PR 正文。",
        update.tag,
        updated.join("、")
    );
    if !update.kept.is_empty() {
        summary.push_str(&format!("未更新的条目：{}", kept_lines(&update.kept)));
    }
    Ok(summary)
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

/// GitHub over HTTPS without credentials. A release download redirects to GitHub's asset host;
/// redirects stay on HTTPS. Every request asks for the whole resource; the download restarts a
/// partial file from the beginning.
struct Http(reqwest::blocking::Client);
impl Http {
    fn new() -> Result<Self, String> {
        reqwest::blocking::Client::builder()
            .user_agent(concat!("lizzieyzy-desktop-katago-release/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .redirect(reqwest::redirect::Policy::limited(5))
            .connect_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(30 * 60))
            .build()
            .map(Self)
            .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))
    }
}
impl r::Fetch for Http {
    fn get(&self, url: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let mut request = self.0.get(url);
        if url.starts_with(COMMIT_URL) {
            request = request.header("Accept", "application/vnd.github.sha");
        } else if url == LATEST_URL {
            request = request.header("Accept", "application/vnd.github+json");
        }
        let response = request
            .send()
            .map_err(|e| r::ResourceError::Invalid(e.without_url().to_string()))?;
        Ok(r::FetchResponse {
            status: response.status().as_u16(),
            total_length: None,
            content_type: None,
            content_range: None,
            body: Box::new(response.take(PACKAGE_SIZE_LIMIT + 1)),
        })
    }
}

/// Recorded responses in a directory (see the module documentation), each whole.
struct Recorded(PathBuf);
impl r::Fetch for Recorded {
    fn get(&self, url: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let file = if url == LATEST_URL {
            "release.json"
        } else if url.starts_with(COMMIT_URL) {
            "commit.txt"
        } else {
            url.strip_prefix(DOWNLOAD_URL)
                .and_then(|rest| rest.split_once('/'))
                .map(|(_, name)| name)
                .filter(|name| !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.'))
                .ok_or(r::ResourceError::Http(404))?
        };
        let path = self.0.join(file);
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
