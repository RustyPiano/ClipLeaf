# Contributing

Bug reports and pull requests are welcome. Please open an issue before starting a large change.

Submit code you have the right to contribute under [GPL-3.0-only](LICENSE). Preserve existing [notices](NOTICE) and identify any third-party material and its license. For independent distributions, see the [brand policy](BRANDING.md) and [online service terms](SERVICES.md).

## Setup

You need Bun 1.3+ and the Rust version pinned in `rust-toolchain.toml`. On Linux, also install `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`.

```bash
bun install
bun tauri dev --config src-tauri/tauri.preview.conf.json
bun tauri build --config src-tauri/tauri.preview.conf.json
```

On the `3.0` branch, use the preview configuration. It keeps development data separate from an installed ClipLeaf.

| Directory | Contents |
| --- | --- |
| `src/` | Interface: Svelte 5, TypeScript, Tailwind CSS 4 |
| `src-tauri/` | App: Rust, Tauri 2, SQLite |
| `phone/` | Web page for phone transfer |
| `e2e/`, `tests/` | Browser and unit tests |
| `docs/adr/` | Design decisions, in Chinese |

## Checks

CI runs these on every pull request.

```bash
bun run lint
bun run check
bun run test:types
bun test tests/
bun run build
bun run test:ui
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Run `bun run build` once before the Rust checks, which need `dist/`. Install the test browsers with `bunx playwright install chromium webkit`.

To test pasting across apps on macOS, build a separate copy and follow [the desktop checklist](docs/dev/NATIVE_QA.md):

```bash
bun tauri build --bundles app --config '{"productName":"ClipLeaf QA","identifier":"app.clipleaf.nativeqa","bundle":{"createUpdaterArtifacts":false}}'
```

## Conventions

- Read the related decision in `docs/adr/` before changing clipboard capture, pasting, the database, window behavior or releases. Update it if the decision changes.
- Keep code free of comments and record non-obvious reasons in `docs/adr/` ([ADR 0001](docs/adr/0001-no-code-comments.md)).
- Types shared by Rust and TypeScript are generated into `src/lib/bindings/` by `cargo test`. Commit the result.
- After changing dependencies, run `scripts/third-party-licenses.sh` with [cargo-about](https://github.com/EmbarkStudios/cargo-about) 0.9.3 and commit the result.
- Return errors where they happen. Do not switch silently to another path or format.
- Use [Conventional Commits](https://www.conventionalcommits.org/), such as `fix: keep the selection after deleting a clip`.

Releases are described in the [release guide](.github/RELEASE_GUIDE.md).
