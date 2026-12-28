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

[对应源码 / Source code](https://github.com/RustyPiano/ClipLeaf/tree/v$version) · [许可证 / License](https://github.com/RustyPiano/ClipLeaf/blob/v$version/LICENSE)

TABLE
if [[ $version != *-beta.* ]]; then
  cat <<'BREW'
Mac 也可以用 Homebrew 安装。 / On Mac, you can also install with Homebrew.

```bash
brew install --cask rustypiano/tap/clipleaf
```

BREW
fi

echo '`.sig` 和 `latest.json` 供自动更新使用，无需下载。 / Skip `.sig` and `latest.json`. They are for automatic updates.'
echo

images=""
if [[ $version == *.0.0 ]]; then
  images="https://raw.githubusercontent.com/RustyPiano/ClipLeaf/v$version/docs/images"
fi

awk -v images="$images" '
  function image(locale, site, alt) {
    if (images != "") printf "<a href=\"%s#demo\"><img src=\"%s/quickbar-%s.png\" alt=\"%s\" width=\"820\"></a>\n\n", site, images, locale, alt
  }
  function close_details() {
    if (folded) print "\n</details>\n"
    folded = 0
  }
  $0 == "---" {
    close_details()
    print
    english = 1
    intro = listed = 0
    next
  }
  /^### / && !listed {
    listed = 1
    if (intro) {
      if (english) image("en", "https://clipleaf.app/en/", "ClipLeaf QuickBar")
      else image("zh", "https://clipleaf.app/", "ClipLeaf QuickBar")
      print "<details>"
      print "<summary>" (english ? "Full release notes" : "完整更新说明") "</summary>\n"
      folded = 1
    }
  }
  !listed && NF && !/^#/ { intro = 1 }
  { print }
  END { close_details() }
' ".github/release-notes/$version.md"
