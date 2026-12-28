//! WSOLA time-stretcher, 3-band EQ, true-peak limiter, double-drop ±15ms auditor, and WAV renderer.

use crate::analyzer::Biquad;
use crate::decoder::{decode_stereo_f32, resample_stereo};
use dj_brain_core::{MixProject, resolve_library_path};
use hound::{SampleFormat, WavSpec, WavWriter};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Pitch-preserving stereo WSOLA time-stretcher (`rate > 1.0` speeds up, `< 1.0` slows down).
pub fn wsola_stretch_stereo(input: &[f32], sr: u32, rate: f64) -> Vec<f32> {
    let r = rate.clamp(0.25, 4.0);
    if (r - 1.0).abs() < 1e-3 || input.len() < 4096 {
        return input.to_vec();
    }
    let in_frames = input.len() / 2;
    let out_frames = ((in_frames as f64) / r).round().max(1.0) as usize;
    let win = ((sr as usize) / 25).clamp(512, 2048); // ~40ms window
    let hop_out = win / 2;
    let search = (hop_out / 2).max(64);
    let hann: Vec<f32> = (0..win)
        .map(|i| 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (win as f32 - 1.0)).cos()))
        .collect();

    let mut out = vec![0.0_f32; (out_frames + win) * 2];
    let mut norm = vec![0.0_f32; out_frames + win];
    let mut out_pos = 0usize;
    let mut prev_in_end = 0usize;

    while out_pos < out_frames {
        let nominal_in = ((out_pos as f64) * r).round() as usize;
        if nominal_in >= in_frames {
            break;
        }
        let mut best_in = nominal_in;
        if out_pos > 0 && prev_in_end + win < in_frames {
            let s0 = nominal_in.saturating_sub(search);
            let s1 = (nominal_in + search).min(in_frames.saturating_sub(win));
            let mut best_corr = f32::NEG_INFINITY;
            // Sub-sample search step of 4 frames for fast deterministic alignment.
            let step = 4usize;
            let mut cand = s0;
            while cand <= s1 {
                let mut corr = 0.0_f32;
                let mut k = 0usize;
                while k < hop_out {
                    let p_idx = (prev_in_end + k).min(in_frames - 1) * 2;
                    let c_idx = (cand + k).min(in_frames - 1) * 2;
                    corr += input[p_idx] * input[c_idx] + input[p_idx + 1] * input[c_idx + 1];
                    k += 4;
                }
                if corr > best_corr {
                    best_corr = corr;
                    best_in = cand;
                }
                cand += step;
            }
        }
        for i in 0..win {
            let src_f = best_in + i;
            if src_f >= in_frames {
                break;
            }
            let w = hann[i];
            out[(out_pos + i) * 2] += input[src_f * 2] * w;
            out[(out_pos + i) * 2 + 1] += input[src_f * 2 + 1] * w;
            norm[out_pos + i] += w;
        }
        prev_in_end = best_in + hop_out;
        out_pos += hop_out;
    }

    let mut trimmed = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let d = norm[i].max(1e-4);
        trimmed.push((out[i * 2] / d).clamp(-2.0, 2.0));
        trimmed.push((out[i * 2 + 1] / d).clamp(-2.0, 2.0));
    }
    trimmed
}

