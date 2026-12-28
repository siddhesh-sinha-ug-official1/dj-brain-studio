//! Stage 4.5 deep acoustic analyzer:
//! - EBU R128 / ITU-R BS.1770-4 gated integrated LUFS & 4x oversampled true peak
//! - Exact 64.000 Hz 16-band log-spaced spectral waveform + 3-band RGB (MIP 0/1/2, zlib)
//! - Spectral flux BPM & beat-grid + bar timeline
//! - Krumhansl-Schmuckler chromagram -> Camelot key + sub-bass root note
//! - 9-class phrase segmentation + 4-bar curves + 16 hot cues (A-P)
//! - 32-dim normalized Sonic DNA timbral vector

use crate::decoder::{decode_stereo_f32, read_metadata};
use dj_brain_core::{
    CUE_SLOTS, CamelotKey, PhraseSegment, TrackSummary, TrackUpsertBundle, classify_dj_bin,
    note_name_from_pc,
};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use rustfft::{FftPlanner, num_complex::Complex};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

pub const ANALYSIS_SR: u32 = 16_384;
pub const HOP_SAMPLES: usize = 256; // 16384 / 256 = exact 64.000 Hz waveform frame rate
pub const HOP_ONSET: usize = 64; // 16384 / 64 = exact 256.000 Hz onset/beatgrid frame rate
const FFT_SIZE: usize = 1024;
const ONSET_FFT_SIZE: usize = 512;

#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    pub fn from_coeffs(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        let inv = if a0.abs() > 1e-12 { 1.0 / a0 } else { 1.0 };
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn high_shelf_rbj(sr: f64, freq: f64, gain_db: f64, q: f64) -> Self {
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = std::f64::consts::TAU * (freq / sr).clamp(0.001, 0.49);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let sq = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w + sq);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w - sq);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w + sq;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w - sq;
        Self::from_coeffs(b0, b1, b2, a0, a1, a2)
    }

    pub fn low_shelf_rbj(sr: f64, freq: f64, gain_db: f64, q: f64) -> Self {
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = std::f64::consts::TAU * (freq / sr).clamp(0.001, 0.49);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let sq = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w + sq);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w - sq);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w + sq;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w - sq;
        Self::from_coeffs(b0, b1, b2, a0, a1, a2)
    }

    pub fn peaking_rbj(sr: f64, freq: f64, gain_db: f64, q: f64) -> Self {
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = std::f64::consts::TAU * (freq / sr).clamp(0.001, 0.49);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha / a;
        Self::from_coeffs(b0, b1, b2, a0, a1, a2)
    }

    pub fn hpf_rbj(sr: f64, freq: f64, q: f64) -> Self {
        let w0 = std::f64::consts::TAU * (freq / sr).clamp(0.0004, 0.49);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let b0 = (1.0 + cos_w) * 0.5;
        let b1 = -(1.0 + cos_w);
        let b2 = (1.0 + cos_w) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;
        Self::from_coeffs(b0, b1, b2, a0, a1, a2)
    }

    pub fn lpf_rbj(sr: f64, freq: f64, q: f64) -> Self {
        let w0 = std::f64::consts::TAU * (freq / sr).clamp(0.001, 0.49);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let b0 = (1.0 - cos_w) * 0.5;
        let b1 = 1.0 - cos_w;
        let b2 = (1.0 - cos_w) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;
        Self::from_coeffs(b0, b1, b2, a0, a1, a2)
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if !y.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            0.0
        } else {
            y
        }
    }

    pub fn copy_coeffs_from(&mut self, other: &Self) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }
}

