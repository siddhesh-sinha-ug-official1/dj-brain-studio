# DJ Brain Studio Architecture

DJ Brain Studio ships as a single native Rust engine shared across three surfaces: a zero-plugin Flutter desktop studio (`dj_brain_studio.exe`), a standalone CLI (`dj-brain.exe`), and a zero-dependency stdio MCP server (`dj-brain.exe mcp`).

## Crate Topology (`native/`)

| Crate | Responsibility | Key dependencies |
| :--- | :--- | :--- |
| `dj-brain-core` | Pure domain models (`MixProject v1` + `flatten_clips`), Camelot wheel theory, strict nearest-octave BPM folding (`[√0.5, √2.0)`), sub-bass pitch compatibility, DJ Bins, Sonic DNA aggregation, 20-track Taste Palette scoring, 5-archetype Set Architect, strict path confinement (`normalize_rel_path`, `resolve_library_path`), and bundled SQLite WAL persistence (`rusqlite`). | `rusqlite` (`bundled`), `serde`, `unicode-normalization`, `chrono`, `thiserror` |
| `dj-brain-dsp` | Native audio decoding (`symphonia`, `all` formats/codecs), tag/quality inspection (`lofty`), ITU-R BS.1770-4 gated LUFS & 4× inter-sample peak metering, 64.000 Hz 16-band log-spaced spectral analysis (`rustfft`), MIP 0/1/2 + 3-band RGB zlib waveform encoding (`flate2`), flux BPM, Krumhansl-Schmuckler Camelot + sub-bass root estimation, 9-class phrase segmentation, 16 beat-snapped cues (`A–P`), 32-dim timbral vector, `rayon` parallel incremental folder scanner + duplicate grouping, WSOLA time-stretcher, limiter, ±15 ms double-drop auditor, and offline WAV renderer (`hound`). | `symphonia`, `lofty`, `rustfft`, `rayon`, `flate2`, `hound`, `sha2`, `walkdir` |
| `dj-brain-audio` | Dedicated background `cpal` stereo output thread driving 4 independent decks with lock-free atomic playheads/parameters/meters, non-blocking `try_lock` buffer swaps, 3-band RBJ biquad EQ, sweepable HPF/LPF, mute/solo, master `tanh` soft ceiling, and automatic headless silent-clock fallback when no audio output device exists. | `cpal`, `parking_lot` |
| `dj-brain-export` | Atomic writers for Rekordbox/djay `DJ_PLAYLISTS` XML (RFC-3986 `file://localhost/...` URIs, 8 or 16 hot cues), UTF-8 `.m3u8`, HiBy/DAP `.m3u` (+ verifier), `.csv`, and multi-sheet `.xlsx` Synergy Matrix (`rust_xlsxwriter`). Spreadsheet cells starting with `=`, `+`, `-`, `@`, `\t`, or `\r` are neutralized with a leading `'`. | `rust_xlsxwriter`, `percent-encoding` |
| `dj-brain-ffi` | `cdylib` (`dj_brain_engine.dll`) exposing C-ABI v1 (`native/include/dj_brain_abi.h`). Every `extern "C"` call is wrapped in `std::panic::catch_unwind` with thread-local last-error strings. Native file/folder pickers (`rfd`) execute on a detached worker thread so Flutter's STA UI thread never blocks. Library scans and WAV renders run asynchronously, reporting progress through an atomic snapshot struct (`track_count` is cached atomically so 30 Hz UI polling performs zero SQLite I/O). | `rfd`, `parking_lot`, `serde_json` |
| `dj-brain-cli` | `clap` CLI binary (`dj-brain.exe`) plus newline-delimited JSON-RPC 2.0 stdio MCP server (`src/mcp.rs`). All diagnostics go strictly to `stderr`; `stdout` emits pure JSON-RPC frames. | `clap`, `serde_json` |

## Cross-Language Contract & `MixProject v1`

- `schemas/mix_project_v1.schema.json` defines the canonical portable timeline project format.
- Both Rust (`dj_brain_core::flatten_clips`) and Dart (`lib/domain/models/mix_project.dart` `flattenClips`) integrate `rate_curve` with midpoint stepping and resolve `cue_jumps` deterministically against `schemas/fixtures/golden_mix_v1.json`.
- `native/include/dj_brain_abi.h` and `lib/data/ffi/dj_brain_abi.dart` verify `abiVersion == 1`, `snapshotSize`, and `deckSize` immediately upon loading `dj_brain_engine.dll`.

## Zero-Plugin Windows Build Architecture

`pubspec.yaml` depends solely on `flutter`, `ffi`, and `path` (pure Dart). Because zero Flutter native plugins are registered (`windows/flutter/generated_plugins.cmake` stays empty), Flutter never invokes `mklink` or `.plugin_symlinks`, allowing `flutter build windows --release` to succeed on standard Windows accounts without Developer Mode. `windows/CMakeLists.txt` invokes `cargo build --locked --release --package dj-brain-ffi --package dj-brain-cli` and installs `dj_brain_engine.dll` and `dj-brain.exe` directly beside `dj_brain_studio.exe`.

## Data Layout & Persistence

- User configuration: `%LOCALAPPDATA%\DJBrainStudio\config.json` (Windows), `~/Library/Application Support/DJBrainStudio/config.json` (macOS), or `$XDG_DATA_HOME/dj-brain-studio/config.json` (Linux).
- Default SQLite database: `dj_studio.db` in the same app-data directory (`WAL` mode, `foreign_keys=ON`, `busy_timeout=5000`).
- Crash diagnostics: `%LOCALAPPDATA%\DJBrainStudio\last_crash.log` (Win32 SEH filter records exception code, module basename, and RVA only — zero user paths or audio filenames).
- Single-instance lock: Win32 mutex `Local\DJBrainStudio_SingleInstance_v1`.
