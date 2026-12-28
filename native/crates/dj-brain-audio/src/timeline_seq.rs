//! Real-time FL Studio-style Arrangement Timeline sequencer & Double-Drop audition voice.
//! Zero allocations inside the audio callback; evaluates MixProject v1 clips + tension curves.

use dj_brain_core::{AutoPoint, MixProject, models::eval_rate, resolve_library_path};
use dj_brain_dsp::{Biquad, decode_stereo_f32, resample_stereo};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct ResolvedTimelineClip {
    pub timeline_start_sec: f64,
    pub timeline_end_sec: f64,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    pub pcm: Arc<Vec<f32>>,
    pub frames: usize,
    pub rate_curve: Vec<dj_brain_core::RatePoint>,
    pub gain_lane: Vec<AutoPoint>,
    pub low_eq_lane: Vec<AutoPoint>,
    pub hpf_lane: Vec<AutoPoint>,
    pub echo_lane: Vec<AutoPoint>,
}

#[derive(Debug, Clone)]
pub struct TimelineProgram {
    pub sample_rate: u32,
    pub duration_sec: f64,
    pub clips: Vec<ResolvedTimelineClip>,
}

/// Evaluate automation curve with FL Studio-style exponential tension (`-1.0..=1.0`).
pub fn eval_automation_tension(points: &[AutoPoint], clip_t_sec: f64, default_val: f64) -> f64 {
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
                let k = 2.0_f64.powf(tension * 3.0);
                u.powf(k)
            };
            return a.value + curved * (b.value - a.value);
        }
    }
    points.last().map(|p| p.value).unwrap_or(default_val)
}

/// Build an immutable `TimelineProgram` on a background thread (decodes referenced audio files).
pub fn build_timeline_program(
    project: &MixProject,
    library_root: &Path,
    out_sr: u32,
) -> Result<TimelineProgram, String> {
    let mut track_paths: HashMap<String, std::path::PathBuf> = HashMap::new();
    for t in &project.tracks {
        if let Ok(p) = resolve_library_path(library_root, &t.library_relative_path, true) {
            track_paths.insert(t.track_id.clone(), p);
        }
    }
    let mut decoded_cache: HashMap<String, Arc<Vec<f32>>> = HashMap::new();
    let mut clips = Vec::new();
    let mut max_end = 0.0_f64;

    for clip in &project.clips {
        let Some(audio_p) = track_paths.get(&clip.track_id) else {
            continue;
        };
        let pcm = if let Some(cached) = decoded_cache.get(&clip.track_id) {
            Arc::clone(cached)
        } else {
            let d = decode_stereo_f32(audio_p)
                .map_err(|e| format!("Timeline decode {}: {e}", audio_p.display()))?;
            let resampled = resample_stereo(&d.stereo, d.sample_rate, out_sr);
            let arc = Arc::new(resampled);
            decoded_cache.insert(clip.track_id.clone(), Arc::clone(&arc));
            arc
        };
        let frames = pcm.len() / 2;
        let avg_rate = if clip.rate_curve.is_empty() {
            1.0
        } else {
            clip.rate_curve.iter().map(|p| p.rate).sum::<f64>() / clip.rate_curve.len() as f64
        };
        let clip_dur = ((clip.source_out_sec - clip.source_in_sec) / avg_rate.max(0.25)).max(0.05);
        let t_end = clip.timeline_start_sec + clip_dur;
        max_end = max_end.max(t_end);

        let mut gain_lane = Vec::new();
        let mut low_eq_lane = Vec::new();
        let mut hpf_lane = Vec::new();
        let mut echo_lane = Vec::new();
        for pt in &clip.automation {
            match pt.param.as_str() {
                "gain_db" => gain_lane.push(pt.clone()),
                "eq_low_db" => low_eq_lane.push(pt.clone()),
                "hpf_hz" => hpf_lane.push(pt.clone()),
                "echo_wet" => echo_lane.push(pt.clone()),
                _ => {}
            }
        }
        gain_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));
        low_eq_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));
        hpf_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));
        echo_lane.sort_by(|a, b| a.clip_t_sec.total_cmp(&b.clip_t_sec));

        clips.push(ResolvedTimelineClip {
            timeline_start_sec: clip.timeline_start_sec,
            timeline_end_sec: t_end,
            source_in_sec: clip.source_in_sec,
            source_out_sec: clip.source_out_sec,
            pcm,
            frames,
            rate_curve: clip.rate_curve.clone(),
            gain_lane,
            low_eq_lane,
            hpf_lane,
            echo_lane,
        });
    }

    Ok(TimelineProgram {
        sample_rate: out_sr,
        duration_sec: max_end.max(0.0),
        clips,
    })
}

/// Callback-owned state for live timeline clip mixing (zero allocations).
pub struct TimelineVoice {
    pub active_prog: Option<Arc<TimelineProgram>>,
    low_l: [Biquad; 8],
    low_r: [Biquad; 8],
    hpf_l: [Biquad; 8],
    hpf_r: [Biquad; 8],
    last_ctrl_frame: usize,
}

