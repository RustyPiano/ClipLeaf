set -euo pipefail
jq -r .plugins.updater.pubkey src-tauri/tauri.conf.json |base64 -d > "$QA/public.key"
for ver in "$@"; do
  cd "$QA/packages/$ver"
  app="ClipLeaf_${ver}_amd64.AppImage"
  base64 -d "$app.sig" > signature
  minisign -V -m "$app" -p "$QA/public.key" -x signature |head -1
  chmod u+x "$app"
  ./"$app" --appimage-extract > files.txt
  file squashfs-root/usr/bin/clipleaf
  head -c 42 squashfs-root/AppRun |od -An -c
done
