# DJ Brain Studio Architecture

DJ Brain Studio ships as a single native Rust engine shared across three surfaces: a zero-plugin Flutter desktop studio (`dj_brain_studio.exe`), a standalone CLI (`dj-brain.exe`), and an 11-tool stdio MCP server (`dj-brain.exe mcp`) with cross-agent Skills and plugins.

## Crate Topology (`native/`)

| Crate | Responsibility | Key dependencies |
| :--- | :--- | :--- |
| `dj-brain-core` | Pure domain models (`MixProject v1` + `flatten_clips`, `AutoPoint.tension`, `first_beat_sec`/`first_downbeat_sec`), Camelot wheel theory, strict nearest-octave BPM folding (`[√0.5, √2.0)`), sub-bass pitch compatibility, DJ Bins, Sonic DNA aggregation, 20-track Taste Palette scoring, 5-archetype Set Architect, strict path confinement (`normalize_rel_path`, `resolve_library_path`, `validate_safe_file_path`), bundled SQLite WAL persistence (schema v2 with idempotent v1→v2 migration & `update_track_grid`), and safe cross-agent MCP config installer (`mcp_install.rs`). | `rusqlite` (`bundled`), `serde`, `serde_json`, `unicode-normalization`, `chrono`, `thiserror` |
| `dj-brain-dsp` | Native audio decoding (`symphonia`), tag/BPM inspection (`lofty`), ITU-R BS.1770-4 gated LUFS & 4× inter-sample peak metering, 64.000 Hz 16-band log-spaced spectral analysis (`rustfft`), MIP 0/1/2 + 3-band RGB zlib waveform encoding (`flate2`), **256 Hz precision beatgrid** (multi-band log-compressed onset flux, comb-filter autocorrelation, unbiased 3-point parabolic interpolation, 64-step phase sweep + 4 ms time-domain transient refinement, 4-beat downbeat detection), Krumhansl-Schmuckler Camelot + sub-bass root estimation, 9-class phrase segmentation, 16 beat-snapped cues (`A–P`), 32-dim timbral vector, safe zero-dep `.zip` audio extractor (`zip_extract.rs`), `rayon` parallel incremental scanner (`force_reanalyze`), WSOLA time-stretcher, ±15 ms double-drop auditor (with playable preview PCM), and offline WAV renderer with tension automation curves (`hound`). | `symphonia`, `lofty`, `rustfft`, `rayon`, `flate2`, `hound`, `sha2`, `walkdir` |
| `dj-brain-audio` | Dedicated background `cpal` stereo output thread driving 4 decks with lock-free atomic state, generation-guarded async track/timeline decoding (`load_deck_async`, `load_timeline_async`), non-blocking `try_lock` buffer swaps with supervisor-thread retirement, **Signalsmith Stretch** real-time pitch-preserving Key Lock & Key Shift (`mixer_dsp.rs`), Master Deck + octave-folded Beat Sync + soft ±0.15% PLL + Quantize, Key Sync, Auto-Loops/Beat Jump/Cue Jump/nudge, LR4 3-band full-kill EQ isolator, bipolar Color FX Filter, lossless LR4 + M/S 4-stem isolator (`VOC`/`MEL`/`BAS`/`DRM`), Crossfader (A/B/THRU + Smooth/Cut/Filter/Echo Out), tempo-synced Master Beat FX (`Off`/`Echo`/`Reverb`/`Flanger`), live playable `MixProject v1` Arrangement Timeline sequencer with curve tension (`timeline_seq.rs`), Double-Drop audition preview voice, and headless silent-clock fallback. | `cpal`, `parking_lot`, `signalsmith-stretch-rust` |
| `dj-brain-export` | Atomic writers for Rekordbox/djay `DJ_PLAYLISTS` XML (RFC-3986 `file://localhost/...` URIs, downbeat `Inizio` anchor, 8 or 16 hot cues), UTF-8 `.m3u8`, HiBy/DAP `.m3u` (+ verifier), `.csv`, and multi-sheet `.xlsx` Synergy Matrix (`rust_xlsxwriter`). Spreadsheet cells starting with `=`, `+`, `-`, `@`, `\t`, `\r`, or `\n` are neutralized with a leading `'`. | `rust_xlsxwriter`, `percent-encoding` |
| `dj-brain-ffi` | `cdylib` (`dj_brain_engine.dll`) exposing **C-ABI v2** (`native/include/dj_brain_abi.h`, `sizeof(Deck) = 356`, `sizeof(Engine) = 2312`, zero implicit padding). Every `extern "C"` entrypoint is wrapped in `std::panic::catch_unwind`. `djbrain_emergency_shutdown` holds `try_lock()` only to avoid Win32 SEH deadlocks. Exposes async deck/timeline loading, Beat/Key Sync, Loops, Beat Jump, Grid Edit, Crossfader, FX, project Open/Save, Audition Preview, and `install_mcp`. | `rfd`, `parking_lot`, `serde_json` |
| `dj-brain-cli` | `clap` CLI binary (`dj-brain.exe`) plus newline-delimited JSON-RPC 2.0 stdio MCP server (`src/mcp.rs`, 11 tools) and `install-mcp` config merger. All diagnostics go strictly to `stderr`; `stdout` emits pure JSON-RPC frames. | `clap`, `serde_json` |

