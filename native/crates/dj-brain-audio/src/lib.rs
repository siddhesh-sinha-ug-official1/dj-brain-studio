//! Real-time 4-deck `cpal` stereo output engine with zero-lock atomic meters,
//! 3-band RBJ EQ, sweepable HPF/LPF, master limiter, and headless silent-clock fallback.

use dj_brain_dsp::{Biquad, decode_stereo_f32, resample_stereo};
use parking_lot::Mutex;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

pub const MAX_DECKS: usize = 4;

#[derive(Debug, Clone)]
pub struct DeckAudioMeta {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub camelot_key: String,
    pub sub_root_note: String,
    pub duration_sec: f32,
    pub bpm: f32,
}

#[derive(Debug, Clone)]
struct LoadedBuffer {
    stereo: Arc<Vec<f32>>,
    frames: usize,
    meta: DeckAudioMeta,
}

struct DeckSlot {
    loaded: AtomicBool,
    playing: AtomicBool,
    key_lock: AtomicBool,
    muted: AtomicBool,
    solo: AtomicBool,
    playhead_bits: AtomicU64, // f64 frame position
    rate_bits: AtomicU32,     // f32
    gain_db_bits: AtomicU32,
    eq_low_bits: AtomicU32,
    eq_mid_bits: AtomicU32,
    eq_high_bits: AtomicU32,
    hpf_hz_bits: AtomicU32,
    lpf_hz_bits: AtomicU32,
    peak_l_bits: AtomicU32,
    peak_r_bits: AtomicU32,
    rms_l_bits: AtomicU32,
    rms_r_bits: AtomicU32,
    buffer: Mutex<Option<Arc<LoadedBuffer>>>,
    pending_swap: Mutex<Option<Option<Arc<LoadedBuffer>>>>,
    retired: Mutex<Option<Arc<LoadedBuffer>>>,
}

impl DeckSlot {
    fn new() -> Self {
        Self {
            loaded: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            key_lock: AtomicBool::new(true),
            muted: AtomicBool::new(false),
            solo: AtomicBool::new(false),
            playhead_bits: AtomicU64::new(0.0_f64.to_bits()),
            rate_bits: AtomicU32::new(1.0_f32.to_bits()),
            gain_db_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_low_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_mid_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_high_bits: AtomicU32::new(0.0_f32.to_bits()),
            hpf_hz_bits: AtomicU32::new(20.0_f32.to_bits()),
            lpf_hz_bits: AtomicU32::new(20_000.0_f32.to_bits()),
            peak_l_bits: AtomicU32::new(0.0_f32.to_bits()),
            peak_r_bits: AtomicU32::new(0.0_f32.to_bits()),
            rms_l_bits: AtomicU32::new(0.0_f32.to_bits()),
            rms_r_bits: AtomicU32::new(0.0_f32.to_bits()),
            buffer: Mutex::new(None),
            pending_swap: Mutex::new(None),
            retired: Mutex::new(None),
        }
    }
}

/// Real-time callback-owned filter bank (zero heap allocations inside audio callback).
struct DeckFilters {
    sr: f64,
    last_low: f32,
    last_mid: f32,
    last_high: f32,
    last_hpf: f32,
    last_lpf: f32,
    low_l: Biquad,
    low_r: Biquad,
    mid_l: Biquad,
    mid_r: Biquad,
    high_l: Biquad,
    high_r: Biquad,
    hpf_l: Biquad,
    hpf_r: Biquad,
    lpf_l: Biquad,
    lpf_r: Biquad,
    active_buf: Option<Arc<LoadedBuffer>>,
}

impl DeckFilters {
    fn new(sr: f64) -> Self {
        Self {
            sr,
            last_low: 0.0,
            last_mid: 0.0,
            last_high: 0.0,
            last_hpf: 20.0,
            last_lpf: 20_000.0,
            low_l: Biquad::identity(),
            low_r: Biquad::identity(),
            mid_l: Biquad::identity(),
            mid_r: Biquad::identity(),
            high_l: Biquad::identity(),
            high_r: Biquad::identity(),
            hpf_l: Biquad::identity(),
            hpf_r: Biquad::identity(),
            lpf_l: Biquad::identity(),
            lpf_r: Biquad::identity(),
            active_buf: None,
        }
    }

