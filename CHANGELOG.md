# Changelog

## v1.0.0 — 2026-12-28

Initial cleanroom public release of **DJ Brain Studio** as a self-contained native Rust + Flutter desktop application, CLI, and stdio MCP server:

- **Native Rust Core (`dj-brain-core`):** Camelot wheel harmony, strict nearest-octave BPM folding, sub-bass root compatibility, automatic DJ Bins, Sonic DNA summary, 20-track Taste Palette scoring, 5-archetype Craft Set Architect, `MixProject v1` parity engine (`flatten_clips`), bundled SQLite WAL database, and read-only legacy `dj_brain.db` importer (`WHERE bucket = 'TRACKS'`).
- **Native DSP & Scanner (`dj-brain-dsp`):** Multi-codec decoding via `symphonia` (WAV, FLAC, MP3, M4A/AAC, ALAC, OGG Vorbis, AIFF) with zero external FFmpeg, `lofty` metadata & quality tiering, ITU-R BS.1770-4 gated LUFS & 4× inter-sample peak measurement, 64.000 Hz 16-band MIP 0/1/2 zlib waveforms, 9-class phrases, 16 beat-snapped hot cues (`A–P`), 32-dim timbral vectors, `rayon` parallel incremental scanning, duplicate clustering, WSOLA pitch-preserving time-stretch, ±15 ms double-drop auditor, and offline WAV renderer.
- **Real-Time 4-Deck Audio (`dj-brain-audio`):** Dedicated `cpal` stereo output thread with zero-alloc callback, 3-band RBJ EQ, HPF/LPF, mute/solo, atomic peak/RMS meters, and headless silent-clock fallback.
- **Exporters (`dj-brain-export`):** Rekordbox / djay XML (8 or 16 cues), M3U8, HiBy DAP M3U (+ verifier), CSV, and multi-sheet Excel Synergy Matrix (`.xlsx`) with formula-injection neutralization.
- **Standalone CLI & MCP Server (`dj-brain.exe`):** 10 CLI subcommands (`probe`, `scan`, `dna`, `synergy`, `architect`, `audition`, `render`, `export`, `verify`, `mcp`) and 8 stdio JSON-RPC 2.0 MCP tools compatible with Claude Cowork/Desktop, Claude Code, Codex, Cursor, and Antigravity.
- **Flutter Desktop Studio (`dj_brain_studio.exe`):** Zero-plugin Flutter Windows app (`dart:ffi` to `dj_brain_engine.dll`) — builds cleanly with zero Windows Developer Mode required. Five workspaces: Decks & Timeline, Library & Scanner, Sonic DNA & Synergy, Taste Palette & Set Architect, and Export & MCP Connect.
- **Dual-License:** GNU AGPL-3.0 with Section 7 User Output Exception (`LICENSE-EXCEPTIONS.md`) + Commercial License option.
