//! Native audio decoding (`symphonia`) and metadata/quality inspection (`lofty`).

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unsupported or corrupt audio stream: {0}")]
    Codec(String),
    #[error("no playable audio track found")]
    NoTrack,
    #[error("decoded audio is empty")]
    Empty,
}

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: usize,
    /// Interleaved stereo PCM (`[L0, R0, L1, R1, ...]`), guaranteed even length.
    pub stereo: Vec<f32>,
    pub duration_sec: f64,
}

#[derive(Debug, Clone)]
pub struct AudioMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: i32,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub bit_depth: u16,
    pub quality_tier: String,
    pub file_size_bytes: u64,
    pub mtime_unix: i64,
    pub sha256_16: String,
    pub bpm_tag: Option<f64>,
}

pub fn sha256_prefix_16(path: &Path) -> Result<String, std::io::Error> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    // Hash up to 16 MB for fast deterministic fingerprinting on giant WAVs while keeping exact prefix.
    let mut remaining: usize = 16 * 1024 * 1024;
    while remaining > 0 {
        let to_read = remaining.min(buf.len());
        let n = f.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        remaining -= n;
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(hex)
}

pub fn classify_quality_tier(codec: &str, bitrate_kbps: u32, bit_depth: u16) -> &'static str {
    let c = codec.to_ascii_lowercase();
    if matches!(c.as_str(), "flac" | "alac" | "wav" | "pcm" | "aiff" | "aif") {
        if bit_depth >= 24 {
            "S-Tier Hi-Res Lossless"
        } else {
            "S-Tier Lossless"
        }
    } else if bitrate_kbps >= 256 {
        "A-Tier Hi-Res Lossy"
    } else if bitrate_kbps >= 192 {
        "B-Tier Standard"
    } else {
        "Upgrade Recommended"
    }
}

pub fn read_metadata(path: &Path) -> AudioMetadata {
    let meta = std::fs::metadata(path).ok();
    let file_size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime_unix = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let sha256_16 = sha256_prefix_16(path).unwrap_or_else(|_| "0000000000000000".to_string());

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    let mut out = AudioMetadata {
        title: fallback_title,
        artist: "Unknown Artist".to_string(),
        album: String::new(),
        genre: String::new(),
        year: 0,
        codec: ext.clone(),
        bitrate_kbps: 0,
        sample_rate: 44100,
        bit_depth: 16,
        quality_tier: "B-Tier Standard".to_string(),
        file_size_bytes,
        mtime_unix,
        sha256_16,
        bpm_tag: None,
    };

    if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
        let props = tagged.properties();
        out.bitrate_kbps = props.audio_bitrate().unwrap_or(0);
        out.sample_rate = props.sample_rate().unwrap_or(44100);
        out.bit_depth = props.bit_depth().unwrap_or(16) as u16;
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(v) = tag.title()
                && !v.trim().is_empty()
            {
                out.title = v.trim().to_string();
            }
            if let Some(v) = tag.artist()
                && !v.trim().is_empty()
            {
                out.artist = v.trim().to_string();
            }
            if let Some(v) = tag.album() {
                out.album = v.trim().to_string();
            }
            if let Some(v) = tag.genre() {
                out.genre = v.trim().to_string();
            }
            if let Some(y) = tag.year() {
                out.year = y as i32;
            }
            let raw_bpm = tag
                .get_string(&ItemKey::Bpm)
                .or_else(|| tag.get_string(&ItemKey::IntegerBpm));
            if let Some(s) = raw_bpm
                && let Ok(val) = s.trim().parse::<f64>()
                && val.is_finite()
                && (40.0..=240.0).contains(&val)
            {
                out.bpm_tag = Some(val);
            }
        }
    }

    if out.bitrate_kbps == 0 && matches!(out.codec.as_str(), "wav" | "aiff" | "aif") {
        out.bitrate_kbps = (out.sample_rate * out.bit_depth as u32 * 2) / 1000;
    }
    out.quality_tier =
        classify_quality_tier(&out.codec, out.bitrate_kbps, out.bit_depth).to_string();
    out
}

/// Decode an audio file natively into interleaved stereo `f32` PCM (`symphonia`, zero FFmpeg).
pub fn decode_stereo_f32(path: &Path) -> Result<DecodedAudio, DecodeError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| DecodeError::Codec(e.to_string()))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or(DecodeError::NoTrack)?;

    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| DecodeError::Codec(e.to_string()))?;

    let mut stereo: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => {
                if !stereo.is_empty() {
                    break;
                }
                return Err(DecodeError::Codec(e.to_string()));
            }
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let frames = decoded.frames();
                if frames == 0 {
                    continue;
                }
                let ch = spec.channels.count().max(1);
                let buf = sample_buf.get_or_insert_with(|| {
                    SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
                });
                if buf.capacity() < frames * ch {
                    *buf = SampleBuffer::<f32>::new((frames * ch) as u64, spec);
                }
                buf.copy_interleaved_ref(decoded);
                let samples = buf.samples();
                stereo.reserve(frames * 2);
                for frame in samples.chunks_exact(ch) {
                    let l = frame[0];
                    let r = if ch >= 2 { frame[1] } else { frame[0] };
                    stereo.push(l);
                    stereo.push(r);
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(_)) => break,
            Err(e) => {
                if !stereo.is_empty() {
                    break;
                }
                return Err(DecodeError::Codec(e.to_string()));
            }
        }
    }

    if stereo.is_empty() {
        return Err(DecodeError::Empty);
    }
    let duration_sec = (stereo.len() / 2) as f64 / (sample_rate.max(1) as f64);
    Ok(DecodedAudio {
        sample_rate,
        channels: 2,
        stereo,
        duration_sec,
    })
}

/// Linear stereo resampler (good quality, fast, deterministic across platforms).
pub fn resample_stereo(input: &[f32], src_sr: u32, dst_sr: u32) -> Vec<f32> {
    if src_sr == dst_sr || input.len() < 4 || src_sr == 0 || dst_sr == 0 {
        return input.to_vec();
    }
    let src_frames = input.len() / 2;
    let ratio = dst_sr as f64 / src_sr as f64;
    let dst_frames = ((src_frames as f64) * ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(dst_frames * 2);
    let step = src_sr as f64 / dst_sr as f64;
    for i in 0..dst_frames {
        let pos = (i as f64) * step;
        let idx = (pos as usize).min(src_frames.saturating_sub(1));
        let next = (idx + 1).min(src_frames.saturating_sub(1));
        let frac = (pos - idx as f64) as f32;
        let l = input[idx * 2] * (1.0 - frac) + input[next * 2] * frac;
        let r = input[idx * 2 + 1] * (1.0 - frac) + input[next * 2 + 1] * frac;
        out.push(l);
        out.push(r);
    }
    out
}
