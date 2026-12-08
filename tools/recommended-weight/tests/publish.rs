//! Publishing an update as the workflow does (`publish.sh` with the tool's `select-pr`), against
//! recorded GitHub REST answers and stand-in `gh` and `git` that record what they were asked.
#![cfg(unix)]
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tempfile::TempDir;

const REPO: &str = "qiyi71w/lizzieyzy-desktop";
const BRANCH: &str = "automation/recommended-weight";
const PUSHED: &str = "1111111111111111111111111111111111111111";
const OLD_HEAD: &str = "3333333333333333333333333333333333333333";

/// One open pull request as `GET /repos/{repo}/pulls` lists it.
fn pr(number: u64, head_repo: Option<&str>, head: &str, base: &str, sha: &str) -> Value {
    serde_json::json!({
        "number": number,
        "head": {"ref": head, "sha": sha, "repo": head_repo.map(|name| serde_json::json!({"full_name": name}))},
        "base": {"ref": base, "sha": "4444444444444444444444444444444444444444", "repo": {"full_name": REPO}},
    })
}
/// 39 forks' pull requests from a branch of the same name, with ours (number 135) the 35th.
fn crowded(own_sha: &str) -> Vec<Value> {
    let mut prs: Vec<Value> = (100..139)
        .map(|n| pr(n, Some(&format!("fork{n}/lizzieyzy-desktop")), BRANCH, "main", PUSHED))
        .collect();
    prs.insert(34, pr(135, Some(REPO), BRANCH, "main", own_sha));
    prs
}

/// The tool's `select-pr` on `prs`: whether it succeeded, what it printed and its errors.
fn select(prs: &[Value], head: Option<&str>) -> (bool, String, String) {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("prs.json");
    fs::write(&file, Value::from(prs.to_vec()).to_string()).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_recommended-weight"));
    command
        .arg("select-pr")
        .arg("--prs")
        .arg(&file)
        .args(["--branch", BRANCH, "--base", "main", "--repository", REPO]);
    if let Some(head) = head {
        command.args(["--head-oid", head]);
    }
    let out = command.output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}
fn none() -> (bool, String, String) {
    (true, String::new(), String::new())
}

#[test]
fn only_this_repositorys_pull_request_from_the_branch_is_chosen() {
    // Ours past the 30th entry is still found, by number.
    assert_eq!(select(&crowded(PUSHED), Some(PUSHED)).1, "135");
    assert_eq!(select(&crowded(OLD_HEAD), None).1, "135");
    // A fork's pull request of the same branch name is never chosen: without ours, one is opened.
    let forks: Vec<Value> = crowded(PUSHED).into_iter().filter(|p| p["number"] != 135).collect();
    assert_eq!(select(&forks, Some(PUSHED)), none());
    assert_eq!(select(&[], Some(PUSHED)), none());
    // Ours to another base, a branch that only starts with ours, a head whose repository is gone
    // and a base in another repository are not it either.
    let mut elsewhere = pr(13, Some(REPO), BRANCH, "main", PUSHED);
    elsewhere["base"]["repo"]["full_name"] = "someone/lizzieyzy-desktop".into();
    for other in [
        pr(10, Some(REPO), BRANCH, "release", PUSHED),
        pr(11, Some(REPO), &format!("{BRANCH}-x"), "main", PUSHED),
        pr(12, None, BRANCH, "main", PUSHED),
        elsewhere,
    ] {
        assert_eq!(select(std::slice::from_ref(&other), Some(PUSHED)), none(), "{other}");
    }
}

#[test]
fn an_unsafe_pull_request_choice_fails() {
    // Our pull request's head is not the commit just pushed.
    let (ok, out, err) = select(&crowded(OLD_HEAD), Some(PUSHED));
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("不是刚推送的提交"), "{err}");
    // Two of ours: which one is meant is unclear.
    let two = [
        pr(7, Some(REPO), BRANCH, "main", PUSHED),
        pr(9, Some(REPO), BRANCH, "main", PUSHED),
    ];
    let (ok, out, err) = select(&two, None);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("2 个"), "{err}");
    // An error answer is no list.
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("prs.json");
    fs::write(&file, r#"{"message":"Bad credentials"}"#).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_recommended-weight"))
        .arg("select-pr")
        .arg("--prs")
        .arg(&file)
        .args(["--branch", BRANCH, "--base", "main", "--repository", REPO])
        .output()
        .unwrap();
    assert!(!out.status.success());
}