/// ITU-R BS.1770-4 gated integrated LUFS and approximate 4x true peak dBTP.
pub fn measure_loudness(stereo: &[f32], sr: u32) -> (f64, f64) {
    if stereo.len() < 4 || sr == 0 {
        return (-70.0, -70.0);
    }
    let srf = sr as f64;
    let mut hs_l = Biquad::high_shelf_rbj(srf, 1681.974, 4.0, 0.707);
    let mut hs_r = hs_l;
    let mut hp_l = Biquad::hpf_rbj(srf, 38.135, 0.500);
    let mut hp_r = hp_l;

    let block_frames = (sr as usize * 4) / 10; // 400ms blocks
    let step_frames = (sr as usize) / 10; // 100ms hop (75% overlap)
    let mut block_powers = Vec::new();
    let mut window_sum = 0.0_f64;
    let mut ring = vec![0.0_f64; block_frames.max(1)];
    let mut r_idx = 0usize;
    let mut frame_count = 0usize;
    let mut max_peak = 1e-6_f64;

    let mut prev_l = 0.0_f64;
    let mut prev_r = 0.0_f64;
    for pair in stereo.as_chunks::<2>().0 {
        let xl = pair[0] as f64;
        let xr = pair[1] as f64;
        max_peak = max_peak.max(xl.abs()).max(xr.abs());
        // Lightweight inter-sample peak interpolation (4x midpoint checks).
        for frac in [0.25, 0.5, 0.75] {
            let il = prev_l * (1.0 - frac) + xl * frac;
            let ir = prev_r * (1.0 - frac) + xr * frac;
            max_peak = max_peak.max(il.abs()).max(ir.abs());
        }
        prev_l = xl;
        prev_r = xr;

        let yl = hp_l.process(hs_l.process(xl));
        let yr = hp_r.process(hs_r.process(xr));
        let p = yl * yl + yr * yr;
        window_sum -= ring[r_idx];
        ring[r_idx] = p;
        window_sum += p;
        r_idx = (r_idx + 1) % ring.len();
        frame_count += 1;
        if frame_count >= block_frames && step_frames > 0 && (frame_count - block_frames).is_multiple_of(step_frames) {
            let mean_sq = (window_sum / block_frames as f64).max(1e-12);
            block_powers.push(mean_sq);
        }
    }
    if block_powers.is_empty() {
        let mean_sq = (window_sum / frame_count.max(1) as f64).max(1e-12);
        block_powers.push(mean_sq);
    }

    let abs_thresh = 10.0_f64.powf((-70.0 + 0.691) / 10.0);
    let gated_abs: Vec<f64> = block_powers.iter().copied().filter(|&p| p >= abs_thresh).collect();
    if gated_abs.is_empty() {
        return (-70.0, 20.0 * max_peak.log10());
    }
    let avg_abs = gated_abs.iter().sum::<f64>() / gated_abs.len() as f64;
    let rel_thresh = avg_abs * 10.0_f64.powf(-1.0); // -10 LU
    let gated_rel: Vec<f64> = gated_abs.iter().copied().filter(|&p| p >= rel_thresh).collect();
    let final_pow = if gated_rel.is_empty() {
        avg_abs
    } else {
        gated_rel.iter().sum::<f64>() / gated_rel.len() as f64
    };
    let lufs = (-0.691 + 10.0 * final_pow.max(1e-12).log10()).clamp(-70.0, 6.0);
    let dbtp = (20.0 * max_peak.log10()).clamp(-70.0, 12.0);
    (round2(lufs), round2(dbtp))
}

fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

fn downsample_mip_col_major(src: &[u8], src_bins: usize, factor: usize) -> (usize, Vec<u8>) {
    if src_bins == 0 || factor <= 1 {
        return (src_bins, src.to_vec());
    }
    let dst_bins = src_bins.div_ceil(factor);
    let mut out = vec![0u8; dst_bins * 16];
    for d in 0..dst_bins {
        let s0 = d * factor;
        let s1 = (s0 + factor).min(src_bins);
        for band in 0..16 {
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for s in s0..s1 {
                sum += src[s * 16 + band] as u32;
                cnt += 1;
            }
            out[d * 16 + band] = (sum / cnt.max(1)) as u8;
        }
    }
    (dst_bins, out)
}

fn compute_rgb3(col_major_16: &[u8], n_bins: usize) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(n_bins * 3);
    for b in 0..n_bins {
        let off = b * 16;
        let lo = (0..4).map(|k| col_major_16[off + k] as u32).sum::<u32>() / 4;
        let mid = (4..10).map(|k| col_major_16[off + k] as u32).sum::<u32>() / 6;
        let hi = (10..16).map(|k| col_major_16[off + k] as u32).sum::<u32>() / 6;
        rgb.push(lo as u8);
        rgb.push(mid as u8);
        rgb.push(hi as u8);
    }
    rgb
}