impl TimelineVoice {
    pub fn new() -> Self {
        Self {
            active_prog: None,
            low_l: [Biquad::identity(); 8],
            low_r: [Biquad::identity(); 8],
            hpf_l: [Biquad::identity(); 8],
            hpf_r: [Biquad::identity(); 8],
            last_ctrl_frame: 0,
        }
    }

    pub fn render_block(
        &mut self,
        pos_sec: &mut f64,
        out: &mut [f32],
        channels: usize,
        playing: &mut bool,
        fx_l: &mut [f32],
        fx_r: &mut [f32],
    ) -> bool {
        let Some(ref prog) = self.active_prog else {
            *playing = false;
            return false;
        };
        let sr = prog.sample_rate.max(1) as f64;
        let frames = out.len() / channels.max(1);
        let dt = 1.0 / sr;
        let mut any_echo = false;

        for f in 0..frames {
            let t = *pos_sec;
            if t >= prog.duration_sec {
                *playing = false;
                break;
            }
            let mut sum_l = 0.0_f32;
            let mut sum_r = 0.0_f32;
            for (c_idx, clip) in prog.clips.iter().enumerate() {
                if t < clip.timeline_start_sec || t >= clip.timeline_end_sec {
                    continue;
                }
                let clip_t = t - clip.timeline_start_sec;
                let rate = eval_rate(&clip.rate_curve, clip_t);
                let src_sec = clip.source_in_sec + clip_t * rate;
                if src_sec >= clip.source_out_sec || src_sec < 0.0 {
                    continue;
                }
                let src_f = src_sec * sr;
                let idx = src_f as usize;
                if idx + 1 >= clip.frames {
                    continue;
                }
                let frac = (src_f - idx as f64) as f32;
                let mut l = clip.pcm[idx * 2] * (1.0 - frac) + clip.pcm[(idx + 1) * 2] * frac;
                let mut r = clip.pcm[idx * 2 + 1] * (1.0 - frac) + clip.pcm[(idx + 1) * 2 + 1] * frac;

                let gain_db = eval_automation_tension(&clip.gain_lane, clip_t, 0.0) as f32;
                let gain_lin = 10.0_f32.powf(gain_db.clamp(-48.0, 12.0) / 20.0);

                // Refresh automation filter coefficients every 64 frames to keep CPU negligible.
                let slot = c_idx & 7;
                if (f & 63) == 0 || f == 0 {
                    if !clip.low_eq_lane.is_empty() {
                        let lo_db = eval_automation_tension(&clip.low_eq_lane, clip_t, 0.0);
                        let flt = Biquad::low_shelf_rbj(sr, 220.0, lo_db.clamp(-24.0, 12.0), 0.707);
                        self.low_l[slot].copy_coeffs_from(&flt);
                        self.low_r[slot].copy_coeffs_from(&flt);
                    } else {
                        let id = Biquad::identity();
                        self.low_l[slot].copy_coeffs_from(&id);
                        self.low_r[slot].copy_coeffs_from(&id);
                    }
                    if !clip.hpf_lane.is_empty() {
                        let hz = eval_automation_tension(&clip.hpf_lane, clip_t, 20.0);
                        let flt = if hz <= 25.0 {
                            Biquad::identity()
                        } else {
                            Biquad::hpf_rbj(sr, hz.clamp(25.0, 12_000.0), 0.707)
                        };
                        self.hpf_l[slot].copy_coeffs_from(&flt);
                        self.hpf_r[slot].copy_coeffs_from(&flt);
                    } else {
                        let id = Biquad::identity();
                        self.hpf_l[slot].copy_coeffs_from(&id);
                        self.hpf_r[slot].copy_coeffs_from(&id);
                    }
                }
                l = self.hpf_l[slot].process(self.low_l[slot].process(l as f64)) as f32 * gain_lin;
                r = self.hpf_r[slot].process(self.low_r[slot].process(r as f64)) as f32 * gain_lin;
                if !clip.echo_lane.is_empty() && f < fx_l.len() && f < fx_r.len() {
                    let echo_wet = eval_automation_tension(&clip.echo_lane, clip_t, 0.0).clamp(0.0, 1.0) as f32;
                    if echo_wet > 0.001 {
                        fx_l[f] += l * echo_wet;
                        fx_r[f] += r * echo_wet;
                        any_echo = true;
                    }
                }
                sum_l += l;
                sum_r += r;
            }
            out[f * channels] += sum_l;
            if channels >= 2 {
                out[f * channels + 1] += sum_r;
            }
            *pos_sec += dt;
            self.last_ctrl_frame = self.last_ctrl_frame.wrapping_add(1);
        }
        any_echo
    }
}

impl Default for TimelineVoice {
    fn default() -> Self {
        Self::new()
    }
}
