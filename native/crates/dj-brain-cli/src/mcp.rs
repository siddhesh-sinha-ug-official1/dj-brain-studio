//! Zero-dependency stdio MCP (Model Context Protocol) JSON-RPC 2.0 server for `dj-brain mcp`.
//! All diagnostics go strictly to stderr; stdout carries newline-delimited JSON-RPC frames only.

use dj_brain_core::{
    MixProject, atomic_write_bytes, compute_sonic_dna, generate_set, load_taste_ratings,
    load_tracks, open_studio_db, score_palette_preferences, score_transition, update_track_grid,
    validate_mix_project, validate_safe_file_path,
};
use dj_brain_dsp::{audition_merge, render_mix_project, scan_library_folder};
use dj_brain_export::{
    export_csv, export_hiby_m3u, export_m3u8, export_rekordbox_xml, export_synergy_xlsx,
};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

fn tool_definitions() -> Value {
    json!([
        {
            "name": "scan_library",
            "description": "Scan and analyze a local music folder or .zip archive natively (WAV, FLAC, MP3, M4A/AAC, ALAC, OGG, AIFF) into a SQLite WAL database.",
            "inputSchema": {
                "type": "object",
                "required": ["folder"],
                "properties": {
                    "folder": { "type": "string", "description": "Absolute path to music library folder or .zip track archive." },
                    "db_path": { "type": "string", "description": "Optional SQLite DB path override." },
                    "target_lufs": { "type": "number", "default": -9.0 },
                    "force_reanalyze": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "search_tracks",
            "description": "Search analyzed tracks by title, artist, Camelot key, genre, or DJ Bin.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "dj_bin": { "type": "string" },
                    "limit": { "type": "integer", "default": 50 },
                    "db_path": { "type": "string" }
                }
            }
        },
        {
            "name": "get_sonic_dna",
            "description": "Compute library Sonic DNA statistics: BPM histogram, Camelot wheel coverage, DJ Bins, LUFS/energy averages, duplicate groups, and upgrade counts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "db_path": { "type": "string" }
                }
            }
        },
        {
            "name": "find_synergy_matches",
            "description": "Rank top harmonic, BPM, sub-bass, vocal-clear, and timbrally compatible tracks to mix into next.",
            "inputSchema": {
                "type": "object",
                "required": ["track_id"],
                "properties": {
                    "track_id": { "type": "string" },
                    "top": { "type": "integer", "default": 10 },
                    "db_path": { "type": "string" }
                }
            }
        },
        {
            "name": "architect_set",
            "description": "Generate a craft-aware multi-deck DJ setlist and MixProject v1 JSON following an energy-wave archetype.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "minutes": { "type": "number", "default": 60 },
                    "archetype": {
                        "type": "string",
                        "enum": ["balanced", "warmup_peak_cooldown", "festival_rollercoaster", "hypnotic_tunnel", "open_format"],
                        "default": "balanced"
                    },
                    "seed": { "type": "integer", "default": 42 },
                    "out_project": { "type": "string" },
                    "db_path": { "type": "string" }
                }
            }
        },
        {
            "name": "audition_transition",
            "description": "Run a two-stage WSOLA tempo stretch and ±15 ms sub-phase sweep double-drop audit between two audio files.",
            "inputSchema": {
                "type": "object",
                "required": ["track_a", "track_b"],
                "properties": {
                    "track_a": { "type": "string" },
                    "track_b": { "type": "string" },
                    "start_a": { "type": "number", "default": 0.0 },
                    "start_b": { "type": "number", "default": 0.0 },
                    "bpm_a": { "type": "number", "default": 128.0 },
                    "bpm_b": { "type": "number", "default": 128.0 },
                    "bars": { "type": "integer", "default": 16 }
                }
            }
        },
        {
            "name": "render_mix",
            "description": "Render a MixProject v1 JSON file offline into a loudness-limited stereo WAV.",
            "inputSchema": {
                "type": "object",
                "required": ["project_path", "library_root", "out_wav"],
                "properties": {
                    "project_path": { "type": "string" },
                    "library_root": { "type": "string" },
                    "out_wav": { "type": "string" }
                }
            }
        },
        {
            "name": "export_library",
            "description": "Export analyzed library to Rekordbox/djay XML, M3U8, HiBy DAP M3U, CSV, or Excel Synergy Matrix (.xlsx).",
            "inputSchema": {
                "type": "object",
                "required": ["format", "out_path"],
                "properties": {
                    "format": {
                        "type": "string",
                        "enum": ["rekordbox-xml", "m3u8", "hiby", "csv", "xlsx"]
                    },
                    "out_path": { "type": "string" },
                    "performance_16cue": { "type": "boolean", "default": true },
                    "hiby_prefix": { "type": "string" },
                    "db_path": { "type": "string" }
                }
            }
        },
        {
            "name": "edit_track_grid",
            "description": "Update a track's BPM, first beat anchor, and first downbeat anchor in the SQLite database.",
            "inputSchema": {
                "type": "object",
                "required": ["track_id", "bpm", "first_beat_sec", "first_downbeat_sec"],
                "properties": {
                    "track_id": { "type": "string" },
                    "bpm": { "type": "number" },
                    "first_beat_sec": { "type": "number" },
                    "first_downbeat_sec": { "type": "number" },
                    "db_path": { "type": "string" }
                }
            }
        },
        {
            "name": "save_mix_project",
            "description": "Validate and atomically save a MixProject v1 JSON file to disk.",
            "inputSchema": {
                "type": "object",
                "required": ["project", "out_path"],
                "properties": {
                    "project": { "type": "object" },
                    "out_path": { "type": "string" }
                }
            }
        },
        {
            "name": "read_mix_project",
            "description": "Read and validate an existing MixProject v1 JSON file from disk so it can be inspected or modified.",
            "inputSchema": {
                "type": "object",
                "required": ["project_path"],
                "properties": {
                    "project_path": { "type": "string" }
                }
            }
        }
    ])
}