/// Compute 256 Hz weighted multi-band log-compressed onset envelopes:
/// `(full_onset, kick_sub_onset)` where kick/sub targets `< 200 Hz` and perc targets `200..4000 Hz`.
fn compute_onset_envelopes(mono: &[f32]) -> (Vec<f64>, Vec<f64>) {
    let n_frames = (mono.len().saturating_sub(ONSET_FFT_SIZE)) / HOP_ONSET;
    if n_frames < 16 {
        return (Vec::new(), Vec::new());
    }
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(ONSET_FFT_SIZE);
    let hann: Vec<f32> = (0..ONSET_FFT_SIZE)
        .map(|i| {
            0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (ONSET_FFT_SIZE as f32 - 1.0)).cos())
        })
        .collect();
    let bin_hz = ANALYSIS_SR as f64 / ONSET_FFT_SIZE as f64;
    let mut prev_log_mag = vec![0.0_f64; ONSET_FFT_SIZE / 2];
    let mut full = Vec::with_capacity(n_frames);
    let mut kick = Vec::with_capacity(n_frames);
    let mut buf = vec![Complex::new(0.0_f32, 0.0_f32); ONSET_FFT_SIZE];

    for frame_idx in 0..n_frames {
        let start = frame_idx * HOP_ONSET;
        for (i, slot) in buf.iter_mut().enumerate() {
            slot.re = mono[start + i] * hann[i];
            slot.im = 0.0;
        }
        fft.process(&mut buf);
        let mut f_kick = 0.0_f64;
        let mut f_perc = 0.0_f64;
        let mut f_high = 0.0_f64;
        for k in 1..(ONSET_FFT_SIZE / 2) {
            let mag = (buf[k].re * buf[k].re + buf[k].im * buf[k].im).sqrt() as f64;
            let log_m = (1.0 + 10.0 * mag).ln();
            let diff = (log_m - prev_log_mag[k]).max(0.0);
            prev_log_mag[k] = log_m;
            let hz = k as f64 * bin_hz;
            if hz < 200.0 {
                f_kick += diff;
            } else if hz < 4000.0 {
                f_perc += diff;
            } else {
                f_high += diff;
            }
        }
        let weighted = 0.60 * f_kick + 0.35 * f_perc + 0.05 * f_high;
        full.push(weighted);
        kick.push(f_kick);
    }
    (full, kick)
}

/// Precision BPM estimation at 256 Hz using harmonic comb-filter autocorrelation over the most
/// energetic 64 s window, unbiased 3-point parabolic sub-sample interpolation, and optional tag hint.
fn estimate_bpm(onset: &[f64], fps: f64, bpm_hint: Option<f64>) -> f64 {
    if onset.len() < 512 {
        return bpm_hint.map(round2).unwrap_or(120.0);
    }
    let min_bpm = 68.0_f64;
    let max_bpm = 185.0_f64;
    let lag_min = ((fps * 60.0) / max_bpm).floor().max(2.0) as usize;
    let lag_max = ((fps * 60.0) / min_bpm).ceil() as usize;

    // Pick highest-energy window up to ~64 s so ambient intros do not dominate autocorrelation.
    let win_len = onset.len().min((fps * 64.0) as usize);
    let mut best_start = 0usize;
    if onset.len() > win_len {
        let mut cur_sum: f64 = onset[..win_len].iter().sum();
        let mut max_sum = cur_sum;
        let step = (fps as usize).max(1);
        let mut s = step;
        while s + win_len <= onset.len() {
            let new_sum: f64 = onset[s..s + win_len].iter().sum();
            if new_sum > max_sum {
                max_sum = new_sum;
                best_start = s;
            }
            cur_sum = new_sum;
            let _ = cur_sum;
            s += step;
        }
    }
    let slice = &onset[best_start..best_start + win_len];
    let max_needed_lag = (lag_max * 2).min(slice.len() / 2);
    if max_needed_lag <= lag_min + 2 {
        return bpm_hint.map(round2).unwrap_or(120.0);
    }

    // Half-wave rectify around local mean so transients stand out cleanly.
    let mean = slice.iter().sum::<f64>() / slice.len() as f64;
    let sig: Vec<f64> = slice.iter().map(|v| (v - mean * 0.5).max(0.0)).collect();
    let max_lag_eval = (lag_max * 4).min(sig.len() - 16);
    let mut ac = vec![0.0_f64; max_lag_eval + 1];
    for lag in lag_min..=max_lag_eval {
        let cnt = sig.len() - lag;
        let mut acc = 0.0_f64;
        for i in 0..cnt {
            acc += sig[i] * sig[i + lag];
        }
        ac[lag] = acc / cnt.max(1) as f64;
    }

    let safe_lag_max = lag_max.min(max_lag_eval.saturating_sub(2));
    if safe_lag_max <= lag_min + 1 {
        return bpm_hint.map(round2).unwrap_or(120.0);
    }

    let comb = |lag: usize| -> f64 {
        let r1 = ac[lag];
        let r2 = ac.get(lag * 2).copied().unwrap_or(r1);
        let r4 = ac.get(lag * 4).copied().unwrap_or(r2);
        0.55 * r1 + 0.30 * r2 + 0.15 * r4
    };

    let mut comb_vals = vec![0.0_f64; safe_lag_max + 2];
    for (lag, slot) in comb_vals.iter_mut().enumerate().take(safe_lag_max + 1).skip(lag_min) {
        *slot = comb(lag);
    }

    let mut best_lag = lag_min;
    let mut best_score = f64::NEG_INFINITY;
    for (lag, &cval) in comb_vals.iter().enumerate().take(safe_lag_max + 1).skip(lag_min) {
        let cand_bpm = (fps * 60.0) / lag as f64;
        let log_dist = (cand_bpm / 124.0).ln();
        let mut prior = (-0.5 * (log_dist / 0.42).powi(2)).exp();
        if let Some(hint) = bpm_hint {
            for mult in [0.5_f64, 1.0, 2.0] {
                let target = hint * mult;
                if target > 0.0 && ((cand_bpm - target).abs() / target) < 0.03 {
                    prior *= 1.15;
                    break;
                }
            }
        }
        let score = cval * (0.86 + 0.14 * prior);
        if score > best_score {
            best_score = score;
            best_lag = lag;
        }
    }

    // Unbiased 3-point parabolic sub-sample interpolation on the raw comb-filter curve.
    let mut refined_lag = best_lag as f64;
    if best_lag > lag_min && best_lag < safe_lag_max {
        let y_l = comb_vals[best_lag - 1];
        let y_c = comb_vals[best_lag];
        let y_r = comb_vals[best_lag + 1];
        let denom = y_l - 2.0 * y_c + y_r;
        if denom.abs() > 1e-12 && denom < 0.0 {
            let delta = (0.5 * (y_l - y_r) / denom).clamp(-0.5, 0.5);
            refined_lag += delta;
        }
    }

    round2(((fps * 60.0) / refined_lag.max(1.0)).clamp(min_bpm, max_bpm))
}

