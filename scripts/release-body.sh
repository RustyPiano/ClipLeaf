#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
source scripts/version-utils.sh

if [ "$#" -ne 1 ]; then
  echo "Usage: scripts/release-body.sh <X.Y.Z|X.Y.Z-beta.N>" >&2
  exit 1
fi
version=$1
validate_version "$version"

base="https://github.com/RustyPiano/ClipLeaf/releases/download/v$version"
prefix="$base/ClipLeaf_${version}"
windows="[.exe](${prefix}_x64-setup.exe)"
linux="[.AppImage](${prefix}_amd64.AppImage)"
if [[ $version != *-beta.* ]]; then
  windows+=" · [.msi](${prefix}_x64_en-US.msi)"
  linux+=" · [.deb](${prefix}_amd64.deb) · [.rpm]($base/ClipLeaf-$version-1.x86_64.rpm)"
fi

cat <<TABLE
| 系统 / Platform | 下载 / Download |
| --- | --- |
| Mac（Apple 芯片 / Apple silicon） | [.dmg](${prefix}_aarch64.dmg) |
| Mac（Intel） | [.dmg](${prefix}_x64.dmg) |
| Windows (x64) | $windows |
| Linux (x64) | $linux |

TABLE
echo '`.sig` 和 `latest.json` 供自动更新使用，无需下载。 / Skip `.sig` and `latest.json`. They are for automatic updates.'
echo
cat ".github/release-notes/$version.md"
