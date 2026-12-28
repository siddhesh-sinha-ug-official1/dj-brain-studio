//! Zero-dependency safe ZIP audio extractor (`std::io` + `flate2::read::DeflateDecoder`).
//! Defends against Zip-Slip traversal, Unix symlinks, encrypted entries, and Zip-Bombs.

use dj_brain_core::{is_allowed_audio_ext, normalize_rel_path, strip_win_verbatim_drive};
use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const EOCD_SIG: u32 = 0x0605_4b50;
const CD_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;

pub const MAX_ZIP_FILES: usize = 5_000;
pub const MAX_SINGLE_FILE_BYTES: u64 = 500 * 1024 * 1024; // 500 MiB
pub const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024; // 4 GiB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZipExtractReport {
    pub zip_path: String,
    pub extract_dir: String,
    pub extracted_files: usize,
    pub skipped_non_audio: usize,
    pub skipped_unsafe: usize,
    pub total_bytes: u64,
}

#[inline]
fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn find_eocd(file: &mut File, file_len: u64) -> Result<(u16, u32, u32), String> {
    if file_len < 22 {
        return Err("Archive is too small to be a valid ZIP file".to_string());
    }
    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    file.seek(SeekFrom::Start(tail_start))
        .map_err(|e| format!("Failed seeking ZIP tail: {e}"))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)
        .map_err(|e| format!("Failed reading ZIP tail: {e}"))?;

    for idx in (0..=tail_len.saturating_sub(22)).rev() {
        if read_u32_le(&tail, idx) == EOCD_SIG {
            let comment_len = read_u16_le(&tail, idx + 20) as usize;
            if idx + 22 + comment_len != tail_len {
                continue;
            }
            let total_entries = read_u16_le(&tail, idx + 10);
            let cd_size = read_u32_le(&tail, idx + 12);
            let cd_offset = read_u32_le(&tail, idx + 16);
            if total_entries == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
                return Err("ZIP64 archives are not yet supported; unzip manually first".to_string());
            }
            return Ok((total_entries, cd_size, cd_offset));
        }
    }
    Err("Invalid ZIP file: End-of-Central-Directory record not found".to_string())
}

fn copy_bounded(
    src: &mut dyn Read,
    dst: &mut File,
    max_single: u64,
    remaining_total: u64,
) -> Result<u64, String> {
    let cap = max_single.min(remaining_total);
    let mut limited = src.take(cap.saturating_add(1));
    let mut buf = [0u8; 65_536];
    let mut written = 0u64;
    loop {
        let n = limited
            .read(&mut buf)
            .map_err(|e| format!("ZIP decompression error: {e}"))?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        if written > max_single {
            return Err(format!(
                "ZIP entry exceeds single-file safety limit ({} MiB)",
                MAX_SINGLE_FILE_BYTES / (1024 * 1024)
            ));
        }
        if written > remaining_total {
            return Err(format!(
                "ZIP archive exceeds total extracted size safety limit ({} GiB)",
                MAX_TOTAL_BYTES / (1024 * 1024 * 1024)
            ));
        }
        dst.write_all(&buf[..n])
            .map_err(|e| format!("Failed writing extracted audio file: {e}"))?;
    }
    Ok(written)
}

