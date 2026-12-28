//! Real-time zero-allocation DSP primitives for the 4-deck DJ engine:
//! - LR4 3-band full-kill isolator EQ (`260 Hz` / `2600 Hz`)
//! - Bipolar Color FX filter (`-1.0` LPF <-> `0.0` bypass <-> `+1.0` HPF)
//! - Lossless 4-stem isolator (`VOC`, `MEL`, `BAS`, `DRM`) via LR4 + M/S separation
//! - Pre-allocated Signalsmith Stretch real-time pitch-preserving time-stretcher
//! - Tempo-synced Master Beat FX unit (`Off`, `Echo`, `Reverb`, `Flanger`)

use dj_brain_dsp::Biquad;
use signalsmith_stretch_rust::{Config as StretchConfig, Stretcher};

/// Fixed planar scratch buffer cap for real-time time-stretching (zero heap alloc in callback).
pub const MAX_STRETCH_IN: usize = 4096;
pub const MAX_STRETCH_OUT: usize = 2048;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    if db <= -59.0 {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}

/// 2-stage Linkwitz-Riley 24 dB/oct stereo crossover node (`Q = 0.7071` x 2).
#[derive(Clone, Copy)]
struct Lr4Stereo {
    lp1_l: Biquad,
    lp2_l: Biquad,
    lp1_r: Biquad,
    lp2_r: Biquad,
    hp1_l: Biquad,
    hp2_l: Biquad,
    hp1_r: Biquad,
    hp2_r: Biquad,
}

impl Lr4Stereo {
    fn new(sr: f64, fc: f64) -> Self {
        let lp = Biquad::lpf_rbj(sr, fc, std::f64::consts::FRAC_1_SQRT_2);
        let hp = Biquad::hpf_rbj(sr, fc, std::f64::consts::FRAC_1_SQRT_2);
        Self {
            lp1_l: lp,
            lp2_l: lp,
            lp1_r: lp,
            lp2_r: lp,
            hp1_l: hp,
            hp2_l: hp,
            hp1_r: hp,
            hp2_r: hp,
        }
    }

    #[inline]
    fn split(&mut self, l: f64, r: f64) -> ((f64, f64), (f64, f64)) {
        let lo_l = self.lp2_l.process(self.lp1_l.process(l));
        let lo_r = self.lp2_r.process(self.lp1_r.process(r));
        let hi_l = self.hp2_l.process(self.hp1_l.process(l));
        let hi_r = self.hp2_r.process(self.hp1_r.process(r));
        ((lo_l, lo_r), (hi_l, hi_r))
    }
}

/// Per-deck real-time isolator EQ + 4-stem M/S isolator + bipolar Color FX filter.
pub struct DeckDspChain {
    sr: f64,
    // 3-band EQ isolator (260 Hz / 2600 Hz LR4)
    eq_lo_split: Lr4Stereo,
    eq_hi_split: Lr4Stereo,
    // 4-stem isolator (240 Hz / 3200 Hz LR4 + M/S vocal/melody separation)
    stem_lo_split: Lr4Stereo,
    stem_hi_split: Lr4Stereo,
    // Smoothed linear gains (prevents zipper noise on rapid twists or kills)
    g_lo: f32,
    g_mid: f32,
    g_hi: f32,
    g_stems: [f32; 4], // [VOC, MEL, BAS, DRM]
    // Bipolar Color FX filter
    last_filter: f32,
    cfx_l: Biquad,
    cfx_r: Biquad,
    // Crossfader "Filter Fade" helper filter
    cf_flt_l: Biquad,
    cf_flt_r: Biquad,
    last_cf_flt: f32,
    // 4 ms de-click fade-in counter after seek / cue / loop wrap
    fade_len: usize,
    fade_rem: usize,
}