fn ensure_ext(path: &Path, allowed: &[&str], label: &str) -> Result<(), String> {
    let ok = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|s| {
            let low = s.to_ascii_lowercase();
            allowed.contains(&low.as_str())
        });
    if ok {
        Ok(())
    } else {
        Err(format!(
            "Invalid {label} extension for {} (expected one of: {})",
            path.display(),
            allowed.join(", ")
        ))
    }
}

fn ensure_existing_db(db_path: &Path) -> Result<(), String> {
    if !db_path.is_file() {
        return Err(format!(
            "Database not found: {} (run scan_library first)",
            db_path.display()
        ));
    }
    Ok(())
}

fn call_tool(name: &str, args: &Value, default_db: &Path, default_hiby: &str) -> Result<Value, String> {
    let db_path = match args.get("db_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        Some(raw) => {
            let p = validate_safe_file_path(raw).map_err(|e| e.to_string())?;
            ensure_ext(&p, &["db", "sqlite", "sqlite3"], "db_path")?;
            p
        }
        None => default_db.to_path_buf(),
    };

    match name {
        "scan_library" => {
            let folder = args
                .get("folder")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: folder")?;
            let safe_folder = validate_safe_file_path(folder).map_err(|e| e.to_string())?;
            let lufs = args.get("target_lufs").and_then(Value::as_f64).unwrap_or(-9.0);
            let force = args.get("force_reanalyze").and_then(Value::as_bool).unwrap_or(false);
            let rep = scan_library_folder(&safe_folder, &db_path, lufs, force, None, |_, _, _, _| {})?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }
        "search_tracks" => {
            let q = args.get("query").and_then(Value::as_str);
            let bin = args.get("dj_bin").and_then(Value::as_str);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50).min(500) as usize;
            ensure_existing_db(&db_path)?;
            let conn = open_studio_db(&db_path).map_err(|e| e.to_string())?;
            let tracks = load_tracks(&conn, q, bin, limit).map_err(|e| e.to_string())?;
            serde_json::to_value(tracks).map_err(|e| e.to_string())
        }
        "get_sonic_dna" => {
            ensure_existing_db(&db_path)?;
            let conn = open_studio_db(&db_path).map_err(|e| e.to_string())?;
            let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
            serde_json::to_value(compute_sonic_dna(&tracks)).map_err(|e| e.to_string())
        }
        "find_synergy_matches" => {
            let tid = args
                .get("track_id")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: track_id")?;
            let top = args.get("top").and_then(Value::as_u64).unwrap_or(10).min(100) as usize;
            ensure_existing_db(&db_path)?;
            let conn = open_studio_db(&db_path).map_err(|e| e.to_string())?;
            let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
            let src = tracks
                .iter()
                .find(|t| t.track_id == tid)
                .ok_or_else(|| format!("Track not found: {tid}"))?;
            let mut list: Vec<_> = tracks
                .iter()
                .filter(|t| t.track_id != tid)
                .map(|dst| {
                    let s = score_transition(src, dst);
                    json!({
                        "track_id": dst.track_id,
                        "title": dst.title,
                        "artist": dst.artist,
                        "bpm": dst.bpm,
                        "camelot_key": dst.camelot_key,
                        "score": s
                    })
                })
                .collect();
            list.sort_by(|a, b| {
                b["score"]["total"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .total_cmp(&a["score"]["total"].as_f64().unwrap_or(0.0))
            });
            list.truncate(top);
            Ok(Value::Array(list))
        }
        "architect_set" => {
            let mins = args.get("minutes").and_then(Value::as_f64).unwrap_or(60.0);
            let arch = args.get("archetype").and_then(Value::as_str).unwrap_or("balanced");
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(42);
            ensure_existing_db(&db_path)?;
            let conn = open_studio_db(&db_path).map_err(|e| e.to_string())?;
            let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
            let ratings = load_taste_ratings(&conn).unwrap_or_default();
            let palette = if ratings.is_empty() {
                None
            } else {
                Some(score_palette_preferences(&tracks, &ratings))
            };
            let plan = generate_set(&tracks, mins, arch, seed, palette.as_ref());
            if let Some(out_p) = args
                .get("out_project")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let safe = validate_safe_file_path(out_p).map_err(|e| e.to_string())?;
                ensure_ext(&safe, &["json"], "out_project")?;
                let data = serde_json::to_vec_pretty(&plan.project).map_err(|e| e.to_string())?;
                dj_brain_core::atomic_write_bytes(&safe, &data).map_err(|e| e.to_string())?;
            }
            serde_json::to_value(plan).map_err(|e| e.to_string())
        }
        "audition_transition" => {
            let ta = args.get("track_a").and_then(Value::as_str).ok_or("Missing track_a")?;
            let tb = args.get("track_b").and_then(Value::as_str).ok_or("Missing track_b")?;
            let pa = validate_safe_file_path(ta).map_err(|e| e.to_string())?;
            let pb = validate_safe_file_path(tb).map_err(|e| e.to_string())?;
            let sa = args.get("start_a").and_then(Value::as_f64).unwrap_or(0.0);
            let sb = args.get("start_b").and_then(Value::as_f64).unwrap_or(0.0);
            let ba = args.get("bpm_a").and_then(Value::as_f64).unwrap_or(128.0);
            let bb = args.get("bpm_b").and_then(Value::as_f64).unwrap_or(128.0);
            let bars = args.get("bars").and_then(Value::as_u64).unwrap_or(16) as u32;
            let res = audition_merge(&pa, &pb, sa, sb, ba, bb, bars).map_err(|e| e.to_string())?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "render_mix" => {
            let proj_raw = args.get("project_path").and_then(Value::as_str).ok_or("Missing project_path")?;
            let lib_raw = args.get("library_root").and_then(Value::as_str).ok_or("Missing library_root")?;
            let out_raw = args.get("out_wav").and_then(Value::as_str).ok_or("Missing out_wav")?;
            let proj_p = validate_safe_file_path(proj_raw).map_err(|e| e.to_string())?;
            let lib_p = validate_safe_file_path(lib_raw).map_err(|e| e.to_string())?;
            let out_p = validate_safe_file_path(out_raw).map_err(|e| e.to_string())?;
            ensure_ext(&proj_p, &["json"], "project_path")?;
            ensure_ext(&out_p, &["wav"], "out_wav")?;
            let proj_str = std::fs::read_to_string(&proj_p).map_err(|e| e.to_string())?;
            let proj: dj_brain_core::MixProject = serde_json::from_str(&proj_str).map_err(|e| e.to_string())?;
            let rep = render_mix_project(&proj, &lib_p, &out_p, |_| {})?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }
        "export_library" => {
            let fmt = args.get("format").and_then(Value::as_str).ok_or("Missing format")?;
            let out_raw = args.get("out_path").and_then(Value::as_str).ok_or("Missing out_path")?;
            let out_p = validate_safe_file_path(out_raw).map_err(|e| e.to_string())?;
            let expected_ext: &[&str] = match fmt {
                "rekordbox-xml" | "xml" => &["xml"],
                "m3u8" => &["m3u8"],
                "hiby" | "hiby-m3u" => &["m3u", "m3u8"],
                "csv" => &["csv"],
                "xlsx" => &["xlsx"],
                _ => return Err(format!("Unsupported export format: {fmt}")),
            };
            ensure_ext(&out_p, expected_ext, "out_path")?;
            let perf_16 = args.get("performance_16cue").and_then(Value::as_bool).unwrap_or(true);
            let hiby = args
                .get("hiby_prefix")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(default_hiby);
            ensure_existing_db(&db_path)?;
            let conn = open_studio_db(&db_path).map_err(|e| e.to_string())?;
            let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
            let stats = match fmt {
                "rekordbox-xml" | "xml" => export_rekordbox_xml(&tracks, &out_p, perf_16),
                "m3u8" => export_m3u8(&tracks, &out_p),
                "hiby" | "hiby-m3u" => export_hiby_m3u(&tracks, &out_p, hiby),
                "csv" => export_csv(&tracks, &out_p),
                "xlsx" => export_synergy_xlsx(&tracks, &out_p),
                _ => return Err(format!("Unsupported export format: {fmt}")),
            }
            .map_err(|e| e.to_string())?;
            serde_json::to_value(stats).map_err(|e| e.to_string())
        }
        "edit_track_grid" => {
            let tid = args
                .get("track_id")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: track_id")?;
            let bpm = args
                .get("bpm")
                .and_then(Value::as_f64)
                .ok_or("Missing required argument: bpm")?;
            let fb = args
                .get("first_beat_sec")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            let fd = args
                .get("first_downbeat_sec")
                .and_then(Value::as_f64)
                .unwrap_or(fb)
                .max(0.0);
            if !bpm.is_finite() || !(40.0..=240.0).contains(&bpm) {
                return Err("bpm must be between 40 and 240".to_string());
            }
            ensure_existing_db(&db_path)?;
            let conn = open_studio_db(&db_path).map_err(|e| e.to_string())?;
            update_track_grid(&conn, tid, bpm, fb, fd).map_err(|e| e.to_string())?;
            Ok(json!({
                "ok": true,
                "track_id": tid,
                "bpm": bpm,
                "first_beat_sec": fb,
                "first_downbeat_sec": fd
            }))
        }
        "save_mix_project" => {
            let out_raw = args
                .get("out_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: out_path")?;
            let safe_out = validate_safe_file_path(out_raw).map_err(|e| e.to_string())?;
            ensure_ext(&safe_out, &["json"], "out_path")?;
            let proj_val = args
                .get("project")
                .ok_or("Missing required argument: project")?;
            let project: MixProject =
                serde_json::from_value(proj_val.clone()).map_err(|e| e.to_string())?;
            validate_mix_project(&project)?;
            let data = serde_json::to_vec_pretty(&project).map_err(|e| e.to_string())?;
            atomic_write_bytes(&safe_out, &data).map_err(|e| e.to_string())?;
            Ok(json!({
                "ok": true,
                "out_path": safe_out.to_string_lossy(),
                "clips": project.clips.len()
            }))
        }
        "read_mix_project" => {
            let raw_path = args
                .get("project_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: project_path")?;
            let safe_in = validate_safe_file_path(raw_path).map_err(|e| e.to_string())?;
            ensure_ext(&safe_in, &["json"], "project_path")?;
            let text = std::fs::read_to_string(&safe_in).map_err(|e| e.to_string())?;
            let project: MixProject = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            validate_mix_project(&project)?;
            serde_json::to_value(project).map_err(|e| e.to_string())
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

pub fn run_mcp_stdio(default_db: PathBuf, default_hiby: String) -> i32 {
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                let _ = writeln!(stdout, "{err_resp}");
                let _ = stdout.flush();
                continue;
            }
        };
        if !req.is_object() {
            let err_resp = json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32600, "message": "Invalid Request: expected JSON object" }
            });
            let _ = writeln!(stdout, "{err_resp}");
            let _ = stdout.flush();
            continue;
        }
        let id = req.get("id").cloned();
        let method_opt = req.get("method").and_then(Value::as_str);
        if let Some(m) = method_opt
            && (id.is_none() || m.starts_with("notifications/"))
        {
            continue;
        }
        let Some(resp_id) = id else {
            let err_resp = json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32600, "message": "Invalid Request: missing method or id" }
            });
            let _ = writeln!(stdout, "{err_resp}");
            let _ = stdout.flush();
            continue;
        };
        let Some(method) = method_opt else {
            let err_resp = json!({
                "jsonrpc": "2.0",
                "id": resp_id,
                "error": { "code": -32600, "message": "Invalid Request: method must be a string" }
            });
            let _ = writeln!(stdout, "{err_resp}");
            let _ = stdout.flush();
            continue;
        };
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": resp_id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "dj-brain-studio",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": resp_id, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": resp_id,
                "result": { "tools": tool_definitions() }
            }),
            "tools/call" => {
                let tname = params.get("name").and_then(Value::as_str).unwrap_or("");
                let targs = params.get("arguments").unwrap_or(&Value::Null);
                match call_tool(tname, targs, &default_db, &default_hiby) {
                    Ok(val) => json!({
                        "jsonrpc": "2.0",
                        "id": resp_id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&val).unwrap_or_default()
                            }],
                            "isError": false
                        }
                    }),
                    Err(err_msg) => json!({
                        "jsonrpc": "2.0",
                        "id": resp_id,
                        "result": {
                            "content": [{ "type": "text", "text": err_msg }],
                            "isError": true
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": resp_id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };
        if writeln!(stdout, "{response}").is_err() || stdout.flush().is_err() {
            break;
        }
    }
    0
}
