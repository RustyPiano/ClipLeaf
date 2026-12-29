<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="ClipLeaf" width="112" />

# ClipLeaf

**Free, open-source clipboard manager for macOS, Windows, and Linux.**

Share between computers and your phone · Copy and search text in images · Paste clean text · Search thousands of clips instantly

[![Latest release](https://img.shields.io/github/v/release/RustyPiano/ClipLeaf)](https://github.com/RustyPiano/ClipLeaf/releases/latest)
[![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue.svg)](LICENSE)

[Website](https://clipleaf.app/en/) · [Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) · **[简体中文](README_ZH.md)**

<br />

<a href="https://clipleaf.app/en/#demo"><img src="docs/images/quickbar-en.png" alt="ClipLeaf QuickBar: search clipboard history and preview the selected item" width="820" /></a>

[Watch the demo](https://clipleaf.app/en/#demo)

</div>

## Why ClipLeaf?

- **Copy here, paste there** — Copy on one computer and paste on another, with history and favorites in sync. Scan a code to exchange text, photos, and files with your phone in its browser. No phone app needed.
- **Copy and search text in images** — Drag across text in an image preview, or find the image by the words in it (macOS and Windows). Add arrows and text, cover private details, compress, or stitch images before you paste.
- **Clean plain-text paste for Word & slides** — Stop pasting messy web fonts, backgrounds, and links. Choose between keeping original formatting, stripping formatting when pasting from ClipLeaf, or converting copied rich text to plain text globally. Press `⌥Enter` anytime to flip the mode for a single paste, or rejoin lines broken by PDFs and web pages before copying.
- **Instant search, zero IME misfires** — Combine words with spaces, search by pinyin, date, source app, or web address, and filter by text, image, file, or link. Pressing `Enter` to confirm Pinyin/CJK input candidates on macOS never triggers an accidental paste.
- **Favorites with blanks to fill in** — Save prompts, commands, and replies, add blanks such as `{{name}}`, and fill them in when you paste. You can also edit a copy and choose “Paste once” to keep the original intact.
- **Paste multiple clips** — Select clips to merge them, or choose “Paste in order” and press `⌘V` or `Ctrl+V` in each field. Split a table or several lines of text to paste one cell or line at a time.
- **Rich preview at a glance** — Auto-detects colors with one-click `HEX` / `RGB` / `HSL` copy, shows transparent PNGs on a clear checkerboard, opens links or shows them as QR codes, reads QR codes in images, reveals files in Finder/Explorer, and displays source-app icons on macOS and Windows—click one to see only what that app copied.
- **Three crafted themes & tray access** — Paper (light), Ink (dark), and Petal themes that follow your system, compact single-column or split preview layouts, plus a menu bar / tray menu for quick copy-only access. On Windows, left-click the tray icon to open QuickBar and right-click it for the menu.
- **No account, history on your own computer** — Clips leave your computer only when you set up sync or connect a phone, and transfers are encrypted. ClipLeaf skips clips marked as sensitive and filters common private keys and API tokens. Photos can be copied without their location, and copied links can have tracking parameters removed. See the [privacy policy](https://clipleaf.app/en/privacy/) for updates and usage statistics.

<details>
<summary>More built-in conveniences</summary>

- On first launch, try copying sample text. **Launch at startup** is checked by default. You can uncheck it before you finish setup. On macOS, choose Copy only if you prefer to enable auto-paste later.
- Missed tips can appear again until you use the feature or choose **Got it**, up to three times each. After an upgrade, open **What’s new** in QuickBar or About to see what changed since your previous version.
- Right-click a clip to edit its label or text. Depending on the clip, you can also copy paths, show a QR code, or clean links.
- Hide recent clips in the tray. The labels-only option hides unlabeled favorites and image thumbnails.
- Background update checks with download progress (you decide when to restart)
- Undo a single deletion within eight seconds. New installations keep 5,000 non-favorites by default. Upgrades preserve your limit. You can set non-favorites to expire after 24 hours, 7 days, 1 month, or 1 year.
- Custom storage directory, disk usage view, favorites export/import, and old backup cleanup
- Settings save automatically. Anonymous usage and error statistics are on by default. You can turn them off in About.
- English and Chinese UI (auto-detects system language)
- Diagnostics and logs without clipboard contents for bug reports

</details>

## Installation

> **Before upgrading from 2.x to 3.0, quit ClipLeaf and [back up the entire data folder](https://clipleaf.app/en/backup/).** Version 2.x cannot open the upgraded database.

### macOS (Apple Silicon & Intel, macOS 13.3+)

Install via Homebrew:

```bash
brew install --cask rustypiano/tap/clipleaf
```

You can also download a DMG from [clipleaf.app](https://clipleaf.app/en/#get). For the stable release, choose `ClipLeaf_2.10.5_aarch64.dmg` (Apple silicon) or `ClipLeaf_2.10.5_x64.dmg` (Intel) on [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest).

> **First launch and auto-paste on macOS**
> - **First launch:** The Mac build is self-signed and has not been notarized by Apple. If macOS blocks it, choose **Open Anyway** in **System Settings → Privacy & Security**.
> - **Auto-paste:** Open **System Settings → Privacy & Security**. On macOS 27.3 or later, add ClipLeaf under **System & App Protection Override** and choose **Override System Protections**. On macOS 27.0 through 27.2, enable ClipLeaf under **Device Control and Data Access**. On earlier versions, use **Accessibility**. You can also choose **Copy only** and press `Cmd+V` to paste manually.

### Windows (Windows 10 / 11, 64-bit)

- Download the EXE installer from [clipleaf.app](https://clipleaf.app/en/#get). For the MSI installer, download `ClipLeaf_2.10.5_x64_en-US.msi` from the stable release on [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest).
- **WinGet:** [Submission under review](https://github.com/microsoft/winget-pkgs/pull/495870).

### Linux (x86_64, X11 / XWayland)

- Download the AppImage from [clipleaf.app](https://clipleaf.app/en/#get) or get the stable version, `ClipLeaf_2.10.5_amd64.AppImage`, from [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest).

> *Upgrading from ClipMan?* ClipLeaf automatically migrates your history, favorites, and settings (and resumes if interrupted).

## Quick Usage

| Action | Shortcut / Trigger |
| :--- | :--- |
| Open / toggle QuickBar | `Cmd+Shift+V` (macOS) / `Ctrl+Shift+V` (Windows & Linux) |
| Paste selected item | `Enter` or click (copies only if auto-paste is disabled) |
| Flip plain-text paste once | `Option+Enter` on Mac / `Alt+Enter` on Windows & Linux |
| Multi-select & merge paste | `⇧↑/↓`, `⇧`-click, or Cmd/Ctrl-click, then `Enter` |
| Paste in order | Select multiple clips, choose **Paste in order**, then press `⌘V` or `Ctrl+V` for each clip. Normal paste resumes after the last clip or when you press `Esc`. |
| Open the clip menu | Right-click a clip, or press `Cmd+K` (Mac) or `Ctrl+K` (Windows & Linux) in QuickBar |
| Open with `Win+V` (Windows) | Turn it on under **Settings → Shortcuts** |
| Paste the previous item | Set a shortcut under **Settings → Shortcuts** |
| Pause or resume recording | In QuickBar, press `Cmd+Shift+P` (Mac) or `Ctrl+Shift+P` (Windows & Linux) |
| Show or hide the preview | In QuickBar, press `Cmd+Shift+I` (Mac) or `Ctrl+Shift+I` (Windows & Linux) |
| Copy-only quick access | Choose a clip from the menu bar or system tray |

## FAQ

**Does ClipLeaf support cross-device sync?**
Yes. Pair your computers with a code under **Settings → Devices**. The first pairing preselects only **Shared clipboard**. Click **Done** on both computers to share text and images while online. You can enable history and favorites separately. macOS, Windows, and Linux can sync with each other, and each computer needs version 3.0 or later. Everything is end-to-end encrypted. Computers connect directly when they can. Otherwise a relay forwards the data without storing it.

**What should I know before upgrading from 2.x?**
ClipLeaf 3.0 backs up and upgrades your history database on first launch. Going back to 2.x requires restoring the backup. It won't include clips added after the upgrade. Read the [backup and restore guide](https://clipleaf.app/en/backup/) before upgrading.

**How lightweight is it?**
ClipLeaf uses the system webview. The Mac installer is about 13–14 MB, the Windows EXE about 7 MB, and the Linux AppImage about 88 MB.

## Development

<details>
<summary>Tech stack & build from source</summary>

- **Stack:** Rust, Tauri 2.13, SQLite (FTS5), Svelte 5, Tailwind CSS 4, Vite 8
- **Requirements:** Bun 1.3+, Rust 1.96.0 (pinned in `rust-toolchain.toml`), Windows 10+ (WebView2 111+) / macOS 13.3+ / Linux (WebKitGTK 4.1)

```bash
git clone --branch 3.0 https://github.com/RustyPiano/ClipLeaf.git
cd ClipLeaf
bun install
bun tauri dev --config src-tauri/tauri.preview.conf.json
bun tauri build --config src-tauri/tauri.preview.conf.json
```

Use the preview configuration on `3.0` to keep development data separate from your installed version. Opening a 2.x database with 3.0 upgrades it permanently.

See [CONTRIBUTING.md](CONTRIBUTING.md) for checks and conventions, and [docs/adr/](docs/adr/) for design decisions.

</details>

## Roadmap

- [ ] Custom filter rules
- [ ] Plugin system
- [ ] CLI tool

## Contributing & License

Send feedback or report a bug in [Issues](https://github.com/RustyPiano/ClipLeaf/issues). Pull requests are welcome. For security issues, follow the [security policy](SECURITY.md).

The desktop app and phone page are licensed under [GNU GPL version 3 only](LICENSE) (`GPL-3.0-only`). Commercial use and paid distribution are allowed. If you distribute a modified version, mark your changes and license the covered work under the same terms. When distributing binaries, make the corresponding source available under section 6.

Use a distinct name and icon for your own distribution. See the [brand and icon policy](BRANDING.md) and [online service terms](SERVICES.md).

Built with [Tauri](https://tauri.app/), [Svelte](https://svelte.dev/), [rusqlite](https://github.com/rusqlite/rusqlite), and [arboard](https://github.com/1Password/arboard).

<div align="center">

**If ClipLeaf helps your daily workflow, consider giving it a Star!**

Made by [RustyPiano](https://github.com/RustyPiano)

</div>
