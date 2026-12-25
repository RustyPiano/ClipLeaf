#!/bin/bash
set -eu
root="$(cd "$(dirname "$0")/../src-tauri" && pwd)"
out="$root/target/pocket-tests"
mkdir -p "$out"
xcrun swiftc -swift-version 5 -warnings-as-errors -D POCKET_TEST -target "$(uname -m)-apple-macosx13.3" \
    "$root"/macos/pocket/*.swift "$root/macos/pocket-tests/main.swift" -o "$out/pocket-tests"
"$out/pocket-tests" "$@"
