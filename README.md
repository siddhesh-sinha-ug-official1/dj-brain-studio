<h1><img src="assets/icon/dj_brain_icon.png" width="38" valign="middle" alt=""> DJ Brain Studio</h1>

[![Windows CI](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/actions/workflows/windows-ci.yml/badge.svg)](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/actions/workflows/windows-ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/siddhesh-sinha-ug-official1/dj-brain-studio?label=release)](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/releases/latest)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE)

**DJ Brain Studio** is an offline-first, self-contained **Pro 4-deck DJ studio, FL Studio-style Arrangement Timeline, standalone CLI, and 11-tool stdio MCP server** built on one native Rust engine (`dj_brain_engine.dll` + `dj-brain.exe`) with a zero-plugin Flutter desktop UI (`dj_brain_studio.exe`).

- **Zero Python required** at runtime.
- **Zero external FFmpeg required** — decodes WAV, FLAC, MP3, M4A/AAC, ALAC, OGG Vorbis, and AIFF natively via `symphonia`, and safely scans `.zip` track archives directly (`flate2`, Zip-Slip/symlink/Zip-Bomb protected).
- **Zero Windows Developer Mode required** to build from source — pure Dart + `dart:ffi` with zero Flutter plugin symlinks.
- **First-class AI Agent Integration** — ships a stdio MCP server (`dj-brain.exe mcp`, 11 tools), one-command config installer (`dj-brain.exe install-mcp`), universal Agent Skill (`.agents/skills/dj-brain/SKILL.md`), **Antigravity plugin** (`plugins/dj-brain/`), and **Claude Code plugin & marketplace** (`.claude-plugin/`).

## What's Inside

| Surface | Binary | Highlights |
| :--- | :--- | :--- |
| **Desktop Studio** | `dj_brain_studio.exe` | **6 workspaces:** `Decks` (2-Deck Focus / 4-Deck Pro, stacked parallel scrolling RGB 64 Hz waveforms, Phase Meter, spinning jogwheels w/ nudge, Master Deck + Beat Sync + Quantize + PLL, **Signalsmith Stretch** real-time Key Lock & Key Shift, Auto-Loops, Beat Jump, 8-pad banks `A–H` / `I–P` / real-time 4-stem isolator `VOC`/`MEL`/`BAS`/`DRM`, rotary HI/MID/LOW Kill EQ, bipolar Filter, Crossfader A/B/THRU + Smooth/Cut/Filter/Echo Out, Beat FX, memoized Synergy Browser, DJ keyboard shortcuts), `Timeline` (FL Studio-style 4-lane drag/trim arrangement canvas, expandable automation lanes w/ curve tension slider, live playback, Double-Drop Audition, Open/Save `.djmix.json`, Render WAV), `Library` (256 Hz precision BPM & downbeat beatgrids, `.zip` or folder scan, Re-analyze Grids, legacy `dj_brain.db` read-only import), `DNA`, `Architect` (20-track Taste Palette + 5 energy-wave archetypes), and `Export/MCP` (1-click client switcher & installer). |
| **Standalone CLI** | `dj-brain.exe` | `probe`, `scan` (folder or `.zip`, `--force`), `dna`, `synergy`, `architect`, `audition`, `render`, `export`, `verify`, `mcp`, `install-mcp`. |
| **Stdio MCP Server** | `dj-brain.exe mcp` | JSON-RPC 2.0 server exposing **11 tools**: `scan_library` (folder or `.zip`), `search_tracks`, `get_sonic_dna`, `find_synergy_matches`, `architect_set`, `audition_transition`, `edit_track_grid`, `read_mix_project`, `save_mix_project`, `render_mix`, `export_library`. |

## Downloads & Install (Windows 10/11 x64)

Builds are published on [GitHub Releases](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/releases/latest):

- **Installer (`DJ-Brain-Studio-Windows-x64-Setup.exe`):** Per-user install under `%LOCALAPPDATA%\Programs\DJ Brain Studio` (no Administrator prompt needed), Start Menu shortcut, optional **add `dj-brain` to user PATH** (checked by default), preserves `%LOCALAPPDATA%\DJBrainStudio` databases/config across upgrades and uninstalls.
- **Portable (`DJ-Brain-Studio-Windows-x64.zip`):** Extract to a normal user folder and run `dj_brain_studio.exe` (or call `dj-brain.exe` directly). Includes `agent-integrations\` (universal Skill + Antigravity plugin).

Verify checksums against `SHA256SUMS.txt`:

```powershell
Get-FileHash .\DJ-Brain-Studio-Windows-x64-Setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

Unsigned binary note: Windows SmartScreen may show an "unrecognized app" prompt (`More info -> Run anyway`). Verify `SHA256SUMS.txt` first.

## Connect to AI Coding & Desktop Assistants

### Fastest: One-Command Installer (or In-App Button)

From the **Export/MCP** tab inside `dj_brain_studio.exe`, pick your client and click **Connect**, **or** run:

