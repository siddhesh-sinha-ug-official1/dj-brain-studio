//! Bundled SQLite WAL store (`dj_studio.db`) + read-only legacy `dj_brain.db` importer.

use crate::craft::classify_dj_bin;
use crate::models::{PhraseSegment, TrackSummary};
use rusqlite::{params, Connection, OpenFlags};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

pub const SCHEMA_VERSION: i32 = 2;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct TrackUpsertBundle {
    pub summary: TrackSummary,
    pub mip0_u8_zlib: Vec<u8>,
    pub mip0_bins: usize,
    pub mip1_u8_zlib: Vec<u8>,
    pub mip1_bins: usize,
    pub mip2_u8_zlib: Vec<u8>,
    pub mip2_bins: usize,
    pub rgb3_mip1_u8_zlib: Vec<u8>,
    pub curves_4bar_f32: Vec<u8>,
    pub n_bars4: usize,
    pub bar_times_f32: Vec<u8>,
    pub bar_bpms_f32: Vec<u8>,
}

pub fn open_studio_db(db_path: &Path) -> Result<Connection, DbError> {
    if let Some(parent) = db_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA busy_timeout=5000;
         PRAGMA foreign_keys=ON;",
    )?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS tracks (
            track_id TEXT PRIMARY KEY,
            sha256_16 TEXT NOT NULL,
            rel_path TEXT NOT NULL,
            abs_path TEXT NOT NULL,
            title TEXT NOT NULL,
            artist TEXT NOT NULL,
            album TEXT NOT NULL,
            genre TEXT NOT NULL,
            year INTEGER NOT NULL,
            codec TEXT NOT NULL,
            bitrate_kbps INTEGER NOT NULL,
            sample_rate INTEGER NOT NULL,
            bit_depth INTEGER NOT NULL,
            quality_tier TEXT NOT NULL,
            file_size_bytes INTEGER NOT NULL,
            mtime_unix INTEGER NOT NULL,
            duration_sec REAL NOT NULL,
            bpm REAL NOT NULL,
            first_beat_sec REAL NOT NULL DEFAULT 0.0,
            first_downbeat_sec REAL NOT NULL DEFAULT 0.0,
            camelot_key TEXT NOT NULL,
            sub_root_note TEXT NOT NULL,
            energy_score REAL NOT NULL,
            lufs_integrated REAL NOT NULL,
            true_peak_dbtp REAL NOT NULL,
            norm_gain_db REAL NOT NULL,
            vocal_overall REAL NOT NULL,
            sub_ratio REAL NOT NULL,
            perc_ratio REAL NOT NULL,
            centroid_hz REAL NOT NULL,
            dup_group TEXT NOT NULL DEFAULT '',
            dj_bin TEXT NOT NULL,
            hot_cues_json TEXT NOT NULL,
            phrases_json TEXT NOT NULL,
            timbral_vec_f32 BLOB NOT NULL,
            updated_utc TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_tracks_sha ON tracks(sha256_16);
        CREATE INDEX IF NOT EXISTS idx_tracks_rel ON tracks(rel_path);
        CREATE INDEX IF NOT EXISTS idx_tracks_bpm ON tracks(bpm);
        CREATE INDEX IF NOT EXISTS idx_tracks_key ON tracks(camelot_key);
        CREATE TABLE IF NOT EXISTS waveforms (
            track_id TEXT NOT NULL,
            mip_level INTEGER NOT NULL,
            n_bins INTEGER NOT NULL,
            col_major_u8_zlib BLOB NOT NULL,
            rgb3_u8_zlib BLOB NOT NULL,
            PRIMARY KEY (track_id, mip_level),
            FOREIGN KEY (track_id) REFERENCES tracks(track_id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS track_curves (
            track_id TEXT PRIMARY KEY,
            n_bars4 INTEGER NOT NULL,
            curves_4bar_f32 BLOB NOT NULL,
            bar_times_f32 BLOB NOT NULL,
            bar_bpms_f32 BLOB NOT NULL,
            FOREIGN KEY (track_id) REFERENCES tracks(track_id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS taste_ratings (
            track_id TEXT PRIMARY KEY,
            rating REAL NOT NULL,
            updated_utc TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS saved_projects (
            project_id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            project_json TEXT NOT NULL,
            updated_utc TEXT NOT NULL
        );",
    )?;
    let mut has_first_beat = false;
    let mut has_first_downbeat = false;
    {
        let mut stmt = conn.prepare("PRAGMA table_info(tracks)")?;
        let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in cols {
            match col?.as_str() {
                "first_beat_sec" => has_first_beat = true,
                "first_downbeat_sec" => has_first_downbeat = true,
                _ => {}
            }
        }
    }
    if !has_first_beat {
        conn.execute(
            "ALTER TABLE tracks ADD COLUMN first_beat_sec REAL NOT NULL DEFAULT 0.0",
            [],
        )?;
    }
    if !has_first_downbeat {
        conn.execute(
            "ALTER TABLE tracks ADD COLUMN first_downbeat_sec REAL NOT NULL DEFAULT 0.0",
            [],
        )?;
    }
    conn.execute(
        "INSERT OR REPLACE INTO schema_meta(key, value) VALUES('schema_version', ?1)",
        params![SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
}

pub fn upsert_track_bundle(conn: &Connection, b: &TrackUpsertBundle) -> Result<(), DbError> {
    let t = &b.summary;
    let now = chrono::Utc::now().to_rfc3339();
    let cues_json = serde_json::to_string(&t.hot_cues)?;
    let phrases_json = serde_json::to_string(&t.phrases)?;
    let mut vec_bytes = Vec::with_capacity(t.timbral_vec.len() * 4);
    for v in &t.timbral_vec {
        vec_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO tracks (
            track_id, sha256_16, rel_path, abs_path, title, artist, album, genre, year,
            codec, bitrate_kbps, sample_rate, bit_depth, quality_tier, file_size_bytes, mtime_unix,
            duration_sec, bpm, first_beat_sec, first_downbeat_sec, camelot_key, sub_root_note,
            energy_score, lufs_integrated, true_peak_dbtp, norm_gain_db, vocal_overall, sub_ratio,
            perc_ratio, centroid_hz, dup_group, dj_bin, hot_cues_json, phrases_json,
            timbral_vec_f32, updated_utc
        ) VALUES (
            ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36
        )
        ON CONFLICT(track_id) DO UPDATE SET
            sha256_16=excluded.sha256_16, rel_path=excluded.rel_path, abs_path=excluded.abs_path,
            title=excluded.title, artist=excluded.artist, album=excluded.album, genre=excluded.genre,
            year=excluded.year, codec=excluded.codec, bitrate_kbps=excluded.bitrate_kbps,
            sample_rate=excluded.sample_rate, bit_depth=excluded.bit_depth, quality_tier=excluded.quality_tier,
            file_size_bytes=excluded.file_size_bytes, mtime_unix=excluded.mtime_unix,
            duration_sec=excluded.duration_sec, bpm=excluded.bpm,
            first_beat_sec=excluded.first_beat_sec, first_downbeat_sec=excluded.first_downbeat_sec,
            camelot_key=excluded.camelot_key,
            sub_root_note=excluded.sub_root_note, energy_score=excluded.energy_score,
            lufs_integrated=excluded.lufs_integrated, true_peak_dbtp=excluded.true_peak_dbtp,
            norm_gain_db=excluded.norm_gain_db, vocal_overall=excluded.vocal_overall,
            sub_ratio=excluded.sub_ratio, perc_ratio=excluded.perc_ratio, centroid_hz=excluded.centroid_hz,
            dup_group=excluded.dup_group, dj_bin=excluded.dj_bin, hot_cues_json=excluded.hot_cues_json,
            phrases_json=excluded.phrases_json, timbral_vec_f32=excluded.timbral_vec_f32,
            updated_utc=excluded.updated_utc",
        params![
            t.track_id, t.sha256_16, t.rel_path, t.abs_path, t.title, t.artist, t.album, t.genre,
            t.year, t.codec, t.bitrate_kbps, t.sample_rate, t.bit_depth, t.quality_tier,
            t.file_size_bytes as i64, t.mtime_unix, t.duration_sec, t.bpm,
            t.first_beat_sec, t.first_downbeat_sec, t.camelot_key,
            t.sub_root_note, t.energy_score, t.lufs_integrated, t.true_peak_dbtp, t.norm_gain_db,
            t.vocal_overall, t.sub_ratio, t.perc_ratio, t.centroid_hz, t.dup_group, t.dj_bin,
            cues_json, phrases_json, vec_bytes, now
        ],
    )?;
    for (lvl, bins, col, rgb) in [
        (0u32, b.mip0_bins, &b.mip0_u8_zlib, &[][..]),
        (1u32, b.mip1_bins, &b.mip1_u8_zlib, &b.rgb3_mip1_u8_zlib[..]),
        (2u32, b.mip2_bins, &b.mip2_u8_zlib, &[][..]),
    ] {
        tx.execute(
            "INSERT OR REPLACE INTO waveforms (track_id, mip_level, n_bins, col_major_u8_zlib, rgb3_u8_zlib)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![t.track_id, lvl, bins as i64, col, rgb],
        )?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO track_curves (track_id, n_bars4, curves_4bar_f32, bar_times_f32, bar_bpms_f32)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![t.track_id, b.n_bars4 as i64, b.curves_4bar_f32, b.bar_times_f32, b.bar_bpms_f32],
    )?;
    tx.commit()?;
    Ok(())
}

/// Check cached file size + mtime for incremental rescanning.
pub fn existing_file_fingerprint(conn: &Connection, rel_path: &str) -> Option<(u64, i64)> {
    conn.query_row(
        "SELECT file_size_bytes, mtime_unix FROM tracks WHERE rel_path = ?1",
        params![rel_path],
        |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)?)),
    )
    .ok()
}

pub fn count_tracks(conn: &Connection) -> Result<usize, DbError> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))?;
    Ok(n.max(0) as usize)
}

