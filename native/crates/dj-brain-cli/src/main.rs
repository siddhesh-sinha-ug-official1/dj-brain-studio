mod mcp;

use clap::{Parser, Subcommand};
use dj_brain_audio::probe_audio_devices;
use dj_brain_core::{
    DEFAULT_HIBY_PREFIX, MixProject, compute_sonic_dna, generate_set, install_mcp_client,
    load_config, load_taste_ratings, load_tracks, open_studio_db, score_palette_preferences,
    score_transition, validate_mix_project, validate_safe_file_path,
};
use dj_brain_dsp::{audition_merge, render_mix_project, scan_library_folder};
use dj_brain_export::{
    export_csv, export_hiby_m3u, export_m3u8, export_rekordbox_xml, export_synergy_xlsx,
    verify_hiby_m3u,
};
use serde_json::json;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "dj-brain",
    version = env!("CARGO_PKG_VERSION"),
    about = "DJ Brain Studio native CLI & stdio MCP server (zero Python, zero external FFmpeg)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print native engine diagnostics, audio host, and supported codecs
    Probe {
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Scan & deeply analyze a local music folder into a SQLite WAL database
    Scan {
        folder: PathBuf,
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value_t = -9.0)]
        target_lufs: f64,
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// Print library Sonic DNA summary
    Dna {
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Find top compatible next tracks for a given track ID
    Synergy {
        track_id: String,
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value_t = 10)]
        top: usize,
    },
    /// Generate a craft-aware setlist and optional MixProject v1 JSON
    Architect {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value_t = 60.0)]
        minutes: f64,
        #[arg(long, default_value = "balanced")]
        archetype: String,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run a two-stage WSOLA + ±15 ms sub-phase sweep double-drop audit
    Audition {
        #[arg(long)]
        track_a: PathBuf,
        #[arg(long)]
        track_b: PathBuf,
        #[arg(long, default_value_t = 0.0)]
        start_a: f64,
        #[arg(long, default_value_t = 0.0)]
        start_b: f64,
        #[arg(long, default_value_t = 128.0)]
        bpm_a: f64,
        #[arg(long, default_value_t = 128.0)]
        bpm_b: f64,
        #[arg(long, default_value_t = 16)]
        bars: u32,
    },
    /// Render a MixProject v1 JSON to stereo WAV
    Render {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        library: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Export library to Rekordbox XML, M3U8, HiBy M3U, CSV, or Excel (.xlsx)
    Export {
        #[arg(long)]
        format: String,
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = true)]
        performance_16cue: bool,
        #[arg(long, default_value = DEFAULT_HIBY_PREFIX)]
        hiby_prefix: String,
    },
    /// Verify MixProject v1 JSON, SQLite DB, or HiBy M3U playlist
    Verify {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(long)]
        hiby: Option<PathBuf>,
        #[arg(long, default_value = DEFAULT_HIBY_PREFIX)]
        hiby_prefix: String,
    },
    /// Run the zero-dependency stdio MCP JSON-RPC 2.0 server for AI coding/desktop assistants
    Mcp {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value = DEFAULT_HIBY_PREFIX)]
        hiby_prefix: String,
    },
    /// Safely register dj-brain MCP server in Antigravity, Claude, Codex, or Cursor configs
    InstallMcp {
        #[arg(long, default_value = "all")]
        client: String,
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}

fn resolve_db(explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(|| PathBuf::from(load_config(None).db_path))
}

fn print_json<T: serde::Serialize>(val: &T) {
    println!("{}", serde_json::to_string_pretty(val).unwrap_or_else(|_| "{}".into()));
}

fn main() {
    let cli = Cli::parse();
    let code = run(cli);
    std::process::exit(code);
}