```powershell
dj-brain.exe install-mcp --client antigravity     # Antigravity global mcp_config.json
dj-brain.exe install-mcp --client claude-code     # Claude Code (~/.claude.json)
dj-brain.exe install-mcp --client claude-desktop  # Claude Desktop / Cowork
dj-brain.exe install-mcp --client codex           # OpenAI Codex CLI (~/.codex/config.toml)
dj-brain.exe install-mcp --client cursor          # Cursor (~/.cursor/mcp.json)
dj-brain.exe install-mcp --client all             # Register in all 5 safely
```

`install-mcp` preserves all existing sibling servers, writes a `.bak` backup once before modifying an existing file, updates atomically, and supports `--dry-run` (preview without writing) and `--db <path>` (pin a specific database).

### Plugins & Universal Agent Skill

- **Claude Code Plugin Marketplace:**
  ```text
  /plugin marketplace add siddhesh-sinha-ug-official1/dj-brain-studio
  /plugin install dj-brain@dj-brain-studio
  ```
- **Antigravity Plugin:** Copy `plugins/dj-brain` (or `agent-integrations\plugins\dj-brain` from the release zip) into your Antigravity plugins folder; includes `plugin.json`, `mcp_config.json`, `assets/logo.png`, and `skills/dj-brain/SKILL.md`. *(The plugin and `.mcp.json` invoke `dj-brain` from `PATH`; `Setup.exe` adds it automatically, and Portable `.zip` users can either add the folder to `PATH` or run `.\dj-brain.exe install-mcp`.)*
- **Universal Agent Skill (Codex, Antigravity, Claude Code, Cursor):** Copy `.agents/skills/dj-brain/` into your project or global `skills/` folder so your agent knows the full folder/`.zip` → DNA → synergy → ±15 ms audition → `MixProject v1` → WAV/XML workflow.

### Handing an Agent a `.zip` of Tracks

Once connected, prompt any supported assistant:

> *"Analyze `C:\path\to\my_tracks.zip` with `dj-brain`, summarize the Sonic DNA, build a 45-minute festival rollercoaster set, audit the top transitions, save a `.djmix.json` with smooth bass swaps, render a stereo WAV, and export a Rekordbox XML with 16 cues."*

You can open the resulting SQLite DB and `.djmix.json` right inside `dj_brain_studio.exe` to play or tweak the mix live. *(Note: `dj-brain.exe mcp` operates on local files, SQLite DBs, and `.djmix.json` projects — it does not remotely press Play inside an already-open GUI window.)*

## CLI Quick Start

```powershell
dj-brain.exe probe
dj-brain.exe scan "D:\Music" --db ".\dj_studio.db"
dj-brain.exe scan "D:\downloads\crate.zip" --db ".\dj_studio.db"
dj-brain.exe dna --db ".\dj_studio.db"
dj-brain.exe architect --db ".\dj_studio.db" --minutes 60 --archetype balanced --out ".\set.djmix.json"
dj-brain.exe render --project ".\set.djmix.json" --library "D:\Music" --out ".\mix.wav"
dj-brain.exe export --format rekordbox-xml --db ".\dj_studio.db" --out ".\rekordbox_export.xml"
dj-brain.exe export --format xlsx --db ".\dj_studio.db" --out ".\DJ_Synergy_Matrix.xlsx"
```

## Supported Formats & Exports

- **Input audio (`symphonia`):** WAV, FLAC, MP3, M4A/AAC, ALAC, OGG Vorbis, AIFF — plus direct `.zip` archive scanning (audio entries only; rejects traversal, symlinks, encrypted entries, and Zip-Bombs).
- **Metadata & quality audit (`lofty`):** Tags (incl. embedded `BPM`/`TBPM`), codec, bitrate, sample rate, bit depth, quality tiers, and duplicate clustering.
- **Exports:** Rekordbox / djay XML (downbeat `Inizio` anchor + 8 or 16 hot cues `A–P`), UTF-8 `.m3u8`, HiBy / portable DAP `.m3u` (configurable prefix), `.csv`, and multi-sheet Excel Synergy Matrix (`.xlsx`, formula-injection neutralized).
- **Legacy DB import:** Read-only importer for legacy `dj_brain.db` (`track_analysis` + `dj_bins`, strictly `WHERE bucket = 'TRACKS'`).

## Building from Source

Requires **Flutter `3.50.1`** (Windows desktop), **Rust stable** (`x86_64-pc-windows-msvc`), **Visual Studio 2022+ C++ Build Tools**, **Python `3.11+`**, and optionally **Inno Setup 6** for `Setup.exe`. **Windows Developer Mode is NOT required.**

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

## License & Contact

DJ Brain Studio is dual-licensed under:

1. **GNU Affero General Public License v3.0** ([`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)), **subject to the User Output Exception in [`LICENSE-EXCEPTIONS.md`](LICENSE-EXCEPTIONS.md)** — your music files, rendered `.wav` mixes, exported XML/M3U/CSV/XLSX playlists, `MixProject` JSON files, and local SQLite databases remain 100% yours and are **not** AGPL-covered; **OR**
2. **A Commercial License** for closed-source bundling or hosted SaaS/MCP deployment without AGPL-3.0 obligations.

Third-party crate and Dart package notices are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

- **Bug reports & feature requests:** [GitHub Issues](https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/issues)
- **Commercial licensing & security:** `siddhesh.sinha.ug.official1@gmail.com` ([`SECURITY.md`](SECURITY.md))
