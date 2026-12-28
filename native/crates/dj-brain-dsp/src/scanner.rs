//! Parallel multi-core music folder scanner (`rayon` + `walkdir` + incremental resume).

use crate::analyzer::analyze_track;
use crate::zip_extract::extract_audio_zip;
use dj_brain_core::{
    existing_file_fingerprint, is_allowed_audio_ext, normalize_rel_path, open_studio_db,
    refresh_duplicate_groups, strip_win_verbatim_drive, upsert_track_bundle,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub library_root: String,
    pub db_path: String,
    pub total_found: usize,
    pub processed: usize,
    pub skipped_cached: usize,
    pub errors: usize,
    pub duplicate_groups: usize,
    pub sample_errors: Vec<String>,
}

pub fn make_track_id(rel_path: &str) -> String {
    let mut h = Sha256::new();
    h.update(rel_path.as_bytes());
    let d = h.finalize();
    let mut hex = String::with_capacity(12);
    for b in &d[..6] {
        hex.push_str(&format!("{b:02X}"));
    }
    format!("TRK-{hex}")
}

pub fn scan_library_folder<F>(
    library_root: &Path,
    db_path: &Path,
    target_lufs: f64,
    force_reanalyze: bool,
    cancel: Option<Arc<AtomicBool>>,
    mut on_progress: F,
) -> Result<ScanReport, String>
where
    F: FnMut(u32, u32, u32, &str),
{
    let target_root = if library_root.is_file()
        && library_root
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
    {
        let zip_canon = library_root
            .canonicalize()
            .map_err(|e| format!("ZIP archive not accessible: {e}"))?;
        let parent = zip_canon
            .parent()
            .ok_or_else(|| "ZIP archive has no parent folder".to_string())?;
        let stem = zip_canon
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("tracks");
        let extract_dir = parent.join(format!("{stem}_extracted"));
        on_progress(0, 0, 0, "Extracting audio files from ZIP archive...");
        extract_audio_zip(&zip_canon, &extract_dir)?;
        extract_dir
    } else {
        library_root.to_path_buf()
    };

    let root = strip_win_verbatim_drive(
        target_root
            .canonicalize()
            .map_err(|e| format!("Library folder not accessible: {e}"))?,
    );
    if !root.is_dir() {
        return Err("Library root is not a directory".to_string());
    }

    let mut files: Vec<(PathBuf, String, u64, i64)> = Vec::new();
    for entry in WalkDir::new(&root).follow_links(false).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if !is_allowed_audio_ext(p) {
            continue;
        }
        let rel_raw = p
            .strip_prefix(&root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let Ok(rel) = normalize_rel_path(&rel_raw) else {
            continue;
        };
        let meta = std::fs::metadata(p).ok();
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        files.push((p.to_path_buf(), rel, size, mtime));
    }
    files.sort_by(|a, b| a.1.cmp(&b.1));

    let conn = open_studio_db(db_path).map_err(|e| e.to_string())?;
    let total = files.len() as u32;
    let mut pending = Vec::new();
    let mut skipped_cached = 0usize;

    for item in files {
        if !force_reanalyze
            && let Some((sz, mt)) = existing_file_fingerprint(&conn, &item.1)
            && sz == item.2
            && mt == item.3
        {
            skipped_cached += 1;
        } else {
            pending.push(item);
        }
    }

    let done = Arc::new(AtomicU32::new(skipped_cached as u32));
    let errs = Arc::new(AtomicU32::new(0));
    on_progress(skipped_cached as u32, total, 0, "Starting analysis...");

    // Process in bounded chunks so SQLite commits incrementally and UI sees live progress.
    let mut processed = 0usize;
    let mut sample_errors = Vec::new();
    for chunk in pending.chunks(12) {
        if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            break;
        }
        let results: Vec<_> = chunk
            .par_iter()
            .map(|(abs_p, rel, _sz, _mt)| {
                if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return None;
                }
                let tid = make_track_id(rel);
                let res = analyze_track(abs_p, &tid, rel, target_lufs);
                let cur_done = done.fetch_add(1, Ordering::Relaxed) + 1;
                if res.is_err() {
                    errs.fetch_add(1, Ordering::Relaxed);
                }
                Some((rel.clone(), cur_done, res))
            })
            .collect();

        for item in results.into_iter().flatten() {
            let (rel, cur_done, res) = item;
            match res {
                Ok(bundle) => {
                    if let Err(e) = upsert_track_bundle(&conn, &bundle) {
                        if sample_errors.len() < 10 {
                            sample_errors.push(format!("{rel}: DB write {e}"));
                        }
                        errs.fetch_add(1, Ordering::Relaxed);
                    } else {
                        processed += 1;
                    }
                }
                Err(e) => {
                    if sample_errors.len() < 10 {
                        sample_errors.push(format!("{rel}: {e}"));
                    }
                }
            }
            on_progress(cur_done, total, errs.load(Ordering::Relaxed), &rel);
        }
    }

    let dup_groups = refresh_duplicate_groups(&conn).unwrap_or(0);
    Ok(ScanReport {
        library_root: root.to_string_lossy().into_owned(),
        db_path: db_path.to_string_lossy().into_owned(),
        total_found: total as usize,
        processed,
        skipped_cached,
        errors: errs.load(Ordering::Relaxed) as usize,
        duplicate_groups: dup_groups,
        sample_errors,
    })
}