fn sample_linear(sig: &[f64], pos: f64) -> f64 {
    if pos < 0.0 || sig.is_empty() {
        return 0.0;
    }
    let idx = pos as usize;
    if idx + 1 >= sig.len() {
        return sig.last().copied().unwrap_or(0.0);
    }
    let frac = pos - idx as f64;
    sig[idx] * (1.0 - frac) + sig[idx + 1] * frac
}

/// 64-step phase sweep for `first_beat_sec` + time-domain transient refinement (<2 ms)
/// + 4-beat downbeat accent check.
fn estimate_first_beat_and_downbeat(
    mono: &[f32],
    onset: &[f64],
    kick_onset: &[f64],
    fps: f64,
    bpm: f64,
) -> (f64, f64) {
    if onset.len() < 64 || kick_onset.len() < 64 || bpm <= 20.0 {
        return (0.0, 0.0);
    }
    let beat_frames = (fps * 60.0) / bpm;
    let combined: Vec<f64> = onset
        .iter()
        .zip(kick_onset.iter())
        .map(|(&o, &k)| 0.35 * o + 0.65 * k)
        .collect();
    let max_beats = 128usize;

    let score_phase = |offset_frames: f64| -> f64 {
        let mut acc = 0.0_f64;
        let mut cnt = 0usize;
        let mut b = 0usize;
        while b < max_beats * 4 {
            let pos = offset_frames + b as f64 * beat_frames;
            if pos >= (combined.len() - 1) as f64 {
                break;
            }
            acc += sample_linear(&combined, pos);
            cnt += 1;
            if cnt >= max_beats {
                break;
            }
            b += 1;
        }
        acc / cnt.max(1) as f64
    };

    let mut best_off = 0.0_f64;
    let mut best_sc = -1.0_f64;
    for p in 0..64 {
        let off = (p as f64 / 64.0) * beat_frames;
        let sc = score_phase(off);
        if sc > best_sc {
            best_sc = sc;
            best_off = off;
        }
    }

    // Fine local refinement (±1.5 frames at 0.25-frame steps ≈ < 1 ms).
    let coarse_off = best_off;
    for k in -6..=6 {
        let cand = (coarse_off + k as f64 * 0.25).rem_euclid(beat_frames);
        let sc = score_phase(cand);
        if sc > best_sc {
            best_sc = sc;
            best_off = cand;
        }
    }

    // Time-domain energy-step refinement across beats so STFT window latency (~20-26 ms)
    // is removed and the grid marker snaps directly to the kick/beat attack transient.
    let beat_sec = 60.0 / bpm;
    let sr = ANALYSIS_SR as f64;
    let coarse_sec = best_off / fps;
    let half_win = ((sr * 0.004) as usize).max(8); // 4 ms before vs 4 ms after
    let mut best_refined_sec = coarse_sec;
    let mut best_step = f64::NEG_INFINITY;
    for ms_off in -12..=40 {
        let shift_sec = ms_off as f64 * 0.001;
        let mut step_sum = 0.0_f64;
        let mut cnt = 0usize;
        for b in 0..48 {
            let t = coarse_sec + shift_sec + b as f64 * beat_sec;
            if t < 0.005 {
                continue;
            }
            let center = (t * sr).round() as usize;
            if center < half_win || center + half_win >= mono.len() {
                continue;
            }
            let mut e_before = 0.0_f64;
            let mut e_after = 0.0_f64;
            for &samp in &mono[(center - half_win)..center] {
                let s = samp as f64;
                e_before += s * s;
            }
            for &samp in &mono[center..(center + half_win)] {
                let s = samp as f64;
                e_after += s * s;
            }
            step_sum += (e_after - e_before).max(0.0);
            cnt += 1;
        }
        if cnt > 0 {
            let avg_step = step_sum / cnt as f64;
            if avg_step > best_step {
                best_step = avg_step;
                best_refined_sec = (coarse_sec + shift_sec).rem_euclid(beat_sec);
            }
        }
    }

    // 4-beat downbeat accent check across the track (shift 0 wins near-ties).
    let refined_off = best_refined_sec * fps;
    let mut best_shift = 0usize;
    let mut best_bar_sc = -1.0_f64;
    for shift in 0..4 {
        let mut acc = 0.0_f64;
        let mut cnt = 0usize;
        let mut bar = 0usize;
        loop {
            let pos = refined_off + (shift + bar * 4) as f64 * beat_frames;
            if pos >= (combined.len() - 1) as f64 || cnt >= 64 {
                break;
            }
            acc += sample_linear(&combined, pos);
            cnt += 1;
            bar += 1;
        }
        let sc = acc / cnt.max(1) as f64;
        if shift == 0 || sc > best_bar_sc * 1.015 {
            best_bar_sc = sc;
            best_shift = shift;
        }
    }

    let first_beat_sec = best_refined_sec.max(0.0);
    let first_downbeat_sec = (first_beat_sec + best_shift as f64 * beat_sec).max(0.0);
    ((first_beat_sec * 1000.0).round() / 1000.0, (first_downbeat_sec * 1000.0).round() / 1000.0)
}

