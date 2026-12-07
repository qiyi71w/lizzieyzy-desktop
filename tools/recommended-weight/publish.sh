#!/usr/bin/env bash
# Publishes the catalog update a check produced: tools/recommended-weight
# (.github/workflows/recommended-weight.yml) or tools/katago-release
# (.github/workflows/katago-release.yml, with DRAFT=true). Commits the catalog to $UPDATE_BRANCH,
# force-pushes it, then updates this repository's open pull request from that branch to $BASE, or
# opens one when there is none (a draft one with DRAFT=true). A fork's pull request from a branch
# of the same name is never touched.
#
# Environment: GITHUB_REPOSITORY (owner/name), OWNER, BASE, UPDATE_BRANCH, CATALOG, TITLE,
# BODY_FILE, RECOMMENDED_WEIGHT (the recommended-weight binary, whose select-pr chooses the pull
# request), RUNNER_TEMP, GITHUB_STEP_SUMMARY, DRAFT (optional); gh reads GH_TOKEN. RETRY_SECONDS
# (default 5) is the wait between checks of the pull request's head.
set -euo pipefail

prs="$RUNNER_TEMP/recommended-weight-prs.json"
pushed=""

summary() {
  printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"
}
finish() {
  local status=$?
  if [ "$status" -ne 0 ]; then
    if [ -n "$pushed" ]; then
      summary "发布失败：$UPDATE_BRANCH 的 head 可能已更新，PR 正文未更新。"
    else
      summary "发布失败：未推送，PR 未改动。"
    fi
  fi
}
trap finish EXIT

# This repository's open pull requests from the branch to the base. GitHub filters by
# owner:branch, so the list does not depend on how many forks use the same branch name.
query() {
  gh api -X GET "repos/$GITHUB_REPOSITORY/pulls" \
    -f state=open -f "head=$OWNER:$UPDATE_BRANCH" -f "base=$BASE" -f per_page=100 > "$prs"
}
select_pr() {
  "$RECOMMENDED_WEIGHT" select-pr --prs "$prs" --branch "$UPDATE_BRANCH" --base "$BASE" \
    --repository "$GITHUB_REPOSITORY" "$@"
}

# Before pushing: a failed query stops here, never read as "no pull request".
query
number="$(select_pr)"

git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git switch --create "$UPDATE_BRANCH"
git add -- "$CATALOG"
git commit --quiet --message "$TITLE"
gh auth setup-git --hostname github.com
pushed=yes
git push --force origin "HEAD:refs/heads/$UPDATE_BRANCH"
head="$(git rev-parse HEAD)"

if [ -z "$number" ]; then
  draft=()
  label="PR"
  if [ "${DRAFT:-}" = true ]; then
    draft=(--draft)
    label="草稿 PR"
  fi
  gh pr create --repo "$GITHUB_REPOSITORY" --base "$BASE" --head "$UPDATE_BRANCH" \
    --title "$TITLE" --body-file "$BODY_FILE" "${draft[@]}"
  summary "已新建 $label（$UPDATE_BRANCH → $BASE）。"
  exit 0
fi

# Edit the pull request only once its head is the commit just pushed (the API can lag the push).
for attempt in 1 2 3 4 5 6; do
  if query && current="$(select_pr --head-oid "$head")" && [ "$current" = "$number" ]; then
    gh pr edit "$number" --repo "$GITHUB_REPOSITORY" --title "$TITLE" --body-file "$BODY_FILE"
    summary "已更新 PR #$number。"
    exit 0
  fi
  sleep "${RETRY_SECONDS:-5}"
done
echo "PR #$number 的 head 没有变成刚推送的提交 $head" >&2
exit 1