impl DeckDspChain {
    pub fn new(sr: f64) -> Self {
        let safe_sr = sr.max(8000.0);
        Self {
            sr: safe_sr,
            eq_lo_split: Lr4Stereo::new(safe_sr, 260.0),
            eq_hi_split: Lr4Stereo::new(safe_sr, 2600.0),
            stem_lo_split: Lr4Stereo::new(safe_sr, 240.0),
            stem_hi_split: Lr4Stereo::new(safe_sr, 3200.0),
            g_lo: 1.0,
            g_mid: 1.0,
            g_hi: 1.0,
            g_stems: [1.0; 4],
            last_filter: 0.0,
            cfx_l: Biquad::identity(),
            cfx_r: Biquad::identity(),
            cf_flt_l: Biquad::identity(),
            cf_flt_r: Biquad::identity(),
            last_cf_flt: 0.0,
            fade_len: ((safe_sr * 0.004) as usize).max(16),
            fade_rem: 0,
        }
    }

    pub fn trigger_declick(&mut self) {
        self.fade_rem = self.fade_len;
    }

    pub fn update_color_filter(&mut self, filter_val: f32) {
        let fv = filter_val.clamp(-1.0, 1.0);
        if (fv - self.last_filter).abs() > 0.008 {
            let f = if fv.abs() < 0.03 {
                Biquad::identity()
            } else if fv < 0.0 {
                // Smooth exponential LPF sweep: 18 kHz -> 120 Hz
                let t = (-fv - 0.03) / 0.97;
                let fc = 18_000.0 * (120.0_f64 / 18_000.0).powf(t as f64);
                Biquad::lpf_rbj(self.sr, fc, 1.05)
            } else {
                // Smooth exponential HPF sweep: 25 Hz -> 8 kHz
                let t = (fv - 0.03) / 0.97;
                let fc = 25.0 * (8_000.0_f64 / 25.0).powf(t as f64);
                Biquad::hpf_rbj(self.sr, fc, 1.05)
            };
            self.cfx_l.copy_coeffs_from(&f);
            self.cfx_r.copy_coeffs_from(&f);
            self.last_filter = fv;
        }
    }

