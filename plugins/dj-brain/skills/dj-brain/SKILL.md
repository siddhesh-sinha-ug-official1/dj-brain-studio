---
name: dj-brain
description: >-
  Analyze local music folders or .zip track archives, inspect Sonic DNA and
  Camelot/BPM/sub-bass synergy, audit ±15 ms double-drop transitions, edit
  beatgrids, author or edit MixProject v1 arrangements with FL-style automation
  curves, render mastered WAV mixes, and export Rekordbox/djay XML, M3U8, HiBy,
  CSV, or Excel matrices using the dj-brain MCP server or CLI.
---

# DJ Brain Studio Workflow

Use the **`dj-brain`** MCP server (11 native tools, zero Python, zero external FFmpeg) whenever the user asks to analyze audio, plan a DJ set, test transitions, fix beatgrids, edit a `.djmix.json` arrangement, render a mix WAV, or export DJ playlists.

## Standard Workflow (Folder or `.zip` of Tracks)

1. **Ingest & Analyze (`scan_library`)**
   - Pass either a local folder path or a `.zip` track archive directly as `folder`.
   - ZIP archives are extracted safely (Zip-Slip/symlink/Zip-Bomb protected, audio files only: WAV, FLAC, MP3, M4A/AAC, ALAC, OGG, AIFF) into `<zip_stem>_extracted` before parallel acoustic analysis.
   - Set `force_reanalyze: true` only when refreshing stale beatgrids or re-scanning after manual file replacement.

2. **Understand the Crate (`get_sonic_dna`, `search_tracks`)**
   - Call `get_sonic_dna` first to see track count, BPM range/histogram, Camelot coverage, DJ Bins, LUFS/energy averages, duplicate groups, and upgrade candidates.
   - Call `search_tracks` (with optional `query`, `dj_bin`, `limit`) to retrieve track IDs, precision BPM, `first_beat_sec`, `first_downbeat_sec`, Camelot key, sub-bass root note, 16 hot cues (`A–P`), and 9-class phrase segments.

3. **Find Compatible Transitions (`find_synergy_matches`)**
   - Rank harmonic, octave-folded BPM, sub-bass root, vocal-clearance, and timbrally compatible tracks to mix next after a given `track_id`.

4. **Audit Risky Blends Before Committing (`audition_transition`)**
   - Run a two-stage WSOLA tempo stretch and ±15 ms sub-phase sweep between `track_a` and `track_b` at candidate phrase/cue timestamps.
   - Check `sub_bass_correlation`, `mid_clash_ratio`, `rating_0_100`, and `verdict` (`Locked Double-Drop`, `Usable — Swap Low EQ`, or `Muddy Overlap — Cut Bass`).

5. **Correct Mis-Detected Beatgrids (`edit_track_grid`)**
   - If a track's BPM is half/double or its first beat/downbeat anchor needs shifting, update it persistently in SQLite with `edit_track_grid`.

6. **Build or Edit Arrangements (`architect_set`, `read_mix_project`, `save_mix_project`)**
   - For a fast automated plan, call `architect_set` (`balanced`, `warmup_peak_cooldown`, `festival_rollercoaster`, `hypnotic_tunnel`, or `open_format`) with optional `out_project`.
   - To refine a user's existing `.djmix.json` arrangement (or build custom transitions), inspect it with `read_mix_project`, edit clip ranges / `rate_curve` / `cue_jumps` / `automation` points (`gain_db`, `eq_low_db`, `hpf_hz`, `echo_wet`, with curve `tension` in `-1.0..1.0`), and write back safely with `save_mix_project`.

7. **Render & Export (`render_mix`, `export_library`)**
   - Bounce any validated `MixProject v1` JSON to a loudness-limited stereo `.wav` via `render_mix`.
   - Export to Rekordbox/djay XML (`rekordbox-xml`, writes downbeat `Inizio` + 8 or 16 hot cues), UTF-8 `.m3u8` (`m3u8`), HiBy DAP `.m3u` (`hiby`), `.csv` (`csv`), or multi-sheet Excel Synergy Matrix (`xlsx`).

8. **Desktop Studio Handoff**
   - Tell the user they can open the generated SQLite database and `.djmix.json` directly in **`dj_brain_studio.exe`** to audition transitions live on the 2/4-deck console or drag/trim clips and automation curves in the **Timeline** tab.

## Guardrails

- Never invent BPMs, keys, track IDs, or transition scores — always read them from MCP tool outputs.
- All file arguments reject traversal (`..`), percent-encoded separators, URI schemes, and UNC/device paths.
- If `dj-brain` MCP tools are unavailable in the current session, invoke `dj-brain` directly via shell (`probe`, `scan`, `dna`, `synergy`, `architect`, `audition`, `render`, `export`, `verify`, `install-mcp`).
