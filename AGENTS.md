# AGENTS.md

Project guidance for AI coding agents working on **ClipLeaf**. User-facing docs live in [`README.md`](README.md) / [`README_ZH.md`](README_ZH.md).

## Overview

ClipLeaf is a local-first desktop clipboard manager (macOS / Windows / Linux) in a single desktop process with no network tier:

- **Backend (`src-tauri/`):** Rust 2021 + Tauri 2, SQLite (FTS5 + keyset pagination), clipboard monitor, tray, global shortcuts, settings, updater.
- **Frontend (`src/`):** Svelte 5 (runes) + TypeScript + Tailwind CSS 4 + Vite (`$lib/*` -> `src/lib/*`).
- **Boundary:** Tauri `invoke`/`emit` is the only interface between UI and Rust.

## Documentation Map

| Doc | Role | Update Rule |
| --- | --- | --- |
| [`docs/dev/STATUS.md`](docs/dev/STATUS.md) | Current state, TODOs, known issues | **Read first every session.** Update whenever code or release/CI state changes; keep ≤ 100 lines and delete stale items. |
| `AGENTS.md` | Commands, enforced conventions, non-inferable gotchas | Update when tooling or core conventions change. Do not duplicate ADR rationales here. |
| `docs/adr/` | Architectural & platform design decisions (0001–0036) | Read the relevant ADR before modifying capture, paste/focus, tray clicks, SQLite schema, macOS windowing, settings, release flows, app identity/naming, or website rendering/SEO; update or replace ADRs when decisions change. |
| `README.md` / `README_ZH.md` | User-facing feature & install docs | Update at release time when user-visible features change. |

If a doc contradicts the code, the code is truth — fix or delete the stale doc in the same session.

## Commands

Use **Bun** (`bun.lock` is the single frontend lockfile). Toolchain: Bun 1.3+, Rust pinned by `rust-toolchain.toml`. Linux also needs `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`.

```bash
bun install            # install frontend deps
bun tauri dev --config src-tauri/tauri.preview.conf.json
bun run build          # frontend bundle -> dist/ (required before `cargo test` / `cargo clippy`)
bun tauri build --config src-tauri/tauri.preview.conf.json
bun run format         # prettier --write "src/**/*.{ts,svelte}"
```

`python3 -B scripts/windows-package.py <branch-or-tag>` prints the GitHub Actions link for that exact remote commit’s Windows MSI and NSIS installers. It waits for an active build or requests one on a miss. Add `--verify` to download and verify both files in memory. Packaging runs independently on Windows build-input pushes to `main`. Artifact retention is 14 days.

Use the preview configuration on `3.0` for both development and packaging. Do not open `bun run dev` in a plain browser. Pushes to `3.0` that change app code run `.github/workflows/preview-package.yml`, which builds a macOS DMG and a Windows installer named ClipLeaf Preview. `src-tauri/tauri.preview.conf.json` gives them a separate identifier, so they keep their own data and never upgrade an installed 2.x database.

`bun run website:build` prerenders `/` (Chinese) and `/en/` (English) and hydrates them in the browser (`docs/adr/0025`), so website components must not touch `window` or `document` at the top level of `<script>`.

The website ships the Latin variable fonts from `@fontsource-variable/geist` and `@fontsource-variable/geist-mono` 5.3.0. Its Noto Serif SC 600 subset comes from `@fontsource/noto-serif-sc` 5.3.1. When adding title characters, collect the text of all `.font-serif` elements in both languages into `headings.txt`, then run the following with the source WOFF2 from that package.

```sh
pyftsubset noto-serif-sc-chinese-simplified-600-normal.woff2 --text-file=headings.txt --flavor=woff2 --layout-features='*' --name-IDs='*' --output-file=website/src/assets/noto-serif-sc-headings.woff2
```

`bun run promo:render` renders the promo video in `promo/` for every language and format to `promo/out/clipleaf-{zh,en}-{16x9,9x16,3x4}.mp4` in about 5 minutes; narrow it with `--lang en --format 9x16`, add `--stills 3.5,12.2` to save single frames, `--draft` for a half-resolution 30 fps preview, or `--loops` to cut the loop clips (MP4 + GIF) in `promo/out/loops/` from existing 16:9 masters. Each master is split into 5-second segments rendered by 12 parallel Chromium instances (`--jobs`), then concatenated. It only runs on macOS with `ffmpeg` installed, because `promo/system-assets.swift` extracts app icons, SF Symbols, cursors and system colors into `promo/out/system/`, and `sips` converts the system wallpaper there; none of these assets are committed. The stage embeds the real QuickBar through `promo/quickbar.html` and an IPC mock, and Playwright advances a fake clock frame by frame, so edit shots, captions and camera moves in `promo/src/timeline.ts`. Story text for both languages lives in `promo/src/story.ts`. The soundtrack is `promo/assets/music.m4a`; `MUSIC` in `promo/src/schedule.ts` sets where it starts and the jump to its ending, so retime those downbeats after changing `THEME_SHOWCASE` or `END_CARD`. After changing caption or end-card text, regenerate `promo/assets/noto-serif-sc-captions.woff2` (CJK) and `promo/assets/noto-serif-sc-latin-captions.woff2` (Latin) with the `pyftsubset` command above, using the captions and end-card text of both languages as the text file.

