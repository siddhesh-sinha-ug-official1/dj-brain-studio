<h1><img src="assets/icon/dj_brain_icon.png" width="38" valign="middle" alt=""> DJ Brain Studio</h1>

[![Windows CI](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/actions/workflows/windows-ci.yml/badge.svg)](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/actions/workflows/windows-ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/siddhesh-sinha-ug-official1/dj-brain-studio?label=release)](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/releases/latest)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE)

**DJ Brain Studio** is an offline-first, self-contained **4-deck DJ preparation studio, native CLI, and stdio MCP server** built on a single Rust audio & DSP engine (`dj_brain_engine.dll` + `dj-brain.exe`) with a zero-plugin Flutter desktop interface (`dj_brain_studio.exe`).

- **Zero Python required** at runtime.
- **Zero external FFmpeg required** — decodes WAV, FLAC, MP3, M4A/AAC, ALAC, OGG Vorbis, and AIFF natively via `symphonia`.
- **Zero Windows Developer Mode required** to build from source — `pubspec.yaml` uses pure Dart + `dart:ffi` with zero Flutter plugin symlinks.
- **First-class MCP server** (`dj-brain.exe mcp`) exposing 8 DJ intelligence tools directly to **Claude Cowork / Desktop, Claude Code, Codex, Cursor, and Antigravity**.

## What it includes

| Surface | Binary | Capabilities |
| :--- | :--- | :--- |
| **4-Deck Desktop Studio** | `dj_brain_studio.exe` | 4-deck `cpal` mixer (3-band RBJ EQ, Mute/Solo, atomic L/R meters, click-to-seek 16-band waveforms, 9-class phrase blocks, beatgrid ticks, cue pads `A–H`), inline **±15 ms Double-Drop Auditor**, Library Scanner + Dedupe/Upgrade Audit, Sonic DNA & Camelot Coverage, 20-track **Taste Palette**, 5-archetype **Craft Set Architect**, Export & MCP Connect hub. |
| **Standalone CLI** | `dj-brain.exe` | `probe`, `scan`, `dna`, `synergy`, `architect`, `audition`, `render`, `export`, `verify`, `mcp`. |
| **Stdio MCP Server** | `dj-brain.exe mcp` | JSON-RPC 2.0 server with 8 tools: `scan_library`, `search_tracks`, `get_sonic_dna`, `find_synergy_matches`, `architect_set`, `audition_transition`, `render_mix`, `export_library`. |

> **Playback note:** Real-time deck playback uses linear varispeed rate matching (pitch shifts with rate). Pitch-preserving **WSOLA time-stretching** is applied during offline mix rendering (`render`) and two-stage double-drop auditing (`audition`).

## Downloads & install (Windows 10/11 x64)

Builds are published on [GitHub Releases](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/releases/latest):

- **Installer (`DJ-Brain-Studio-Windows-x64-Setup.exe`):** Per-user install under `%LOCALAPPDATA%\Programs\DJ Brain Studio` (no Administrator prompt needed), Start Menu shortcut, keeps `%LOCALAPPDATA%\DJBrainStudio` databases/config across upgrades and uninstalls.
- **Portable (`DJ-Brain-Studio-Windows-x64.zip`):** Extract to a normal user folder and run `dj_brain_studio.exe` (or call `dj-brain.exe` directly from PowerShell).

Verify checksums against `SHA256SUMS.txt`:

```powershell
Get-FileHash .\DJ-Brain-Studio-Windows-x64-Setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

Unsigned binary note: Windows SmartScreen may show an "unrecognized app" prompt (`More info -> Run anyway`). Verify `SHA256SUMS.txt` before running.

## Connect as an MCP Server

Point **Claude Desktop / Cowork**, **Claude Code**, **Codex**, **Cursor**, or **Antigravity** at the bundled `dj-brain.exe`:

```json
{
  "mcpServers": {
    "dj-brain": {
      "command": "C:\\path\\to\\dj-brain.exe",
      "args": ["mcp", "--db", "C:\\path\\to\\dj_studio.db"]
    }
  }
}
```

The **Export/MCP** tab inside `dj_brain_studio.exe` shows a one-click copyable JSON snippet pre-filled with your exact install path and active database.

### CLI Quick Start

```powershell
.\dj-brain.exe probe
.\dj-brain.exe scan "D:\Music" --db ".\dj_studio.db"
.\dj-brain.exe dna --db ".\dj_studio.db"
.\dj-brain.exe architect --db ".\dj_studio.db" --minutes 60 --archetype balanced --out ".\set.json"
.\dj-brain.exe render --project ".\set.json" --library "D:\Music" --out ".\mix.wav"
.\dj-brain.exe export --format rekordbox-xml --db ".\dj_studio.db" --out ".\rekordbox_export.xml"
.\dj-brain.exe export --format xlsx --db ".\dj_studio.db" --out ".\DJ_Synergy_Matrix.xlsx"
```

## Supported formats & exports

- **Input audio (decoded natively via `symphonia`):** WAV, FLAC, MP3, M4A/AAC, ALAC, OGG Vorbis, AIFF.
- **Metadata & quality audit (`lofty`):** Tags, codec, bitrate, sample rate, bit depth, quality tiers (`S-Tier Hi-Res Lossless`, `S-Tier Lossless`, `A-Tier Hi-Res Lossy`, `B-Tier Standard`, `Upgrade Recommended`), and duplicate clustering.
- **Exports:** Rekordbox / djay XML (8 or 16 hot cues `A–P`), UTF-8 `.m3u8`, HiBy / portable DAP `.m3u` (configurable path prefix), `.csv`, and multi-sheet Excel Synergy Matrix (`.xlsx`) with formula-injection neutralization.
- **Legacy DB import:** Read-only importer for legacy `dj_brain.db` databases (strictly filters `WHERE bucket = 'TRACKS'`).

## Building from source

Requires **Flutter `3.50.1`** (Windows desktop enabled), **Rust stable** (`x86_64-pc-windows-msvc`), **Visual Studio 2022+ C++ Build Tools**, **Python `3.11+`**, and optionally **Inno Setup 6** for `Setup.exe`. **Windows Developer Mode is NOT required.**

```powershell
python scripts/check_repo_hygiene.py

cargo clippy --locked --manifest-path native/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --locked --manifest-path native/Cargo.toml --workspace
cargo build --locked --manifest-path native/Cargo.toml --release --package dj-brain-ffi --package dj-brain-cli

flutter pub get --enforce-lockfile
dart analyze --fatal-warnings
flutter test --reporter expanded
flutter build windows --release

powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package_windows_release.ps1 -RequireInstaller
```

Architecture notes live in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## License & contact

DJ Brain Studio is dual-licensed under:

1. **GNU Affero General Public License v3.0** ([`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)), **subject to the User Output Exception in [`LICENSE-EXCEPTIONS.md`](LICENSE-EXCEPTIONS.md)** — your music files, rendered `.wav` mixes, exported XML/M3U/CSV/XLSX playlists, `MixProject` JSON files, and local SQLite databases remain 100% yours and are **not** AGPL-covered; **OR**
2. **A Commercial License** for closed-source bundling or hosted SaaS/MCP deployment without AGPL-3.0 obligations.

Third-party crate and Dart package notices are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

- **Bug reports & feature requests:** [GitHub Issues](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/issues)
- **Commercial licensing & security:** `siddhesh.sinha.ug.official1@gmail.com` ([`SECURITY.md`](SECURITY.md))