/// `publish.sh` with stand-in `gh` and `git`. The n-th `gh api` call answers
/// `answers[n - 1]`; `None` fails it as GitHub's errors do.
struct Publish {
    success: bool,
    log: String,
    summary: String,
}
const FAKE_GH: &str = r#"#!/usr/bin/env bash
printf 'gh %s\n' "$*" >> "$FAKE/log"
if [ "$1" = api ]; then
  n=$(( $(cat "$FAKE/api-count" 2>/dev/null || echo 0) + 1 ))
  echo "$n" > "$FAKE/api-count"
  if [ ! -e "$FAKE/api-$n.json" ]; then echo "HTTP 502: Bad Gateway" >&2; exit 1; fi
  cat "$FAKE/api-$n.json"
fi
"#;
const FAKE_GIT: &str = r#"#!/usr/bin/env bash
printf 'git %s\n' "$*" >> "$FAKE/log"
if [ "$1" = rev-parse ]; then echo "$PUSHED_OID"; fi
"#;
fn publish(answers: &[Option<Vec<Value>>]) -> Publish {
    publish_with(answers, false)
}
/// [`publish`] as the KataGo release workflow runs it when `draft` (`DRAFT=true`).
fn publish_with(answers: &[Option<Vec<Value>>], draft: bool) -> Publish {
    let dir = TempDir::new().unwrap();
    let fake = dir.path();
    let bin = fake.join("bin");
    fs::create_dir(&bin).unwrap();
    for (name, script) in [("gh", FAKE_GH), ("git", FAKE_GIT)] {
        fs::write(bin.join(name), script).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    for (i, answer) in answers.iter().enumerate() {
        if let Some(prs) = answer {
            fs::write(
                fake.join(format!("api-{}.json", i + 1)),
                Value::from(prs.clone()).to_string(),
            )
            .unwrap();
        }
    }
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("publish.sh");
    let out = Command::new("bash")
        .arg(script)
        .current_dir(fake)
        .env("PATH", path)
        .env("FAKE", fake)
        .env("PUSHED_OID", PUSHED)
        .env("GITHUB_REPOSITORY", REPO)
        .env("OWNER", "qiyi71w")
        .env("BASE", "main")
        .env("UPDATE_BRANCH", BRANCH)
        .env("CATALOG", "crates/lizzie-core/resources/catalog.json")
        .env(
            "TITLE",
            "chore(catalog): 推荐权重更新为 kata1-tf3-b11c768-s12382M-d6533M",
        )
        .env("BODY_FILE", fake.join("body.md"))
        .env("RECOMMENDED_WEIGHT", env!("CARGO_BIN_EXE_recommended-weight"))
        .env("RUNNER_TEMP", fake)
        .env("GITHUB_STEP_SUMMARY", fake.join("summary"))
        .env("RETRY_SECONDS", "0")
        .env("DRAFT", if draft { "true" } else { "" })
        .output()
        .unwrap();
    let read = |name: &str| fs::read_to_string(fake.join(name)).unwrap_or_default();
    Publish {
        success: out.status.success(),
        log: read("log"),
        summary: read("summary"),
    }
}
impl Publish {
    fn edits(&self) -> Vec<&str> {
        self.log.lines().filter(|l| l.starts_with("gh pr edit")).collect()
    }
    fn creates(&self) -> usize {
        self.log.lines().filter(|l| l.starts_with("gh pr create")).count()
    }
    fn pushed(&self) -> bool {
        self.log.lines().any(|l| l.starts_with("git push --force origin"))
    }
}

#[test]
fn our_pull_request_among_many_forks_is_updated_once_its_head_is_the_push() {
    // The second answer still shows the old head (the API lags the push), the third the new one.
    let run = publish(&[Some(crowded(OLD_HEAD)), Some(crowded(OLD_HEAD)), Some(crowded(PUSHED))]);
    assert!(run.success, "{}\n{}", run.log, run.summary);
    assert!(run.pushed());
    let edits = run.edits();
    assert_eq!(edits.len(), 1, "{}", run.log);
    assert!(
        edits[0].starts_with(&format!("gh pr edit 135 --repo {REPO} ")),
        "{}",
        edits[0]
    );
    assert_eq!(run.creates(), 0);
    assert!(run.summary.contains("已更新 PR #135"), "{}", run.summary);
    // GitHub was asked for this repository's branch only.
    assert!(
        run.log.contains(&format!(
            "gh api -X GET repos/{REPO}/pulls -f state=open -f head=qiyi71w:{BRANCH} -f base=main"
        )),
        "{}",
        run.log
    );
}

#[test]
fn only_forks_from_the_branch_name_open_a_new_pull_request() {
    let forks: Vec<Value> = crowded(PUSHED).into_iter().filter(|p| p["number"] != 135).collect();
    let run = publish(&[Some(forks)]);
    assert!(run.success, "{}\n{}", run.log, run.summary);
    assert!(run.pushed());
    assert!(run.edits().is_empty(), "{}", run.log);
    assert_eq!(run.creates(), 1);
    assert!(
        run.log
            .contains(&format!("gh pr create --repo {REPO} --base main --head {BRANCH} ")),
        "{}",
        run.log
    );
    assert!(!run.log.contains("--draft"), "{}", run.log);
}

#[test]
fn a_draft_run_opens_a_draft_pull_request_or_updates_the_open_one() {
    let forks: Vec<Value> = crowded(PUSHED).into_iter().filter(|p| p["number"] != 135).collect();
    let run = publish_with(&[Some(forks)], true);
    assert!(run.success, "{}\n{}", run.log, run.summary);
    let creates: Vec<&str> = run.log.lines().filter(|l| l.starts_with("gh pr create")).collect();
    assert_eq!(creates.len(), 1, "{}", run.log);
    assert!(creates[0].ends_with(" --draft"), "{}", creates[0]);
    assert!(run.summary.contains("已新建 草稿 PR"), "{}", run.summary);

    // An open pull request of the same branch (the same or an older release) is force-pushed and
    // edited as without DRAFT; no second one is opened.
    let run = publish_with(&[Some(crowded(OLD_HEAD)), Some(crowded(PUSHED))], true);
    assert!(run.success, "{}\n{}", run.log, run.summary);
    assert!(run.pushed());
    assert_eq!(run.creates(), 0, "{}", run.log);
    assert_eq!(run.edits().len(), 1, "{}", run.log);
    assert!(run.summary.contains("已更新 PR #135"), "{}", run.summary);
}

#[test]
fn a_failed_query_before_the_push_changes_nothing() {
    let run = publish(&[None]);
    assert!(!run.success);
    assert!(!run.pushed(), "{}", run.log);
    assert!(run.edits().is_empty() && run.creates() == 0, "{}", run.log);
    assert!(run.summary.contains("未推送，PR 未改动"), "{}", run.summary);
}

#[test]
fn a_failed_check_after_the_push_says_the_body_was_not_updated() {
    // Every query after the push fails, or the head never becomes the pushed commit.
    for after in [vec![None; 6], vec![Some(crowded(OLD_HEAD)); 6]] {
        let mut answers = vec![Some(crowded(OLD_HEAD))];
        answers.extend(after);
        let run = publish(&answers);
        assert!(!run.success);
        assert!(run.pushed(), "{}", run.log);
        assert!(run.edits().is_empty() && run.creates() == 0, "{}", run.log);
        assert!(
            run.summary.contains("head 可能已更新，PR 正文未更新"),
            "{}",
            run.summary
        );
    }
}
