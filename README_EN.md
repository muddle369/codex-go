# CodexGO

<p align="center">
  <img src="assets/images/codex-go.png" alt="CodexGO icon" width="160">
</p>

<p align="center">
  <a href="README.md">中文</a> | English
</p>

<p align="center">
  <img alt="Release" src="https://img.shields.io/github/v/release/muddle369/codex-go">
  <img alt="Stars" src="https://img.shields.io/github/stars/muddle369/codex-go">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange">
  <img alt="Tauri" src="https://img.shields.io/badge/tauri-2.x-24C8DB">
</p>

CodexGO is an external launcher and management console for Codex App. It does not modify the original Codex installation. Instead, it launches Codex externally and injects enhancements through Chromium DevTools Protocol.

## Quick Start

Download the latest installer from [GitHub Releases](https://github.com/muddle369/codex-go/releases):

- Windows: `CodexGO-*-windows-x64-setup.exe`
- macOS Apple Silicon: `CodexGO-*-macos-arm64.dmg`
- macOS Intel: `CodexGO-*-macos-x64.dmg`

After installation, open `CodexGO`:

- If no configuration exists, the quick launch card helps you enter a token and configure `SCD_Ai`.
- If configuration exists, you can choose a provider profile, pure API / mixed API mode, and launch Codex.
- In the management console, use `Quick Launch` in the sidebar to return to the launch card at any time.

### Mixed API Mode

Sign in to ChatGPT in Codex before enabling Mixed API Mode. The picker lists official models and models from the selected third-party provider, with labels to distinguish models that share a name. Failed requests never fall back to another route. Official and third-party conversations cannot switch categories. Existing third-party conversations can continue with the selected third-party provider without per-conversation approval. If it does not support the old model, choose another model. The conversation context may be sent to the selected provider when you resume.

Mixed mode reads official models from Codex's local model cache and falls back to the bundled catalog if the cache is unavailable. After official mode refreshes the cache, restart in mixed mode to pick up the new catalog. Model access still depends on the official account's permissions.

Mixed mode preserves Codex's sending restrictions. When your ChatGPT quota runs out, the native composer may block sending even if a third-party model is selected. Switch to `Pure API Mode` to keep using your third-party provider.

Grouping is enabled by default only for SCD_Ai in pure API or mixed mode. Official models appear under `官方` (Official); SCD_Ai shows its family, series, variants, and success rates. Other providers use a searchable flat list.

## Features

- Single App entry for quick launch and advanced configuration.
- One-click `SCD_Ai` setup with `https://007.007ai.cc/v1`.
- Pure API mode and mixed API mode.
- Provider configuration, model fetching, profile switching, and injection launch.
- Script Lab for installing user scripts from the public repository index.
- Codex page enhancements, session management, tools/plugins management, and Zed remote project support.
- macOS menu bar / Windows tray hide and restore.
- GitHub Release update checks.

## Script Lab

Script Lab reads the static index from the public repository:

```text
https://raw.githubusercontent.com/muddle369/codex-go/main/index.json
```

Scripts live in the `scripts/` directory. To update scripts, sync `index.json` and `scripts/*.js` to the public repository's `main` branch. Users can refresh Script Lab to see updates.

## Development

Requirements:

- Rust / Cargo
- Node.js / npm
- Tauri 2 dependencies
- macOS packaging: `iconutil`, `hdiutil`, `codesign`
- Windows packaging: Windows or cross-compilation environment, NSIS, WebView2Loader

Common commands:

```bash
cd apps/codexx-manager
npm install
npm run check
npm run vite:build

cd ../..
cargo check --workspace
```

macOS packaging example:

```bash
cd apps/codexx-manager
npm run vite:build
cargo build --release -p codexx-launcher -p codexx-manager --manifest-path ../../Cargo.toml
VERSION=1.0.0 ../../scripts/installer/macos/package-dmg.sh 1.0.0 $(uname -m)
```

## Buy Me a Coffee

If CodexGO helps you, you can buy me a coffee or support ongoing maintenance.

<p align="center">
  <img src="assets/images/feng-alipay.JPG" alt="Alipay sponsor QR code" width="220">
  <img src="assets/images/feng-wechat.JPG" alt="WeChat sponsor QR code" width="220">
</p>
