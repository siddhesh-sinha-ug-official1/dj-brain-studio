//! C-ABI v2 FFI library (`dj_brain_engine.dll`) powering the Flutter 4-deck studio.
//! Every extern "C" entrypoint is wrapped in `catch_unwind` with thread-local error reporting.

use dj_brain_audio::{AudioEngine, DeckAudioMeta, MAX_DECKS};
use dj_brain_core::{
    MixProject, StudioConfig, atomic_write_bytes, compute_sonic_dna, count_tracks, generate_set,
    import_legacy_dj_brain_db, install_mcp_client, load_config, load_taste_ratings, load_tracks,
    load_waveform_blob, open_studio_db, save_config, save_taste_rating, score_palette_preferences,
    score_transition, select_palette_candidates, update_track_grid, validate_mix_project,
    validate_safe_file_path,
};
use dj_brain_dsp::{
    audition_merge, audition_merge_with_preview, render_mix_project, scan_library_folder,
};
use dj_brain_export::{
    export_csv, export_hiby_m3u, export_m3u8, export_rekordbox_xml, export_synergy_xlsx,
};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

pub const DJBRAIN_ABI_VERSION: u32 = 2;

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_last_error(msg: impl Into<String>) {
    LAST_ERROR.with(|slot| *slot.borrow_mut() = msg.into());
}