    pub fn update_cf_hpf(&mut self, hpf_amount: f32) {
        let amt = hpf_amount.clamp(0.0, 1.0);
        if (amt - self.last_cf_flt).abs() > 0.015 {
            let f = if amt < 0.02 {
                Biquad::identity()
            } else {
                let fc = 25.0 * (2_400.0_f64 / 25.0).powf(amt as f64);
                Biquad::hpf_rbj(self.sr, fc, 0.707)
            };
            self.cf_flt_l.copy_coeffs_from(&f);
            self.cf_flt_r.copy_coeffs_from(&f);
            self.last_cf_flt = amt;
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        target_eq_lo: f32,
        target_eq_mid: f32,
        target_eq_hi: f32,
        target_stems: [f32; 4],
    ) -> (f32, f32) {
        const SMOOTH: f32 = 0.012;
        self.g_lo += (target_eq_lo - self.g_lo) * SMOOTH;
        self.g_mid += (target_eq_mid - self.g_mid) * SMOOTH;
        self.g_hi += (target_eq_hi - self.g_hi) * SMOOTH;
        for i in 0..4 {
            self.g_stems[i] += (target_stems[i] - self.g_stems[i]) * SMOOTH;
        }

        // Step 1: 4-stem M/S + LR4 isolator (unity when all 4 stems = 1.0).
        let stems_bypass = (self.g_stems[0] - 1.0).abs() < 0.002
            && (self.g_stems[1] - 1.0).abs() < 0.002
            && (self.g_stems[2] - 1.0).abs() < 0.002
            && (self.g_stems[3] - 1.0).abs() < 0.002;
        let (sl, sr) = if stems_bypass {
            (in_l as f64, in_r as f64)
        } else {
            let ((bas_l, bas_r), (hi1_l, hi1_r)) = self.stem_lo_split.split(in_l as f64, in_r as f64);
            let ((mid_l, mid_r), (drm_l, drm_r)) = self.stem_hi_split.split(hi1_l, hi1_r);
            let m = 0.5 * (mid_l + mid_r); // center vocal stem
            let s = 0.5 * (mid_l - mid_r); // side melody/synth stem
            let gv = self.g_stems[0] as f64;
            let gm = self.g_stems[1] as f64;
            let gb = self.g_stems[2] as f64;
            let gd = self.g_stems[3] as f64;
            let l_out = gb * bas_l + (gv * m + gm * s) + gd * drm_l;
            let r_out = gb * bas_r + (gv * m - gm * s) + gd * drm_r;
            (l_out, r_out)
        };

        // Step 2: 3-band full-kill LR4 isolator EQ.
        let eq_bypass = (self.g_lo - 1.0).abs() < 0.002
            && (self.g_mid - 1.0).abs() < 0.002
            && (self.g_hi - 1.0).abs() < 0.002;
        let (el, er) = if eq_bypass {
            (sl, sr)
        } else {
            let ((lo_l, lo_r), (mid_hi_l, mid_hi_r)) = self.eq_lo_split.split(sl, sr);
            let ((mid_l, mid_r), (hi_l, hi_r)) = self.eq_hi_split.split(mid_hi_l, mid_hi_r);
            let l_eq = lo_l * self.g_lo as f64 + mid_l * self.g_mid as f64 + hi_l * self.g_hi as f64;
            let r_eq = lo_r * self.g_lo as f64 + mid_r * self.g_mid as f64 + hi_r * self.g_hi as f64;
            (l_eq, r_eq)
        };

        // Step 3: Bipolar Color FX filter + Crossfader Filter-Fade HPF.
        let mut fl = self.cf_flt_l.process(self.cfx_l.process(el)) as f32;
        let mut fr = self.cf_flt_r.process(self.cfx_r.process(er)) as f32;

        // Step 4: Smooth 4 ms fade-in after jumps/loop wraps.
        if self.fade_rem > 0 {
            let gain = 1.0 - (self.fade_rem as f32 / self.fade_len as f32);
            fl *= gain;
            fr *= gain;
            self.fade_rem -= 1;
        }
        (fl, fr)
    }
}

/// Pre-allocated Signalsmith Stretch wrapper for zero-allocation real-time Key Lock & Key Shift.
pub struct RealTimeDeckStretcher {
    stretcher: Stretcher,
    in_l: Vec<f32>,
    in_r: Vec<f32>,
    out_l: Vec<f32>,
    out_r: Vec<f32>,
    in_accum: f64,
    last_semitones: f32,
}

impl RealTimeDeckStretcher {
    pub fn new(sr: u32) -> Self {
        let safe_sr = sr.max(8000);
        let cfg = StretchConfig::from_cheaper_preset(2, safe_sr);
        let stretcher = Stretcher::new(cfg);
        Self {
            stretcher,
            in_l: vec![0.0_f32; MAX_STRETCH_IN],
            in_r: vec![0.0_f32; MAX_STRETCH_IN],
            out_l: vec![0.0_f32; MAX_STRETCH_OUT],
            out_r: vec![0.0_f32; MAX_STRETCH_OUT],
            in_accum: 0.0,
            last_semitones: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.stretcher.reset();
        self.in_accum = 0.0;
    }

    pub fn set_key_shift_semitones(&mut self, semitones: f32) {
        let st = semitones.clamp(-12.0, 12.0);
        if (st - self.last_semitones).abs() > 0.01 {
            self.stretcher.set_transpose_semitones(st, 0.0);
            self.last_semitones = st;
        }
    }

    /// Process one audio block reading from interleaved stereo `pcm` starting at `pos` frames.
    /// Returns `(new_pos, reached_end, wrapped_loop)`.
    #[allow(clippy::too_many_arguments)]
    pub fn process_block(
        &mut self,
        pcm: &[f32],
        max_frames: usize,
        mut pos: f64,
        rate: f64,
        out_frames: usize,
        loop_range: Option<(f64, f64)>,
    ) -> (f64, bool, bool) {
        let out_n = out_frames.min(MAX_STRETCH_OUT);
        let desired_in = self.in_accum + out_n as f64 * rate;
        let in_n = (desired_in.floor() as usize).clamp(0, MAX_STRETCH_IN);
        self.in_accum = desired_in - in_n as f64;

        let mut reached_end = false;
        let mut wrapped_loop = false;
        let mut cur_idx = pos.max(0.0);

        for i in 0..in_n {
            if let Some((ls, le)) = loop_range
                && le > ls + 0.05
                && cur_idx >= le
            {
                cur_idx = ls + (cur_idx - le);
                wrapped_loop = true;
            }
            let idx = cur_idx as usize;
            if idx >= max_frames {
                self.in_l[i] = 0.0;
                self.in_r[i] = 0.0;
                reached_end = true;
            } else {
                self.in_l[i] = pcm[idx * 2];
                self.in_r[i] = pcm[idx * 2 + 1];
            }
            cur_idx += 1.0;
        }

        pos = cur_idx;
        if let Some((ls, le)) = loop_range
            && le > ls + 0.05
            && pos >= le
        {
            pos = ls + (pos - le).rem_euclid(le - ls);
            wrapped_loop = true;
        }
        if pos >= max_frames as f64 && loop_range.is_none() {
            reached_end = true;
        }

        let in_slices = [&self.in_l[..in_n], &self.in_r[..in_n]];
        let (ol, or) = (&mut self.out_l[..out_n], &mut self.out_r[..out_n]);
        ol.fill(0.0);
        or.fill(0.0);
        let mut out_slices: [&mut [f32]; 2] = [ol, or];
        self.stretcher.process(&in_slices, &mut out_slices);

        (pos.min(max_frames as f64), reached_end, wrapped_loop)
    }

    #[inline]
    pub fn out_sample(&self, frame_idx: usize) -> (f32, f32) {
        (self.out_l[frame_idx], self.out_r[frame_idx])
    }
}

/// Compact pre-allocated stereo Master Beat FX unit: Off (0), Echo (1), Reverb (2), Flanger (3).
pub struct MasterFxUnit {
    sr: f64,
    // Ping-pong tempo-synced echo (up to 3s at 48 kHz)
    echo_l: Vec<f32>,
    echo_r: Vec<f32>,
    echo_idx: usize,
    // Compact Schroeder reverb (4 parallel combs + 2 series allpasses per side)
    comb_l: [Vec<f32>; 4],
    comb_r: [Vec<f32>; 4],
    comb_idx: [usize; 4],
    ap_l: [Vec<f32>; 2],
    ap_r: [Vec<f32>; 2],
    ap_idx: [usize; 2],
    // Stereo flanger
    fl_l: Vec<f32>,
    fl_r: Vec<f32>,
    fl_idx: usize,
    fl_phase: f64,
}

impl MasterFxUnit {
    pub fn new(sr: f64) -> Self {
        let safe_sr = sr.max(8000.0);
        let max_echo = ((safe_sr * 3.0) as usize).max(16_384);
        let comb_ms = [29.7, 37.1, 41.1, 43.7];
        let ap_ms = [5.0, 1.7];
        let scale_len = |ms: f64| ((safe_sr * ms / 1000.0).round() as usize).max(16);
        let fl_len = ((safe_sr * 0.025) as usize).max(256);
        Self {
            sr: safe_sr,
            echo_l: vec![0.0; max_echo],
            echo_r: vec![0.0; max_echo],
            echo_idx: 0,
            comb_l: [
                vec![0.0; scale_len(comb_ms[0])],
                vec![0.0; scale_len(comb_ms[1] + 0.5)],
                vec![0.0; scale_len(comb_ms[2])],
                vec![0.0; scale_len(comb_ms[3] + 0.6)],
            ],
            comb_r: [
                vec![0.0; scale_len(comb_ms[0] + 0.4)],
                vec![0.0; scale_len(comb_ms[1])],
                vec![0.0; scale_len(comb_ms[2] + 0.5)],
                vec![0.0; scale_len(comb_ms[3])],
            ],
            comb_idx: [0; 4],
            ap_l: [vec![0.0; scale_len(ap_ms[0])], vec![0.0; scale_len(ap_ms[1])]],
            ap_r: [
                vec![0.0; scale_len(ap_ms[0] + 0.3)],
                vec![0.0; scale_len(ap_ms[1] + 0.2)],
            ],
            ap_idx: [0; 2],
            fl_l: vec![0.0; fl_len],
            fl_r: vec![0.0; fl_len],
            fl_idx: 0,
            fl_phase: 0.0,
        }
    }

