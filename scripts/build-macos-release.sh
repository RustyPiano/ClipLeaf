set -euo pipefail

bun tauri "$@"

shopt -s nullglob
images=(src-tauri/target/*-apple-darwin/release/bundle/dmg/*.dmg)
if [[ ${#images[@]} -ne 1 ]]; then
  echo "Expected one macOS release DMG, found ${#images[@]}" >&2
  exit 1
fi

image=${images[0]}
work=$(mktemp -d "$RUNNER_TEMP/clipleaf-dmg.XXXXXXXX")
unsigned="$work/ClipLeaf.dmg"
mount="$work/volume"
hdiutil convert "$image" -format UDZO -o "$unsigned"
hdiutil verify "$unsigned"
if LC_ALL=C codesign --display "$unsigned" 2>"$work/status" ||
   ! grep -Fq 'code object is not signed at all' "$work/status"; then
  cat "$work/status" >&2
  echo "Expected an unsigned DMG" >&2
  exit 1
fi

hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$unsigned"
trap 'hdiutil detach "$mount"' EXIT
fingerprint=$(openssl x509 -in "$RUNNER_TEMP/clipleaf-cert.pem" -noout -sha1 -fingerprint | cut -d= -f2 | tr -d :)
codesign --verify --strict --verbose -R="certificate leaf = H\"$fingerprint\"" "$mount/ClipLeaf.app"
test -s "$mount/.DS_Store"
test -s "$mount/.background/dmg-background.tiff"
hdiutil detach "$mount"
trap - EXIT
mv "$unsigned" "$image"
