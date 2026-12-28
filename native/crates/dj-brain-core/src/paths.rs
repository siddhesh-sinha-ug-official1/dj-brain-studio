//! Safe cross-platform path normalization, confinement, and config management.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

pub const DEFAULT_HIBY_PREFIX: &str = r"a:\Tracks\";
pub const ALLOWED_AUDIO_EXTS: &[&str] = &[
    "wav", "flac", "m4a", "mp3", "aiff", "aif", "ogg",
];

#[derive(Debug, Error)]
pub enum PathError {
    #[error("relative path must not be empty")]
    Empty,
    #[error("path contains forbidden control characters")]
    ControlChars,
    #[error("absolute path forbidden where relative path expected: {0}")]
    AbsoluteForbidden(String),
    #[error("URI scheme forbidden in path: {0}")]
    UriForbidden(String),
    #[error("path traversal forbidden: {0}")]
    Traversal(String),
    #[error("encoded traversal sequence forbidden: {0}")]
    EncodedTraversal(String),
    #[error("path escapes library root: {0}")]
    Escape(String),
    #[error("file not found: {0}")]
    NotFound(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Strip a Windows extended-length verbatim drive prefix (`\\?\C:\...` -> `C:\...`).
/// Leaves `\\?\UNC\...` and `\\.\...` device paths untouched so callers keep rejecting them.
pub fn strip_win_verbatim_str(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if bytes.len() >= 7
        && raw.starts_with(r"\\?\")
        && bytes[4].is_ascii_alphabetic()
        && bytes[5] == b':'
        && (bytes[6] == b'\\' || bytes[6] == b'/')
    {
        &raw[4..]
    } else {
        raw
    }
}

/// Strip a Windows extended-length verbatim drive prefix from a `PathBuf`.
pub fn strip_win_verbatim_drive(path: PathBuf) -> PathBuf {
    if let Some(s) = path.to_str() {
        let stripped = strip_win_verbatim_str(s);
        if stripped.len() != s.len() {
            return PathBuf::from(stripped);
        }
    }
    path
}

fn is_windows_reserved_name(seg: &str) -> bool {
    let stem = seg.split('.').next().unwrap_or(seg).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    if let Some(rest) = upper.strip_prefix("COM").or_else(|| upper.strip_prefix("LPT")) {
        return matches!(
            rest,
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        );
    }
    false
}

fn is_invalid_windows_segment(seg: &str) -> bool {
    seg.chars()
        .any(|c| matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        || seg.ends_with(' ')
        || seg.ends_with('.')
        || is_windows_reserved_name(seg)
}

/// Normalize a portable library-relative path to Unicode NFC + POSIX forward slashes.
/// Rejects control chars, percent-encoded slashes/backslashes, URI schemes, absolute paths,
/// NTFS ADS (`:`), Windows reserved names, illegal chars, trailing dots/spaces, and `..`.
pub fn normalize_rel_path(raw: &str) -> Result<String, PathError> {
    if raw.is_empty() {
        return Err(PathError::Empty);
    }
    if raw.chars().any(|c| (c as u32) < 0x20 || c == '\x7f') {
        return Err(PathError::ControlChars);
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("%5c") || lower.contains("%2f") || lower.contains("%2e%2e") {
        return Err(PathError::EncodedTraversal(raw.to_string()));
    }
    if lower.contains("://") {
        return Err(PathError::UriForbidden(raw.to_string()));
    }
    let replaced = raw.replace('\\', "/");
    let norm: String = replaced.nfc().collect();
    if norm.starts_with('/') {
        return Err(PathError::AbsoluteForbidden(raw.to_string()));
    }
    let bytes = norm.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err(PathError::AbsoluteForbidden(raw.to_string()));
    }
    let mut parts = Vec::new();
    for seg in norm.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(PathError::Traversal(raw.to_string()));
        }
        if is_invalid_windows_segment(seg) {
            return Err(PathError::Traversal(raw.to_string()));
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err(PathError::Empty);
    }
    Ok(parts.join("/"))
}

/// Resolve a library-relative path strictly inside `library_root`, handling macOS NFD fallback.
pub fn resolve_library_path(
    library_root: &Path,
    rel_path: &str,
    must_exist: bool,
) -> Result<PathBuf, PathError> {
    let clean = normalize_rel_path(rel_path)?;
    let root = library_root.canonicalize()?;
    let mut candidate = root.clone();
    for seg in clean.split('/') {
        candidate.push(seg);
    }

    if must_exist {
        if candidate.exists() {
            let canon = candidate.canonicalize()?;
            if !canon.starts_with(&root) {
                return Err(PathError::Escape(rel_path.to_string()));
            }
            return Ok(canon);
        }
        // NFD fallback walk matching NFC-normalized segment names.
        let mut cur = root.clone();
        for seg in clean.split('/') {
            let mut matched = None;
            if cur.is_dir() {
                for entry in fs::read_dir(&cur)? {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let name_nfc: String = name.nfc().collect();
                    if name_nfc == seg {
                        matched = Some(entry.path());
                        break;
                    }
                }
            }
            match matched {
                Some(p) => cur = p,
                None => return Err(PathError::NotFound(clean)),
            }
        }
        let canon = cur.canonicalize()?;
        if !canon.starts_with(&root) {
            return Err(PathError::Escape(rel_path.to_string()));
        }
        Ok(canon)
    } else {
        // Lexical + parent canonical check for non-existent target files.
        for comp in candidate.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(PathError::Traversal(rel_path.to_string()));
            }
        }
        if !candidate.starts_with(&root) {
            return Err(PathError::Escape(rel_path.to_string()));
        }
        Ok(candidate)
    }
}

/// Validate a user-supplied file or folder path against control chars, encoded separators,
/// parent traversal (`..`), NTFS ADS (`:`), Windows reserved names, URI schemes, and UNC/device prefixes.
/// Accepts Windows verbatim drive prefixes (`\\?\C:\...`) by normalizing them to `C:\...`.
pub fn validate_safe_file_path(raw: &str) -> Result<PathBuf, PathError> {
    if raw.trim().is_empty() {
        return Err(PathError::Empty);
    }
    if raw.chars().any(|c| (c as u32) < 0x20 || c == '\x7f') {
        return Err(PathError::ControlChars);
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("%5c") || lower.contains("%2f") || lower.contains("%2e%2e") {
        return Err(PathError::EncodedTraversal(raw.to_string()));
    }
    let norm_raw = strip_win_verbatim_str(raw);
    let norm_lower = norm_raw.to_ascii_lowercase();
    if norm_lower.contains("://")
        || norm_lower.starts_with("concat:")
        || norm_lower.starts_with("pipe:")
        || norm_lower.starts_with("http:")
        || norm_lower.starts_with("https:")
        || norm_raw.starts_with(r"\\")
        || norm_raw.starts_with("//")
    {
        return Err(PathError::UriForbidden(raw.to_string()));
    }
    let path = PathBuf::from(norm_raw);
    for comp in path.components() {
        match comp {
            Component::ParentDir => return Err(PathError::Traversal(raw.to_string())),
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if is_invalid_windows_segment(&s) {
                    return Err(PathError::Traversal(raw.to_string()));
                }
            }
            _ => {}
        }
    }
    Ok(path)
}

pub fn is_allowed_audio_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| {
            let low = s.to_ascii_lowercase();
            ALLOWED_AUDIO_EXTS.contains(&low.as_str())
        })
        .unwrap_or(false)
}

