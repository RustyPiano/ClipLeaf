#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
if [[ "$(cargo-about --version)" != "cargo-about 0.9.3" ]]; then
  echo "Expected cargo-about 0.9.3" >&2
  exit 1
fi
case "${1:-desktop}" in
  desktop) export SCOPE=desktop MANIFEST=src-tauri/Cargo.toml ;;
  phone) export SCOPE=phone MANIFEST=phone/page/Cargo.toml ;;
  *)
    echo "Usage: scripts/third-party-licenses.sh [desktop|phone]" >&2
    exit 1
    ;;
esac
cargo fetch --locked --manifest-path "$MANIFEST"

bun - <<'EOF'
import { $ } from 'bun';
import { dirname, join } from 'node:path';
import { build } from 'vite';

const { SCOPE, MANIFEST } = process.env;
const phone = SCOPE === 'phone';
const groups = new Map();
function add(id, text, name, version) {
  if (!id || !text?.trim() || text.startsWith('SPDXVersion:') || text.includes('<year>')) {
    throw new Error(`Missing license text for ${name} ${version}`);
  }
  text = text.replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim();
  const key = text.replace(/\s+/g, ' ');
  if (!groups.has(key)) groups.set(key, { text, ids: new Set(), packages: new Set() });
  const group = groups.get(key);
  if (text < group.text) group.text = text;
  group.ids.add(id);
  group.packages.add(`${name} ${version}`);
}

const targets = phone
  ? ['wasm32-unknown-unknown']
  : Bun.TOML.parse(await Bun.file('src-tauri/about.toml').text()).targets;
const runtime = new Set();
for (const target of targets) {
  const tree = await $`cargo tree --frozen --manifest-path ${MANIFEST} --target ${target} --edges normal,no-proc-macro --prefix none`.text();
  for (const line of tree.trim().split('\n').slice(1)) {
    const [name, version] = line.split(' ');
    runtime.add(`${name} ${version.slice(1)}`);
  }
}

const notices = new Map([
  ['https://github.com/Aleph-Alpha/ts-rs', 'Copyright (c) 2020 Aleph Alpha GmbH'],
  ['https://github.com/wravery/webview2-rs', 'Copyright (c) 2021 Bill Avery'],
  ['https://github.com/madsmtm/objc2', 'Copyright (c) Steven Sheldon'],
  ['https://github.com/OpenByteDev/dlopen2', `Copyright (c) 2017 Szymon Wieloch
Copyright (C) 2019 Ahmed Masud <ahmed.masud@saf.ai>
Copyright (C) 2022 OpenByte <development.openbyte@gmail.com>`],
]);
const licenses = await $`cargo-about generate --frozen --fail --config src-tauri/about.toml ${targets.flatMap(target => ['--target', target])} --manifest-path ${MANIFEST} src-tauri/licenses/about.hbs`.json();
const covered = new Set();
for (const [id, text, crates] of licenses) {
  for (const [name, version, manifest, repository] of crates) {
    const key = `${name} ${version}`;
    if (!runtime.has(key)) continue;
    covered.add(key);
    const read = file => Bun.file(join(dirname(manifest), file)).text();
    if (!text.includes('<year>')) {
      add(id, text, name, version);
    } else if (name === 'alloc-stdlib') {
      add(id, text.replace('<year> <owner>.', '2016 Dropbox, Inc.\nAll rights reserved.'), name, version);
    } else if (name === 'brotli-decompressor') {
      add('BSD-3-Clause', await read('LICENSE'), name, version);
    } else if (notices.has(repository)) {
      add(id, text.replace('Copyright (c) <year> <copyright holders>', notices.get(repository)), name, version);
    } else if (name === 'dpi') {
      add(id, await read('LICENSE-LIBM-MIT'), name, version);
    } else if (name.startsWith('netlink-')) {
      add(id, await read('LICENSE-MIT'), name, version);
    } else if (name === 'sha1_smol' || name === 'minisign-verify') {
      add(id, await read('LICENSE'), name, version);
    } else {
      throw new Error(`Missing copyright notice for ${key}`);
    }
  }
}
const missing = [...runtime.difference(covered)];
if (missing.length) throw new Error(`Missing licenses: ${missing.join(', ')}`);

const { output } = await build({
  configFile: phone ? 'phone/vite.config.ts' : 'vite.config.js',
  build: { write: false, license: { fileName: 'licenses.json' } },
});
const packages = JSON.parse(output.find(file => file.fileName === 'licenses.json').source);
for (const { name, version, identifier, text } of packages) {
  if (['@tauri-apps/api', '@tauri-apps/plugin-log'].includes(name) && identifier.split(' OR ').includes('MIT')) {
    add('MIT', await Bun.file('node_modules/@tauri-apps/api/LICENSE-MIT').text(), name, version);
  } else {
    add(identifier, text, name, version);
  }
}

if (phone) {
  const texts = [...groups.values()].map(({ text, ids, packages }) =>
    [[...ids].sort().join(' / '), [...packages].sort().join(' · '), '', text].join('\n')
  );
  const divider = '\n\n' + '-'.repeat(72) + '\n\n';
  await Bun.write('phone/web/src/pkg/third-party.txt', texts.sort().join(divider) + '\n');
  process.exit();
}

const escape = Bun.escapeHTML;
const sections = [];
for (const { text, ids, packages } of groups.values()) {
  const title = [...ids].sort().join(' / ');
  const names = [...packages].sort().join(' · ');
  sections.push(`<details>
<summary><strong>${escape(title)}</strong><br>${escape(names)}</summary>
<pre>${escape(text)}</pre>
</details>`);
}

await Bun.write('src-tauri/licenses/third-party.html', `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Licenses · ClipLeaf</title>
<style>
  :root { color-scheme: light dark; font: 15px/1.6 system-ui, sans-serif }
  body { max-width: 60rem; margin: 3rem auto; padding: 0 1.5rem; overflow-wrap: anywhere }
  h1 { font-size: 1.5rem }
  details { border-top: 1px solid #8886 }
  summary { cursor: pointer; padding: 1rem 0 }
  strong { color: #176744 }
  @media (prefers-color-scheme: dark) { strong { color: #81dbb1 } }
  pre { white-space: pre-wrap; font: 0.9rem/1.55 ui-monospace, monospace; margin: 0 0 1.5rem }
</style>
<h1>ClipLeaf · GPL-3.0-only</h1>
<p>Copyright © 2025–2026 RustyPiano and contributors. Distributed without warranty.</p>
<p><a href="LICENSE.txt">GNU GPL v3</a> · <a href="NOTICE.txt">Notices</a> · <a href="https://github.com/RustyPiano/ClipLeaf/releases">Source by version</a></p>
<p><a href="BRANDING.txt">Brand and icon policy</a> · <a href="SERVICES.txt">Online service terms</a></p>
<h2>Third-party licenses</h2>
${sections.sort().join('\n')}
</html>
`);
EOF