    fn update_coeffs(&mut self, low: f32, mid: f32, high: f32, hpf: f32, lpf: f32) {
        if (low - self.last_low).abs() > 0.05 {
            let f = Biquad::low_shelf_rbj(self.sr, 220.0, low as f64, 0.707);
            self.low_l.copy_coeffs_from(&f);
            self.low_r.copy_coeffs_from(&f);
            self.last_low = low;
        }
        if (mid - self.last_mid).abs() > 0.05 {
            let f = Biquad::peaking_rbj(self.sr, 1200.0, mid as f64, 1.0);
            self.mid_l.copy_coeffs_from(&f);
            self.mid_r.copy_coeffs_from(&f);
            self.last_mid = mid;
        }
        if (high - self.last_high).abs() > 0.05 {
            let f = Biquad::high_shelf_rbj(self.sr, 4200.0, high as f64, 0.707);
            self.high_l.copy_coeffs_from(&f);
            self.high_r.copy_coeffs_from(&f);
            self.last_high = high;
        }
        if (hpf - self.last_hpf).abs() > 1.0 {
            let f = if hpf <= 25.0 {
                Biquad::identity()
            } else {
                Biquad::hpf_rbj(self.sr, hpf.clamp(25.0, 12_000.0) as f64, 0.707)
            };
            self.hpf_l.copy_coeffs_from(&f);
            self.hpf_r.copy_coeffs_from(&f);
            self.last_hpf = hpf;
        }
        if (lpf - self.last_lpf).abs() > 10.0 {
            let f = if lpf >= 19_500.0 {
                Biquad::identity()
            } else {
                Biquad::lpf_rbj(self.sr, lpf.clamp(120.0, 19_500.0) as f64, 0.707)
            };
            self.lpf_l.copy_coeffs_from(&f);
            self.lpf_r.copy_coeffs_from(&f);
            self.last_lpf = lpf;
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeckStateView {
    pub loaded: bool,
    pub playing: bool,
    pub key_lock: bool,
    pub muted: bool,
    pub solo: bool,
    pub playhead_sec: f32,
    pub duration_sec: f32,
    pub bpm: f32,
    pub rate: f32,
    pub gain_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub hpf_hz: f32,
    pub lpf_hz: f32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub meta: Option<DeckAudioMeta>,
}

struct SharedState {
    decks: [DeckSlot; MAX_DECKS],
    sample_rate: AtomicU32,
    master_bpm_bits: AtomicU32,
    master_gain_bits: AtomicU32,
    master_peak_l_bits: AtomicU32,
    master_peak_r_bits: AtomicU32,
    audio_ready: AtomicBool,
    audio_headless: AtomicBool,
    shutdown: AtomicBool,
    _dummy: AtomicU8,
}

impl SharedState {
    fn new(sr: u32) -> Self {
        Self {
            decks: [DeckSlot::new(), DeckSlot::new(), DeckSlot::new(), DeckSlot::new()],
            sample_rate: AtomicU32::new(sr),
            master_bpm_bits: AtomicU32::new(124.0_f32.to_bits()),
            master_gain_bits: AtomicU32::new(0.0_f32.to_bits()),
            master_peak_l_bits: AtomicU32::new(0.0_f32.to_bits()),
            master_peak_r_bits: AtomicU32::new(0.0_f32.to_bits()),
            audio_ready: AtomicBool::new(false),
            audio_headless: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            _dummy: AtomicU8::new(0),
        }
    }
}

/// Real-time 4-deck mixer thread controller.
pub struct AudioEngine {
    shared: Arc<SharedState>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl AudioEngine {
    pub fn start() -> Self {
        let shared = Arc::new(SharedState::new(44100));
        let sh_bg = Arc::clone(&shared);
        let worker = std::thread::Builder::new()
            .name("djbrain-audio".to_string())
            .spawn(move || run_audio_thread(sh_bg))
            .ok();
        // Give audio thread a brief window to probe device status.
        for _ in 0..20 {
            if shared.audio_ready.load(Ordering::Relaxed)
                || shared.audio_headless.load(Ordering::Relaxed)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Self { shared, worker }
    }

    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate.load(Ordering::Relaxed)
    }

    pub fn is_ready(&self) -> bool {
        self.shared.audio_ready.load(Ordering::Relaxed)
    }

    pub fn is_headless(&self) -> bool {
        self.shared.audio_headless.load(Ordering::Relaxed)
    }

    pub fn master_bpm(&self) -> f32 {
        f32::from_bits(self.shared.master_bpm_bits.load(Ordering::Relaxed))
    }

    pub fn set_master_bpm(&self, bpm: f32) {
        self.shared
            .master_bpm_bits
            .store(bpm.clamp(40.0, 240.0).to_bits(), Ordering::Relaxed);
    }

    pub fn master_gain_db(&self) -> f32 {
        f32::from_bits(self.shared.master_gain_bits.load(Ordering::Relaxed))
    }

    pub fn set_master_gain_db(&self, db: f32) {
        self.shared
            .master_gain_bits
            .store(db.clamp(-48.0, 6.0).to_bits(), Ordering::Relaxed);
    }

    pub fn master_peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.shared.master_peak_l_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.shared.master_peak_r_bits.load(Ordering::Relaxed)),
        )
    }

    pub fn load_deck(&self, deck: usize, audio_path: &Path, meta: DeckAudioMeta) -> Result<(), String> {
        if deck >= MAX_DECKS {
            return Err("deck index out of range (0..3)".to_string());
        }
        let decoded = decode_stereo_f32(audio_path).map_err(|e| format!("Decode failed: {e}"))?;
        let out_sr = self.sample_rate();
        let pcm = resample_stereo(&decoded.stereo, decoded.sample_rate, out_sr);
        let frames = pcm.len() / 2;
        let mut final_meta = meta;
        final_meta.duration_sec = (frames as f32) / (out_sr.max(1) as f32);
        let loaded = Arc::new(LoadedBuffer {
            stereo: Arc::new(pcm),
            frames,
            meta: final_meta,
        });
        let slot = &self.shared.decks[deck];
        slot.playing.store(false, Ordering::Release);
        slot.playhead_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        *slot.buffer.lock() = Some(Arc::clone(&loaded));
        *slot.pending_swap.lock() = Some(Some(loaded));
        slot.loaded.store(true, Ordering::Release);
        Ok(())
    }

    pub fn unload_deck(&self, deck: usize) {
        if deck >= MAX_DECKS {
            return;
        }
        let slot = &self.shared.decks[deck];
        slot.playing.store(false, Ordering::Release);
        slot.loaded.store(false, Ordering::Release);
        slot.playhead_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        *slot.buffer.lock() = None;
        *slot.pending_swap.lock() = Some(None);
    }

    pub fn set_playing(&self, deck: usize, playing: bool) {
        if deck < MAX_DECKS {
            let slot = &self.shared.decks[deck];
            if !playing || slot.loaded.load(Ordering::Acquire) {
                slot.playing.store(playing, Ordering::Release);
            }
        }
    }

    pub fn seek(&self, deck: usize, sec: f32) {
        if deck < MAX_DECKS {
            let sr = self.sample_rate() as f64;
            let slot = &self.shared.decks[deck];
            let max_f = slot
                .buffer
                .lock()
                .as_ref()
                .map(|b| b.frames as f64)
                .unwrap_or(0.0);
            let f = (sec.max(0.0) as f64 * sr).clamp(0.0, max_f);
            slot.playhead_bits.store(f.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn set_param(&self, deck: usize, param: &str, value: f32) {
        if deck >= MAX_DECKS {
            return;
        }
        let s = &self.shared.decks[deck];
        match param {
            "rate" => s.rate_bits.store(value.clamp(0.25, 4.0).to_bits(), Ordering::Relaxed),
            "gain_db" => s.gain_db_bits.store(value.clamp(-48.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_low_db" => s.eq_low_bits.store(value.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_mid_db" => s.eq_mid_bits.store(value.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_high_db" => s.eq_high_bits.store(value.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed),
            "hpf_hz" => s.hpf_hz_bits.store(value.clamp(20.0, 12_000.0).to_bits(), Ordering::Relaxed),
            "lpf_hz" => s.lpf_hz_bits.store(value.clamp(120.0, 20_000.0).to_bits(), Ordering::Relaxed),
            "key_lock" => s.key_lock.store(value >= 0.5, Ordering::Relaxed),
            "muted" => s.muted.store(value >= 0.5, Ordering::Relaxed),
            "solo" => s.solo.store(value >= 0.5, Ordering::Relaxed),
            _ => {}
        }
    }

    pub fn deck_view(&self, deck: usize) -> DeckStateView {
        let s = &self.shared.decks[deck.min(MAX_DECKS - 1)];
        let sr = self.sample_rate().max(1) as f64;
        let meta = s.buffer.lock().as_ref().map(|b| b.meta.clone());
        let dur = meta.as_ref().map(|m| m.duration_sec).unwrap_or(0.0);
        let bpm = meta.as_ref().map(|m| m.bpm).unwrap_or(0.0);
        DeckStateView {
            loaded: s.loaded.load(Ordering::Acquire),
            playing: s.playing.load(Ordering::Acquire),
            key_lock: s.key_lock.load(Ordering::Relaxed),
            muted: s.muted.load(Ordering::Relaxed),
            solo: s.solo.load(Ordering::Relaxed),
            playhead_sec: (f64::from_bits(s.playhead_bits.load(Ordering::Relaxed)) / sr) as f32,
            duration_sec: dur,
            bpm,
            rate: f32::from_bits(s.rate_bits.load(Ordering::Relaxed)),
            gain_db: f32::from_bits(s.gain_db_bits.load(Ordering::Relaxed)),
            eq_low_db: f32::from_bits(s.eq_low_bits.load(Ordering::Relaxed)),
            eq_mid_db: f32::from_bits(s.eq_mid_bits.load(Ordering::Relaxed)),
            eq_high_db: f32::from_bits(s.eq_high_bits.load(Ordering::Relaxed)),
            hpf_hz: f32::from_bits(s.hpf_hz_bits.load(Ordering::Relaxed)),
            lpf_hz: f32::from_bits(s.lpf_hz_bits.load(Ordering::Relaxed)),
            peak_l: f32::from_bits(s.peak_l_bits.load(Ordering::Relaxed)),
            peak_r: f32::from_bits(s.peak_r_bits.load(Ordering::Relaxed)),
            rms_l: f32::from_bits(s.rms_l_bits.load(Ordering::Relaxed)),
            rms_r: f32::from_bits(s.rms_r_bits.load(Ordering::Relaxed)),
            meta,
        }
    }

    pub fn stop_all(&self) {
        for d in &self.shared.decks {
            d.playing.store(false, Ordering::Release);
            d.peak_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            d.peak_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            d.rms_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            d.rms_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        }
        self.shared.master_peak_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.shared.master_peak_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
    }

    pub fn shutdown(&mut self) {
        self.stop_all();
        self.shared.shutdown.store(true, Ordering::Release);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn render_mix_block(
    shared: &SharedState,
    filters: &mut [DeckFilters; MAX_DECKS],
    out: &mut [f32],
    channels: usize,
) {
    let ch = channels.max(1);
    let frames = out.len() / ch;
    for s in out.iter_mut() {
        *s = 0.0;
    }

    let any_solo = shared.decks.iter().any(|d| d.solo.load(Ordering::Relaxed));
    let master_lin = 10.0_f32.powf(f32::from_bits(shared.master_gain_bits.load(Ordering::Relaxed)) / 20.0);
    let mut m_peak_l = 0.0_f32;
    let mut m_peak_r = 0.0_f32;

    for d_idx in 0..MAX_DECKS {
        let slot = &shared.decks[d_idx];
        let flt = &mut filters[d_idx];
        // Non-blocking try_lock swap: move outgoing Arc to `retired` so large PCM buffers
        // are deallocated on the supervisor thread, never inside the real-time audio callback.
        if let Some(mut guard) = slot.pending_swap.try_lock()
            && let Some(next_opt) = guard.take()
        {
            if let Some(old_buf) = flt.active_buf.take()
                && let Some(mut ret_guard) = slot.retired.try_lock()
            {
                *ret_guard = Some(old_buf);
            }
            flt.active_buf = next_opt;
            slot.playhead_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        }
        if !slot.playing.load(Ordering::Acquire) {
            slot.peak_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            slot.peak_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            slot.rms_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            slot.rms_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            continue;
        }
        if flt.active_buf.is_none() {
            continue;
        }
        let audible = if any_solo {
            slot.solo.load(Ordering::Relaxed)
        } else {
            !slot.muted.load(Ordering::Relaxed)
        };
        let rate = f32::from_bits(slot.rate_bits.load(Ordering::Relaxed)).clamp(0.25, 4.0) as f64;
        let gain_lin = if audible {
            10.0_f32.powf(f32::from_bits(slot.gain_db_bits.load(Ordering::Relaxed)) / 20.0)
        } else {
            0.0
        };
        flt.update_coeffs(
            f32::from_bits(slot.eq_low_bits.load(Ordering::Relaxed)),
            f32::from_bits(slot.eq_mid_bits.load(Ordering::Relaxed)),
            f32::from_bits(slot.eq_high_bits.load(Ordering::Relaxed)),
            f32::from_bits(slot.hpf_hz_bits.load(Ordering::Relaxed)),
            f32::from_bits(slot.lpf_hz_bits.load(Ordering::Relaxed)),
        );

        let Some(ref buf) = flt.active_buf else {
            continue;
        };

        let mut pos = f64::from_bits(slot.playhead_bits.load(Ordering::Relaxed));
        let mut pk_l = 0.0_f32;
        let mut pk_r = 0.0_f32;
        let mut sq_l = 0.0_f32;
        let mut sq_r = 0.0_f32;
        let max_f = buf.frames;
        let pcm = &buf.stereo;

        for f in 0..frames {
            let idx = pos as usize;
            if idx + 1 >= max_f {
                slot.playing.store(false, Ordering::Release);
                pos = max_f as f64;
                break;
            }
            let frac = (pos - idx as f64) as f32;
            let l_raw = pcm[idx * 2] * (1.0 - frac) + pcm[(idx + 1) * 2] * frac;
            let r_raw = pcm[idx * 2 + 1] * (1.0 - frac) + pcm[(idx + 1) * 2 + 1] * frac;
            let l_eq = flt.lpf_l.process(flt.hpf_l.process(flt.high_l.process(flt.mid_l.process(flt.low_l.process(l_raw as f64))))) as f32;
            let r_eq = flt.lpf_r.process(flt.hpf_r.process(flt.high_r.process(flt.mid_r.process(flt.low_r.process(r_raw as f64))))) as f32;
            let l_out = l_eq * gain_lin;
            let r_out = r_eq * gain_lin;
            pk_l = pk_l.max(l_out.abs());
            pk_r = pk_r.max(r_out.abs());
            sq_l += l_out * l_out;
            sq_r += r_out * r_out;

            out[f * ch] += l_out;
            if ch >= 2 {
                out[f * ch + 1] += r_out;
            }
            pos += rate;
        }
        slot.playhead_bits.store(pos.to_bits(), Ordering::Relaxed);
        let inv_n = 1.0 / frames.max(1) as f32;
        slot.peak_l_bits.store(pk_l.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        slot.peak_r_bits.store(pk_r.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        slot.rms_l_bits.store((sq_l * inv_n).sqrt().clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        slot.rms_r_bits.store((sq_r * inv_n).sqrt().clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
    }

    // Master gain + soft ceiling clipper (zero allocations).
    for f in 0..frames {
        let l = (out[f * ch] * master_lin).tanh();
        out[f * ch] = l;
        m_peak_l = m_peak_l.max(l.abs());
        if ch >= 2 {
            let r = (out[f * ch + 1] * master_lin).tanh();
            out[f * ch + 1] = r;
            m_peak_r = m_peak_r.max(r.abs());
        } else {
            m_peak_r = m_peak_l;
        }
    }
    shared.master_peak_l_bits.store(m_peak_l.to_bits(), Ordering::Relaxed);
    shared.master_peak_r_bits.store(m_peak_r.to_bits(), Ordering::Relaxed);
}

fn run_audio_thread(shared: Arc<SharedState>) {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let host = cpal::default_host();
    if let Some(device) = host.default_output_device()
        && let Ok(cfg) = device.default_output_config()
    {
        let sr = cfg.sample_rate().0;
        let ch = cfg.channels() as usize;
        shared.sample_rate.store(sr, Ordering::Relaxed);
        let sh_cb = Arc::clone(&shared);
        let mut filters = [
            DeckFilters::new(sr as f64),
            DeckFilters::new(sr as f64),
            DeckFilters::new(sr as f64),
            DeckFilters::new(sr as f64),
        ];

        let stream_res = device.build_output_stream(
            &cfg.into(),
            move |data: &mut [f32], _| {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    render_mix_block(&sh_cb, &mut filters, data, ch);
                }));
            },
            |_err| {},
            None,
        );
        if let Ok(stream) = stream_res
            && stream.play().is_ok()
        {
            shared.audio_ready.store(true, Ordering::Release);
            while !shared.shutdown.load(Ordering::Acquire) {
                for slot in &shared.decks {
                    drop(slot.retired.lock().take());
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            drop(stream);
            return;
        }
    }

    // Headless silent-clock fallback for CI runners or systems without active audio output.
    shared.audio_headless.store(true, Ordering::Release);
    let mut filters = [
        DeckFilters::new(44100.0),
        DeckFilters::new(44100.0),
        DeckFilters::new(44100.0),
        DeckFilters::new(44100.0),
    ];
        let mut scratch = vec![0.0_f32; 512 * 2];
        while !shared.shutdown.load(Ordering::Acquire) {
            for slot in &shared.decks {
                drop(slot.retired.lock().take());
            }
            render_mix_block(&shared, &mut filters, &mut scratch, 2);
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
}

pub fn probe_audio_devices() -> (String, usize) {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let host_name = format!("{:?}", host.id());
    let count = host
        .output_devices()
        .map(|it| it.filter(|d| d.name().is_ok()).count())
        .unwrap_or(0);
    (host_name, count)
}