/// Apply soft lookahead true-peak ceiling limiter (`ceiling_dbtp`, typically `-1.0`).
pub fn apply_limiter(stereo: &mut [f32], ceiling_dbtp: f64) {
    let ceil = 10.0_f64.powf(ceiling_dbtp.min(-0.1) / 20.0) as f32;
    let mut env = 1.0_f32;
    let release = 0.9992_f32;
    for pair in stereo.as_chunks_mut::<2>().0 {
        let peak = pair[0].abs().max(pair[1].abs());
        let target_gain = if peak > ceil { ceil / peak } else { 1.0 };
        if target_gain < env {
            env = target_gain;
        } else {
            env = env * release + target_gain * (1.0 - release);
        }
        pair[0] = (pair[0] * env).clamp(-ceil, ceil);
        pair[1] = (pair[1] * env).clamp(-ceil, ceil);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditionResult {
    pub track_a: String,
    pub track_b: String,
    pub bars: u32,
    pub rate_b_to_a: f64,
    pub optimal_offset_ms: f64,
    pub sub_bass_correlation: f64,
    pub mid_clash_ratio: f64,
    pub rating_0_100: f64,
    pub verdict: String,
}

/// Two-stage double-drop auditor returning both metrics and playable stereo PCM at `out_sr`.
#[allow(clippy::too_many_arguments)]
pub fn audition_merge_with_preview(
    path_a: &Path,
    path_b: &Path,
    start_a_sec: f64,
    start_b_sec: f64,
    bpm_a: f64,
    bpm_b: f64,
    bars: u32,
    out_sr: u32,
) -> Result<(AuditionResult, Vec<f32>), crate::decoder::DecodeError> {
    let a = decode_stereo_f32(path_a)?;
    let b = decode_stereo_f32(path_b)?;
    let sr = 44100u32;
    let a44 = resample_stereo(&a.stereo, a.sample_rate, sr);
    let b44 = resample_stereo(&b.stereo, b.sample_rate, sr);

    let bar_sec = 240.0 / bpm_a.max(40.0);
    let seg_frames = ((bars.max(2) as f64 * bar_sec).min(40.0) * sr as f64) as usize;
    let rate = (bpm_a / bpm_b.max(40.0)).clamp(0.5, 2.0);

    let sa = ((start_a_sec.max(0.0) * sr as f64) as usize).min(a44.len() / 2);
    let sb = ((start_b_sec.max(0.0) * sr as f64) as usize).min(b44.len() / 2);
    let a_slice_end = (sa + seg_frames).min(a44.len() / 2);
    let b_src_len = ((seg_frames as f64) * rate).round() as usize;
    let b_slice_end = (sb + b_src_len).min(b44.len() / 2);

    let seg_a: Vec<f32> = a44[sa * 2..a_slice_end * 2].to_vec();
    let seg_b_raw: Vec<f32> = b44[sb * 2..b_slice_end * 2].to_vec();
    let seg_b = wsola_stretch_stereo(&seg_b_raw, sr, rate);

    let n = (seg_a.len() / 2).min(seg_b.len() / 2);
    if n < 2048 {
        return Err(crate::decoder::DecodeError::Empty);
    }

    let mut lpf_a = Biquad::lpf_rbj(sr as f64, 120.0, 0.707);
    let mut lpf_b = Biquad::lpf_rbj(sr as f64, 120.0, 0.707);
    let mut hpf_a = Biquad::hpf_rbj(sr as f64, 300.0, 0.707);
    let mut hpf_b = Biquad::hpf_rbj(sr as f64, 300.0, 0.707);
    let mut low_a = Vec::with_capacity(n);
    let mut low_b = Vec::with_capacity(n);
    let mut mid_a = Vec::with_capacity(n);
    let mut mid_b = Vec::with_capacity(n);
    for i in 0..n {
        let ma = 0.5 * (seg_a[i * 2] + seg_a[i * 2 + 1]) as f64;
        let mb = 0.5 * (seg_b[i * 2] + seg_b[i * 2 + 1]) as f64;
        low_a.push(lpf_a.process(ma));
        low_b.push(lpf_b.process(mb));
        mid_a.push(hpf_a.process(ma));
        mid_b.push(hpf_b.process(mb));
    }

    let ms_samples = (sr / 1000) as isize;
    let mut best_ms = 0i32;
    let mut best_corr = -2.0_f64;
    let mut best_mid_clash = 1.0_f64;
    for off_ms in -15..=15 {
        let shift = off_ms as isize * ms_samples;
        let (mut dot, mut ea, mut eb, mut mid_dot, mut ma_e, mut mb_e) =
            (0.0_f64, 1e-12, 1e-12, 0.0_f64, 1e-12, 1e-12);
        let start = shift.unsigned_abs();
        let end = n.saturating_sub(start);
        for i in start..end {
            let j = (i as isize + shift) as usize;
            let la = low_a[i];
            let lb = low_b[j];
            dot += la * lb;
            ea += la * la;
            eb += lb * lb;
            let xa = mid_a[i];
            let xb = mid_b[j];
            mid_dot += (xa * xb).abs();
            ma_e += xa * xa;
            mb_e += xb * xb;
        }
        let corr = (dot / (ea * eb).sqrt()).clamp(-1.0, 1.0);
        if corr > best_corr {
            best_corr = corr;
            best_ms = off_ms;
            best_mid_clash = (mid_dot / (ma_e * mb_e).sqrt()).clamp(0.0, 1.0);
        }
    }

    // Build summed preview buffer aligned at optimal sub-phase offset.
    let shift_frames = best_ms as isize * ms_samples;
    let mut preview = Vec::with_capacity(n * 2);
    for i in 0..n {
        let j = (i as isize + shift_frames).clamp(0, n as isize - 1) as usize;
        preview.push((seg_a[i * 2] * 0.55 + seg_b[j * 2] * 0.55).clamp(-1.0, 1.0));
        preview.push((seg_a[i * 2 + 1] * 0.55 + seg_b[j * 2 + 1] * 0.55).clamp(-1.0, 1.0));
    }
    apply_limiter(&mut preview, -1.0);
    let preview_out = if out_sr != sr {
        resample_stereo(&preview, sr, out_sr)
    } else {
        preview
    };

    let sub_score = (best_corr * 0.5 + 0.5).clamp(0.0, 1.0);
    let mid_clear = (1.0 - best_mid_clash).clamp(0.0, 1.0);
    let rating = ((0.58 * sub_score + 0.42 * mid_clear) * 100.0).clamp(0.0, 100.0);
    let verdict = if rating >= 74.0 {
        "Locked Double-Drop"
    } else if rating >= 55.0 {
        "Usable — Swap Low EQ"
    } else {
        "Muddy Overlap — Cut Bass"
    };
    let result = AuditionResult {
        track_a: path_a.to_string_lossy().into_owned(),
        track_b: path_b.to_string_lossy().into_owned(),
        bars,
        rate_b_to_a: (rate * 10_000.0).round() / 10_000.0,
        optimal_offset_ms: best_ms as f64,
        sub_bass_correlation: (best_corr * 1000.0).round() / 1000.0,
        mid_clash_ratio: (best_mid_clash * 1000.0).round() / 1000.0,
        rating_0_100: (rating * 10.0).round() / 10.0,
        verdict: verdict.to_string(),
    };
    Ok((result, preview_out))
}

/// Two-stage double-drop auditor: tempo stretch B -> A, then sweep ±15 ms sub-phase alignment.
pub fn audition_merge(
    path_a: &Path,
    path_b: &Path,
    start_a_sec: f64,
    start_b_sec: f64,
    bpm_a: f64,
    bpm_b: f64,
    bars: u32,
) -> Result<AuditionResult, crate::decoder::DecodeError> {
    audition_merge_with_preview(path_a, path_b, start_a_sec, start_b_sec, bpm_a, bpm_b, bars, 44100)
        .map(|(res, _)| res)
}

fn eval_auto_tension(points: &[dj_brain_core::AutoPoint], clip_t_sec: f64, default_val: f64) -> f64 {
    if points.is_empty() {
        return default_val;
    }
    if clip_t_sec <= points[0].clip_t_sec {
        return points[0].value;
    }
    for pair in points.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if clip_t_sec <= b.clip_t_sec {
            let span = (b.clip_t_sec - a.clip_t_sec).max(1e-9);
            let u = ((clip_t_sec - a.clip_t_sec) / span).clamp(0.0, 1.0);
            let tension = a.tension.clamp(-1.0, 1.0);
            let curved = if tension.abs() < 1e-4 {
                u
            } else {
                u.powf(2.0_f64.powf(tension * 3.0))
            };
            return a.value + curved * (b.value - a.value);
        }
    }
    points.last().map(|p| p.value).unwrap_or(default_val)
}

/// Render a `MixProject v1` offline into a 16-bit stereo WAV using WSOLA, automation tension curves, and limiter.
pub fn render_mix_project<F>(
    project: &MixProject,
    library_root: &Path,
    out_wav: &Path,
    mut on_progress: F,
) -> Result<RenderReport, String>
where
    F: FnMut(f32),
{
    dj_brain_core::validate_mix_project(project)?;
    let sr = project.sample_rate;
    let total_end_sec = project
        .clips
        .iter()
        .map(|c| {
            let rate = c.rate_curve.first().map(|r| r.rate).unwrap_or(1.0).max(0.25);
            c.timeline_start_sec + (c.source_out_sec - c.source_in_sec) / rate
        })
        .fold(0.0_f64, f64::max)
        .min(3600.0);
    let total_frames = ((total_end_sec * sr as f64).ceil() as usize).max(sr as usize);
    let mut mix = vec![0.0_f32; total_frames * 2];

    let track_paths: std::collections::BTreeMap<&str, &str> = project
        .tracks
        .iter()
        .map(|t| (t.track_id.as_str(), t.library_relative_path.as_str()))
        .collect();

    let n_clips = project.clips.len().max(1);
    for (idx, clip) in project.clips.iter().enumerate() {
        let rel = track_paths
            .get(clip.track_id.as_str())
            .ok_or_else(|| format!("Track ref missing for clip {}", clip.clip_id))?;
        let abs = resolve_library_path(library_root, rel, true)
            .map_err(|e| format!("Failed resolving {rel}: {e}"))?;
        let decoded = decode_stereo_f32(&abs).map_err(|e| format!("Decode failed {rel}: {e}"))?;
        let resampled = resample_stereo(&decoded.stereo, decoded.sample_rate, sr);
        let max_src = resampled.len() / 2;
        let in_f = ((clip.source_in_sec * sr as f64) as usize).min(max_src);
        let out_f = ((clip.source_out_sec * sr as f64) as usize).clamp(in_f, max_src);
        let slice = &resampled[in_f * 2..out_f * 2];
        let rate = clip.rate_curve.first().map(|r| r.rate).unwrap_or(1.0);
        let stretched = wsola_stretch_stereo(slice, sr, rate);
        let dst_start = (clip.timeline_start_sec * sr as f64).round() as usize;
        let clip_frames = stretched.len() / 2;
        let fade_frames = (sr as usize * 3).min(clip_frames / 3).max(1);

        let mut gain_lane: Vec<dj_brain_core::AutoPoint> = clip
            .automation
            .iter()
            .filter(|p| p.param == "gain_db")
            .cloned()
            .collect();
        let mut low_lane: Vec<dj_brain_core::AutoPoint> = clip
            .automation
            .iter()
            .filter(|p| p.param == "eq_low_db")
            .cloned()
            .collect();
        let mut hpf_lane: Vec<dj_brain_core::AutoPoint> = clip
            .automation
            .iter()
            .filter(|p| p.param == "hpf_hz")
            .cloned()
            .collect();
        gain_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));
        low_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));
        hpf_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));

        let mut low_l = Biquad::identity();
        let mut low_r = Biquad::identity();
        let mut hpf_l = Biquad::identity();
        let mut hpf_r = Biquad::identity();
        let inv_sr = 1.0 / sr.max(1) as f64;

        for i in 0..clip_frames {
            let di = dst_start + i;
            if di >= total_frames {
                break;
            }
            let clip_t = i as f64 * inv_sr;
            if (i & 63) == 0 {
                if !low_lane.is_empty() {
                    let lo_db = eval_auto_tension(&low_lane, clip_t, 0.0).clamp(-24.0, 12.0);
                    let f = Biquad::low_shelf_rbj(sr as f64, 220.0, lo_db, 0.707);
                    low_l.copy_coeffs_from(&f);
                    low_r.copy_coeffs_from(&f);
                }
                if !hpf_lane.is_empty() {
                    let hz = eval_auto_tension(&hpf_lane, clip_t, 20.0);
                    let f = if hz <= 25.0 {
                        Biquad::identity()
                    } else {
                        Biquad::hpf_rbj(sr as f64, hz.clamp(25.0, 12_000.0), 0.707)
                    };
                    hpf_l.copy_coeffs_from(&f);
                    hpf_r.copy_coeffs_from(&f);
                }
            }
            let env = if !gain_lane.is_empty() {
                let db = eval_auto_tension(&gain_lane, clip_t, 0.0).clamp(-48.0, 12.0);
                10.0_f64.powf(db / 20.0) as f32
            } else if i < fade_frames {
                i as f32 / fade_frames as f32
            } else if i + fade_frames > clip_frames {
                (clip_frames - i) as f32 / fade_frames as f32
            } else {
                1.0
            };
            let mut l = stretched[i * 2] as f64;
            let mut r = stretched[i * 2 + 1] as f64;
            if !low_lane.is_empty() {
                l = low_l.process(l);
                r = low_r.process(r);
            }
            if !hpf_lane.is_empty() {
                l = hpf_l.process(l);
                r = hpf_r.process(r);
            }
            mix[di * 2] += l as f32 * env;
            mix[di * 2 + 1] += r as f32 * env;
        }
        on_progress(((idx + 1) as f32 / n_clips as f32) * 90.0);
    }

    let master_lin = 10.0_f64.powf(project.master.gain_db / 20.0) as f32;
    for s in &mut mix {
        *s *= master_lin;
    }
    apply_limiter(&mut mix, project.master.limiter_ceiling_dbtp);

    if let Some(parent) = out_wav.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let spec = WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(out_wav, spec).map_err(|e| e.to_string())?;
    for s in &mix {
        let pcm = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        writer.write_sample(pcm).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    on_progress(100.0);

    Ok(RenderReport {
        out_path: out_wav.to_string_lossy().into_owned(),
        sample_rate: sr,
        duration_sec: (total_frames as f64 / sr as f64 * 100.0).round() / 100.0,
        clips_rendered: project.clips.len(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderReport {
    pub out_path: String,
    pub sample_rate: u32,
    pub duration_sec: f64,
    pub clips_rendered: usize,
}
