<p align="center">
  <img src="assets/banner.jpg" alt="Packrs banner" width="100%">
</p>

<h1 align="center">Packrs</h1>

<p align="center">
  Fast, lightweight desktop file manager and archive utility written in Rust.
</p>

<p align="center">
  <a href="https://github.com/qqqwv72/packrs/actions/workflows/ci.yml"><img src="https://github.com/qqqwv72/packrs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/qqqwv72/packrs/releases/latest"><img src="https://img.shields.io/github/v/release/qqqwv72/packrs" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-006CC4" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/built%20with-Rust-1F2126" alt="Built with Rust">
</p>

## Download

Grab the latest Windows x64 binary from [**Releases**](https://github.com/qqqwv72/packrs/releases/latest):

- `packrs-v0.2.0-windows-x64.exe` (~5.1 MB, single standalone executable, no installer required)
- `SHA256SUMS.txt` (SHA-256 verification checksum)

## Features

- **Wide format support** (browse, extract, test, create):
  - Multi-file archives: `.7z`, `.zip` (with AES-256 encryption), `.tar`, `.tar.gz` / `.tgz`, `.tar.bz2` / `.tbz2`, `.tar.xz` / `.txz`, `.tar.zst` / `.tzst`
  - Single-file compression: `.gz`, `.bz2`, `.xz`, `.zst`
- **Desktop GUI** (`eframe` / `egui`):
  - Custom vector toolbar and file-type icons (sharp on light and dark themes)
  - Single and dual-panel modes (`F9`)
  - Full-width sortable table with right-aligned tabular file sizes
  - Live filename filter, drive switcher, and persistent favorites
  - Right-click context menu for quick file and archive actions
  - Drag & drop (internal folder/panel moves and copies, plus external drops from File Explorer)
- **Built-in checksums**: streaming `CRC32`, `MD5`, and `SHA-256` with one-click copy
- **Low memory & small binary**:
  - Fixed `64 KB` streaming I/O buffers
  - Background worker threads with live progress bar and cancel button
  - Release profile: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Enter` / Double-click | Open folder, archive, or file |
| `Backspace` | Go to parent folder / exit archive |
| `F2` | Rename selected item |
| `F5` / `Ctrl+R` | Refresh panel |
| `F7` | Create new folder |
| `F8` / `Delete` | Delete selected items |
| `F9` | Toggle dual-panel mode |
| `Ctrl+A` | Select all |

## Build & Test

```bash
cargo test
cargo build --release
cargo run --release
```

## License

MIT