fn run(cli: Cli) -> i32 {
    match cli.cmd {
        Command::Probe { db } => {
            let db_p = resolve_db(db);
            let (host, devices) = probe_audio_devices();
            let count = if db_p.is_file() {
                open_studio_db(&db_p)
                    .ok()
                    .and_then(|c| dj_brain_core::count_tracks(&c).ok())
                    .unwrap_or(0)
            } else {
                0
            };
            println!("DJ Brain Studio v{} (Native Rust Core + CLI + MCP)", env!("CARGO_PKG_VERSION"));
            print_json(&json!({
                "version": env!("CARGO_PKG_VERSION"),
                "audio_host": host,
                "output_devices": devices,
                "codecs": ["wav", "flac", "mp3", "m4a/aac", "alac", "ogg", "aiff"],
                "external_ffmpeg_required": false,
                "python_required": false,
                "db_path": db_p.to_string_lossy(),
                "track_count": count,
            }));
            0
        }
        Command::Scan {
            folder,
            db,
            target_lufs,
            force,
        } => {
            let db_p = resolve_db(db);
            match scan_library_folder(&folder, &db_p, target_lufs, force, None, |d, t, e, cur| {
                if t > 0 && (d == t || d % 10 == 0) {
                    eprintln!("[scan] {d}/{t} errors={e} {cur}");
                }
            }) {
                Ok(rep) => {
                    print_json(&rep);
                    if rep.errors == 0 { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    1
                }
            }
        }
        Command::Dna { db } => {
            let db_p = resolve_db(db);
            match open_studio_db(&db_p).and_then(|c| load_tracks(&c, None, None, 100_000)) {
                Ok(tracks) => {
                    print_json(&compute_sonic_dna(&tracks));
                    0
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    1
                }
            }
        }
        Command::Synergy { track_id, db, top } => {
            let db_p = resolve_db(db);
            let tracks = match open_studio_db(&db_p).and_then(|c| load_tracks(&c, None, None, 100_000)) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Error: {e}");
                    return 1;
                }
            };
            let Some(src) = tracks.iter().find(|t| t.track_id == track_id) else {
                eprintln!("Track not found: {track_id}");
                return 1;
            };
            let mut list: Vec<_> = tracks
                .iter()
                .filter(|t| t.track_id != track_id)
                .map(|dst| {
                    let s = score_transition(src, dst);
                    json!({ "track_id": dst.track_id, "title": dst.title, "artist": dst.artist, "score": s })
                })
                .collect();
            list.sort_by(|a, b| {
                b["score"]["total"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .total_cmp(&a["score"]["total"].as_f64().unwrap_or(0.0))
            });
            list.truncate(top);
            print_json(&list);
            0
        }
        Command::Architect {
            db,
            minutes,
            archetype,
            seed,
            out,
        } => {
            let db_p = resolve_db(db);
            let Ok(conn) = open_studio_db(&db_p) else {
                eprintln!("Failed opening database: {}", db_p.display());
                return 1;
            };
            let Ok(tracks) = load_tracks(&conn, None, None, 100_000) else {
                eprintln!("Failed loading tracks");
                return 1;
            };
            let ratings = load_taste_ratings(&conn).unwrap_or_default();
            let palette = if ratings.is_empty() {
                None
            } else {
                Some(score_palette_preferences(&tracks, &ratings))
            };
            let plan = generate_set(&tracks, minutes, &archetype, seed, palette.as_ref());
            if let Some(out_p) = out {
                let data = serde_json::to_vec_pretty(&plan.project).unwrap_or_default();
                if let Err(e) = dj_brain_core::atomic_write_bytes(&out_p, &data) {
                    eprintln!("Write failed: {e}");
                    return 1;
                }
            }
            print_json(&plan);
            0
        }
        Command::Audition {
            track_a,
            track_b,
            start_a,
            start_b,
            bpm_a,
            bpm_b,
            bars,
        } => match audition_merge(&track_a, &track_b, start_a, start_b, bpm_a, bpm_b, bars) {
            Ok(res) => {
                print_json(&res);
                0
            }
            Err(e) => {
                eprintln!("Error: {e}");
                1
            }
        },
        Command::Render {
            project,
            library,
            out,
        } => {
            let raw = match std::fs::read_to_string(&project) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Failed reading project: {e}");
                    return 1;
                }
            };
            let proj: MixProject = match serde_json::from_str(&raw) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("Invalid MixProject JSON: {e}");
                    return 1;
                }
            };
            match render_mix_project(&proj, &library, &out, |pct| eprintln!("[render] {pct:.0}%")) {
                Ok(rep) => {
                    print_json(&rep);
                    0
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    1
                }
            }
        }
        Command::Export {
            format,
            db,
            out,
            performance_16cue,
            hiby_prefix,
        } => {
            let db_p = resolve_db(db);
            if let Err(e) = validate_safe_file_path(&out.to_string_lossy()) {
                eprintln!("Invalid output path: {e}");
                return 1;
            }
            let Ok(tracks) = open_studio_db(&db_p).and_then(|c| load_tracks(&c, None, None, 100_000)) else {
                eprintln!("Failed reading tracks from {}", db_p.display());
                return 1;
            };
            let res = match format.as_str() {
                "rekordbox-xml" | "xml" => export_rekordbox_xml(&tracks, &out, performance_16cue),
                "m3u8" => export_m3u8(&tracks, &out),
                "hiby" | "hiby-m3u" => export_hiby_m3u(&tracks, &out, &hiby_prefix),
                "csv" => export_csv(&tracks, &out),
                "xlsx" => export_synergy_xlsx(&tracks, &out),
                other => {
                    eprintln!("Unsupported format: {other}");
                    return 1;
                }
            };
            match res {
                Ok(stats) => {
                    print_json(&stats);
                    0
                }
                Err(e) => {
                    eprintln!("Export failed: {e}");
                    1
                }
            }
        }
        Command::Verify {
            db,
            project,
            hiby,
            hiby_prefix,
        } => {
            let mut ok = true;
            let mut report = json!({});
            if let Some(db_p) = db {
                match open_studio_db(&db_p).and_then(|c| dj_brain_core::count_tracks(&c)) {
                    Ok(n) => report["db"] = json!({ "ok": true, "track_count": n }),
                    Err(e) => {
                        ok = false;
                        report["db"] = json!({ "ok": false, "error": e.to_string() });
                    }
                }
            }
            if let Some(proj_p) = project {
                let r = std::fs::read_to_string(&proj_p)
                    .map_err(|e| e.to_string())
                    .and_then(|s| serde_json::from_str::<MixProject>(&s).map_err(|e| e.to_string()))
                    .and_then(|p| validate_mix_project(&p).map(|_| p.clips.len()));
                match r {
                    Ok(n) => report["project"] = json!({ "ok": true, "clips": n }),
                    Err(e) => {
                        ok = false;
                        report["project"] = json!({ "ok": false, "error": e });
                    }
                }
            }
            if let Some(hiby_p) = hiby {
                match verify_hiby_m3u(&hiby_p, &hiby_prefix) {
                    Ok(v) => {
                        if !v.ok {
                            ok = false;
                        }
                        report["hiby"] = json!(v);
                    }
                    Err(e) => {
                        ok = false;
                        report["hiby"] = json!({ "ok": false, "error": e.to_string() });
                    }
                }
            }
            print_json(&report);
            if ok { 0 } else { 1 }
        }
        Command::Mcp { db, hiby_prefix } => mcp::run_mcp_stdio(resolve_db(db), hiby_prefix),
        Command::InstallMcp { client, db, dry_run } => {
            let exe = match std::env::current_exe() {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("Failed locating dj-brain executable: {e}");
                    return 1;
                }
            };
            match install_mcp_client(&client, &exe, db.as_deref(), dry_run, None) {
                Ok(reports) => {
                    print_json(&reports);
                    0
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    1
                }
            }
        }
    }
}
