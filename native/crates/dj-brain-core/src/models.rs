//! Portable MixProject v1, track metadata, waveform, phrase, and Sonic DNA models.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CUE_SLOTS: [char; 16] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P',
];

pub const PHRASE_CLASSES: [&str; 9] = [
    "intro",
    "verse",
    "pre_drop",
    "buildup",
    "drop",
    "breakdown",
    "bridge",
    "outro",
    "ambient",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhraseSegment {
    pub start_sec: f64,
    pub end_sec: f64,
    pub label: String,
    #[serde(default)]
    pub energy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackSummary {
    pub track_id: String,
    pub sha256_16: String,
    pub rel_path: String,
    pub abs_path: String,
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
    pub duration_sec: f64,
    pub bpm: f64,
    #[serde(default)]
    pub first_beat_sec: f64,
    #[serde(default)]
    pub first_downbeat_sec: f64,
    pub camelot_key: String,
    pub sub_root_note: String,
    pub energy_score: f64,
    pub lufs_integrated: f64,
    pub true_peak_dbtp: f64,
    pub norm_gain_db: f64,
    pub vocal_overall: f64,
    pub sub_ratio: f64,
    pub perc_ratio: f64,
    pub centroid_hz: f64,
    pub dup_group: String,
    pub dj_bin: String,
    #[serde(default)]
    pub hot_cues: BTreeMap<String, f64>,
    #[serde(default)]
    pub phrases: Vec<PhraseSegment>,
    #[serde(default)]
    pub timbral_vec: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MasterConfig {
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default = "default_limiter_ceiling")]
    pub limiter_ceiling_dbtp: f64,
}

fn default_limiter_ceiling() -> f64 {
    -1.0
}

impl Default for MasterConfig {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            limiter_ceiling_dbtp: default_limiter_ceiling(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackRef {
    pub track_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256_16: Option<String>,
    pub library_relative_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camelot_key: Option<String>,
    pub duration_sec: f64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hot_cues: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RatePoint {
    pub clip_t_sec: f64,
    pub rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AutoPoint {
    pub clip_t_sec: f64,
    pub param: String,
    pub value: f64,
    /// FL Studio-style curve tension in `-1.0..=1.0` (`0.0` = linear).
    #[serde(default)]
    pub tension: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CueJump {
    pub trigger_source_sec: f64,
    pub target_slot: String,
    pub max_fires: u32,
    pub xfade_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    pub clip_id: String,
    pub track_id: String,
    pub deck: u8,
    pub timeline_start_sec: f64,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    #[serde(default = "default_true")]
    pub key_lock: bool,
    #[serde(default)]
    pub key_shift_semitones: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rate_curve: Vec<RatePoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_trim_16_db: Option<[f64; 16]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automation: Vec<AutoPoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cue_jumps: Vec<CueJump>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MixProject {
    pub schema_version: u32,
    pub project_id: String,
    pub title: String,
    pub sample_rate: u32,
    pub bpm_nominal: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_utc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub master: MasterConfig,
    #[serde(default)]
    pub tracks: Vec<TrackRef>,
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FlattenedSegment {
    pub clip_id: String,
    pub track_id: String,
    pub deck: u8,
    pub timeline_start_sec: f64,
    pub timeline_end_sec: f64,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    pub rate_start: f64,
    pub rate_end: f64,
    pub xfade_in_ms: f64,
}

/// Evaluate piecewise-linear playback rate at timeline-elapsed `clip_t_sec`.
pub fn eval_rate(curve: &[RatePoint], clip_t_sec: f64) -> f64 {
    if curve.is_empty() {
        return 1.0;
    }
    if clip_t_sec <= curve[0].clip_t_sec {
        return curve[0].rate.clamp(0.25, 4.0);
    }
    for pair in curve.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if clip_t_sec <= b.clip_t_sec {
            let span = (b.clip_t_sec - a.clip_t_sec).max(1e-9);
            let u = ((clip_t_sec - a.clip_t_sec) / span).clamp(0.0, 1.0);
            return (a.rate + u * (b.rate - a.rate)).clamp(0.25, 4.0);
        }
    }
    curve.last().map(|p| p.rate.clamp(0.25, 4.0)).unwrap_or(1.0)
}

/// Integrate rate curve over `[t0, t0 + dt]` using midpoint rule to advance source time.
fn integrate_source_advance(curve: &[RatePoint], t0: f64, dt: f64) -> f64 {
    let r_mid = eval_rate(curve, t0 + dt * 0.5);
    r_mid * dt
}

/// Deterministically flatten `MixProject` clips (integrating `rate_curve` and `cue_jumps`).
/// Guarantees cross-language parity with Dart `flattenClips`.
pub fn flatten_clips(project: &MixProject) -> Vec<FlattenedSegment> {
    let track_map: BTreeMap<&str, &TrackRef> = project
        .tracks
        .iter()
        .map(|t| (t.track_id.as_str(), t))
        .collect();
    let mut out = Vec::new();
    const STEP_SEC: f64 = 0.05;
    const MAX_WALL_SEC: f64 = 7200.0;

    for clip in &project.clips {
        let hot_cues = track_map
            .get(clip.track_id.as_str())
            .map(|t| &t.hot_cues);
        let mut sorted_curve = clip.rate_curve.clone();
        sorted_curve.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));

        let mut fires: Vec<u32> = vec![0; clip.cue_jumps.len()];
        let mut clip_t = 0.0_f64;
        let mut seg_t_start = 0.0_f64;
        let mut src_pos = clip.source_in_sec;
        let mut seg_src_start = src_pos;
        let mut seg_rate_start = eval_rate(&sorted_curve, 0.0);
        let mut pending_xfade = 0.0_f64;

        let mut safety = 0usize;
        while src_pos < clip.source_out_sec - 1e-6 && clip_t < MAX_WALL_SEC && safety < 200_000 {
            safety += 1;
            let rate_now = eval_rate(&sorted_curve, clip_t);
            let max_dt = ((clip.source_out_sec - src_pos) / rate_now.max(0.25)).min(STEP_SEC);
            let dt = max_dt.max(1e-5);
            let next_src = src_pos + integrate_source_advance(&sorted_curve, clip_t, dt);

            let mut jumped = false;
            for (idx, cj) in clip.cue_jumps.iter().enumerate() {
                if fires[idx] >= cj.max_fires {
                    continue;
                }
                if src_pos < cj.trigger_source_sec && next_src >= cj.trigger_source_sec {
                    let frac = ((cj.trigger_source_sec - src_pos) / (next_src - src_pos).max(1e-9))
                        .clamp(0.0, 1.0);
                    let jump_t = clip_t + dt * frac;
                    let rate_at_jump = eval_rate(&sorted_curve, jump_t);
                    out.push(FlattenedSegment {
                        clip_id: clip.clip_id.clone(),
                        track_id: clip.track_id.clone(),
                        deck: clip.deck,
                        timeline_start_sec: round6(clip.timeline_start_sec + seg_t_start),
                        timeline_end_sec: round6(clip.timeline_start_sec + jump_t),
                        source_in_sec: round6(seg_src_start),
                        source_out_sec: round6(cj.trigger_source_sec),
                        rate_start: round6(seg_rate_start),
                        rate_end: round6(rate_at_jump),
                        xfade_in_ms: pending_xfade,
                    });
                    fires[idx] += 1;
                    let target_sec = hot_cues
                        .and_then(|m| m.get(&cj.target_slot))
                        .copied()
                        .unwrap_or(clip.source_in_sec);
                    src_pos = target_sec.clamp(0.0, clip.source_out_sec);
                    clip_t = jump_t;
                    seg_t_start = clip_t;
                    seg_src_start = src_pos;
                    seg_rate_start = rate_at_jump;
                    pending_xfade = cj.xfade_ms;
                    jumped = true;
                    break;
                }
            }

            if !jumped {
                src_pos = next_src.min(clip.source_out_sec);
                clip_t += dt;
            }
        }

        if src_pos > seg_src_start + 1e-6 || clip_t > seg_t_start + 1e-6 {
            out.push(FlattenedSegment {
                clip_id: clip.clip_id.clone(),
                track_id: clip.track_id.clone(),
                deck: clip.deck,
                timeline_start_sec: round6(clip.timeline_start_sec + seg_t_start),
                timeline_end_sec: round6(clip.timeline_start_sec + clip_t),
                source_in_sec: round6(seg_src_start),
                source_out_sec: round6(src_pos),
                rate_start: round6(seg_rate_start),
                rate_end: round6(eval_rate(&sorted_curve, clip_t)),
                xfade_in_ms: pending_xfade,
            });
        }
    }
    out.sort_by(|a, b| {
        a.timeline_start_sec
            .total_cmp(&b.timeline_start_sec)
            .then_with(|| a.deck.cmp(&b.deck))
    });
    out
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

pub fn validate_mix_project(project: &MixProject) -> Result<(), String> {
    if project.schema_version != 1 {
        return Err(format!(
            "Unsupported schema_version {} (expected 1)",
            project.schema_version
        ));
    }
    if !(project.sample_rate == 44100 || project.sample_rate == 48000) {
        return Err(format!("Unsupported sample_rate {}", project.sample_rate));
    }
    if !project.bpm_nominal.is_finite() || project.bpm_nominal <= 20.0 || project.bpm_nominal > 300.0
    {
        return Err(format!("Invalid bpm_nominal {}", project.bpm_nominal));
    }
    for clip in &project.clips {
        if clip.deck > 3 {
            return Err(format!("Clip {} has invalid deck {}", clip.clip_id, clip.deck));
        }
        if clip.timeline_start_sec < 0.0 || !clip.timeline_start_sec.is_finite() {
            return Err(format!("Clip {} has invalid timeline_start_sec", clip.clip_id));
        }
        if !clip.source_in_sec.is_finite()
            || !clip.source_out_sec.is_finite()
            || clip.source_out_sec <= clip.source_in_sec
            || clip.source_in_sec < 0.0
        {
            return Err(format!(
                "Clip {} has invalid source range [{}..{}]",
                clip.clip_id, clip.source_in_sec, clip.source_out_sec
            ));
        }
        for rp in &clip.rate_curve {
            if !rp.clip_t_sec.is_finite()
                || rp.clip_t_sec < 0.0
                || !rp.rate.is_finite()
                || !(0.25..=4.0).contains(&rp.rate)
            {
                return Err(format!("Clip {} has invalid rate_curve point", clip.clip_id));
            }
        }
        for ap in &clip.automation {
            if !ap.clip_t_sec.is_finite()
                || ap.clip_t_sec < 0.0
                || !ap.value.is_finite()
                || !ap.tension.is_finite()
                || !(-1.0..=1.0).contains(&ap.tension)
            {
                return Err(format!("Clip {} has invalid automation point", clip.clip_id));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_fixture_flattens_deterministically() {
        let raw = include_str!("../../../../schemas/fixtures/golden_mix_v1.json");
        let proj: MixProject = serde_json::from_str(raw).unwrap();
        validate_mix_project(&proj).unwrap();
        let segs = flatten_clips(&proj);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0].clip_id, "clip-1");
        assert!((segs[0].source_out_sec - 12.0).abs() < 1e-3);
        assert!((segs[1].source_in_sec - 8.0).abs() < 1e-3);
        assert!((segs[1].xfade_in_ms - 20.0).abs() < 1e-6);
        assert_eq!(segs.iter().filter(|s| s.clip_id == "clip-2").count(), 1);
    }
}