pub fn update_track_grid(
    conn: &Connection,
    track_id: &str,
    bpm: f64,
    first_beat_sec: f64,
    first_downbeat_sec: f64,
) -> Result<(), DbError> {
    let safe_bpm = bpm.clamp(40.0, 240.0);
    let safe_fb = first_beat_sec.max(0.0);
    let safe_fd = first_downbeat_sec.max(0.0);
    let now = chrono::Utc::now().to_rfc3339();
    let changed = conn.execute(
        "UPDATE tracks
         SET bpm = ?1, first_beat_sec = ?2, first_downbeat_sec = ?3, updated_utc = ?4
         WHERE track_id = ?5",
        params![safe_bpm, safe_fb, safe_fd, now, track_id],
    )?;
    if changed == 0 {
        return Err(DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows));
    }
    Ok(())
}

pub fn load_tracks(
    conn: &Connection,
    query: Option<&str>,
    dj_bin: Option<&str>,
    limit: usize,
) -> Result<Vec<TrackSummary>, DbError> {
    let q_like = format!("%{}%", query.unwrap_or("").trim().to_ascii_lowercase());
    let bin_filter = dj_bin.unwrap_or("").trim();
    let mut stmt = conn.prepare(
        "SELECT track_id, sha256_16, rel_path, abs_path, title, artist, album, genre, year,
                codec, bitrate_kbps, sample_rate, bit_depth, quality_tier, file_size_bytes, mtime_unix,
                duration_sec, bpm, first_beat_sec, first_downbeat_sec, camelot_key, sub_root_note,
                energy_score, lufs_integrated, true_peak_dbtp, norm_gain_db, vocal_overall, sub_ratio,
                perc_ratio, centroid_hz, dup_group, dj_bin, hot_cues_json, phrases_json, timbral_vec_f32
         FROM tracks
         WHERE (?1 = '%%' OR lower(title) LIKE ?1 OR lower(artist) LIKE ?1 OR lower(camelot_key) LIKE ?1 OR lower(genre) LIKE ?1)
           AND (?2 = '' OR dj_bin = ?2)
         ORDER BY artist COLLATE NOCASE, title COLLATE NOCASE
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![q_like, bin_filter, limit as i64], |r| {
        let cues_str: String = r.get(32)?;
        let phr_str: String = r.get(33)?;
        let vec_blob: Vec<u8> = r.get(34)?;
        let hot_cues: BTreeMap<String, f64> =
            serde_json::from_str(&cues_str).unwrap_or_default();
        let phrases: Vec<PhraseSegment> =
            serde_json::from_str(&phr_str).unwrap_or_default();
        let timbral_vec: Vec<f32> = vec_blob
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        Ok(TrackSummary {
            track_id: r.get(0)?,
            sha256_16: r.get(1)?,
            rel_path: r.get(2)?,
            abs_path: r.get(3)?,
            title: r.get(4)?,
            artist: r.get(5)?,
            album: r.get(6)?,
            genre: r.get(7)?,
            year: r.get(8)?,
            codec: r.get(9)?,
            bitrate_kbps: r.get::<_, i64>(10)? as u32,
            sample_rate: r.get::<_, i64>(11)? as u32,
            bit_depth: r.get::<_, i64>(12)? as u16,
            quality_tier: r.get(13)?,
            file_size_bytes: r.get::<_, i64>(14)? as u64,
            mtime_unix: r.get(15)?,
            duration_sec: r.get(16)?,
            bpm: r.get(17)?,
            first_beat_sec: r.get(18)?,
            first_downbeat_sec: r.get(19)?,
            camelot_key: r.get(20)?,
            sub_root_note: r.get(21)?,
            energy_score: r.get(22)?,
            lufs_integrated: r.get(23)?,
            true_peak_dbtp: r.get(24)?,
            norm_gain_db: r.get(25)?,
            vocal_overall: r.get(26)?,
            sub_ratio: r.get(27)?,
            perc_ratio: r.get(28)?,
            centroid_hz: r.get(29)?,
            dup_group: r.get(30)?,
            dj_bin: r.get(31)?,
            hot_cues,
            phrases,
            timbral_vec,
        })
    })?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

pub fn load_waveform_blob(
    conn: &Connection,
    track_id: &str,
    mip_level: u32,
) -> Result<Option<(usize, Vec<u8>)>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT n_bins, col_major_u8_zlib FROM waveforms WHERE track_id = ?1 AND mip_level = ?2",
    )?;
    let mut rows = stmt.query(params![track_id, mip_level])?;
    if let Some(row) = rows.next()? {
        let bins: i64 = row.get(0)?;
        let blob: Vec<u8> = row.get(1)?;
        Ok(Some((bins.max(0) as usize, blob)))
    } else {
        Ok(None)
    }
}