/// Atomically write bytes using a same-directory temp file + fsync + replace (Win32 retry).
pub fn atomic_write_bytes(target: &Path, payload: &[u8]) -> Result<(), std::io::Error> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("artifact");
    let pid = std::process::id();
    let tmp = target.with_file_name(format!(".{file_name}.{pid}.tmp"));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(payload)?;
        f.sync_all()?;
    }
    let mut last_err = None;
    for attempt in 0..3 {
        match fs::rename(&tmp, target) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err.unwrap_or_else(|| std::io::Error::other("atomic rename failed")))
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("DJBrainStudio");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.is_empty()
        {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("DJBrainStudio");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("dj-brain-studio");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("dj-brain-studio");
    }
    PathBuf::from(".dj-brain-studio")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioConfig {
    #[serde(default)]
    pub library_root: String,
    #[serde(default)]
    pub db_path: String,
    #[serde(default = "default_hiby_prefix")]
    pub hiby_prefix: String,
    #[serde(default = "default_target_lufs")]
    pub target_lufs: f64,
}

fn default_hiby_prefix() -> String {
    DEFAULT_HIBY_PREFIX.to_string()
}

fn default_target_lufs() -> f64 {
    -9.0
}

impl Default for StudioConfig {
    fn default() -> Self {
        let base = app_data_dir();
        Self {
            library_root: String::new(),
            db_path: base.join("dj_studio.db").to_string_lossy().into_owned(),
            hiby_prefix: default_hiby_prefix(),
            target_lufs: default_target_lufs(),
        }
    }
}

pub fn default_config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn load_config(path: Option<&Path>) -> StudioConfig {
    let p = path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_config_path);
    if !p.is_file() {
        return StudioConfig::default();
    }
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &StudioConfig, path: Option<&Path>) -> Result<PathBuf, std::io::Error> {
    let p = path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_config_path);
    let mut data = serde_json::to_vec_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    data.push(b'\n');
    atomic_write_bytes(&p, &data)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_normalizer_blocks_escapes_and_encoded_separators() {
        assert_eq!(normalize_rel_path(r"sets\track.flac").unwrap(), "sets/track.flac");
        assert!(normalize_rel_path("../secret.wav").is_err());
        assert!(normalize_rel_path("a/..%5cb.wav").is_err());
        assert!(normalize_rel_path("a/%2fetc/passwd").is_err());
        assert!(normalize_rel_path("file:///etc/passwd").is_err());
        assert!(normalize_rel_path(r"C:\Windows\system32\x.wav").is_err());
        assert!(normalize_rel_path("bad\0name.wav").is_err());
        assert!(validate_safe_file_path(r"\\attacker\share\x.wav").is_err());
        assert!(validate_safe_file_path(r"\\?\UNC\attacker\share\x.wav").is_err());
        assert!(validate_safe_file_path("//attacker/share/x.wav").is_err());
        assert!(validate_safe_file_path("foo/../bar.csv").is_err());
        assert!(validate_safe_file_path("foo%2fbar.csv").is_err());
        assert!(validate_safe_file_path(r"C:\out\mix.wav:ads").is_err());
        assert_eq!(
            validate_safe_file_path(r"\\?\D:\Music\song.wav").unwrap(),
            PathBuf::from(r"D:\Music\song.wav")
        );
        assert!(normalize_rel_path("notes.txt:hidden.wav").is_err());
        assert!(normalize_rel_path("CON.wav").is_err());
        assert!(normalize_rel_path("album/NUL.flac").is_err());
        assert!(normalize_rel_path("COM1.mp3").is_err());
        assert!(normalize_rel_path("dir. /track.wav").is_err());
        assert!(normalize_rel_path("dir./track.wav").is_err());
    }
}