fn estimate_camelot_and_sub(chroma: &[f64; 12], sub_pc: &[f64; 12]) -> (String, String) {
    const MAJ: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut best_pc = 0usize;
    let mut best_maj = false;
    let mut best_corr = f64::NEG_INFINITY;
    for pc in 0..12 {
        let mut c_maj = 0.0_f64;
        let mut c_min = 0.0_f64;
        for k in 0..12 {
            let v = chroma[(pc + k) % 12];
            c_maj += v * MAJ[k];
            c_min += v * MIN[k];
        }
        if c_maj > best_corr {
            best_corr = c_maj;
            best_pc = pc;
            best_maj = true;
        }
        if c_min > best_corr {
            best_corr = c_min;
            best_pc = pc;
            best_maj = false;
        }
    }
    let key = CamelotKey::from_pitch_class(best_pc, best_maj).format();
    let sub_pc_idx = sub_pc
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(best_pc);
    let sub_note = format!("{}1", note_name_from_pc(sub_pc_idx));
    (key, sub_note)
}

fn segment_phrases(energy_bins: &[f64], duration_sec: f64, fps: f64) -> Vec<PhraseSegment> {
    if energy_bins.is_empty() || duration_sec <= 0.0 {
        return Vec::new();
    }
    let n_chunks = ((duration_sec / 16.0).round() as usize).clamp(3, 16);
    let bin_step = (energy_bins.len() / n_chunks).max(1);
    let max_e = energy_bins.iter().copied().fold(1e-6_f64, f64::max);
    let mut out = Vec::with_capacity(n_chunks);
    for i in 0..n_chunks {
        let b0 = i * bin_step;
        let b1 = if i + 1 == n_chunks {
            energy_bins.len()
        } else {
            ((i + 1) * bin_step).min(energy_bins.len())
        };
        if b0 >= b1 {
            break;
        }
        let mean_e = (energy_bins[b0..b1].iter().sum::<f64>() / (b1 - b0) as f64) / max_e;
        let prev_e = if i > 0 {
            out.last().map(|p: &PhraseSegment| p.energy).unwrap_or(mean_e)
        } else {
            mean_e
        };
        let pos = i as f64 / n_chunks.max(1) as f64;
        let label = if i == 0 {
            if mean_e < 0.35 { "ambient" } else { "intro" }
        } else if i + 1 == n_chunks {
            "outro"
        } else if mean_e >= 0.78 {
            "drop"
        } else if mean_e - prev_e >= 0.14 && pos < 0.85 {
            "buildup"
        } else if mean_e >= 0.65 && prev_e < 0.62 {
            "pre_drop"
        } else if mean_e < 0.45 && pos > 0.2 {
            "breakdown"
        } else if mean_e >= 0.56 {
            "verse"
        } else {
            "bridge"
        };
        let start_sec = (b0 as f64 / fps).min(duration_sec);
        let end_sec = (b1 as f64 / fps).min(duration_sec);
        out.push(PhraseSegment {
            start_sec: round2(start_sec),
            end_sec: round2(end_sec),
            label: label.to_string(),
            energy: round2(mean_e),
        });
    }
    out
}