## Cross-Language Contract & `MixProject v1`

- `schemas/mix_project_v1.schema.json` defines the canonical portable timeline project format (with backwards-compatible `AutoPoint.tension` in `-1.0..=1.0`).
- Both Rust (`dj_brain_core::flatten_clips`) and Dart (`lib/domain/models/mix_project.dart` `flattenClips`) integrate `rate_curve` and resolve `cue_jumps` deterministically against `schemas/fixtures/golden_mix_v1.json`.
- `native/include/dj_brain_abi.h`, `native/crates/dj-brain-ffi/src/lib.rs`, and `lib/data/ffi/dj_brain_abi.dart` verify `abiVersion == 2`, `deckSize == 356`, and `snapshotSize == 2312` at load time.

## Cross-Agent Distribution Layout

- `.agents/skills/dj-brain/SKILL.md` — universal Agent Skill (`agentskills.io`).
- `plugins/dj-brain/` — Antigravity plugin (`plugin.json`, `mcp_config.json`, `skills/dj-brain/SKILL.md`, `assets/logo.png`).
- `.claude-plugin/` + `.mcp.json` — Claude Code plugin and self-hosted marketplace manifest.
- `scripts/package_windows_release.ps1` bundles `agent-integrations/` beside the desktop & CLI binaries and verifies `dj-brain.exe probe`, 11-tool MCP `tools/list`, and `install-mcp --dry-run` under stripped `PATH`.

## Zero-Plugin Windows Build & Data Layout

`pubspec.yaml` depends solely on `flutter`, `ffi`, and `path` (pure Dart, empty `windows/flutter/generated_plugins.cmake`), so `flutter build windows --release` works with zero Windows Developer Mode. `windows/CMakeLists.txt` runs `cargo build --locked --release --package dj-brain-ffi --package dj-brain-cli` and copies `dj_brain_engine.dll` and `dj-brain.exe` beside `dj_brain_studio.exe`.

- User config & default SQLite WAL DB (`dj_studio.db`): `%LOCALAPPDATA%\DJBrainStudio\` (Windows), `~/Library/Application Support/DJBrainStudio/` (macOS), or `$XDG_DATA_HOME/dj-brain-studio/` (Linux).
- Crash diagnostics: `%LOCALAPPDATA%\DJBrainStudio\last_crash.log` (Win32 SEH filter records exception code, module basename, and RVA only — zero user paths or audio filenames).
- Single-instance lock: Win32 mutex `Local\DJBrainStudio_SingleInstance_v1`.