    #[inline]
    pub fn process_send(
        &mut self,
        mode: u8,
        in_l: f32,
        in_r: f32,
        master_bpm: f32,
        fx_beats: f32,
        wet: f32,
    ) -> (f32, f32) {
        let w = wet.clamp(0.0, 1.0);
        if mode == 0 || w <= 0.001 {
            return (0.0, 0.0);
        }
        match mode {
            1 => {
                // Tempo-synced ping-pong echo
                let beat_sec = 60.0 / master_bpm.clamp(40.0, 240.0) as f64;
                let delay_sec = (beat_sec * fx_beats.clamp(0.125, 4.0) as f64).clamp(0.02, 2.8);
                let d_samp = ((delay_sec * self.sr).round() as usize).clamp(1, self.echo_l.len() - 1);
                let read_i = (self.echo_idx + self.echo_l.len() - d_samp) % self.echo_l.len();
                let dl = self.echo_l[read_i];
                let dr = self.echo_r[read_i];
                let fb = 0.48_f32;
                self.echo_l[self.echo_idx] = (in_l + dr * fb).clamp(-2.0, 2.0);
                self.echo_r[self.echo_idx] = (in_r + dl * fb).clamp(-2.0, 2.0);
                self.echo_idx = (self.echo_idx + 1) % self.echo_l.len();
                (dl * w, dr * w)
            }
            2 => {
                // Schroeder stereo reverb
                let fb = 0.78_f32;
                let mut sum_l = 0.0_f32;
                let mut sum_r = 0.0_f32;
                for c in 0..4 {
                    let i_l = self.comb_idx[c] % self.comb_l[c].len();
                    let i_r = self.comb_idx[c] % self.comb_r[c].len();
                    let yl = self.comb_l[c][i_l];
                    let yr = self.comb_r[c][i_r];
                    self.comb_l[c][i_l] = (in_l + yl * fb).clamp(-2.0, 2.0);
                    self.comb_r[c][i_r] = (in_r + yr * fb).clamp(-2.0, 2.0);
                    self.comb_idx[c] = self.comb_idx[c].wrapping_add(1);
                    sum_l += yl;
                    sum_r += yr;
                }
                let mut xl = sum_l * 0.25;
                let mut xr = sum_r * 0.25;
                for a in 0..2 {
                    let i_l = self.ap_idx[a] % self.ap_l[a].len();
                    let i_r = self.ap_idx[a] % self.ap_r[a].len();
                    let bl = self.ap_l[a][i_l];
                    let br = self.ap_r[a][i_r];
                    let g = 0.5_f32;
                    let ol = bl - g * xl;
                    let or = br - g * xr;
                    self.ap_l[a][i_l] = (xl + g * ol).clamp(-2.0, 2.0);
                    self.ap_r[a][i_r] = (xr + g * or).clamp(-2.0, 2.0);
                    self.ap_idx[a] = self.ap_idx[a].wrapping_add(1);
                    xl = ol;
                    xr = or;
                }
                (xl * w, xr * w)
            }
            3 => {
                // Tempo-synced stereo flanger
                let lfo_hz = (master_bpm.clamp(40.0, 240.0) as f64 / 60.0)
                    / (fx_beats.clamp(0.25, 16.0) as f64 * 4.0);
                self.fl_phase = (self.fl_phase + lfo_hz / self.sr).fract();
                let lfo = 0.5 * (1.0 + (std::f64::consts::TAU * self.fl_phase).sin());
                let d_ms = 1.0 + lfo * 6.0;
                let d_samp = ((d_ms * 0.001 * self.sr) as usize).clamp(1, self.fl_l.len() - 1);
                let ri = (self.fl_idx + self.fl_l.len() - d_samp) % self.fl_l.len();
                let dl = self.fl_l[ri];
                let dr = self.fl_r[ri];
                self.fl_l[self.fl_idx] = (in_l + dl * 0.45).clamp(-2.0, 2.0);
                self.fl_r[self.fl_idx] = (in_r + dr * 0.45).clamp(-2.0, 2.0);
                self.fl_idx = (self.fl_idx + 1) % self.fl_l.len();
                (dl * w, dr * w)
            }
            _ => (0.0, 0.0),
        }
    }
}