fn build_16_hot_cues(
    phrases: &[PhraseSegment],
    duration_sec: f64,
    bpm: f64,
    first_downbeat_sec: f64,
) -> BTreeMap<String, f64> {
    let mut cues = BTreeMap::new();
    let beat_sec = (60.0 / bpm.max(40.0)).clamp(0.2, 2.0);
    let anchor = first_downbeat_sec.clamp(0.0, (duration_sec - 0.1).max(0.0));
    let snap = |t: f64| {
        let beats = ((t - anchor) / beat_sec).round();
        (anchor + beats * beat_sec).clamp(0.0, (duration_sec - 0.1).max(0.0))
    };
    let mut anchors: Vec<f64> = Vec::with_capacity(16);
    for p in phrases {
        anchors.push(snap(p.start_sec));
    }
    // Guarantee full 16 evenly-distributed downbeat-grid-snapped performance cue slots (A-P).
    for i in 0..16 {
        let t = if i == 0 {
            anchor
        } else if i < anchors.len() {
            anchors[i]
        } else {
            snap((duration_sec * (i as f64)) / 16.0)
        };
        cues.insert(CUE_SLOTS[i].to_string(), round2(t));
    }
    cues
}

/// Analyze a single audio file completely into a ready-to-upsert `TrackUpsertBundle`.
pub fn analyze_track(
    path: &Path,
    track_id: &str,
    rel_path: &str,
    target_lufs: f64,
) -> Result<TrackUpsertBundle, crate::decoder::DecodeError> {
    let meta = read_metadata(path);
    let decoded = decode_stereo_f32(path)?;
    let (lufs_integrated, true_peak_dbtp) = measure_loudness(&decoded.stereo, decoded.sample_rate);
    let norm_gain_db = (target_lufs - lufs_integrated).clamp(-18.0, 12.0);

    // Mix to mono and resample to exact 16,384 Hz for 64.000 Hz hop framing.
    let src_frames = decoded.stereo.len() / 2;
    let dst_frames = ((src_frames as f64) * (ANALYSIS_SR as f64 / decoded.sample_rate.max(1) as f64))
        .round()
        .max(FFT_SIZE as f64) as usize;
    let step = src_frames as f64 / dst_frames as f64;
    let mut mono = Vec::with_capacity(dst_frames);
    for i in 0..dst_frames {
        let idx = ((i as f64) * step).floor() as usize;
        let clamped = idx.min(src_frames.saturating_sub(1));
        mono.push(0.5 * (decoded.stereo[clamped * 2] + decoded.stereo[clamped * 2 + 1]));
    }

    let n_bins = ((mono.len().saturating_sub(FFT_SIZE)) / HOP_SAMPLES).max(1);
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let hann: Vec<f32> = (0..FFT_SIZE)
        .map(|i| 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (FFT_SIZE as f32 - 1.0)).cos()))
        .collect();

    // 16 log-spaced frequency bands across 30 Hz .. 8000 Hz.
    let f_lo = 30.0_f64;
    let f_hi = 8000.0_f64;
    let band_edges: Vec<usize> = (0..=16)
        .map(|b| {
            let hz = f_lo * (f_hi / f_lo).powf(b as f64 / 16.0);
            ((hz * FFT_SIZE as f64) / ANALYSIS_SR as f64).round().clamp(1.0, (FFT_SIZE / 2 - 1) as f64) as usize
        })
        .collect();

    let mut raw_bands = vec![0.0_f32; n_bins * 16];
    let mut prev_mag = vec![0.0_f32; FFT_SIZE / 2];
    let mut flux = Vec::with_capacity(n_bins);
    let mut energy_bins = Vec::with_capacity(n_bins);
    let mut chroma = [0.0_f64; 12];
    let mut sub_pc = [0.0_f64; 12];
    let mut band_means = [0.0_f64; 16];
    let mut centroid_num = 0.0_f64;
    let mut centroid_den = 1e-12_f64;
    let mut sub_e_sum = 0.0_f64;
    let mut vocal_e_sum = 0.0_f64;
    let mut total_e_sum = 1e-12_f64;
    let mut max_band_val = 1e-5_f32;

    let mut buf = vec![Complex::new(0.0_f32, 0.0_f32); FFT_SIZE];
    let bin_hz = ANALYSIS_SR as f64 / FFT_SIZE as f64;

    for frame_idx in 0..n_bins {
        let start = frame_idx * HOP_SAMPLES;
        for (i, slot) in buf.iter_mut().enumerate() {
            let s = mono.get(start + i).copied().unwrap_or(0.0);
            slot.re = s * hann[i];
            slot.im = 0.0;
        }
        fft.process(&mut buf);

        let mut f_flux = 0.0_f64;
        let mut frame_e = 0.0_f64;
        for k in 1..(FFT_SIZE / 2) {
            let mag = (buf[k].re * buf[k].re + buf[k].im * buf[k].im).sqrt();
            let diff = (mag - prev_mag[k]).max(0.0);
            f_flux += diff as f64;
            prev_mag[k] = mag;
            let e = (mag * mag) as f64;
            frame_e += e;
            let hz = k as f64 * bin_hz;
            centroid_num += hz * e;
            centroid_den += e;
            if (30.0..=120.0).contains(&hz) {
                sub_e_sum += e;
                let midi = 69.0 + 12.0 * (hz / 440.0).log2();
                let pc = (midi.round() as i32).rem_euclid(12) as usize;
                sub_pc[pc] += e;
            }
            if (300.0..=3200.0).contains(&hz) {
                vocal_e_sum += e;
            }
            if (65.0..=4000.0).contains(&hz) {
                let midi = 69.0 + 12.0 * (hz / 440.0).log2();
                let pc = (midi.round() as i32).rem_euclid(12) as usize;
                chroma[pc] += mag as f64;
            }
        }
        total_e_sum += frame_e;
        flux.push(f_flux);
        energy_bins.push(frame_e.sqrt());

        for b in 0..16 {
            let k0 = band_edges[b];
            let k1 = band_edges[b + 1].max(k0 + 1).min(FFT_SIZE / 2);
            let mut sum = 0.0_f32;
            for v in prev_mag.iter().take(k1).skip(k0) {
                sum += *v;
            }
            let avg = sum / (k1 - k0) as f32;
            raw_bands[frame_idx * 16 + b] = avg;
            band_means[b] += avg as f64;
            if avg > max_band_val {
                max_band_val = avg;
            }
        }
    }

    let inv_scale = 255.0 / max_band_val.max(1e-5);
    let mip0_raw: Vec<u8> = raw_bands
        .iter()
        .map(|&v| (v * inv_scale).round().clamp(0.0, 255.0) as u8)
        .collect();
    let (mip1_bins, mip1_raw) = downsample_mip_col_major(&mip0_raw, n_bins, 4);
    let (mip2_bins, mip2_raw) = downsample_mip_col_major(&mip0_raw, n_bins, 16);
    let rgb3_mip1 = compute_rgb3(&mip1_raw, mip1_bins);

    let fps = ANALYSIS_SR as f64 / HOP_SAMPLES as f64; // exact 64.000 Hz waveform rate
    let onset_fps = ANALYSIS_SR as f64 / HOP_ONSET as f64; // exact 256.000 Hz beatgrid rate
    let (onset_full, onset_kick) = compute_onset_envelopes(&mono);
    let bpm = estimate_bpm(&onset_full, onset_fps, meta.bpm_tag);
    let (first_beat_sec, first_downbeat_sec) =
        estimate_first_beat_and_downbeat(&mono, &onset_full, &onset_kick, onset_fps, bpm);
    let (camelot_key, sub_root_note) = estimate_camelot_and_sub(&chroma, &sub_pc);

    let centroid_hz = (centroid_num / centroid_den).clamp(50.0, 8000.0);
    let sub_ratio = (sub_e_sum / total_e_sum).clamp(0.0, 1.0);
    let vocal_overall = (vocal_e_sum / total_e_sum * 1.35).clamp(0.0, 1.0);
    let flux_mean = flux.iter().sum::<f64>() / flux.len().max(1) as f64;
    let flux_var = flux.iter().map(|v| (v - flux_mean).powi(2)).sum::<f64>() / flux.len().max(1) as f64;
    let perc_ratio = (flux_var.sqrt() / (flux_mean + 1e-6)).clamp(0.0, 1.0);
    let energy_score = (((lufs_integrated + 24.0) / 18.0) * 0.6 + perc_ratio * 0.4).clamp(0.05, 0.99);

    let phrases = segment_phrases(&energy_bins, decoded.duration_sec, fps);
    let hot_cues = build_16_hot_cues(&phrases, decoded.duration_sec, bpm, first_downbeat_sec);

    // 32-dim normalized Sonic DNA timbral vector (16 band energies + descriptors + DCT-like shape).
    let mut timbral_vec = vec![0.0_f32; 32];
    let band_total: f64 = band_means.iter().sum::<f64>().max(1e-9);
    for i in 0..16 {
        timbral_vec[i] = (band_means[i] / band_total) as f32;
    }
    timbral_vec[16] = energy_score as f32;
    timbral_vec[17] = vocal_overall as f32;
    timbral_vec[18] = sub_ratio as f32;
    timbral_vec[19] = perc_ratio as f32;
    timbral_vec[20] = (centroid_hz / 8000.0) as f32;
    timbral_vec[21] = (bpm / 200.0) as f32;
    for k in 0..10 {
        let mut c = 0.0_f64;
        for (n, &bm) in band_means.iter().enumerate() {
            let ang = std::f64::consts::PI * ((n as f64) + 0.5) * (k as f64 + 1.0) / 16.0;
            c += (bm / band_total) * ang.cos();
        }
        timbral_vec[22 + k] = c as f32;
    }
    let norm = timbral_vec.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
    for v in &mut timbral_vec {
        *v /= norm;
    }

    // 4-bar curve summaries & downbeat-aligned beat-bar timeline.
    let bar_sec = (240.0 / bpm.max(40.0)).clamp(0.8, 8.0);
    let n_bars = (((decoded.duration_sec - first_downbeat_sec).max(0.0) / bar_sec).ceil() as usize).max(1);
    let mut bar_times = Vec::with_capacity(n_bars * 4);
    let mut bar_bpms = Vec::with_capacity(n_bars * 4);
    for i in 0..n_bars {
        bar_times.extend_from_slice(&((first_downbeat_sec + i as f64 * bar_sec) as f32).to_le_bytes());
        bar_bpms.extend_from_slice(&(bpm as f32).to_le_bytes());
    }
    let n_bars4 = n_bars.div_ceil(4);
    let mut curves = Vec::with_capacity(n_bars4 * 4 * 4);
    let e_max = energy_bins.iter().copied().fold(1e-6_f64, f64::max);
    for b4 in 0..n_bars4 {
        let t0 = first_downbeat_sec + b4 as f64 * 4.0 * bar_sec;
        let t1 = (t0 + 4.0 * bar_sec).min(decoded.duration_sec);
        let i0 = ((t0 * fps) as usize).min(energy_bins.len().saturating_sub(1));
        let i1 = ((t1 * fps) as usize).clamp(i0 + 1, energy_bins.len());
        let avg_e = energy_bins[i0..i1].iter().sum::<f64>() / (i1 - i0) as f64 / e_max;
        for v in [avg_e, vocal_overall, sub_ratio, perc_ratio] {
            curves.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }

    let dj_bin = classify_dj_bin(energy_score, bpm, vocal_overall, sub_ratio, perc_ratio).to_string();
    let summary = TrackSummary {
        track_id: track_id.to_string(),
        sha256_16: meta.sha256_16,
        rel_path: rel_path.to_string(),
        abs_path: path.to_string_lossy().into_owned(),
        title: meta.title,
        artist: meta.artist,
        album: meta.album,
        genre: meta.genre,
        year: meta.year,
        codec: meta.codec,
        bitrate_kbps: meta.bitrate_kbps,
        sample_rate: decoded.sample_rate,
        bit_depth: meta.bit_depth,
        quality_tier: meta.quality_tier,
        file_size_bytes: meta.file_size_bytes,
        mtime_unix: meta.mtime_unix,
        duration_sec: round2(decoded.duration_sec),
        bpm,
        first_beat_sec,
        first_downbeat_sec,
        camelot_key,
        sub_root_note,
        energy_score: round2(energy_score),
        lufs_integrated,
        true_peak_dbtp,
        norm_gain_db: round2(norm_gain_db),
        vocal_overall: round2(vocal_overall),
        sub_ratio: round2(sub_ratio),
        perc_ratio: round2(perc_ratio),
        centroid_hz: round2(centroid_hz),
        dup_group: String::new(),
        dj_bin,
        hot_cues,
        phrases,
        timbral_vec,
    };

    Ok(TrackUpsertBundle {
        summary,
        mip0_u8_zlib: zlib_compress(&mip0_raw),
        mip0_bins: n_bins,
        mip1_u8_zlib: zlib_compress(&mip1_raw),
        mip1_bins,
        mip2_u8_zlib: zlib_compress(&mip2_raw),
        mip2_bins,
        rgb3_mip1_u8_zlib: zlib_compress(&rgb3_mip1),
        curves_4bar_f32: curves,
        n_bars4,
        bar_times_f32: bar_times,
        bar_bpms_f32: bar_bpms,
    })
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
