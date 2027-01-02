#!/usr/bin/env bash
set -euo pipefail

sha=${1:?missing commit SHA}
branch=${2:-}
[[ "$sha" =~ ^[0-9a-f]{40}$ ]]
endpoint="repos/{owner}/{repo}/actions/workflows/ci.yml/runs?event=push&head_sha=$sha"
while true; do
  run=$(gh api "$endpoint" | jq -r --arg sha "$sha" --arg branch "$branch" '
    [.workflow_runs[] | select(
      .event == "push" and .head_sha == $sha and
      .repository.full_name != null and .repository.full_name == .head_repository.full_name and
      (.head_branch == "main" or .head_branch == "3.0") and
      ($branch == "" or .head_branch == $branch)
    )] | max_by(.id) // empty | [.status, (.conclusion // "-"), .html_url] | @tsv')
  if [[ -n "$run" ]]; then
    read -r status conclusion url <<< "$run"
    if [[ "$status" == completed ]]; then
      echo "CI $conclusion: $url"
      [[ "$conclusion" == success ]] && exit 0
      exit 1
    fi
    echo "CI $status: $url"
  elif (( SECONDS >= 120 )); then
    echo "未找到 $sha 的分支 CI，请检查 Actions 触发记录。" >&2
    exit 1
  fi
  if [[ -z "$branch" ]] || (( SECONDS >= 3600 )); then
    echo "提交 $sha 尚未通过分支 CI。" >&2
    exit 1
  fi
  sleep 15
done