fn copy_utf8_buf(dst: &mut [u8], s: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let bytes = s.as_bytes();
    let max_len = dst.len() - 1;
    let mut n = bytes.len().min(max_len);
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    dst[..n].copy_from_slice(&bytes[..n]);
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DjBrainDeckSnapshotC {
    pub loaded: u8,
    pub loading: u8,
    pub playing: u8,
    pub key_lock: u8,
    pub muted: u8,
    pub solo: u8,
    pub sync_enabled: u8,
    pub quantize: u8,
    pub eq_kill_bits: u8,
    pub cf_assign: u8,
    pub loop_enabled: u8,
    pub bar_beat: u8,
    pub playhead_sec: f32,
    pub duration_sec: f32,
    pub bpm: f32,
    pub first_beat_sec: f32,
    pub first_downbeat_sec: f32,
    pub rate: f32,
    pub key_shift_semitones: f32,
    pub gain_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub filter_val: f32,
    pub fx_send: f32,
    pub loop_start_sec: f32,
    pub loop_end_sec: f32,
    pub loop_beats: f32,
    pub beat_phase: f32,
    pub phase_offset_beats: f32,
    pub stem_voc: f32,
    pub stem_mel: f32,
    pub stem_bas: f32,
    pub stem_drm: f32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub track_id_utf8: [u8; 64],
    pub title_utf8: [u8; 96],
    pub artist_utf8: [u8; 64],
    pub camelot_utf8: [u8; 8],
    pub sub_root_utf8: [u8; 8],
}

impl Default for DjBrainDeckSnapshotC {
    fn default() -> Self {
        Self {
            loaded: 0,
            loading: 0,
            playing: 0,
            key_lock: 1,
            muted: 0,
            solo: 0,
            sync_enabled: 0,
            quantize: 1,
            eq_kill_bits: 0,
            cf_assign: 0,
            loop_enabled: 0,
            bar_beat: 1,
            playhead_sec: 0.0,
            duration_sec: 0.0,
            bpm: 0.0,
            first_beat_sec: 0.0,
            first_downbeat_sec: 0.0,
            rate: 1.0,
            key_shift_semitones: 0.0,
            gain_db: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            filter_val: 0.0,
            fx_send: 0.0,
            loop_start_sec: 0.0,
            loop_end_sec: 0.0,
            loop_beats: 16.0,
            beat_phase: 0.0,
            phase_offset_beats: 0.0,
            stem_voc: 1.0,
            stem_mel: 1.0,
            stem_bas: 1.0,
            stem_drm: 1.0,
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            track_id_utf8: [0; 64],
            title_utf8: [0; 96],
            artist_utf8: [0; 64],
            camelot_utf8: [0; 8],
            sub_root_utf8: [0; 8],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DjBrainEngineSnapshotC {
    pub abi_version: u32,
    pub audio_ready: u8,
    pub audio_headless: u8,
    pub scan_running: u8,
    pub render_running: u8,
    pub timeline_loaded: u8,
    pub timeline_playing: u8,
    pub audition_playing: u8,
    pub cf_mode: u8,
    pub master_deck: i8,
    pub fx_mode: u8,
    pub pad0: u8,
    pub pad1: u8,
    pub master_bpm: f32,
    pub master_gain_db: f32,
    pub master_peak_l: f32,
    pub master_peak_r: f32,
    pub crossfader: f32,
    pub fx_beats: f32,
    pub fx_wet: f32,
    pub timeline_pos_sec: f32,
    pub timeline_duration_sec: f32,
    pub track_count: u32,
    pub scan_done: u32,
    pub scan_total: u32,
    pub scan_errors: u32,
    pub render_progress_pct: f32,
    pub db_revision: u32,
    pub audio_sample_rate: u32,
    pub db_path_utf8: [u8; 260],
    pub library_root_utf8: [u8; 260],
    pub scan_current_utf8: [u8; 128],
    pub status_msg_utf8: [u8; 160],
    pub decks: [DjBrainDeckSnapshotC; MAX_DECKS],
}

impl Default for DjBrainEngineSnapshotC {
    fn default() -> Self {
        Self {
            abi_version: DJBRAIN_ABI_VERSION,
            audio_ready: 0,
            audio_headless: 0,
            scan_running: 0,
            render_running: 0,
            timeline_loaded: 0,
            timeline_playing: 0,
            audition_playing: 0,
            cf_mode: 0,
            master_deck: -1,
            fx_mode: 0,
            pad0: 0,
            pad1: 0,
            master_bpm: 124.0,
            master_gain_db: 0.0,
            master_peak_l: 0.0,
            master_peak_r: 0.0,
            crossfader: 0.0,
            fx_beats: 1.0,
            fx_wet: 0.35,
            timeline_pos_sec: 0.0,
            timeline_duration_sec: 0.0,
            track_count: 0,
            scan_done: 0,
            scan_total: 0,
            scan_errors: 0,
            render_progress_pct: 0.0,
            db_revision: 0,
            audio_sample_rate: 44100,
            db_path_utf8: [0; 260],
            library_root_utf8: [0; 260],
            scan_current_utf8: [0; 128],
            status_msg_utf8: [0; 160],
            decks: [DjBrainDeckSnapshotC::default(); MAX_DECKS],
        }
    }
}

struct JobState {
    scan_running: AtomicBool,
    scan_cancel: Mutex<Option<Arc<AtomicBool>>>,
    scan_done: AtomicU32,
    scan_total: AtomicU32,
    scan_errors: AtomicU32,
    scan_current: Mutex<String>,
    render_running: AtomicBool,
    render_progress_bits: AtomicU32,
    track_count: AtomicU32,
    db_revision: AtomicU32,
    status_msg: Mutex<String>,
}

pub struct DjBrainEngine {
    audio: Mutex<AudioEngine>,
    config: Mutex<StudioConfig>,
    jobs: Arc<JobState>,
}

static ACTIVE_ENGINE: OnceLock<Mutex<Option<usize>>> = OnceLock::new();

fn active_slot() -> &'static Mutex<Option<usize>> {
    ACTIVE_ENGINE.get_or_init(|| Mutex::new(None))
}

impl DjBrainEngine {
    fn new() -> Self {
        let cfg = load_config(None);
        let init_count = open_studio_db(&PathBuf::from(&cfg.db_path))
            .ok()
            .and_then(|c| count_tracks(&c).ok())
            .unwrap_or(0) as u32;
        let init_status = if !cfg.library_root.is_empty() {
            format!("Ready — {init_count} tracks indexed")
        } else {
            "Ready — Choose a music folder to analyze".to_string()
        };
        Self {
            audio: Mutex::new(AudioEngine::start()),
            config: Mutex::new(cfg),
            jobs: Arc::new(JobState {
                scan_running: AtomicBool::new(false),
                scan_cancel: Mutex::new(None),
                scan_done: AtomicU32::new(0),
                scan_total: AtomicU32::new(0),
                scan_errors: AtomicU32::new(0),
                scan_current: Mutex::new(String::new()),
                render_running: AtomicBool::new(false),
                render_progress_bits: AtomicU32::new(0.0_f32.to_bits()),
                track_count: AtomicU32::new(init_count),
                db_revision: AtomicU32::new(1),
                status_msg: Mutex::new(init_status),
            }),
        }
    }

    fn refresh_track_count(&self, db_path: &std::path::Path) {
        let count = open_studio_db(db_path)
            .ok()
            .and_then(|c| count_tracks(&c).ok())
            .unwrap_or(0) as u32;
        self.jobs.track_count.store(count, Ordering::Relaxed);
    }

    fn db_path(&self) -> PathBuf {
        PathBuf::from(self.config.lock().db_path.clone())
    }

    fn set_status(&self, msg: impl Into<String>) {
        *self.jobs.status_msg.lock() = msg.into();
    }

    fn snapshot(&self) -> DjBrainEngineSnapshotC {
        let mut s = DjBrainEngineSnapshotC::default();
        let audio = self.audio.lock();
        s.audio_ready = u8::from(audio.is_ready());
        s.audio_headless = u8::from(audio.is_headless());
        s.audio_sample_rate = audio.sample_rate();
        s.master_deck = audio.master_deck();
        s.master_bpm = audio.master_bpm();
        s.master_gain_db = audio.master_gain_db();
        let (mpl, mpr) = audio.master_peaks();
        s.master_peak_l = mpl;
        s.master_peak_r = mpr;
        s.crossfader = audio.crossfader();
        s.cf_mode = audio.cf_mode();
        let (fx_mode, fx_beats, fx_wet) = audio.fx_state();
        s.fx_mode = fx_mode;
        s.fx_beats = fx_beats;
        s.fx_wet = fx_wet;
        let tv = audio.timeline_view();
        s.timeline_loaded = u8::from(tv.loaded);
        s.timeline_playing = u8::from(tv.playing);
        s.audition_playing = u8::from(tv.audition_playing);
        s.timeline_pos_sec = tv.pos_sec;
        s.timeline_duration_sec = tv.duration_sec;

        for (i, dst) in s.decks.iter_mut().enumerate().take(MAX_DECKS) {
            let dv = audio.deck_view(i);
            dst.loaded = u8::from(dv.loaded);
            dst.loading = u8::from(dv.loading);
            dst.playing = u8::from(dv.playing);
            dst.key_lock = u8::from(dv.key_lock);
            dst.muted = u8::from(dv.muted);
            dst.solo = u8::from(dv.solo);
            dst.sync_enabled = u8::from(dv.sync_enabled);
            dst.quantize = u8::from(dv.quantize);
            dst.eq_kill_bits = dv.eq_kill_bits;
            dst.cf_assign = dv.cf_assign;
            dst.loop_enabled = u8::from(dv.loop_enabled);
            dst.bar_beat = dv.bar_beat;
            dst.playhead_sec = dv.playhead_sec;
            dst.duration_sec = dv.duration_sec;
            dst.bpm = dv.bpm;
            dst.first_beat_sec = dv.first_beat_sec;
            dst.first_downbeat_sec = dv.first_downbeat_sec;
            dst.rate = dv.rate;
            dst.key_shift_semitones = dv.key_shift_semitones;
            dst.gain_db = dv.gain_db;
            dst.eq_low_db = dv.eq_low_db;
            dst.eq_mid_db = dv.eq_mid_db;
            dst.eq_high_db = dv.eq_high_db;
            dst.filter_val = dv.filter_val;
            dst.fx_send = dv.fx_send;
            dst.loop_start_sec = dv.loop_start_sec;
            dst.loop_end_sec = dv.loop_end_sec;
            dst.loop_beats = dv.loop_beats;
            dst.beat_phase = dv.beat_phase;
            dst.phase_offset_beats = dv.phase_offset_beats;
            dst.stem_voc = dv.stems[0];
            dst.stem_mel = dv.stems[1];
            dst.stem_bas = dv.stems[2];
            dst.stem_drm = dv.stems[3];
            dst.peak_l = dv.peak_l;
            dst.peak_r = dv.peak_r;
            dst.rms_l = dv.rms_l;
            dst.rms_r = dv.rms_r;
            if let Some(ref m) = dv.meta {
                copy_utf8_buf(&mut dst.track_id_utf8, &m.track_id);
                copy_utf8_buf(&mut dst.title_utf8, &m.title);
                copy_utf8_buf(&mut dst.artist_utf8, &m.artist);
                copy_utf8_buf(&mut dst.camelot_utf8, &m.camelot_key);
                copy_utf8_buf(&mut dst.sub_root_utf8, &m.sub_root_note);
            }
        }
        drop(audio);

        let cfg = self.config.lock().clone();
        s.scan_running = u8::from(self.jobs.scan_running.load(Ordering::Relaxed));
        s.render_running = u8::from(self.jobs.render_running.load(Ordering::Relaxed));
        s.scan_done = self.jobs.scan_done.load(Ordering::Relaxed);
        s.scan_total = self.jobs.scan_total.load(Ordering::Relaxed);
        s.scan_errors = self.jobs.scan_errors.load(Ordering::Relaxed);
        s.render_progress_pct =
            f32::from_bits(self.jobs.render_progress_bits.load(Ordering::Relaxed));
        s.db_revision = self.jobs.db_revision.load(Ordering::Relaxed);
        s.track_count = self.jobs.track_count.load(Ordering::Relaxed);
        copy_utf8_buf(&mut s.db_path_utf8, &cfg.db_path);
        copy_utf8_buf(&mut s.library_root_utf8, &cfg.library_root);
        copy_utf8_buf(&mut s.scan_current_utf8, &self.jobs.scan_current.lock());
        copy_utf8_buf(&mut s.status_msg_utf8, &self.jobs.status_msg.lock());
        s
    }

    fn handle_cmd(&self, req: &Value) -> Result<Value, String> {
        let cmd = req
            .get("cmd")
            .and_then(Value::as_str)
            .ok_or_else(|| "Missing 'cmd' string".to_string())?;
        match cmd {
            "get_config" => {
                let cfg = self.config.lock().clone();
                Ok(json!({ "ok": true, "config": cfg }))
            }
            "set_config" => {
                let mut cfg = self.config.lock();
                if let Some(v) = req.get("library_root").and_then(Value::as_str) {
                    if !v.trim().is_empty() {
                        validate_safe_file_path(v).map_err(|e| e.to_string())?;
                    }
                    cfg.library_root = v.to_string();
                }
                if let Some(v) = req.get("db_path").and_then(Value::as_str)
                    && !v.trim().is_empty()
                {
                    validate_safe_file_path(v).map_err(|e| e.to_string())?;
                    cfg.db_path = v.to_string();
                }
                if let Some(v) = req.get("hiby_prefix").and_then(Value::as_str) {
                    cfg.hiby_prefix = v.to_string();
                }
                if let Some(v) = req.get("target_lufs").and_then(Value::as_f64) {
                    cfg.target_lufs = v.clamp(-24.0, -4.0);
                }
                let _ = save_config(&cfg, None);
                let db_p = PathBuf::from(&cfg.db_path);
                drop(cfg);
                self.refresh_track_count(&db_p);
                self.jobs.db_revision.fetch_add(1, Ordering::Relaxed);
                Ok(json!({ "ok": true, "config": self.config.lock().clone() }))
            }
            "pick_folder" => {
                let title = req
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Select Music Library Folder")
                    .to_string();
                let picked = std::thread::spawn(move || rfd::FileDialog::new().set_title(title).pick_folder())
                    .join()
                    .map_err(|_| "Dialog thread failed".to_string())?;
                Ok(json!({
                    "ok": true,
                    "path": picked.map(|p| p.to_string_lossy().into_owned())
                }))
            }
            "pick_save_file" => {
                let title = req
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Save File")
                    .to_string();
                let default_name = req
                    .get("default_name")
                    .and_then(Value::as_str)
                    .unwrap_or("export.xml")
                    .to_string();
                let picked = std::thread::spawn(move || {
                    rfd::FileDialog::new()
                        .set_title(title)
                        .set_file_name(default_name)
                        .save_file()
                })
                .join()
                .map_err(|_| "Dialog thread failed".to_string())?;
                Ok(json!({
                    "ok": true,
                    "path": picked.map(|p| p.to_string_lossy().into_owned())
                }))
            }
            "pick_open_file" => {
                let title = req
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Open File")
                    .to_string();
                let picked = std::thread::spawn(move || rfd::FileDialog::new().set_title(title).pick_file())
                    .join()
                    .map_err(|_| "Dialog thread failed".to_string())?;
                Ok(json!({
                    "ok": true,
                    "path": picked.map(|p| p.to_string_lossy().into_owned())
                }))
            }
            "scan_folder" => {
                if self.jobs.scan_running.load(Ordering::Relaxed) {
                    return Err("Scan already running".to_string());
                }
                let folder = req
                    .get("folder")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| self.config.lock().library_root.clone());
                if folder.trim().is_empty() {
                    return Err("No library folder specified".to_string());
                }
                let force_reanalyze = req
                    .get("force_reanalyze")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let safe_folder = validate_safe_file_path(&folder).map_err(|e| e.to_string())?;
                let db_path = match req.get("db_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    Some(raw) => validate_safe_file_path(raw).map_err(|e| e.to_string())?,
                    None => self.db_path(),
                };
                let folder = safe_folder.to_string_lossy().into_owned();
                let target_lufs = self.config.lock().target_lufs;
                {
                    let mut cfg = self.config.lock();
                    cfg.library_root = folder.clone();
                    cfg.db_path = db_path.to_string_lossy().into_owned();
                    let _ = save_config(&cfg, None);
                }

                let cancel = Arc::new(AtomicBool::new(false));
                *self.jobs.scan_cancel.lock() = Some(Arc::clone(&cancel));
                self.jobs.scan_running.store(true, Ordering::Release);
                self.jobs.scan_done.store(0, Ordering::Relaxed);
                self.jobs.scan_total.store(0, Ordering::Relaxed);
                self.jobs.scan_errors.store(0, Ordering::Relaxed);
                *self.jobs.status_msg.lock() = if force_reanalyze {
                    format!("Re-analyzing precision beatgrids in {folder}...")
                } else {
                    format!("Scanning {folder}...")
                };

                let jobs = Arc::clone(&self.jobs);
                std::thread::Builder::new()
                    .name("djbrain-scan".to_string())
                    .spawn(move || {
                        let res = scan_library_folder(
                            &PathBuf::from(&folder),
                            &db_path,
                            target_lufs,
                            force_reanalyze,
                            Some(cancel),
                            |done, total, errs, cur| {
                                jobs.scan_done.store(done, Ordering::Relaxed);
                                jobs.scan_total.store(total, Ordering::Relaxed);
                                jobs.scan_errors.store(errs, Ordering::Relaxed);
                                *jobs.scan_current.lock() = cur.to_string();
                            },
                        );
                        match res {
                            Ok(rep) => {
                                *jobs.status_msg.lock() = format!(
                                    "Scan complete: {} tracks ({} analyzed, {} cached, {} errors)",
                                    rep.total_found, rep.processed, rep.skipped_cached, rep.errors
                                );
                            }
                            Err(e) => {
                                *jobs.status_msg.lock() = format!("Scan error: {e}");
                            }
                        }
                        if let Ok(c) = open_studio_db(&db_path)
                            && let Ok(n) = count_tracks(&c)
                        {
                            jobs.track_count.store(n as u32, Ordering::Relaxed);
                        }
                        jobs.db_revision.fetch_add(1, Ordering::Relaxed);
                        jobs.scan_running.store(false, Ordering::Release);
                    })
                    .map_err(|e| e.to_string())?;
                Ok(json!({ "ok": true, "started": true }))
            }
            "cancel_scan" => {
                if let Some(c) = self.jobs.scan_cancel.lock().as_ref() {
                    c.store(true, Ordering::Relaxed);
                }
                Ok(json!({ "ok": true }))
            }
            "import_legacy_db" => {
                let src = req
                    .get("legacy_db_path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing legacy_db_path".to_string())?;
                let safe_src = validate_safe_file_path(src).map_err(|e| e.to_string())?;
                let db_p = self.db_path();
                let conn = open_studio_db(&db_p).map_err(|e| e.to_string())?;
                let n = import_legacy_dj_brain_db(&safe_src, &conn).map_err(|e| e.to_string())?;
                if let Ok(total) = count_tracks(&conn) {
                    self.jobs.track_count.store(total as u32, Ordering::Relaxed);
                }
                self.jobs.db_revision.fetch_add(1, Ordering::Relaxed);
                self.set_status(format!("Imported {n} legacy TRACKS rows (read-only)"));
                Ok(json!({ "ok": true, "imported": n }))
            }
            "list_tracks" => {
                let query = req.get("query").and_then(Value::as_str);
                let dj_bin = req.get("dj_bin").and_then(Value::as_str);
                let limit = req.get("limit").and_then(Value::as_u64).unwrap_or(500) as usize;
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, query, dj_bin, limit).map_err(|e| e.to_string())?;
                Ok(json!({ "ok": true, "tracks": tracks }))
            }
            "get_sonic_dna" => {
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let dna = compute_sonic_dna(&tracks);
                Ok(json!({ "ok": true, "dna": dna }))
            }
            "find_synergy" => {
                let tid = req
                    .get("track_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing track_id".to_string())?;
                let top = req.get("top").and_then(Value::as_u64).unwrap_or(12) as usize;
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let src = tracks
                    .iter()
                    .find(|t| t.track_id == tid)
                    .ok_or_else(|| format!("Track not found: {tid}"))?;
                let mut matches: Vec<_> = tracks
                    .iter()
                    .filter(|t| t.track_id != tid)
                    .map(|dst| {
                        let s = score_transition(src, dst);
                        json!({ "track": dst, "score": s })
                    })
                    .collect();
                matches.sort_by(|a, b| {
                    let sa = a["score"]["total"].as_f64().unwrap_or(0.0);
                    let sb = b["score"]["total"].as_f64().unwrap_or(0.0);
                    sb.total_cmp(&sa)
                });
                matches.truncate(top);
                Ok(json!({ "ok": true, "matches": matches }))
            }
            "get_palette_candidates" => {
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let cands = select_palette_candidates(&tracks, 20);
                let ratings = load_taste_ratings(&conn).unwrap_or_default();
                Ok(json!({ "ok": true, "candidates": cands, "ratings": ratings }))
            }
            "save_taste_rating" => {
                let tid = req
                    .get("track_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing track_id".to_string())?;
                let rating = req.get("rating").and_then(Value::as_f64).unwrap_or(3.0);
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                save_taste_rating(&conn, tid, rating).map_err(|e| e.to_string())?;
                Ok(json!({ "ok": true }))
            }
            "architect_set" => {
                let minutes = req.get("minutes").and_then(Value::as_f64).unwrap_or(60.0);
                let archetype = req
                    .get("archetype")
                    .and_then(Value::as_str)
                    .unwrap_or("balanced");
                let seed = req.get("seed").and_then(Value::as_u64).unwrap_or(42);
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let ratings = load_taste_ratings(&conn).unwrap_or_default();
                let palette = if ratings.is_empty() {
                    None
                } else {
                    Some(score_palette_preferences(&tracks, &ratings))
                };
                let plan = generate_set(&tracks, minutes, archetype, seed, palette.as_ref());
                Ok(json!({ "ok": true, "plan": plan }))
            }
            "load_deck" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let tid = req
                    .get("track_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing track_id".to_string())?;
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let tr = tracks
                    .iter()
                    .find(|t| t.track_id == tid)
                    .ok_or_else(|| format!("Track not found: {tid}"))?;
                let meta = DeckAudioMeta {
                    track_id: tr.track_id.clone(),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    camelot_key: tr.camelot_key.clone(),
                    sub_root_note: tr.sub_root_note.clone(),
                    duration_sec: tr.duration_sec as f32,
                    bpm: tr.bpm as f32,
                    first_beat_sec: tr.first_beat_sec,
                    first_downbeat_sec: tr.first_downbeat_sec,
                };
                self.audio
                    .lock()
                    .load_deck_async(deck, PathBuf::from(&tr.abs_path), meta)?;
                self.set_status(format!("Loading \"{}\" on Deck {}...", tr.title, deck + 1));
                Ok(json!({ "ok": true, "loading": true }))
            }
            "unload_deck" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                self.audio.lock().unload_deck(deck);
                Ok(json!({ "ok": true }))
            }
            "deck_play" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let playing = req.get("playing").and_then(Value::as_bool).unwrap_or(true);
                self.audio.lock().set_playing(deck, playing);
                Ok(json!({ "ok": true }))
            }
            "deck_seek" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let sec = req.get("sec").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                self.audio.lock().seek(deck, sec);
                Ok(json!({ "ok": true }))
            }
            "deck_cue_jump" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let sec = req.get("sec").and_then(Value::as_f64).unwrap_or(0.0);
                self.audio.lock().cue_jump(deck, sec);
                Ok(json!({ "ok": true }))
            }
            "deck_param" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let param = req
                    .get("param")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing param".to_string())?;
                let val = req.get("value").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                self.audio.lock().set_param(deck, param, val);
                Ok(json!({ "ok": true }))
            }
            "set_master_deck" => {
                let deck = req.get("deck").and_then(Value::as_i64).unwrap_or(-1) as i8;
                self.audio.lock().set_master_deck(deck);
                Ok(json!({ "ok": true }))
            }
            "deck_sync" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let enabled = req.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                self.audio.lock().sync_deck(deck, enabled);
                Ok(json!({ "ok": true }))
            }
            "deck_key_sync" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let shift = self.audio.lock().key_sync_deck(deck);
                Ok(json!({ "ok": true, "shift_semitones": shift }))
            }
            "deck_loop" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let action = req.get("action").and_then(Value::as_str).unwrap_or("set");
                let beats = req.get("beats").and_then(Value::as_f64).unwrap_or(16.0) as f32;
                let audio = self.audio.lock();
                match action {
                    "set" => audio.set_loop(deck, beats),
                    "halve" => audio.scale_loop(deck, 0.5),
                    "double" => audio.scale_loop(deck, 2.0),
                    "exit" => audio.exit_loop(deck),
                    other => return Err(format!("Unknown loop action: {other}")),
                }
                Ok(json!({ "ok": true }))
            }
            "deck_beat_jump" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let beats = req.get("beats").and_then(Value::as_f64).unwrap_or(4.0) as f32;
                self.audio.lock().beat_jump(deck, beats);
                Ok(json!({ "ok": true }))
            }
            "deck_nudge" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let delta = req.get("delta_rate").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                self.audio.lock().set_nudge(deck, delta);
                Ok(json!({ "ok": true }))
            }
            "deck_grid_edit" => {
                let deck = req.get("deck").and_then(Value::as_u64).unwrap_or(0) as usize;
                let bpm = req.get("bpm").and_then(Value::as_f64).unwrap_or(120.0).clamp(40.0, 240.0);
                let fb = req.get("first_beat_sec").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
                let fd = req.get("first_downbeat_sec").and_then(Value::as_f64).unwrap_or(fb).max(0.0);
                self.audio.lock().edit_grid(deck, bpm as f32, fb, fd);
                if let Some(tid) = req.get("track_id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                    let _ = update_track_grid(&conn, tid, bpm, fb, fd);
                    self.jobs.db_revision.fetch_add(1, Ordering::Relaxed);
                }
                Ok(json!({ "ok": true, "bpm": bpm, "first_beat_sec": fb, "first_downbeat_sec": fd }))
            }
            "mixer_crossfader" => {
                let pos = req.get("pos").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let mode = req.get("mode").and_then(Value::as_u64).map(|m| m.min(3) as u8);
                self.audio.lock().set_crossfader(pos, mode);
                Ok(json!({ "ok": true }))
            }
            "mixer_fx" => {
                let mode = req.get("mode").and_then(Value::as_u64).unwrap_or(0).min(3) as u8;
                let beats = req.get("beats").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let wet = req.get("wet").and_then(Value::as_f64).unwrap_or(0.35) as f32;
                self.audio.lock().set_fx(mode, beats, wet);
                Ok(json!({ "ok": true }))
            }
            "master_bpm" => {
                let bpm = req.get("bpm").and_then(Value::as_f64).unwrap_or(124.0) as f32;
                self.audio.lock().set_master_bpm(bpm);
                Ok(json!({ "ok": true }))
            }
            "master_gain" => {
                let db = req.get("gain_db").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                self.audio.lock().set_master_gain_db(db);
                Ok(json!({ "ok": true }))
            }
            "stop_all" => {
                self.audio.lock().stop_all();
                Ok(json!({ "ok": true }))
            }
            "timeline_load" | "timeline_update_project" => {
                let proj_val = req.get("project").ok_or_else(|| "Missing project".to_string())?;
                let project: MixProject =
                    serde_json::from_value(proj_val.clone()).map_err(|e| e.to_string())?;
                let lib_root = PathBuf::from(self.config.lock().library_root.clone());
                self.audio.lock().load_timeline_async(project, lib_root)?;
                self.set_status("Loading arrangement timeline into audio engine...");
                Ok(json!({ "ok": true, "loading": true }))
            }
            "timeline_play" => {
                let playing = req.get("playing").and_then(Value::as_bool).unwrap_or(true);
                self.audio.lock().timeline_set_playing(playing);
                Ok(json!({ "ok": true }))
            }
            "timeline_seek" => {
                let sec = req.get("sec").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                self.audio.lock().timeline_seek(sec);
                Ok(json!({ "ok": true }))
            }
            "save_project_file" => {
                let raw_path = req.get("path").and_then(Value::as_str).ok_or("Missing path")?;
                let safe = validate_safe_file_path(raw_path).map_err(|e| e.to_string())?;
                let proj_val = req.get("project").ok_or("Missing project")?;
                let project: MixProject =
                    serde_json::from_value(proj_val.clone()).map_err(|e| e.to_string())?;
                validate_mix_project(&project)?;
                let data = serde_json::to_vec_pretty(&project).map_err(|e| e.to_string())?;
                atomic_write_bytes(&safe, &data).map_err(|e| e.to_string())?;
                self.set_status(format!("Saved project -> {}", safe.display()));
                Ok(json!({ "ok": true, "path": safe.to_string_lossy() }))
            }
            "open_project_file" => {
                let raw_path = req.get("path").and_then(Value::as_str).ok_or("Missing path")?;
                let safe = validate_safe_file_path(raw_path).map_err(|e| e.to_string())?;
                let text = std::fs::read_to_string(&safe).map_err(|e| e.to_string())?;
                let project: MixProject = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                validate_mix_project(&project)?;
                self.set_status(format!("Opened project \"{}\"", project.title));
                Ok(json!({ "ok": true, "project": project }))
            }
            "audition_tracks" => {
                let track_a = req.get("track_a").and_then(Value::as_str).ok_or("Missing track_a")?;
                let track_b = req.get("track_b").and_then(Value::as_str).ok_or("Missing track_b")?;
                let start_a = req.get("start_a").and_then(Value::as_f64).unwrap_or(0.0);
                let start_b = req.get("start_b").and_then(Value::as_f64).unwrap_or(0.0);
                let bars = req.get("bars").and_then(Value::as_u64).unwrap_or(8) as u32;
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let ta = tracks.iter().find(|t| t.track_id == track_a).ok_or("track_a not found")?;
                let tb = tracks.iter().find(|t| t.track_id == track_b).ok_or("track_b not found")?;
                let res = audition_merge(
                    &PathBuf::from(&ta.abs_path),
                    &PathBuf::from(&tb.abs_path),
                    start_a,
                    start_b,
                    ta.bpm,
                    tb.bpm,
                    bars,
                )
                .map_err(|e| e.to_string())?;
                Ok(json!({ "ok": true, "audition": res }))
            }
            "play_audition_preview" => {
                let track_a = req.get("track_a").and_then(Value::as_str).ok_or("Missing track_a")?;
                let track_b = req.get("track_b").and_then(Value::as_str).ok_or("Missing track_b")?;
                let start_a = req.get("start_a").and_then(Value::as_f64).unwrap_or(0.0);
                let start_b = req.get("start_b").and_then(Value::as_f64).unwrap_or(0.0);
                let bars = req.get("bars").and_then(Value::as_u64).unwrap_or(8) as u32;
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let ta = tracks.iter().find(|t| t.track_id == track_a).ok_or("track_a not found")?;
                let tb = tracks.iter().find(|t| t.track_id == track_b).ok_or("track_b not found")?;
                let out_sr = self.audio.lock().sample_rate();
                let (res, pcm) = audition_merge_with_preview(
                    &PathBuf::from(&ta.abs_path),
                    &PathBuf::from(&tb.abs_path),
                    start_a,
                    start_b,
                    ta.bpm,
                    tb.bpm,
                    bars,
                    out_sr,
                )
                .map_err(|e| e.to_string())?;
                self.audio.lock().play_audition_pcm(pcm);
                self.set_status(format!("Auditioning double-drop: {}", res.verdict));
                Ok(json!({ "ok": true, "audition": res }))
            }
            "stop_audition_preview" => {
                self.audio.lock().stop_audition();
                Ok(json!({ "ok": true }))
            }
            "install_mcp" => {
                let client = req
                    .get("client")
                    .and_then(Value::as_str)
                    .unwrap_or("antigravity");
                let dry_run = req
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let use_db = req.get("use_db").and_then(Value::as_bool).unwrap_or(false);
                let exe_name = if cfg!(target_os = "windows") {
                    "dj-brain.exe"
                } else {
                    "dj-brain"
                };
                let beside = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join(exe_name)));
                let fallback = PathBuf::from("native/target/release").join(exe_name);
                let raw_cli = beside
                    .filter(|p| p.is_file())
                    .or_else(|| fallback.is_file().then_some(fallback))
                    .ok_or_else(|| {
                        format!("{exe_name} not found beside studio executable")
                    })?;
                let cli_exe = dj_brain_core::strip_win_verbatim_drive(
                    raw_cli.canonicalize().map_err(|e| e.to_string())?,
                );
                let db_opt = if use_db { Some(self.db_path()) } else { None };
                let reports =
                    install_mcp_client(client, &cli_exe, db_opt.as_deref(), dry_run, None)?;
                if !dry_run {
                    self.set_status(format!("Connected dj-brain MCP to {client}"));
                }
                Ok(json!({ "ok": true, "reports": reports }))
            }
            "export_library" => {
                let fmt = req.get("format").and_then(Value::as_str).ok_or("Missing format")?;
                let out_raw = req.get("out_path").and_then(Value::as_str).ok_or("Missing out_path")?;
                let out_path = validate_safe_file_path(out_raw).map_err(|e| e.to_string())?;
                let perf_16 = req
                    .get("performance_16cue")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let hiby_prefix = req
                    .get("hiby_prefix")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| self.config.lock().hiby_prefix.clone());
                let conn = open_studio_db(&self.db_path()).map_err(|e| e.to_string())?;
                let tracks = load_tracks(&conn, None, None, 100_000).map_err(|e| e.to_string())?;
                let stats = match fmt {
                    "rekordbox-xml" | "xml" => export_rekordbox_xml(&tracks, &out_path, perf_16),
                    "m3u8" => export_m3u8(&tracks, &out_path),
                    "hiby" | "hiby-m3u" => export_hiby_m3u(&tracks, &out_path, &hiby_prefix),
                    "csv" => export_csv(&tracks, &out_path),
                    "xlsx" => export_synergy_xlsx(&tracks, &out_path),
                    _ => return Err(format!("Unsupported export format: {fmt}")),
                }
                .map_err(|e| e.to_string())?;
                self.set_status(format!("Exported {} ({} tracks)", stats.format, stats.track_count));
                Ok(json!({ "ok": true, "stats": stats }))
            }
            "render_mix" => {
                if self.jobs.render_running.load(Ordering::Relaxed) {
                    return Err("Render already in progress".to_string());
                }
                let out_raw = req.get("out_path").and_then(Value::as_str).ok_or("Missing out_path")?;
                let out_path = validate_safe_file_path(out_raw).map_err(|e| e.to_string())?;
                let proj_val = req.get("project").ok_or("Missing project")?;
                let project: MixProject =
                    serde_json::from_value(proj_val.clone()).map_err(|e| e.to_string())?;
                let lib_root = PathBuf::from(self.config.lock().library_root.clone());
                self.jobs.render_running.store(true, Ordering::Release);
                self.jobs.render_progress_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                let jobs = Arc::clone(&self.jobs);
                std::thread::Builder::new()
                    .name("djbrain-render".to_string())
                    .spawn(move || {
                        let res = render_mix_project(&project, &lib_root, &out_path, |pct| {
                            jobs.render_progress_bits.store(pct.to_bits(), Ordering::Relaxed);
                        });
                        match res {
                            Ok(rep) => {
                                *jobs.status_msg.lock() =
                                    format!("Rendered mix ({:.1}s) -> {}", rep.duration_sec, rep.out_path);
                            }
                            Err(e) => {
                                *jobs.status_msg.lock() = format!("Render failed: {e}");
                            }
                        }
                        jobs.render_running.store(false, Ordering::Release);
                    })
                    .map_err(|e| e.to_string())?;
                Ok(json!({ "ok": true, "started": true }))
            }
            _ => Err(format!("Unknown command: {cmd}")),
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn djbrain_abi_version() -> u32 {
    DJBRAIN_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn djbrain_snapshot_size() -> u32 {
    std::mem::size_of::<DjBrainEngineSnapshotC>() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn djbrain_deck_size() -> u32 {
    std::mem::size_of::<DjBrainDeckSnapshotC>() as u32
}

/// # Safety
/// Caller must provide a valid writable buffer of at least `out_cap` bytes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn djbrain_last_error(out_buf: *mut u8, out_cap: u32) -> u32 {
    std::panic::catch_unwind(|| {
        let msg = LAST_ERROR.with(|slot| slot.borrow().clone());
        let bytes = msg.as_bytes();
        let len = bytes.len();
        if !out_buf.is_null() && out_cap > 0 {
            let mut copy_n = len.min(out_cap as usize - 1);
            while copy_n > 0 && !msg.is_char_boundary(copy_n) {
                copy_n -= 1;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, copy_n);
                *out_buf.add(copy_n) = 0;
            }
        }
        len as u32
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn djbrain_engine_create() -> *mut c_void {
    let res = std::panic::catch_unwind(|| {
        let engine = Box::new(DjBrainEngine::new());
        let raw = Box::into_raw(engine);
        *active_slot().lock() = Some(raw as usize);
        raw as *mut c_void
    });
    match res {
        Ok(ptr) => ptr,
        Err(_) => {
            set_last_error("panic during djbrain_engine_create");
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `handle` must come from `djbrain_engine_create` and must not be freed twice.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn djbrain_engine_destroy(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return 0;
    }
    let res = std::panic::catch_unwind(|| {
        {
            let mut slot = active_slot().lock();
            if *slot == Some(handle as usize) {
                *slot = None;
            }
        }
        let mut engine = unsafe { Box::from_raw(handle as *mut DjBrainEngine) };
        if let Some(c) = engine.jobs.scan_cancel.lock().as_ref() {
            c.store(true, Ordering::Relaxed);
        }
        engine.audio.get_mut().shutdown();
        0
    });
    res.unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn djbrain_emergency_shutdown() -> i32 {
    let res = std::panic::catch_unwind(|| {
        if let Some(slot_guard) = active_slot().try_lock()
            && let Some(addr) = *slot_guard
            && addr != 0
        {
            let eng = unsafe { &*(addr as *const DjBrainEngine) };
            if let Some(cancel_guard) = eng.jobs.scan_cancel.try_lock()
                && let Some(c) = cancel_guard.as_ref()
            {
                c.store(true, Ordering::Relaxed);
            }
            if let Some(audio_guard) = eng.audio.try_lock() {
                audio_guard.stop_all();
            }
        }
        0
    });
    res.unwrap_or(-1)
}

/// # Safety
/// `handle` and `out_snap` must be valid pointers, with `snap_size == sizeof(DjBrainEngineSnapshotC)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn djbrain_poll_snapshot(
    handle: *mut c_void,
    out_snap: *mut DjBrainEngineSnapshotC,
    snap_size: u32,
) -> i32 {
    if handle.is_null() || out_snap.is_null() {
        set_last_error("null pointer in djbrain_poll_snapshot");
        return -1;
    }
    if snap_size as usize != std::mem::size_of::<DjBrainEngineSnapshotC>() {
        set_last_error("snapshot struct size mismatch");
        return -2;
    }
    let res = std::panic::catch_unwind(|| {
        let eng = unsafe { &*(handle as *const DjBrainEngine) };
        let snap = eng.snapshot();
        unsafe { *out_snap = snap };
        0
    });
    res.unwrap_or(-3)
}

/// # Safety
/// All non-null pointers must remain valid for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn djbrain_invoke_json(
    handle: *mut c_void,
    req_utf8: *const u8,
    req_len: u32,
    resp_buf: *mut u8,
    resp_cap: u32,
    out_resp_len: *mut u32,
) -> i32 {
    if handle.is_null() || req_utf8.is_null() || out_resp_len.is_null() {
        set_last_error("null pointer in djbrain_invoke_json");
        return -1;
    }
    let res = std::panic::catch_unwind(|| {
        let eng = unsafe { &*(handle as *const DjBrainEngine) };
        let slice = unsafe { std::slice::from_raw_parts(req_utf8, req_len as usize) };
        let parsed: Result<Value, _> = serde_json::from_slice(slice);
        let payload = match parsed {
            Ok(v) => match eng.handle_cmd(&v) {
                Ok(ans) => ans,
                Err(e) => {
                    set_last_error(&e);
                    json!({ "ok": false, "error": e })
                }
            },
            Err(e) => {
                set_last_error(e.to_string());
                json!({ "ok": false, "error": format!("Invalid JSON: {e}") })
            }
        };
        let bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
        unsafe { *out_resp_len = bytes.len() as u32 };
        if resp_buf.is_null() || (resp_cap as usize) < bytes.len() {
            return -2;
        }
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), resp_buf, bytes.len()) };
        0
    });
    res.unwrap_or(-3)
}

/// # Safety
/// All non-null pointers must remain valid for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn djbrain_get_waveform_mip(
    handle: *mut c_void,
    track_id_utf8: *const u8,
    track_id_len: u32,
    mip_level: u32,
    out_buf: *mut u8,
    out_cap: u32,
    out_bins: *mut u32,
    out_len: *mut u32,
) -> i32 {
    if handle.is_null() || track_id_utf8.is_null() || out_bins.is_null() || out_len.is_null() {
        return -1;
    }
    let res = std::panic::catch_unwind(|| {
        let eng = unsafe { &*(handle as *const DjBrainEngine) };
        let tid_bytes = unsafe { std::slice::from_raw_parts(track_id_utf8, track_id_len as usize) };
        let Ok(tid) = std::str::from_utf8(tid_bytes) else {
            return -1;
        };
        let Ok(conn) = open_studio_db(&eng.db_path()) else {
            return -3;
        };
        let Ok(Some((bins, blob))) = load_waveform_blob(&conn, tid, mip_level) else {
            unsafe {
                *out_bins = 0;
                *out_len = 0;
            }
            return 1;
        };
        unsafe {
            *out_bins = bins as u32;
            *out_len = blob.len() as u32;
        }
        if out_buf.is_null() || (out_cap as usize) < blob.len() {
            return -2;
        }
        unsafe { std::ptr::copy_nonoverlapping(blob.as_ptr(), out_buf, blob.len()) };
        0
    });
    res.unwrap_or(-4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_abi_v2_and_roundtrip_smoke() {
        assert_eq!(djbrain_abi_version(), 2);
        assert_eq!(std::mem::size_of::<DjBrainDeckSnapshotC>(), 356);
        assert_eq!(std::mem::size_of::<DjBrainEngineSnapshotC>(), 2312);
        assert_eq!(djbrain_snapshot_size() as usize, std::mem::size_of::<DjBrainEngineSnapshotC>());
        assert_eq!(djbrain_deck_size() as usize, std::mem::size_of::<DjBrainDeckSnapshotC>());
        let h = djbrain_engine_create();
        assert!(!h.is_null());
        let mut snap = DjBrainEngineSnapshotC::default();
        let rc = unsafe { djbrain_poll_snapshot(h, &mut snap, djbrain_snapshot_size()) };
        assert_eq!(rc, 0);
        assert_eq!(snap.abi_version, 2);
        assert_eq!(unsafe { djbrain_engine_destroy(h) }, 0);
    }
}