pub fn save_taste_rating(conn: &Connection, track_id: &str, rating: f64) -> Result<(), DbError> {
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR REPLACE INTO taste_ratings (track_id, rating, updated_utc) VALUES (?1, ?2, ?3)",
        params![track_id, rating.clamp(1.0, 5.0), now],
    )?;
    Ok(())
}

pub fn load_taste_ratings(conn: &Connection) -> Result<BTreeMap<String, f64>, DbError> {
    let mut stmt = conn.prepare("SELECT track_id, rating FROM taste_ratings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
    let mut out = BTreeMap::new();
    for r in rows {
        let (k, v) = r?;
        out.insert(k, v);
    }
    Ok(out)
}

/// Read-only duplicate group detection (normalized artist + title + rounded duration).
pub fn refresh_duplicate_groups(conn: &Connection) -> Result<usize, DbError> {
    let tracks = load_tracks(conn, None, None, 100_000)?;
    let mut buckets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in &tracks {
        let norm_artist: String = t
            .artist
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        let norm_title: String = t
            .title
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        if norm_title.is_empty() {
            continue;
        }
        let dur_bucket = (t.duration_sec / 3.0).round() as i64;
        let key = format!("{norm_artist}|{norm_title}|{dur_bucket}");
        buckets.entry(key).or_default().push(t.track_id.clone());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute("UPDATE tracks SET dup_group = ''", [])?;
    let mut dup_groups = 0usize;
    for (idx, (_k, ids)) in buckets.iter().filter(|(_, v)| v.len() > 1).enumerate() {
        let gid = format!("DUP-{:04}", idx + 1);
        dup_groups += 1;
        for id in ids {
            tx.execute(
                "UPDATE tracks SET dup_group = ?1 WHERE track_id = ?2",
                params![gid, id],
            )?;
        }
    }
    tx.commit()?;
    Ok(dup_groups)
}

/// Read-only importer for legacy `dj_brain.db` databases (strictly `WHERE bucket = 'TRACKS'`).
/// Reads directly from `track_analysis` (and joins `dj_bins` when present).
pub fn import_legacy_dj_brain_db(legacy_db: &Path, dst_conn: &Connection) -> Result<usize, DbError> {
    let ro = Connection::open_with_flags(
        legacy_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let has_dj_bins: bool = ro
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='dj_bins'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        > 0;
    let sql = if has_dj_bins {
        "SELECT a.cluster_id, COALESCE(a.sha256, ''), COALESCE(a.filename, ''), COALESCE(a.dest_path, ''),
                COALESCE(a.title, ''), COALESCE(a.artist, ''), COALESCE(a.album, ''), COALESCE(a.genre, ''),
                COALESCE(CAST(a.year AS INTEGER), 0), COALESCE(a.codec, 'legacy'),
                COALESCE(CAST(ROUND(a.bitrate_kbps) AS INTEGER), 0),
                COALESCE(a.q_label, 'Imported (Legacy)'),
                COALESCE(a.duration_s, 0.0), COALESCE(a.bpm, 120.0),
                COALESCE(a.first_downbeat_sec, 0.0), COALESCE(a.camelot_key, ''),
                COALESCE(a.sub_root_note, ''), COALESCE(a.lufs_integrated, -12.0),
                COALESCE(a.true_peak_dbtp, -1.0), COALESCE(a.rg_gain_db, 0.0),
                COALESCE(a.vocal_overall, 0.2), COALESCE(a.band_sub_20_80_pct, 20.0),
                COALESCE(a.hpss_percussive_ratio, 0.3), COALESCE(a.spectral_centroid_hz, 1500.0),
                COALESCE(a.cue_a_sec, -1.0), COALESCE(a.cue_b_sec, -1.0),
                COALESCE(a.cue_c_sec, -1.0), COALESCE(a.cue_d_sec, -1.0),
                COALESCE(a.cue_e_sec, -1.0), COALESCE(a.cue_f_sec, -1.0),
                COALESCE(a.cue_g_sec, -1.0), COALESCE(a.cue_h_sec, -1.0),
                COALESCE(b.energy_score, -1.0), COALESCE(b.sonic_bin, '')
         FROM track_analysis a
         LEFT JOIN dj_bins b ON b.cluster_id = a.cluster_id
         WHERE a.bucket = 'TRACKS'"
    } else {
        "SELECT a.cluster_id, COALESCE(a.sha256, ''), COALESCE(a.filename, ''), COALESCE(a.dest_path, ''),
                COALESCE(a.title, ''), COALESCE(a.artist, ''), COALESCE(a.album, ''), COALESCE(a.genre, ''),
                COALESCE(CAST(a.year AS INTEGER), 0), COALESCE(a.codec, 'legacy'),
                COALESCE(CAST(ROUND(a.bitrate_kbps) AS INTEGER), 0),
                COALESCE(a.q_label, 'Imported (Legacy)'),
                COALESCE(a.duration_s, 0.0), COALESCE(a.bpm, 120.0),
                COALESCE(a.first_downbeat_sec, 0.0), COALESCE(a.camelot_key, ''),
                COALESCE(a.sub_root_note, ''), COALESCE(a.lufs_integrated, -12.0),
                COALESCE(a.true_peak_dbtp, -1.0), COALESCE(a.rg_gain_db, 0.0),
                COALESCE(a.vocal_overall, 0.2), COALESCE(a.band_sub_20_80_pct, 20.0),
                COALESCE(a.hpss_percussive_ratio, 0.3), COALESCE(a.spectral_centroid_hz, 1500.0),
                COALESCE(a.cue_a_sec, -1.0), COALESCE(a.cue_b_sec, -1.0),
                COALESCE(a.cue_c_sec, -1.0), COALESCE(a.cue_d_sec, -1.0),
                COALESCE(a.cue_e_sec, -1.0), COALESCE(a.cue_f_sec, -1.0),
                COALESCE(a.cue_g_sec, -1.0), COALESCE(a.cue_h_sec, -1.0),
                -1.0, ''
         FROM track_analysis a
         WHERE a.bucket = 'TRACKS'"
    };
    let mut stmt = ro.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        let sha_raw: String = r.get(1)?;
        let sha256_16: String = sha_raw.chars().take(16).collect();
        let dur: f64 = r.get(12)?;
        let bpm: f64 = r.get(13)?;
        let first_downbeat: f64 = r.get::<_, f64>(14)?.max(0.0);
        let lufs: f64 = r.get(17)?;
        let true_peak: f64 = r.get(18)?;
        let rg_gain: f64 = r.get(19)?;
        let vocal: f64 = r.get::<_, f64>(20)?.clamp(0.0, 1.0);
        let sub_r: f64 = (r.get::<_, f64>(21)? / 100.0).clamp(0.0, 1.0);
        let perc_r: f64 = r.get::<_, f64>(22)?.clamp(0.0, 1.0);
        let centroid: f64 = r.get(23)?;
        let bin_energy: f64 = r.get(32)?;
        let energy = if bin_energy >= 0.0 && bin_energy.is_finite() {
            bin_energy.clamp(0.05, 0.99)
        } else {
            (((lufs + 24.0) / 18.0) * 0.6 + perc_r * 0.4).clamp(0.05, 0.99)
        };
        let bin_label: String = r.get(33)?;
        let dj_bin = if !bin_label.trim().is_empty() {
            bin_label
        } else {
            classify_dj_bin(energy, bpm, vocal, sub_r, perc_r).to_string()
        };
        let mut hot_cues = BTreeMap::new();
        for (slot, col_idx) in ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H']
            .into_iter()
            .zip(24usize..32usize)
        {
            let sec: f64 = r.get(col_idx)?;
            if sec.is_finite() && sec >= 0.0 && (dur <= 0.0 || sec <= dur) {
                hot_cues.insert(slot.to_string(), (sec * 100.0).round() / 100.0);
            }
        }
        let q_tier_raw: String = r.get(11)?;
        let quality_tier = if q_tier_raw.trim().is_empty() {
            "Imported (Legacy)".to_string()
        } else {
            q_tier_raw
        };
        Ok(TrackSummary {
            track_id: r.get(0)?,
            sha256_16,
            rel_path: r.get(2)?,
            abs_path: r.get(3)?,
            title: r.get(4)?,
            artist: r.get(5)?,
            album: r.get(6)?,
            genre: r.get(7)?,
            year: r.get(8)?,
            codec: r.get(9)?,
            bitrate_kbps: r.get::<_, i64>(10)?.max(0) as u32,
            sample_rate: 44100,
            bit_depth: 16,
            quality_tier,
            file_size_bytes: 0,
            mtime_unix: 0,
            duration_sec: dur,
            bpm,
            first_beat_sec: first_downbeat,
            first_downbeat_sec: first_downbeat,
            camelot_key: r.get(15)?,
            sub_root_note: r.get(16)?,
            energy_score: energy,
            lufs_integrated: lufs,
            true_peak_dbtp: true_peak,
            norm_gain_db: rg_gain,
            vocal_overall: vocal,
            sub_ratio: sub_r,
            perc_ratio: perc_r,
            centroid_hz: centroid,
            dup_group: String::new(),
            dj_bin,
            hot_cues,
            phrases: Vec::new(),
            timbral_vec: Vec::new(),
        })
    })?;
    let mut imported = 0usize;
    for row in rows {
        let summary = row?;
        let bundle = TrackUpsertBundle {
            summary,
            mip0_u8_zlib: Vec::new(),
            mip0_bins: 0,
            mip1_u8_zlib: Vec::new(),
            mip1_bins: 0,
            mip2_u8_zlib: Vec::new(),
            mip2_bins: 0,
            rgb3_mip1_u8_zlib: Vec::new(),
            curves_4bar_f32: Vec::new(),
            n_bars4: 0,
            bar_times_f32: Vec::new(),
            bar_bpms_f32: Vec::new(),
        };
        upsert_track_bundle(dst_conn, &bundle)?;
        imported += 1;
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_schema_and_imports_legacy_track_analysis() {
        let dir = std::env::temp_dir().join(format!("djbrain-db-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_p = dir.join("studio.db");
        {
            // Simulate a v1 studio DB lacking first_beat_sec / first_downbeat_sec.
            let c = Connection::open(&db_p).unwrap();
            c.execute_batch(
                "CREATE TABLE tracks (
                    track_id TEXT PRIMARY KEY, sha256_16 TEXT NOT NULL, rel_path TEXT NOT NULL,
                    abs_path TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL,
                    album TEXT NOT NULL, genre TEXT NOT NULL, year INTEGER NOT NULL,
                    codec TEXT NOT NULL, bitrate_kbps INTEGER NOT NULL, sample_rate INTEGER NOT NULL,
                    bit_depth INTEGER NOT NULL, quality_tier TEXT NOT NULL, file_size_bytes INTEGER NOT NULL,
                    mtime_unix INTEGER NOT NULL, duration_sec REAL NOT NULL, bpm REAL NOT NULL,
                    camelot_key TEXT NOT NULL, sub_root_note TEXT NOT NULL, energy_score REAL NOT NULL,
                    lufs_integrated REAL NOT NULL, true_peak_dbtp REAL NOT NULL, norm_gain_db REAL NOT NULL,
                    vocal_overall REAL NOT NULL, sub_ratio REAL NOT NULL, perc_ratio REAL NOT NULL,
                    centroid_hz REAL NOT NULL, dup_group TEXT NOT NULL DEFAULT '', dj_bin TEXT NOT NULL,
                    hot_cues_json TEXT NOT NULL, phrases_json TEXT NOT NULL, timbral_vec_f32 BLOB NOT NULL,
                    updated_utc TEXT NOT NULL
                );
                INSERT INTO tracks VALUES (
                    'TRK-OLD','abc','old.wav','/old.wav','Old','Art','','',2024,'wav',1411,44100,16,'S',
                    100,1,120.0,128.0,'8A','A1',0.7,-8.0,-1.0,0.0,0.2,0.3,0.4,1500.0,'','Peak','{}','[]',X'','now'
                );",
            )
            .unwrap();
        }
        let studio = open_studio_db(&db_p).unwrap();
        let tracks = load_tracks(&studio, None, None, 10).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track_id, "TRK-OLD");
        update_track_grid(&studio, "TRK-OLD", 132.25, 0.35, 1.25).unwrap();
        let tracks2 = load_tracks(&studio, None, None, 10).unwrap();
        assert!((tracks2[0].bpm - 132.25).abs() < 1e-6);
        assert!((tracks2[0].first_beat_sec - 0.35).abs() < 1e-6);
        assert!((tracks2[0].first_downbeat_sec - 1.25).abs() < 1e-6);

        // Simulate legacy dj_brain.db using track_analysis + dj_bins.
        let leg_p = dir.join("legacy.db");
        {
            let leg = Connection::open(&leg_p).unwrap();
            leg.execute_batch(
                "CREATE TABLE track_analysis (
                    cluster_id TEXT, bucket TEXT, filename TEXT, dest_path TEXT, artist TEXT, title TEXT,
                    album TEXT, year TEXT, genre TEXT, q_label TEXT, codec TEXT, bitrate_kbps REAL,
                    duration_s REAL, sha256 TEXT, lufs_integrated REAL, rg_gain_db REAL, true_peak_dbtp REAL,
                    band_sub_20_80_pct REAL, spectral_centroid_hz REAL, hpss_percussive_ratio REAL,
                    bpm REAL, first_downbeat_sec REAL, camelot_key TEXT, sub_root_note TEXT,
                    cue_a_sec REAL, cue_b_sec REAL, cue_c_sec REAL, cue_d_sec REAL,
                    cue_e_sec REAL, cue_f_sec REAL, cue_g_sec REAL, cue_h_sec REAL,
                    vocal_overall REAL
                );
                CREATE TABLE dj_bins (cluster_id TEXT, energy_score REAL, sonic_bin TEXT);
                INSERT INTO track_analysis VALUES (
                    'CLU-1','TRACKS','a.m4a','/a.m4a','Knock2','dashstar','EP','2023','Bass House',
                    'AAC256','aac',256.0,140.0,'0123456789abcdef99',-5.2,-3.8,1.1,72.0,3200.0,0.4,
                    125.65,0.98,'8B','E1',0.98,16.2,37.1,46.9,103.8,119.2,127.7,139.0,0.18
                );
                INSERT INTO track_analysis VALUES (
                    'CLU-2','DUP','b.m4a','/b.m4a','Skip','Me','','2023','','','aac',128.0,
                    100.0,'ff',-8.0,0.0,0.0,30.0,1000.0,0.2,120.0,0.0,'1A','C1',
                    0.0,-1.0,-1.0,-1.0,-1.0,-1.0,-1.0,-1.0,0.1
                );
                INSERT INTO dj_bins VALUES ('CLU-1', 0.88, 'Peak Weapons');",
            )
            .unwrap();
        }
        let n = import_legacy_dj_brain_db(&leg_p, &studio).unwrap();
        assert_eq!(n, 1);
        let imported = load_tracks(&studio, Some("dashstar"), None, 10).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].hot_cues.len(), 8);
        assert!((imported[0].first_downbeat_sec - 0.98).abs() < 1e-6);
        assert!((imported[0].sub_ratio - 0.72).abs() < 1e-6);
        assert_eq!(imported[0].dj_bin, "Peak Weapons");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