/// Safely extract only allowed audio files from `zip_path` into `dst_dir`.
pub fn extract_audio_zip(zip_path: &Path, dst_dir: &Path) -> Result<ZipExtractReport, String> {
    let mut file = File::open(zip_path).map_err(|e| format!("Failed opening ZIP: {e}"))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("Failed reading ZIP metadata: {e}"))?
        .len();
    let (total_entries, cd_size, cd_offset) = find_eocd(&mut file, file_len)?;
    if total_entries as usize > MAX_ZIP_FILES {
        return Err(format!(
            "ZIP contains {total_entries} entries (exceeds safety limit of {MAX_ZIP_FILES})"
        ));
    }
    if (cd_offset as u64).saturating_add(cd_size as u64) > file_len {
        return Err("Corrupt ZIP: central directory extends past end of file".to_string());
    }

    if fs::symlink_metadata(dst_dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("Refusing to extract ZIP into a symlinked directory".to_string());
    }
    fs::create_dir_all(dst_dir).map_err(|e| format!("Failed creating extract directory: {e}"))?;
    let dst_canon = dst_dir
        .canonicalize()
        .map_err(|e| format!("Failed resolving extract directory: {e}"))?;
    let dst_display = strip_win_verbatim_drive(dst_canon.clone());

    file.seek(SeekFrom::Start(cd_offset as u64))
        .map_err(|e| format!("Failed seeking ZIP central directory: {e}"))?;
    let mut cd_buf = vec![0u8; cd_size as usize];
    file.read_exact(&mut cd_buf)
        .map_err(|e| format!("Failed reading ZIP central directory: {e}"))?;

    let mut pos = 0usize;
    let mut extracted_files = 0usize;
    let mut skipped_non_audio = 0usize;
    let mut skipped_unsafe = 0usize;
    let mut total_bytes = 0u64;
    let mut seen_lower: HashSet<String> = HashSet::new();

    for _ in 0..total_entries {
        if pos + 46 > cd_buf.len() || read_u32_le(&cd_buf, pos) != CD_SIG {
            return Err("Corrupt ZIP: invalid central directory header".to_string());
        }
        let version_made_by = read_u16_le(&cd_buf, pos + 4);
        let flags = read_u16_le(&cd_buf, pos + 8);
        let method = read_u16_le(&cd_buf, pos + 10);
        let comp_size_raw = read_u32_le(&cd_buf, pos + 20);
        let uncomp_size_raw = read_u32_le(&cd_buf, pos + 24);
        let name_len = read_u16_le(&cd_buf, pos + 28) as usize;
        let extra_len = read_u16_le(&cd_buf, pos + 30) as usize;
        let comment_len = read_u16_le(&cd_buf, pos + 32) as usize;
        let external_attr = read_u32_le(&cd_buf, pos + 38);
        let local_off_raw = read_u32_le(&cd_buf, pos + 42);
        if comp_size_raw == u32::MAX || uncomp_size_raw == u32::MAX || local_off_raw == u32::MAX {
            return Err("ZIP64 archives are not yet supported; unzip manually first".to_string());
        }
        let comp_size = comp_size_raw as u64;
        let local_off = local_off_raw as u64;
        let header_end = pos + 46 + name_len + extra_len + comment_len;
        if header_end > cd_buf.len() {
            return Err("Corrupt ZIP: truncated central directory entry".to_string());
        }
        let raw_name = String::from_utf8_lossy(&cd_buf[pos + 46..pos + 46 + name_len]).into_owned();
        pos = header_end;

        // Skip directory entries and macOS Finder metadata forks.
        if raw_name.ends_with('/') || raw_name.ends_with('\\') {
            continue;
        }
        let slash_name = raw_name.replace('\\', "/");
        if slash_name.starts_with("__MACOSX/")
            || slash_name.contains("/__MACOSX/")
            || slash_name
                .rsplit('/')
                .next()
                .is_some_and(|base| base.starts_with("._"))
        {
            skipped_non_audio += 1;
            continue;
        }

        // Reject Unix symlinks & special device/FIFO entries.
        if (version_made_by >> 8) == 3 {
            let mode = (external_attr >> 16) & 0o170000;
            if mode == 0o120000 || (mode != 0 && mode != 0o100000) {
                skipped_unsafe += 1;
                continue;
            }
        }

        // Reject Zip-Slip or illegal paths via strict canonical relative normalizer.
        let Ok(clean_rel) = normalize_rel_path(&raw_name) else {
            skipped_unsafe += 1;
            continue;
        };

        let rel_path = Path::new(&clean_rel);
        if !is_allowed_audio_ext(rel_path) {
            skipped_non_audio += 1;
            continue;
        }
        if (flags & 1) != 0 {
            return Err(format!("Encrypted ZIP entry is not supported: {clean_rel}"));
        }
        if method != 0 && method != 8 {
            return Err(format!(
                "Unsupported ZIP compression method {method} for entry: {clean_rel}"
            ));
        }

        // Verify local header and compute payload byte range strictly from CD `comp_size`.
        if local_off.saturating_add(30) > file_len {
            return Err("Corrupt ZIP: local header offset out of bounds".to_string());
        }
        file.seek(SeekFrom::Start(local_off))
            .map_err(|e| format!("Failed seeking local header: {e}"))?;
        let mut lhdr = [0u8; 30];
        file.read_exact(&mut lhdr)
            .map_err(|e| format!("Failed reading local header: {e}"))?;
        if read_u32_le(&lhdr, 0) != LOCAL_SIG {
            return Err("Corrupt ZIP: invalid local file header signature".to_string());
        }
        let l_name_len = read_u16_le(&lhdr, 26) as u64;
        let l_extra_len = read_u16_le(&lhdr, 28) as u64;
        let data_off = local_off
            .saturating_add(30)
            .saturating_add(l_name_len)
            .saturating_add(l_extra_len);
        if data_off.saturating_add(comp_size) > file_len {
            return Err(format!("Corrupt ZIP: entry data out of bounds for {clean_rel}"));
        }

        let mut target = PathBuf::from(&dst_canon);
        for seg in clean_rel.split('/') {
            target.push(seg);
        }
        if !seen_lower.insert(clean_rel.to_ascii_lowercase()) {
            skipped_unsafe += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating subfolder for {clean_rel}: {e}"))?;
            let p_canon = parent
                .canonicalize()
                .map_err(|e| format!("Failed resolving subfolder for {clean_rel}: {e}"))?;
            if !p_canon.starts_with(&dst_canon) {
                skipped_unsafe += 1;
                continue;
            }
        }
        if fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
            skipped_unsafe += 1;
            continue;
        }

        file.seek(SeekFrom::Start(data_off))
            .map_err(|e| format!("Failed seeking ZIP payload: {e}"))?;
        let mut out_file =
            File::create(&target).map_err(|e| format!("Failed creating {clean_rel}: {e}"))?;
        let remaining_total = MAX_TOTAL_BYTES.saturating_sub(total_bytes);
        let written_res = {
            let mut slice_reader = (&mut file).take(comp_size);
            if method == 0 {
                copy_bounded(
                    &mut slice_reader,
                    &mut out_file,
                    MAX_SINGLE_FILE_BYTES,
                    remaining_total,
                )
            } else {
                let mut dec = DeflateDecoder::new(slice_reader);
                copy_bounded(
                    &mut dec,
                    &mut out_file,
                    MAX_SINGLE_FILE_BYTES,
                    remaining_total,
                )
            }
        };
        match written_res {
            Ok(n) => {
                total_bytes = total_bytes.saturating_add(n);
                extracted_files += 1;
            }
            Err(e) => {
                drop(out_file);
                let _ = fs::remove_file(&target);
                return Err(e);
            }
        }
    }

    Ok(ZipExtractReport {
        zip_path: zip_path.to_string_lossy().into_owned(),
        extract_dir: dst_display.to_string_lossy().into_owned(),
        extracted_files,
        skipped_non_audio,
        skipped_unsafe,
        total_bytes,
    })
}