`bun run promo:render --film` renders the 35.5-second film in Chinese at 16:9 by default. Add `--lang zh,en --format 16x9,9x16,3x4` to generate all six `promo/out/clipleaf-film-{zh,en}-{16x9,9x16,3x4}.mp4` files. Edit the scenes in `promo/src/Film.svelte`, timing in `promo/src/film.ts`, text and QuickBar actions in `promo/src/film-story.ts` and audio in `promo/sound.ts`. Include its headings and end cards when rebuilding the shared caption fonts.

### CI Quality Gates (keep all green before finishing a change)

```bash
cd src-tauri && cargo fmt --check
cd src-tauri && cargo clippy --all-targets -- -D warnings
cd src-tauri && cargo test
bun run lint
bun run check
bun run test:types
bun test tests/
bun run build
bun run test:ui
python3 -B -m unittest discover -s scripts -p 'test_verify_release.py' -v
```

- `bun run test:ui` runs Chromium + WebKit against compiled Svelte with a synthetic IPC mock (`e2e/`). First-time browser setup: `bunx playwright install chromium webkit`.
- After UI changes, run `bun run test:ui -g "screenshots cover"` and open the `quickbar-{wide,dark,narrow,pink}.png` files under `test-results/quickbar-Tab-reaches-*-{chromium,webkit}/` to check layout before finishing.
- `test_verify_release.py` needs `minisign` (pass `MINISIGN=/path/to/minisign` if not in `PATH`; verification artifacts live in ignored `src-tauri/target/release-verification/`).
- Optional native macOS QA smoke: build an isolated bundle with `bun tauri build --bundles app --config '{"productName":"ClipLeaf QA","identifier":"app.clipleaf.nativeqa","bundle":{"createUpdaterArtifacts":false}}'`, grant Accessibility to terminal + `ClipLeaf QA.app`, then run `python3 scripts/native-qa/run.py "$PWD/src-tauri/target/release/bundle/macos/ClipLeaf QA.app"` (`--storage-only` skips auto-paste).
- Optional search benchmark: `cd src-tauri && cargo test --release search_latency_baseline -- --ignored --nocapture`.
- Release steps and signing rules: [`.github/RELEASE_GUIDE.md`](.github/RELEASE_GUIDE.md).

## Enforced Conventions & Gotchas

- **No code comments** (`docs/adr/0001-no-code-comments.md`): ESLint (`bun run lint`) and `src-tauri/tests/no_comments.rs` (`cargo test`) enforce zero new comments in code, tests, scripts, and configs; legacy suppression counts can only decrease. Put non-obvious rationale in `docs/adr/`.
- **IPC contract:** Tauri command names are `snake_case` and must be registered in `invoke_handler![]` in `src-tauri/src/main.rs`. Payloads serialize as `camelCase` (`#[serde(rename_all = "camelCase")]`). Structs and enums crossing IPC derive `ts_rs::TS` with `#[ts(export)]`; `cargo test` regenerates `src/lib/bindings/` (re-exported from `src/lib/types.ts`), and CI fails if the committed bindings differ. Commands return `Result<T, String>`.
- **Fail fast:** Return errors or panic at the fault site instead of silently falling back to alternate paths, formats, or modes, and never treat failed commands as success in UI. `std::sync::Mutex::lock().unwrap()` is intentional because release builds use `panic = "abort"`.
- **TypeScript & Prettier:** Strict TS (`noUnusedLocals`, `noUnusedParameters`, `noFallthroughCasesInSwitch`; prefix unused params with `_`). Prettier: 2 spaces, single quotes, semicolons, `es5` trailing commas, width 100.
- **Settings & threading:** Settings persistence and data migration run via `spawn_blocking`; never wait on `settings_write_lock` from a Tauri main-thread callback. Backend owns defaults (`update_settings(null)` resets) and input validation; frontend never duplicates defaults. Locale lives in backend `settings.locale`; theme lives in frontend `localStorage`.
- **Single-capture & privacy:** Clipboard monitor starts once and reads one snapshot per change (`Files > Text(+html) > Image`). All clipboard writes hold `clipboard_use_lock` and update `last_copied_by_us` (`docs/adr/0002`–`0004`, `0012`).
- **Database schema v4:** File lists store JSON string arrays; never lower `CURRENT_DB_USER_VERSION` or write newline-joined file rows (`docs/adr/0008`). Timestamps are fractional Unix seconds (`f64`); never truncate to whole seconds (`docs/adr/0006`).
- **QuickBar UI:** Keep fixed `ROW_HEIGHT_REM` virtualization, non-nested `grid`/`row`/`gridcell` buttons, IME `isComposing || keyCode === 229` guards, and native macOS window shadow without CSS shadows/translucent halos on `.quickbar-panel` (`docs/adr/0014`, `0015`).
- **Tracking rules:** `website/public/rules/tracking-rules-v1.json` is compiled into the app and served from clipleaf.app for daily updates. Every site and share-text rule needs `examples`, which load-time validation and `cargo test` run; bump `version` after editing or installed apps ignore the file (`docs/adr/0027`).
- **External links & folders:** Always use `tauri-plugin-opener` (never shell out to `cmd /C start` or raw `spawn()`).
- **Commits:** Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `chore:`), directly on `main`, only when asked; stage only relevant files.
