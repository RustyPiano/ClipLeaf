#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
source scripts/version-utils.sh
version=${1:?missing version}
validate_version "$version"
require_unused_release_tag "$version"
branch=$(git symbolic-ref --short HEAD)
if [[ "$branch" != main && "$branch" != 3.0 ]]; then
  echo '请从 main 或 3.0 发布。' >&2
  exit 1
fi
if [[ "$branch" == 3.0 && "$version" != *-beta.* ]]; then
  echo '请从 main 发布正式版。' >&2
  exit 1
fi
bash scripts/check-versions.sh "$version"
sha=$(git rev-parse HEAD)
notes=".github/release-notes/$version.md"
if ! git diff --quiet "$sha" || ! git cat-file -e "$sha:$notes" || [[ ! -s "$notes" ]]; then
  echo '请先提交版本改动和发布说明。' >&2
  exit 1
fi
tag="refs/tags/v$version"
existing=$(git ls-remote --refs origin "$tag")
if [[ -n "$existing" ]]; then
  echo "远端已存在 $tag。" >&2
  exit 1
fi
git push origin "$sha:refs/heads/$branch"
bash scripts/require-ci.sh "$sha" "$branch"
git push --atomic origin "$sha:refs/heads/$branch" "$sha:$tag"
git fetch --no-tags origin "$tag:$tag"
