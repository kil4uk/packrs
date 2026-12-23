# Packrs

Fast, lightweight desktop file manager and archive utility written in Rust.

## Features

- **Wide format support** (browse, extract, test, create):
  - Multi-file archives: `.7z`, `.zip` (with AES-256 encryption), `.tar`, `.tar.gz` / `.tgz`, `.tar.bz2` / `.tbz2`, `.tar.xz` / `.txz`, `.tar.zst` / `.tzst`
  - Single-file compression: `.gz`, `.bz2`, `.xz`, `.zst`
- **Desktop GUI** (`eframe` / `egui`):
  - Custom vector toolbar & file-type icons (sharp on light and dark themes)
  - Single and dual-panel modes (`F9`)
  - Sortable columns with right-aligned tabular sizes
  - Live filename filter, drive switcher, and persistent favorites
  - Right-click context menu and keyboard shortcuts (`Enter`, `Backspace`, `F2`, `F5`, `F7`, `F8`/`Del`, `F9`, `Ctrl+A`)
  - Drag & drop (internal folder/panel moves & copies, plus external drops from File Explorer)
- **Built-in checksums**: streaming `CRC32`, `MD5`, and `SHA-256` with one-click copy
- **Low memory & small binary**:
  - Fixed `64 KB` streaming I/O buffers
  - Background worker threads with progress bar and cancel button
  - Release profile optimized with `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`

## Build & Run

```bash
cargo test
cargo build --release
cargo run --release
```

## License

MIT
