//! Real-time 4-deck `cpal` stereo DJ engine with:
//! - Signalsmith Stretch real-time pitch-preserving Key Lock & Key Shift
//! - True Master Deck, Beat Sync (octave-folded + immediate phase snap + soft ±0.15% PLL), Quantize
//! - Key Sync (Camelot wheel shortest semitone shift -6..+6)
//! - Auto-Loops (de-clicked wrap), halve/double/exit, Beat Jump, quantized Cue Jump, Pitch Bend nudge
//! - LR4 3-band full-kill isolator EQ, bipolar Color FX Filter, lossless 4-stem M/S isolator
//! - Crossfader (`A/B/THRU`, Smooth/Cut/Filter/Echo Out) & tempo-synced Master Beat FX
//! - FL Studio-style live playable Arrangement Timeline sequencer + double-drop audition voice

pub mod mixer_dsp;
pub mod timeline_seq;

pub use mixer_dsp::{DeckDspChain, MasterFxUnit, RealTimeDeckStretcher};
pub use timeline_seq::{TimelineProgram, TimelineVoice, build_timeline_program, eval_automation_tension};

use dj_brain_core::{CamelotKey, fold_bpm_strict_octave};
use dj_brain_dsp::{decode_stereo_f32, resample_stereo};
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, AtomicU32, AtomicU64, Ordering};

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
    pub first_beat_sec: f64,
    pub first_downbeat_sec: f64,
}

#[derive(Debug, Clone)]
struct LoadedBuffer {
    stereo: Arc<Vec<f32>>,
    frames: usize,
    meta: DeckAudioMeta,
}

/// Shortest semitone shift (`-6..=6`) to align `from_key` harmonically onto `to_key` on the Camelot wheel.
pub fn camelot_shift_semitones(from_key: &str, to_key: &str) -> i32 {
    let (Some(f), Some(t)) = (CamelotKey::parse(from_key), CamelotKey::parse(to_key)) else {
        return 0;
    };
    let wheel_diff = (t.num as i32) - (f.num as i32);
    let raw = (wheel_diff * 7).rem_euclid(12);
    if raw > 6 { raw - 12 } else { raw }
}

struct DeckSlot {
    loaded: AtomicBool,
    loading: AtomicBool,
    load_gen: AtomicU64,
    playing: AtomicBool,
    key_lock: AtomicBool,
    muted: AtomicBool,
    solo: AtomicBool,
    sync_enabled: AtomicBool,
    quantize: AtomicBool,
    eq_kill_bits: AtomicU8, // bit0=LOW, bit1=MID, bit2=HIGH
    cf_assign: AtomicU8,    // 0=THRU, 1=A, 2=B
    bar_beat: AtomicU8,     // 1..=4
    seek_reset: AtomicBool,
    playhead_bits: AtomicU64,       // f64 frames
    rate_bits: AtomicU32,           // f32 base pitch fader rate
    nudge_bits: AtomicU32,          // f32 temporary pitch bend offset (-0.08..+0.08)
    key_shift_bits: AtomicU32,      // f32 semitones (-12..+12)
    gain_db_bits: AtomicU32,        // f32
    eq_low_bits: AtomicU32,         // f32
    eq_mid_bits: AtomicU32,         // f32
    eq_high_bits: AtomicU32,        // f32
    filter_bits: AtomicU32,         // f32 bipolar (-1..+1)
    fx_send_bits: AtomicU32,        // f32 (0..1)
    stem_bits: [AtomicU32; 4],      // [VOC, MEL, BAS, DRM] linear gains 0..1.5
    loop_enabled: AtomicBool,
    loop_start_bits: AtomicU64,     // f64 sec
    loop_end_bits: AtomicU64,       // f64 sec
    loop_beats_bits: AtomicU32,     // f32 beats
    grid_bpm_bits: AtomicU32,       // f32
    first_beat_bits: AtomicU64,     // f64 sec
    first_downbeat_bits: AtomicU64, // f64 sec
    beat_phase_bits: AtomicU32,     // f32 0..1
    phase_offset_bits: AtomicU32,   // f32 -0.5..+0.5 vs Master
    peak_l_bits: AtomicU32,
    peak_r_bits: AtomicU32,
    rms_l_bits: AtomicU32,
    rms_r_bits: AtomicU32,
    buffer: Mutex<Option<Arc<LoadedBuffer>>>,
    pending_swap: Mutex<Option<Option<Arc<LoadedBuffer>>>>,
    retired: Mutex<Option<Arc<LoadedBuffer>>>,
}

impl DeckSlot {
    fn new(default_cf_assign: u8) -> Self {
        Self {
            loaded: AtomicBool::new(false),
            loading: AtomicBool::new(false),
            load_gen: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            key_lock: AtomicBool::new(true),
            muted: AtomicBool::new(false),
            solo: AtomicBool::new(false),
            sync_enabled: AtomicBool::new(false),
            quantize: AtomicBool::new(true),
            eq_kill_bits: AtomicU8::new(0),
            cf_assign: AtomicU8::new(default_cf_assign),
            bar_beat: AtomicU8::new(1),
            seek_reset: AtomicBool::new(false),
            playhead_bits: AtomicU64::new(0.0_f64.to_bits()),
            rate_bits: AtomicU32::new(1.0_f32.to_bits()),
            nudge_bits: AtomicU32::new(0.0_f32.to_bits()),
            key_shift_bits: AtomicU32::new(0.0_f32.to_bits()),
            gain_db_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_low_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_mid_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_high_bits: AtomicU32::new(0.0_f32.to_bits()),
            filter_bits: AtomicU32::new(0.0_f32.to_bits()),
            fx_send_bits: AtomicU32::new(0.0_f32.to_bits()),
            stem_bits: [
                AtomicU32::new(1.0_f32.to_bits()),
                AtomicU32::new(1.0_f32.to_bits()),
                AtomicU32::new(1.0_f32.to_bits()),
                AtomicU32::new(1.0_f32.to_bits()),
            ],
            loop_enabled: AtomicBool::new(false),
            loop_start_bits: AtomicU64::new(0.0_f64.to_bits()),
            loop_end_bits: AtomicU64::new(0.0_f64.to_bits()),
            loop_beats_bits: AtomicU32::new(16.0_f32.to_bits()),
            grid_bpm_bits: AtomicU32::new(120.0_f32.to_bits()),
            first_beat_bits: AtomicU64::new(0.0_f64.to_bits()),
            first_downbeat_bits: AtomicU64::new(0.0_f64.to_bits()),
            beat_phase_bits: AtomicU32::new(0.0_f32.to_bits()),
            phase_offset_bits: AtomicU32::new(0.0_f32.to_bits()),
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

#[derive(Debug, Clone)]
pub struct DeckStateView {
    pub loaded: bool,
    pub loading: bool,
    pub playing: bool,
    pub key_lock: bool,
    pub muted: bool,
    pub solo: bool,
    pub sync_enabled: bool,
    pub quantize: bool,
    pub eq_kill_bits: u8,
    pub cf_assign: u8,
    pub loop_enabled: bool,
    pub bar_beat: u8,
    pub playhead_sec: f32,
    pub duration_sec: f32,
    pub bpm: f32,
    pub first_beat_sec: f32,
    pub first_downbeat_sec: f32,
    pub rate: f32,
    pub key_shift_semitones: f32,
    pub gain_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub filter_val: f32,
    pub fx_send: f32,
    pub loop_start_sec: f32,
    pub loop_end_sec: f32,
    pub loop_beats: f32,
    pub beat_phase: f32,
    pub phase_offset_beats: f32,
    pub stems: [f32; 4],
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub meta: Option<DeckAudioMeta>,
}

#[derive(Debug, Clone, Copy)]
pub struct TimelineStateView {
    pub loaded: bool,
    pub playing: bool,
    pub pos_sec: f32,
    pub duration_sec: f32,
    pub audition_playing: bool,
}

struct SharedState {
    decks: [DeckSlot; MAX_DECKS],
    sample_rate: AtomicU32,
    master_deck: AtomicI8,
    master_bpm_bits: AtomicU32,
    master_phase_bits: AtomicU64, // f64 internal free-running beat clock phase 0..1
    master_gain_bits: AtomicU32,
    master_peak_l_bits: AtomicU32,
    master_peak_r_bits: AtomicU32,
    crossfader_bits: AtomicU32, // -1.0 (A) .. +1.0 (B)
    cf_mode: AtomicU8,          // 0=Smooth, 1=Cut, 2=Filter, 3=Echo Out
    fx_mode: AtomicU8,          // 0=Off, 1=Echo, 2=Reverb, 3=Flanger
    fx_beats_bits: AtomicU32,
    fx_wet_bits: AtomicU32,
    // Timeline live playback
    timeline_gen: AtomicU64,
    timeline_loaded: AtomicBool,
    timeline_playing: AtomicBool,
    timeline_pos_bits: AtomicU64,
    timeline_dur_bits: AtomicU32,
    timeline_pending: Mutex<Option<Option<Arc<TimelineProgram>>>>,
    timeline_retired: Mutex<Option<Arc<TimelineProgram>>>,
    // Double-drop audition preview voice
    audition_playing: AtomicBool,
    audition_pos_bits: AtomicU64,
    audition_pending: Mutex<Option<Option<Arc<Vec<f32>>>>>,
    audition_retired: Mutex<Option<Arc<Vec<f32>>>>,
    audio_ready: AtomicBool,
    audio_headless: AtomicBool,
    shutdown: AtomicBool,
}

impl SharedState {
    fn new(sr: u32) -> Self {
        Self {
            decks: [
                DeckSlot::new(1), // Deck 1 -> Crossfader A
                DeckSlot::new(2), // Deck 2 -> Crossfader B
                DeckSlot::new(1), // Deck 3 -> Crossfader A
                DeckSlot::new(2), // Deck 4 -> Crossfader B
            ],
            sample_rate: AtomicU32::new(sr),
            master_deck: AtomicI8::new(-1),
            master_bpm_bits: AtomicU32::new(124.0_f32.to_bits()),
            master_phase_bits: AtomicU64::new(0.0_f64.to_bits()),
            master_gain_bits: AtomicU32::new(0.0_f32.to_bits()),
            master_peak_l_bits: AtomicU32::new(0.0_f32.to_bits()),
            master_peak_r_bits: AtomicU32::new(0.0_f32.to_bits()),
            crossfader_bits: AtomicU32::new(0.0_f32.to_bits()),
            cf_mode: AtomicU8::new(0),
            fx_mode: AtomicU8::new(0),
            fx_beats_bits: AtomicU32::new(1.0_f32.to_bits()),
            fx_wet_bits: AtomicU32::new(0.35_f32.to_bits()),
            timeline_gen: AtomicU64::new(0),
            timeline_loaded: AtomicBool::new(false),
            timeline_playing: AtomicBool::new(false),
            timeline_pos_bits: AtomicU64::new(0.0_f64.to_bits()),
            timeline_dur_bits: AtomicU32::new(0.0_f32.to_bits()),
            timeline_pending: Mutex::new(None),
            timeline_retired: Mutex::new(None),
            audition_playing: AtomicBool::new(false),
            audition_pos_bits: AtomicU64::new(0.0_f64.to_bits()),
            audition_pending: Mutex::new(None),
            audition_retired: Mutex::new(None),
            audio_ready: AtomicBool::new(false),
            audio_headless: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
        }
    }
}

struct AudioCallbackState {
    dsp: [DeckDspChain; MAX_DECKS],
    stretch: [RealTimeDeckStretcher; MAX_DECKS],
    active_bufs: [Option<Arc<LoadedBuffer>>; MAX_DECKS],
    fx: MasterFxUnit,
    timeline: TimelineVoice,
    audition_buf: Option<Arc<Vec<f32>>>,
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    scratch_fx_l: Vec<f32>,
    scratch_fx_r: Vec<f32>,
}

impl AudioCallbackState {
    fn new(sr: u32) -> Self {
        let srf = sr.max(8000) as f64;
        Self {
            dsp: [
                DeckDspChain::new(srf),
                DeckDspChain::new(srf),
                DeckDspChain::new(srf),
                DeckDspChain::new(srf),
            ],
            stretch: [
                RealTimeDeckStretcher::new(sr),
                RealTimeDeckStretcher::new(sr),
                RealTimeDeckStretcher::new(sr),
                RealTimeDeckStretcher::new(sr),
            ],
            active_bufs: [None, None, None, None],
            fx: MasterFxUnit::new(srf),
            timeline: TimelineVoice::new(),
            audition_buf: None,
            scratch_l: vec![0.0_f32; mixer_dsp::MAX_STRETCH_OUT],
            scratch_r: vec![0.0_f32; mixer_dsp::MAX_STRETCH_OUT],
            scratch_fx_l: vec![0.0_f32; mixer_dsp::MAX_STRETCH_OUT],
            scratch_fx_r: vec![0.0_f32; mixer_dsp::MAX_STRETCH_OUT],
        }
    }
}

#[inline]
fn wrap_phase_error(diff: f64) -> f64 {
    let mut e = diff.rem_euclid(1.0);
    if e > 0.5 {
        e -= 1.0;
    }
    e
}

#[inline]
fn compute_beat_state(pos_sec: f64, first_downbeat_sec: f64, bpm: f64) -> (f64, u8) {
    if bpm <= 20.0 {
        return (0.0, 1);
    }
    let beats_elapsed = (pos_sec - first_downbeat_sec) * (bpm / 60.0);
    let phase = beats_elapsed.rem_euclid(1.0);
    let bar_beat = (beats_elapsed.floor() as i64).rem_euclid(4) as u8 + 1;
    (phase, bar_beat)
}

#[inline]
fn snap_sec_to_beat(sec: f64, first_beat_sec: f64, bpm: f64) -> f64 {
    if bpm <= 20.0 {
        return sec.max(0.0);
    }
    let beat_sec = 60.0 / bpm;
    let beats = ((sec - first_beat_sec) / beat_sec).round();
    (first_beat_sec + beats * beat_sec).max(0.0)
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

    pub fn master_deck(&self) -> i8 {
        self.shared.master_deck.load(Ordering::Relaxed)
    }

    pub fn set_master_deck(&self, deck: i8) {
        let clamped = if (0..MAX_DECKS as i8).contains(&deck) { deck } else { -1 };
        self.shared.master_deck.store(clamped, Ordering::Relaxed);
        if clamped >= 0 {
            let s = &self.shared.decks[clamped as usize];
            let bpm = f32::from_bits(s.grid_bpm_bits.load(Ordering::Relaxed));
            let rate = f32::from_bits(s.rate_bits.load(Ordering::Relaxed));
            if bpm > 20.0 {
                self.set_master_bpm(bpm * rate);
            }
            // Master deck itself disables follower sync to prevent circular lock.
            s.sync_enabled.store(false, Ordering::Relaxed);
        }
    }

    pub fn master_bpm(&self) -> f32 {
        let md = self.shared.master_deck.load(Ordering::Relaxed);
        if md >= 0 && (md as usize) < MAX_DECKS {
            let s = &self.shared.decks[md as usize];
            if s.loaded.load(Ordering::Relaxed) {
                let bpm = f32::from_bits(s.grid_bpm_bits.load(Ordering::Relaxed));
                let rate = f32::from_bits(s.rate_bits.load(Ordering::Relaxed));
                if bpm > 20.0 {
                    return bpm * rate;
                }
            }
        }
        f32::from_bits(self.shared.master_bpm_bits.load(Ordering::Relaxed))
    }

    pub fn set_master_bpm(&self, bpm: f32) {
        let clamped = bpm.clamp(40.0, 240.0);
        self.shared
            .master_bpm_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
        let md = self.shared.master_deck.load(Ordering::Relaxed);
        if md >= 0 && (md as usize) < MAX_DECKS {
            let s = &self.shared.decks[md as usize];
            if s.loaded.load(Ordering::Relaxed) {
                let grid_bpm = f32::from_bits(s.grid_bpm_bits.load(Ordering::Relaxed));
                if grid_bpm > 20.0 {
                    let rate = (clamped / grid_bpm).clamp(0.25, 4.0);
                    s.rate_bits.store(rate.to_bits(), Ordering::Relaxed);
                }
            }
        }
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

    pub fn crossfader(&self) -> f32 {
        f32::from_bits(self.shared.crossfader_bits.load(Ordering::Relaxed))
    }

    pub fn cf_mode(&self) -> u8 {
        self.shared.cf_mode.load(Ordering::Relaxed)
    }

    pub fn set_crossfader(&self, pos: f32, mode: Option<u8>) {
        self.shared
            .crossfader_bits
            .store(pos.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        if let Some(m) = mode {
            self.shared.cf_mode.store(m.min(3), Ordering::Relaxed);
        }
    }

    pub fn fx_state(&self) -> (u8, f32, f32) {
        (
            self.shared.fx_mode.load(Ordering::Relaxed),
            f32::from_bits(self.shared.fx_beats_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.shared.fx_wet_bits.load(Ordering::Relaxed)),
        )
    }

    pub fn set_fx(&self, mode: u8, beats: f32, wet: f32) {
        self.shared.fx_mode.store(mode.min(3), Ordering::Relaxed);
        self.shared
            .fx_beats_bits
            .store(beats.clamp(0.125, 4.0).to_bits(), Ordering::Relaxed);
        self.shared
            .fx_wet_bits
            .store(wet.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_loading(&self, deck: usize, loading: bool) {
        if deck < MAX_DECKS {
            self.shared.decks[deck].loading.store(loading, Ordering::Release);
        }
    }

    pub fn load_deck(&self, deck: usize, audio_path: &Path, meta: DeckAudioMeta) -> Result<(), String> {
        if deck >= MAX_DECKS {
            return Err("deck index out of range (0..3)".to_string());
        }
        let generation = self.shared.decks[deck].load_gen.fetch_add(1, Ordering::AcqRel) + 1;
        load_deck_into_shared(&self.shared, deck, audio_path, meta, generation)
    }

    pub fn load_deck_async(
        &self,
        deck: usize,
        audio_path: std::path::PathBuf,
        meta: DeckAudioMeta,
    ) -> Result<(), String> {
        if deck >= MAX_DECKS {
            return Err("deck index out of range (0..3)".to_string());
        }
        let generation = self.shared.decks[deck].load_gen.fetch_add(1, Ordering::AcqRel) + 1;
        self.shared.decks[deck].loading.store(true, Ordering::Release);
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name(format!("djbrain-load-{deck}"))
            .spawn(move || {
                let _ = load_deck_into_shared(&shared, deck, &audio_path, meta, generation);
            })
            .map_err(|e| {
                self.shared.decks[deck].loading.store(false, Ordering::Release);
                e.to_string()
            })?;
        Ok(())
    }

    pub fn load_timeline_async(
        &self,
        project: dj_brain_core::MixProject,
        library_root: std::path::PathBuf,
    ) -> Result<(), String> {
        dj_brain_core::validate_mix_project(&project)?;
        let generation = self.shared.timeline_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name("djbrain-timeline-load".to_string())
            .spawn(move || {
                let sr = shared.sample_rate.load(Ordering::Relaxed).max(8000);
                if let Ok(prog) = build_timeline_program(&project, &library_root, sr) {
                    if shared.shutdown.load(Ordering::Relaxed)
                        || shared.timeline_gen.load(Ordering::Acquire) != generation
                    {
                        return;
                    }
                    let mut pending = shared.timeline_pending.lock();
                    if shared.timeline_gen.load(Ordering::Acquire) != generation {
                        return;
                    }
                    shared
                        .timeline_dur_bits
                        .store((prog.duration_sec as f32).to_bits(), Ordering::Relaxed);
                    shared.timeline_pos_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
                    shared.timeline_playing.store(false, Ordering::Release);
                    *pending = Some(Some(Arc::new(prog)));
                    shared.timeline_loaded.store(true, Ordering::Release);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn unload_deck(&self, deck: usize) {
        if deck >= MAX_DECKS {
            return;
        }
        let slot = &self.shared.decks[deck];
        slot.load_gen.fetch_add(1, Ordering::AcqRel);
        slot.playing.store(false, Ordering::Release);
        slot.loaded.store(false, Ordering::Release);
        slot.loading.store(false, Ordering::Release);
        slot.sync_enabled.store(false, Ordering::Relaxed);
        slot.loop_enabled.store(false, Ordering::Relaxed);
        slot.playhead_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        *slot.buffer.lock() = None;
        *slot.pending_swap.lock() = Some(None);
        if self.shared.master_deck.load(Ordering::Relaxed) == deck as i8 {
            self.shared.master_deck.store(-1, Ordering::Relaxed);
        }
    }

    pub fn set_playing(&self, deck: usize, playing: bool) {
        if deck < MAX_DECKS {
            let slot = &self.shared.decks[deck];
            if !playing || slot.loaded.load(Ordering::Acquire) {
                slot.playing.store(playing, Ordering::Release);
                if playing && slot.sync_enabled.load(Ordering::Relaxed) {
                    self.align_phase_to_master(deck);
                }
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
            slot.seek_reset.store(true, Ordering::Release);
        }
    }

    pub fn cue_jump(&self, deck: usize, target_sec: f64) {
        if deck >= MAX_DECKS {
            return;
        }
        let slot = &self.shared.decks[deck];
        let bpm = f32::from_bits(slot.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        let fb = f64::from_bits(slot.first_beat_bits.load(Ordering::Relaxed));
        let final_sec = if slot.quantize.load(Ordering::Relaxed) {
            snap_sec_to_beat(target_sec, fb, bpm)
        } else {
            target_sec.max(0.0)
        };
        self.seek(deck, final_sec as f32);
    }

    pub fn edit_grid(&self, deck: usize, bpm: f32, first_beat_sec: f64, first_downbeat_sec: f64) {
        if deck >= MAX_DECKS {
            return;
        }
        let s = &self.shared.decks[deck];
        s.grid_bpm_bits.store(bpm.clamp(40.0, 240.0).to_bits(), Ordering::Relaxed);
        s.first_beat_bits.store(first_beat_sec.max(0.0).to_bits(), Ordering::Relaxed);
        s.first_downbeat_bits.store(first_downbeat_sec.max(0.0).to_bits(), Ordering::Relaxed);
    }

    fn align_phase_to_master(&self, deck: usize) {
        let sr = self.sample_rate().max(1) as f64;
        let md = self.shared.master_deck.load(Ordering::Relaxed);
        let (target_bpm, target_phase) = if md >= 0 && (md as usize) < MAX_DECKS && md as usize != deck {
            let ms = &self.shared.decks[md as usize];
            let m_bpm = f32::from_bits(ms.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
            let m_rate = f32::from_bits(ms.rate_bits.load(Ordering::Relaxed)) as f64;
            let m_eff = (m_bpm * m_rate).clamp(40.0, 240.0);
            let m_pos = f64::from_bits(ms.playhead_bits.load(Ordering::Relaxed)) / sr;
            let m_fd = f64::from_bits(ms.first_downbeat_bits.load(Ordering::Relaxed));
            let (ph, _) = compute_beat_state(m_pos, m_fd, m_bpm);
            (m_eff, ph)
        } else {
            let bpm = f32::from_bits(self.shared.master_bpm_bits.load(Ordering::Relaxed)) as f64;
            let ph = f64::from_bits(self.shared.master_phase_bits.load(Ordering::Relaxed));
            (bpm, ph)
        };

        let s = &self.shared.decks[deck];
        let d_bpm = f32::from_bits(s.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        if d_bpm <= 20.0 {
            return;
        }
        let folded = fold_bpm_strict_octave(d_bpm, target_bpm);
        let new_rate = (target_bpm / folded).clamp(0.25, 4.0);
        // Check: playing at `rate = target_bpm / folded` makes deck's effective octave-folded BPM equal `target_bpm`.
        s.rate_bits.store((new_rate as f32).to_bits(), Ordering::Relaxed);

        let cur_sec = f64::from_bits(s.playhead_bits.load(Ordering::Relaxed)) / sr;
        let fd = f64::from_bits(s.first_downbeat_bits.load(Ordering::Relaxed));
        let (cur_ph, _) = compute_beat_state(cur_sec, fd, d_bpm);
        let err_beats = wrap_phase_error(cur_ph - target_phase);
        let beat_sec = 60.0 / d_bpm;
        let max_sec = s.buffer.lock().as_ref().map(|b| b.frames as f64 / sr).unwrap_or(0.0);
        let snapped_sec = (cur_sec - err_beats * beat_sec).clamp(0.0, max_sec);
        s.playhead_bits.store((snapped_sec * sr).to_bits(), Ordering::Relaxed);
        s.seek_reset.store(true, Ordering::Release);
    }

    pub fn sync_deck(&self, deck: usize, enable: bool) {
        if deck >= MAX_DECKS {
            return;
        }
        let slot = &self.shared.decks[deck];
        if !enable {
            slot.sync_enabled.store(false, Ordering::Relaxed);
            slot.phase_offset_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            return;
        }
        // Promote another loaded/playing deck to Master if none is assigned or self was Master.
        let cur_md = self.shared.master_deck.load(Ordering::Relaxed);
        if cur_md < 0 || cur_md == deck as i8 {
            let candidate = (0..MAX_DECKS)
                .find(|&i| i != deck && self.shared.decks[i].playing.load(Ordering::Relaxed))
                .or_else(|| (0..MAX_DECKS).find(|&i| i != deck && self.shared.decks[i].loaded.load(Ordering::Relaxed)));
            if let Some(other) = candidate {
                self.set_master_deck(other as i8);
            }
        }
        slot.sync_enabled.store(true, Ordering::Relaxed);
        self.align_phase_to_master(deck);
    }

    pub fn key_sync_deck(&self, deck: usize) -> i32 {
        if deck >= MAX_DECKS {
            return 0;
        }
        let md = self.shared.master_deck.load(Ordering::Relaxed);
        if md < 0 || md as usize == deck || md as usize >= MAX_DECKS {
            return 0;
        }
        let from_key = self.shared.decks[deck]
            .buffer
            .lock()
            .as_ref()
            .map(|b| b.meta.camelot_key.clone())
            .unwrap_or_default();
        let to_key = self.shared.decks[md as usize]
            .buffer
            .lock()
            .as_ref()
            .map(|b| b.meta.camelot_key.clone())
            .unwrap_or_default();
        let shift = camelot_shift_semitones(&from_key, &to_key);
        self.shared.decks[deck]
            .key_shift_bits
            .store((shift as f32).to_bits(), Ordering::Relaxed);
        shift
    }

    pub fn set_loop(&self, deck: usize, beats: f32) {
        if deck >= MAX_DECKS {
            return;
        }
        let sr = self.sample_rate().max(1) as f64;
        let slot = &self.shared.decks[deck];
        let bpm = f32::from_bits(slot.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        if bpm <= 20.0 {
            return;
        }
        let beat_sec = 60.0 / bpm;
        let cur_sec = f64::from_bits(slot.playhead_bits.load(Ordering::Relaxed)) / sr;
        let fb = f64::from_bits(slot.first_beat_bits.load(Ordering::Relaxed));
        let start = if slot.quantize.load(Ordering::Relaxed) {
            snap_sec_to_beat(cur_sec, fb, bpm)
        } else {
            cur_sec
        };
        let safe_beats = beats.clamp(0.5, 64.0);
        let max_sec = slot.buffer.lock().as_ref().map(|b| b.frames as f64 / sr).unwrap_or(0.0);
        let clamped_start = start.clamp(0.0, (max_sec - 0.1).max(0.0));
        let end = (clamped_start + safe_beats as f64 * beat_sec).min(max_sec.max(clamped_start + 0.1));
        slot.loop_beats_bits.store(safe_beats.to_bits(), Ordering::Relaxed);
        slot.loop_start_bits.store(clamped_start.to_bits(), Ordering::Relaxed);
        slot.loop_end_bits.store(end.to_bits(), Ordering::Relaxed);
        slot.loop_enabled.store(true, Ordering::Release);
    }

    pub fn scale_loop(&self, deck: usize, factor: f32) {
        if deck >= MAX_DECKS {
            return;
        }
        let sr = self.sample_rate().max(1) as f64;
        let slot = &self.shared.decks[deck];
        let bpm = f32::from_bits(slot.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        let cur_beats = f32::from_bits(slot.loop_beats_bits.load(Ordering::Relaxed));
        let new_beats = (cur_beats * factor).clamp(0.5, 64.0);
        let start = f64::from_bits(slot.loop_start_bits.load(Ordering::Relaxed));
        let max_sec = slot.buffer.lock().as_ref().map(|b| b.frames as f64 / sr).unwrap_or(0.0);
        let end = (start + new_beats as f64 * (60.0 / bpm.max(20.0))).min(max_sec.max(start + 0.05));
        slot.loop_beats_bits.store(new_beats.to_bits(), Ordering::Relaxed);
        slot.loop_end_bits.store(end.to_bits(), Ordering::Relaxed);
    }

    pub fn exit_loop(&self, deck: usize) {
        if deck < MAX_DECKS {
            self.shared.decks[deck].loop_enabled.store(false, Ordering::Release);
        }
    }

    pub fn beat_jump(&self, deck: usize, beats: f32) {
        if deck >= MAX_DECKS {
            return;
        }
        let sr = self.sample_rate().max(1) as f64;
        let slot = &self.shared.decks[deck];
        let bpm = f32::from_bits(slot.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        if bpm <= 20.0 {
            return;
        }
        let cur_sec = f64::from_bits(slot.playhead_bits.load(Ordering::Relaxed)) / sr;
        let max_sec = slot.buffer.lock().as_ref().map(|b| b.frames as f64 / sr).unwrap_or(0.0);
        let next = (cur_sec + beats as f64 * (60.0 / bpm)).clamp(0.0, max_sec);
        slot.playhead_bits.store((next * sr).to_bits(), Ordering::Relaxed);
        if slot.loop_enabled.load(Ordering::Relaxed) {
            let ls = f64::from_bits(slot.loop_start_bits.load(Ordering::Relaxed));
            let le = f64::from_bits(slot.loop_end_bits.load(Ordering::Relaxed));
            let delta = next - cur_sec;
            let nls = (ls + delta).clamp(0.0, max_sec);
            let nle = (le + delta).clamp(nls + 0.05, max_sec.max(nls + 0.05));
            slot.loop_start_bits.store(nls.to_bits(), Ordering::Relaxed);
            slot.loop_end_bits.store(nle.to_bits(), Ordering::Relaxed);
        }
        slot.seek_reset.store(true, Ordering::Release);
    }

    pub fn set_nudge(&self, deck: usize, delta_rate: f32) {
        if deck < MAX_DECKS {
            self.shared.decks[deck]
                .nudge_bits
                .store(delta_rate.clamp(-0.08, 0.08).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn set_param(&self, deck: usize, param: &str, value: f32) {
        if deck >= MAX_DECKS {
            return;
        }
        let s = &self.shared.decks[deck];
        match param {
            "rate" => s.rate_bits.store(value.clamp(0.25, 4.0).to_bits(), Ordering::Relaxed),
            "key_shift" | "key_shift_semitones" => {
                s.key_shift_bits.store(value.clamp(-12.0, 12.0).to_bits(), Ordering::Relaxed);
            }
            "gain_db" => s.gain_db_bits.store(value.clamp(-48.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_low_db" => s.eq_low_bits.store(value.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_mid_db" => s.eq_mid_bits.store(value.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_high_db" => s.eq_high_bits.store(value.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed),
            "eq_kill_low" => update_bit(&s.eq_kill_bits, 0, value >= 0.5),
            "eq_kill_mid" => update_bit(&s.eq_kill_bits, 1, value >= 0.5),
            "eq_kill_high" => update_bit(&s.eq_kill_bits, 2, value >= 0.5),
            "filter" => s.filter_bits.store(value.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed),
            "hpf_hz" => {
                let fv = if value <= 25.0 { 0.0 } else { ((value / 25.0).ln() / (8000.0_f32 / 25.0).ln()).clamp(0.0, 1.0) };
                s.filter_bits.store(fv.to_bits(), Ordering::Relaxed);
            }
            "lpf_hz" => {
                let fv = if value >= 19_500.0 { 0.0 } else { -((18_000.0 / value.max(120.0)).ln() / (18_000.0_f32 / 120.0).ln()).clamp(0.0, 1.0) };
                s.filter_bits.store(fv.to_bits(), Ordering::Relaxed);
            }
            "fx_send" => s.fx_send_bits.store(value.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed),
            "cf_assign" => s.cf_assign.store((value.round() as i32).clamp(0, 2) as u8, Ordering::Relaxed),
            "stem_voc" => s.stem_bits[0].store(value.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed),
            "stem_mel" => s.stem_bits[1].store(value.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed),
            "stem_bas" => s.stem_bits[2].store(value.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed),
            "stem_drm" => s.stem_bits[3].store(value.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed),
            "key_lock" => s.key_lock.store(value >= 0.5, Ordering::Relaxed),
            "quantize" => s.quantize.store(value >= 0.5, Ordering::Relaxed),
            "muted" => s.muted.store(value >= 0.5, Ordering::Relaxed),
            "solo" => s.solo.store(value >= 0.5, Ordering::Relaxed),
            "sync" => self.sync_deck(deck, value >= 0.5),
            _ => {}
        }
    }

    // --- Live Arrangement Timeline controls ---

    pub fn install_timeline_program(&self, prog: TimelineProgram) {
        self.shared.timeline_gen.fetch_add(1, Ordering::AcqRel);
        let mut pending = self.shared.timeline_pending.lock();
        self.shared
            .timeline_dur_bits
            .store((prog.duration_sec as f32).to_bits(), Ordering::Relaxed);
        self.shared.timeline_pos_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        self.shared.timeline_playing.store(false, Ordering::Release);
        *pending = Some(Some(Arc::new(prog)));
        self.shared.timeline_loaded.store(true, Ordering::Release);
    }

    pub fn timeline_set_playing(&self, playing: bool) {
        if !playing || self.shared.timeline_loaded.load(Ordering::Acquire) {
            self.shared.timeline_playing.store(playing, Ordering::Release);
        }
    }

    pub fn timeline_seek(&self, sec: f32) {
        let dur = f32::from_bits(self.shared.timeline_dur_bits.load(Ordering::Relaxed)) as f64;
        let clamped = (sec.max(0.0) as f64).clamp(0.0, dur.max(0.0));
        self.shared.timeline_pos_bits.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn timeline_view(&self) -> TimelineStateView {
        TimelineStateView {
            loaded: self.shared.timeline_loaded.load(Ordering::Acquire),
            playing: self.shared.timeline_playing.load(Ordering::Acquire),
            pos_sec: f64::from_bits(self.shared.timeline_pos_bits.load(Ordering::Relaxed)) as f32,
            duration_sec: f32::from_bits(self.shared.timeline_dur_bits.load(Ordering::Relaxed)),
            audition_playing: self.shared.audition_playing.load(Ordering::Acquire),
        }
    }

    // --- Double-Drop Audition Preview Voice ---

    pub fn play_audition_pcm(&self, stereo_pcm: Vec<f32>) {
        self.shared.audition_pos_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        *self.shared.audition_pending.lock() = Some(Some(Arc::new(stereo_pcm)));
        self.shared.audition_playing.store(true, Ordering::Release);
    }

    pub fn stop_audition(&self) {
        self.shared.audition_playing.store(false, Ordering::Release);
        *self.shared.audition_pending.lock() = Some(None);
    }

    pub fn deck_view(&self, deck: usize) -> DeckStateView {
        let s = &self.shared.decks[deck.min(MAX_DECKS - 1)];
        let sr = self.sample_rate().max(1) as f64;
        let meta = s.buffer.lock().as_ref().map(|b| b.meta.clone());
        let dur = meta.as_ref().map(|m| m.duration_sec).unwrap_or(0.0);
        let bpm = f32::from_bits(s.grid_bpm_bits.load(Ordering::Relaxed));
        DeckStateView {
            loaded: s.loaded.load(Ordering::Acquire),
            loading: s.loading.load(Ordering::Acquire),
            playing: s.playing.load(Ordering::Acquire),
            key_lock: s.key_lock.load(Ordering::Relaxed),
            muted: s.muted.load(Ordering::Relaxed),
            solo: s.solo.load(Ordering::Relaxed),
            sync_enabled: s.sync_enabled.load(Ordering::Relaxed),
            quantize: s.quantize.load(Ordering::Relaxed),
            eq_kill_bits: s.eq_kill_bits.load(Ordering::Relaxed),
            cf_assign: s.cf_assign.load(Ordering::Relaxed),
            loop_enabled: s.loop_enabled.load(Ordering::Relaxed),
            bar_beat: s.bar_beat.load(Ordering::Relaxed),
            playhead_sec: (f64::from_bits(s.playhead_bits.load(Ordering::Relaxed)) / sr) as f32,
            duration_sec: dur,
            bpm,
            first_beat_sec: f64::from_bits(s.first_beat_bits.load(Ordering::Relaxed)) as f32,
            first_downbeat_sec: f64::from_bits(s.first_downbeat_bits.load(Ordering::Relaxed)) as f32,
            rate: f32::from_bits(s.rate_bits.load(Ordering::Relaxed)),
            key_shift_semitones: f32::from_bits(s.key_shift_bits.load(Ordering::Relaxed)),
            gain_db: f32::from_bits(s.gain_db_bits.load(Ordering::Relaxed)),
            eq_low_db: f32::from_bits(s.eq_low_bits.load(Ordering::Relaxed)),
            eq_mid_db: f32::from_bits(s.eq_mid_bits.load(Ordering::Relaxed)),
            eq_high_db: f32::from_bits(s.eq_high_bits.load(Ordering::Relaxed)),
            filter_val: f32::from_bits(s.filter_bits.load(Ordering::Relaxed)),
            fx_send: f32::from_bits(s.fx_send_bits.load(Ordering::Relaxed)),
            loop_start_sec: f64::from_bits(s.loop_start_bits.load(Ordering::Relaxed)) as f32,
            loop_end_sec: f64::from_bits(s.loop_end_bits.load(Ordering::Relaxed)) as f32,
            loop_beats: f32::from_bits(s.loop_beats_bits.load(Ordering::Relaxed)),
            beat_phase: f32::from_bits(s.beat_phase_bits.load(Ordering::Relaxed)),
            phase_offset_beats: f32::from_bits(s.phase_offset_bits.load(Ordering::Relaxed)),
            stems: [
                f32::from_bits(s.stem_bits[0].load(Ordering::Relaxed)),
                f32::from_bits(s.stem_bits[1].load(Ordering::Relaxed)),
                f32::from_bits(s.stem_bits[2].load(Ordering::Relaxed)),
                f32::from_bits(s.stem_bits[3].load(Ordering::Relaxed)),
            ],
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
        self.shared.timeline_playing.store(false, Ordering::Release);
        self.shared.audition_playing.store(false, Ordering::Release);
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

fn load_deck_into_shared(
    shared: &Arc<SharedState>,
    deck: usize,
    audio_path: &Path,
    meta: DeckAudioMeta,
    generation: u64,
) -> Result<(), String> {
    let slot = &shared.decks[deck];
    slot.loading.store(true, Ordering::Release);
    let decoded = match decode_stereo_f32(audio_path) {
        Ok(d) => d,
        Err(e) => {
            if slot.load_gen.load(Ordering::Acquire) == generation {
                slot.loading.store(false, Ordering::Release);
            }
            return Err(format!("Decode failed: {e}"));
        }
    };
    if shared.shutdown.load(Ordering::Relaxed) || slot.load_gen.load(Ordering::Acquire) != generation {
        return Ok(());
    }
    let out_sr = shared.sample_rate.load(Ordering::Relaxed).max(8000);
    let pcm = resample_stereo(&decoded.stereo, decoded.sample_rate, out_sr);
    if shared.shutdown.load(Ordering::Relaxed) || slot.load_gen.load(Ordering::Acquire) != generation {
        return Ok(());
    }
    let frames = pcm.len() / 2;
    let mut final_meta = meta;
    final_meta.duration_sec = (frames as f32) / (out_sr as f32);
    let grid_bpm = if final_meta.bpm > 20.0 { final_meta.bpm } else { 120.0 };
    let loaded = Arc::new(LoadedBuffer {
        stereo: Arc::new(pcm),
        frames,
        meta: final_meta.clone(),
    });
    let mut pending = slot.pending_swap.lock();
    if shared.shutdown.load(Ordering::Relaxed) || slot.load_gen.load(Ordering::Acquire) != generation {
        return Ok(());
    }
    slot.playing.store(false, Ordering::Release);
    slot.playhead_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
    slot.rate_bits.store(1.0_f32.to_bits(), Ordering::Relaxed);
    slot.key_shift_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
    slot.loop_enabled.store(false, Ordering::Relaxed);
    slot.sync_enabled.store(false, Ordering::Relaxed);
    slot.grid_bpm_bits.store(grid_bpm.to_bits(), Ordering::Relaxed);
    slot.first_beat_bits
        .store(final_meta.first_beat_sec.max(0.0).to_bits(), Ordering::Relaxed);
    slot.first_downbeat_bits
        .store(final_meta.first_downbeat_sec.max(0.0).to_bits(), Ordering::Relaxed);
    slot.seek_reset.store(true, Ordering::Release);
    *slot.buffer.lock() = Some(Arc::clone(&loaded));
    *pending = Some(Some(loaded));
    slot.loaded.store(true, Ordering::Release);
    slot.loading.store(false, Ordering::Release);

    if shared.master_deck.load(Ordering::Relaxed) < 0 {
        shared.master_deck.store(deck as i8, Ordering::Relaxed);
        shared.master_bpm_bits.store(grid_bpm.clamp(40.0, 240.0).to_bits(), Ordering::Relaxed);
        slot.sync_enabled.store(false, Ordering::Relaxed);
    }
    Ok(())
}

#[inline]
fn update_bit(atom: &AtomicU8, bit: u8, on: bool) {
    let mask = 1u8 << bit;
    if on {
        atom.fetch_or(mask, Ordering::Relaxed);
    } else {
        atom.fetch_and(!mask, Ordering::Relaxed);
    }
}

fn render_sub_block(
    shared: &SharedState,
    cb: &mut AudioCallbackState,
    out: &mut [f32],
    channels: usize,
) {
    let ch = channels.max(1);
    let frames = (out.len() / ch).min(mixer_dsp::MAX_STRETCH_OUT);
    let sr = shared.sample_rate.load(Ordering::Relaxed).max(8000) as f64;
    out[..frames * ch].fill(0.0);
    cb.scratch_fx_l[..frames].fill(0.0);
    cb.scratch_fx_r[..frames].fill(0.0);

    // Non-blocking try_lock swaps for Timeline & Audition voices; only swap when retired slot
    // is empty so large PCM Arcs are never freed inside the real-time audio callback.
    if let Some(mut ret) = shared.timeline_retired.try_lock()
        && ret.is_none()
        && let Some(mut g) = shared.timeline_pending.try_lock()
        && let Some(next_opt) = g.take()
    {
        if let Some(old) = cb.timeline.active_prog.take() {
            *ret = Some(old);
        }
        cb.timeline.active_prog = next_opt;
    }
    if let Some(mut ret) = shared.audition_retired.try_lock()
        && ret.is_none()
        && let Some(mut g) = shared.audition_pending.try_lock()
        && let Some(next_opt) = g.take()
    {
        if let Some(old) = cb.audition_buf.take() {
            *ret = Some(old);
        }
        cb.audition_buf = next_opt;
    }

    // Step 1: Determine Master Beat Clock (Master Deck or internal clock).
    let md = shared.master_deck.load(Ordering::Relaxed);
    let (master_bpm_eff, master_phase, master_playing) = if md >= 0
        && (md as usize) < MAX_DECKS
        && shared.decks[md as usize].loaded.load(Ordering::Relaxed)
    {
        let ms = &shared.decks[md as usize];
        let m_bpm = f32::from_bits(ms.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        let m_rate = f32::from_bits(ms.rate_bits.load(Ordering::Relaxed)) as f64;
        let m_pos = f64::from_bits(ms.playhead_bits.load(Ordering::Relaxed)) / sr;
        let m_fd = f64::from_bits(ms.first_downbeat_bits.load(Ordering::Relaxed));
        let (ph, bb) = compute_beat_state(m_pos, m_fd, m_bpm);
        ms.beat_phase_bits.store((ph as f32).to_bits(), Ordering::Relaxed);
        ms.bar_beat.store(bb, Ordering::Relaxed);
        ms.phase_offset_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        ((m_bpm * m_rate).clamp(40.0, 240.0), ph, ms.playing.load(Ordering::Relaxed))
    } else {
        let m_bpm = f32::from_bits(shared.master_bpm_bits.load(Ordering::Relaxed)) as f64;
        let mut ph = f64::from_bits(shared.master_phase_bits.load(Ordering::Relaxed));
        ph = (ph + (frames as f64 / sr) * (m_bpm / 60.0)).rem_euclid(1.0);
        shared.master_phase_bits.store(ph.to_bits(), Ordering::Relaxed);
        (m_bpm, ph, false)
    };

    let any_solo = shared.decks.iter().any(|d| d.solo.load(Ordering::Relaxed));
    let cf_pos = f32::from_bits(shared.crossfader_bits.load(Ordering::Relaxed)).clamp(-1.0, 1.0);
    let cf_mode = shared.cf_mode.load(Ordering::Relaxed);

    // Step 2: Render all 4 decks.
    for d_idx in 0..MAX_DECKS {
        let slot = &shared.decks[d_idx];
        if let Some(mut ret_guard) = slot.retired.try_lock()
            && ret_guard.is_none()
            && let Some(mut guard) = slot.pending_swap.try_lock()
            && let Some(next_opt) = guard.take()
        {
            if let Some(old_buf) = cb.active_bufs[d_idx].take() {
                *ret_guard = Some(old_buf);
            }
            cb.active_bufs[d_idx] = next_opt;
            cb.stretch[d_idx].reset();
            cb.dsp[d_idx].trigger_declick();
            slot.playhead_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        }

        if slot.seek_reset.swap(false, Ordering::AcqRel) {
            cb.stretch[d_idx].reset();
            cb.dsp[d_idx].trigger_declick();
        }

        if !slot.playing.load(Ordering::Acquire) || cb.active_bufs[d_idx].is_none() {
            slot.peak_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            slot.peak_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            slot.rms_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            slot.rms_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            continue;
        }

        let Some(ref buf) = cb.active_bufs[d_idx] else {
            continue;
        };

        let deck_bpm = f32::from_bits(slot.grid_bpm_bits.load(Ordering::Relaxed)) as f64;
        let first_downbeat = f64::from_bits(slot.first_downbeat_bits.load(Ordering::Relaxed));
        let mut pos = f64::from_bits(slot.playhead_bits.load(Ordering::Relaxed));
        let (ph_now, bb_now) = compute_beat_state(pos / sr, first_downbeat, deck_bpm);
        slot.beat_phase_bits.store((ph_now as f32).to_bits(), Ordering::Relaxed);
        slot.bar_beat.store(bb_now, Ordering::Relaxed);

        let err_beats = wrap_phase_error(ph_now - master_phase);
        if d_idx as i8 != md {
            slot.phase_offset_bits.store((err_beats as f32).to_bits(), Ordering::Relaxed);
        }

        // Compute playback rate with octave-folded Beat Sync + soft ±0.15% PLL + temporary nudge.
        let mut rate = f32::from_bits(slot.rate_bits.load(Ordering::Relaxed)).clamp(0.25, 4.0) as f64;
        if slot.sync_enabled.load(Ordering::Relaxed) && d_idx as i8 != md && deck_bpm > 20.0 {
            let folded = fold_bpm_strict_octave(deck_bpm, master_bpm_eff);
            rate = (master_bpm_eff / folded).clamp(0.25, 4.0);
            if master_playing {
                let pll = (-err_beats * 0.015).clamp(-0.0015, 0.0015);
                rate = (rate * (1.0 + pll)).clamp(0.25, 4.0);
            }
            slot.rate_bits.store((rate as f32).to_bits(), Ordering::Relaxed);
        }
        let nudge = f32::from_bits(slot.nudge_bits.load(Ordering::Relaxed)) as f64;
        let eff_rate = (rate * (1.0 + nudge)).clamp(0.25, 4.0);

        let loop_range = if slot.loop_enabled.load(Ordering::Relaxed) {
            let ls = f64::from_bits(slot.loop_start_bits.load(Ordering::Relaxed)) * sr;
            let le = f64::from_bits(slot.loop_end_bits.load(Ordering::Relaxed)) * sr;
            if le > ls + 64.0 { Some((ls, le)) } else { None }
        } else {
            None
        };

        let key_lock = slot.key_lock.load(Ordering::Relaxed);
        let key_shift = f32::from_bits(slot.key_shift_bits.load(Ordering::Relaxed));
        let max_f = buf.frames;
        let pcm = &buf.stereo;

        if key_lock {
            cb.stretch[d_idx].set_key_shift_semitones(key_shift);
            let (new_pos, reached_end, _wrapped) =
                cb.stretch[d_idx].process_block(pcm, max_f, pos, eff_rate, frames, loop_range);
            for f in 0..frames {
                let (l, r) = cb.stretch[d_idx].out_sample(f);
                cb.scratch_l[f] = l;
                cb.scratch_r[f] = r;
            }
            pos = new_pos;
            if reached_end {
                slot.playing.store(false, Ordering::Release);
            }
        } else {
            for f in 0..frames {
                if let Some((ls, le)) = loop_range
                    && pos >= le
                {
                    pos = ls + (pos - le);
                    cb.dsp[d_idx].trigger_declick();
                }
                let idx = pos as usize;
                if idx + 1 >= max_f {
                    cb.scratch_l[f] = 0.0;
                    cb.scratch_r[f] = 0.0;
                    slot.playing.store(false, Ordering::Release);
                    pos = max_f as f64;
                } else {
                    let frac = (pos - idx as f64) as f32;
                    cb.scratch_l[f] = pcm[idx * 2] * (1.0 - frac) + pcm[(idx + 1) * 2] * frac;
                    cb.scratch_r[f] = pcm[idx * 2 + 1] * (1.0 - frac) + pcm[(idx + 1) * 2 + 1] * frac;
                    pos += eff_rate;
                }
            }
        }
        slot.playhead_bits.store(pos.to_bits(), Ordering::Relaxed);

        // Gain, Kill EQ, Color FX Filter, 4-Stem Isolator, Crossfader Curve & FX Send.
        let audible = if any_solo {
            slot.solo.load(Ordering::Relaxed)
        } else {
            !slot.muted.load(Ordering::Relaxed)
        };
        let cf_assign = slot.cf_assign.load(Ordering::Relaxed);
        let (cf_gain, cf_hpf, cf_echo_boost) = if cf_assign == 0 {
            (1.0_f32, 0.0_f32, 0.0_f32)
        } else {
            // side_t: 1.0 = fully open, 0.0 = fully faded out
            let side_t = if cf_assign == 1 {
                ((1.0 - cf_pos) * 0.5).clamp(0.0, 1.0)
            } else {
                ((1.0 + cf_pos) * 0.5).clamp(0.0, 1.0)
            };
            match cf_mode {
                0 => ((side_t * std::f32::consts::FRAC_PI_2).sin(), 0.0, 0.0), // Equal-power Smooth
                1 => (if side_t > 0.08 { 1.0 } else { side_t / 0.08 }, 0.0, 0.0), // Sharp Cut
                2 => ((side_t * std::f32::consts::FRAC_PI_2).sin(), (1.0 - side_t).powf(1.2), 0.0), // Filter Fade
                3 => ((side_t * std::f32::consts::FRAC_PI_2).sin(), 0.0, (1.0 - side_t) * 0.85), // Echo Out
                _ => (side_t, 0.0, 0.0),
            }
        };

        let gain_lin = if audible {
            mixer_dsp::db_to_lin(f32::from_bits(slot.gain_db_bits.load(Ordering::Relaxed))) * cf_gain
        } else {
            0.0
        };
        let kill_bits = slot.eq_kill_bits.load(Ordering::Relaxed);
        let eq_lo = if (kill_bits & 1) != 0 {
            0.0
        } else {
            let db = f32::from_bits(slot.eq_low_bits.load(Ordering::Relaxed));
            if db <= -23.5 { 0.0 } else { mixer_dsp::db_to_lin(db) }
        };
        let eq_mid = if (kill_bits & 2) != 0 {
            0.0
        } else {
            let db = f32::from_bits(slot.eq_mid_bits.load(Ordering::Relaxed));
            if db <= -23.5 { 0.0 } else { mixer_dsp::db_to_lin(db) }
        };
        let eq_hi = if (kill_bits & 4) != 0 {
            0.0
        } else {
            let db = f32::from_bits(slot.eq_high_bits.load(Ordering::Relaxed));
            if db <= -23.5 { 0.0 } else { mixer_dsp::db_to_lin(db) }
        };
        let stems = [
            f32::from_bits(slot.stem_bits[0].load(Ordering::Relaxed)),
            f32::from_bits(slot.stem_bits[1].load(Ordering::Relaxed)),
            f32::from_bits(slot.stem_bits[2].load(Ordering::Relaxed)),
            f32::from_bits(slot.stem_bits[3].load(Ordering::Relaxed)),
        ];
        let filter_val = f32::from_bits(slot.filter_bits.load(Ordering::Relaxed));
        let fx_send = (f32::from_bits(slot.fx_send_bits.load(Ordering::Relaxed)) + cf_echo_boost)
            .clamp(0.0, 1.0);

        cb.dsp[d_idx].update_color_filter(filter_val);
        cb.dsp[d_idx].update_cf_hpf(cf_hpf);

        let mut pk_l = 0.0_f32;
        let mut pk_r = 0.0_f32;
        let mut sq_l = 0.0_f32;
        let mut sq_r = 0.0_f32;
        for f in 0..frames {
            let (dl, dr) = cb.dsp[d_idx].process_sample(
                cb.scratch_l[f],
                cb.scratch_r[f],
                eq_lo,
                eq_mid,
                eq_hi,
                stems,
            );
            let l_out = dl * gain_lin;
            let r_out = dr * gain_lin;
            pk_l = pk_l.max(l_out.abs());
            pk_r = pk_r.max(r_out.abs());
            sq_l += l_out * l_out;
            sq_r += r_out * r_out;
            out[f * ch] += l_out;
            if ch >= 2 {
                out[f * ch + 1] += r_out;
            }
            if fx_send > 0.001 {
                cb.scratch_fx_l[f] += l_out * fx_send;
                cb.scratch_fx_r[f] += r_out * fx_send;
            }
        }
        let inv_n = 1.0 / frames.max(1) as f32;
        slot.peak_l_bits.store(pk_l.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        slot.peak_r_bits.store(pk_r.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        slot.rms_l_bits.store((sq_l * inv_n).sqrt().clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        slot.rms_r_bits.store((sq_r * inv_n).sqrt().clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
    }

    // Step 3: Mix live FL Studio Arrangement Timeline if playing.
    let mut tl_echo_active = false;
    if shared.timeline_playing.load(Ordering::Acquire) {
        let mut pos_sec = f64::from_bits(shared.timeline_pos_bits.load(Ordering::Relaxed));
        let mut tl_playing = true;
        tl_echo_active = cb.timeline.render_block(
            &mut pos_sec,
            &mut out[..frames * ch],
            ch,
            &mut tl_playing,
            &mut cb.scratch_fx_l[..frames],
            &mut cb.scratch_fx_r[..frames],
        );
        shared.timeline_pos_bits.store(pos_sec.to_bits(), Ordering::Relaxed);
        if !tl_playing {
            shared.timeline_playing.store(false, Ordering::Release);
        }
    }

    // Step 4: Mix Double-Drop Audition Preview Voice if playing.
    if shared.audition_playing.load(Ordering::Acquire)
        && let Some(ref aud) = cb.audition_buf
    {
        let max_f = aud.len() / 2;
        let mut pos = f64::from_bits(shared.audition_pos_bits.load(Ordering::Relaxed)) as usize;
        for f in 0..frames {
            if pos >= max_f {
                shared.audition_playing.store(false, Ordering::Release);
                break;
            }
            out[f * ch] += aud[pos * 2] * 0.9;
            if ch >= 2 {
                out[f * ch + 1] += aud[pos * 2 + 1] * 0.9;
            }
            pos += 1;
        }
        shared.audition_pos_bits.store((pos as f64).to_bits(), Ordering::Relaxed);
    }

    // Step 5: Master Beat FX bus + Master Gain + Soft Ceiling Limiter.
    let fx_mode = shared.fx_mode.load(Ordering::Relaxed);
    let fx_beats = f32::from_bits(shared.fx_beats_bits.load(Ordering::Relaxed));
    let fx_wet = f32::from_bits(shared.fx_wet_bits.load(Ordering::Relaxed));
    let eff_fx_mode = if fx_mode == 0 && tl_echo_active { 1 } else { fx_mode };
    let eff_fx_wet = if fx_mode == 0 && tl_echo_active { 1.0 } else { fx_wet };
    let master_lin = mixer_dsp::db_to_lin(f32::from_bits(shared.master_gain_bits.load(Ordering::Relaxed)));
    let mut m_peak_l = 0.0_f32;
    let mut m_peak_r = 0.0_f32;
    for f in 0..frames {
        let (fxl, fxr) = cb.fx.process_send(
            eff_fx_mode,
            cb.scratch_fx_l[f],
            cb.scratch_fx_r[f],
            master_bpm_eff as f32,
            fx_beats,
            eff_fx_wet,
        );
        let l = ((out[f * ch] + fxl) * master_lin).tanh();
        out[f * ch] = l;
        m_peak_l = m_peak_l.max(l.abs());
        if ch >= 2 {
            let r = ((out[f * ch + 1] + fxr) * master_lin).tanh();
            out[f * ch + 1] = r;
            m_peak_r = m_peak_r.max(r.abs());
        } else {
            m_peak_r = m_peak_l;
        }
    }
    shared.master_peak_l_bits.store(m_peak_l.to_bits(), Ordering::Relaxed);
    shared.master_peak_r_bits.store(m_peak_r.to_bits(), Ordering::Relaxed);
}

fn render_mix_block(
    shared: &SharedState,
    cb: &mut AudioCallbackState,
    out: &mut [f32],
    channels: usize,
) {
    let ch = channels.max(1);
    let chunk_samples = mixer_dsp::MAX_STRETCH_OUT * ch;
    let mut offset = 0usize;
    while offset < out.len() {
        let end = (offset + chunk_samples).min(out.len());
        render_sub_block(shared, cb, &mut out[offset..end], ch);
        offset = end;
    }
}

fn drain_retired(shared: &SharedState) {
    for slot in &shared.decks {
        drop(slot.retired.lock().take());
    }
    drop(shared.timeline_retired.lock().take());
    drop(shared.audition_retired.lock().take());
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
        let mut cb = AudioCallbackState::new(sr);

        let stream_res = device.build_output_stream(
            &cfg.into(),
            move |data: &mut [f32], _| {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    render_mix_block(&sh_cb, &mut cb, data, ch);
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
                drain_retired(&shared);
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            drop(stream);
            return;
        }
    }

    shared.audio_headless.store(true, Ordering::Release);
    let mut cb = AudioCallbackState::new(44100);
    let mut scratch = vec![0.0_f32; 512 * 2];
    while !shared.shutdown.load(Ordering::Acquire) {
        drain_retired(&shared);
        render_mix_block(&shared, &mut cb, &mut scratch, 2);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sine_buf(sr: u32, secs: f32, freq_hz: f32, bpm: f32, first_downbeat: f64) -> Arc<LoadedBuffer> {
        let frames = (sr as f32 * secs) as usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f32 / sr as f32;
            let s = (std::f32::consts::TAU * freq_hz * t).sin() * 0.5;
            stereo.push(s);
            stereo.push(s);
        }
        Arc::new(LoadedBuffer {
            stereo: Arc::new(stereo),
            frames,
            meta: DeckAudioMeta {
                track_id: "T1".to_string(),
                title: "Test".to_string(),
                artist: "Artist".to_string(),
                camelot_key: "8A".to_string(),
                sub_root_note: "A1".to_string(),
                duration_sec: secs,
                bpm,
                first_beat_sec: first_downbeat,
                first_downbeat_sec: first_downbeat,
            },
        })
    }

    #[test]
    fn camelot_key_sync_shift_is_minimal() {
        assert_eq!(camelot_shift_semitones("8A", "9A"), -5);
        assert_eq!(camelot_shift_semitones("8A", "10A"), 2);
        assert_eq!(camelot_shift_semitones("8A", "8B"), 0);
        assert_eq!(camelot_shift_semitones("12A", "1A"), -5);
    }

    #[test]
    fn kill_eq_attenuates_low_sine_over_30db() {
        let mut chain = DeckDspChain::new(44100.0);
        let mut rms_open = 0.0_f64;
        let mut rms_killed = 0.0_f64;
        for i in 0..4410 {
            let s = (std::f32::consts::TAU * 60.0 * i as f32 / 44100.0).sin() * 0.5;
            let (l, _) = chain.process_sample(s, s, 1.0, 1.0, 1.0, [1.0; 4]);
            if i >= 2205 {
                rms_open += (l as f64) * (l as f64);
            }
        }
        for i in 0..8820 {
            let s = (std::f32::consts::TAU * 60.0 * i as f32 / 44100.0).sin() * 0.5;
            let (l, _) = chain.process_sample(s, s, 0.0, 1.0, 1.0, [1.0; 4]);
            if i >= 4410 {
                rms_killed += (l as f64) * (l as f64);
            }
        }
        let db = 20.0 * ((rms_killed / 4410.0).sqrt().max(1e-9) / (rms_open / 2205.0).sqrt().max(1e-9)).log10();
        assert!(db < -30.0, "Expected >30dB low-band kill attenuation, got {db:.2} dB");
    }

    #[test]
    fn beat_sync_loop_wrap_and_signalsmith_stretch_work() {
        let sr = 44100u32;
        let shared = Arc::new(SharedState::new(sr));
        let mut cb = AudioCallbackState::new(sr);

        // Deck 0 = Master at 128 BPM, Deck 1 = Follower at 120 BPM (key_lock + sync).
        let buf0 = make_sine_buf(sr, 6.0, 220.0, 128.0, 0.0);
        let buf1 = make_sine_buf(sr, 6.0, 330.0, 120.0, 0.12);
        shared.decks[0].grid_bpm_bits.store(128.0_f32.to_bits(), Ordering::Relaxed);
        shared.decks[0].loaded.store(true, Ordering::Release);
        shared.decks[0].playing.store(true, Ordering::Release);
        shared.decks[0].key_lock.store(false, Ordering::Relaxed);
        *shared.decks[0].pending_swap.lock() = Some(Some(buf0));
        shared.master_deck.store(0, Ordering::Relaxed);

        shared.decks[1].grid_bpm_bits.store(120.0_f32.to_bits(), Ordering::Relaxed);
        shared.decks[1].first_downbeat_bits.store(0.12_f64.to_bits(), Ordering::Relaxed);
        shared.decks[1].loaded.store(true, Ordering::Release);
        shared.decks[1].playing.store(true, Ordering::Release);
        shared.decks[1].sync_enabled.store(true, Ordering::Relaxed);
        shared.decks[1].key_lock.store(true, Ordering::Relaxed);
        shared.decks[1].key_shift_bits.store(2.0_f32.to_bits(), Ordering::Relaxed);
        shared.decks[1].loop_enabled.store(true, Ordering::Release);
        shared.decks[1].loop_start_bits.store(0.25_f64.to_bits(), Ordering::Relaxed);
        shared.decks[1].loop_end_bits.store(0.55_f64.to_bits(), Ordering::Relaxed);
        *shared.decks[1].pending_swap.lock() = Some(Some(buf1));

        let mut out = vec![0.0_f32; 512 * 2];
        let mut non_silent = false;
        for _ in 0..80 {
            render_mix_block(&shared, &mut cb, &mut out, 2);
            if out.iter().any(|&v| v.abs() > 0.01) {
                non_silent = true;
            }
            assert!(out.iter().all(|v| v.is_finite()));
        }
        assert!(non_silent, "Expected non-silent stretched output");

        // Sync rate on Deck 1 must match 128/120 ≈ 1.0667 within PLL tolerance.
        let r1 = f32::from_bits(shared.decks[1].rate_bits.load(Ordering::Relaxed));
        assert!((r1 - (128.0 / 120.0)).abs() < 0.01, "Expected synced rate ~1.067, got {r1}");

        // Deck 1 playhead must stay wrapped inside [0.25, 0.55] sec loop range.
        let pos1_sec = f64::from_bits(shared.decks[1].playhead_bits.load(Ordering::Relaxed)) / sr as f64;
        assert!(
            (0.24..=0.56).contains(&pos1_sec),
            "Expected loop wrap inside [0.25, 0.55]s, got {pos1_sec:.3}s"
        );
    }

    #[test]
    fn automation_tension_curve_matches_fl_bounds() {
        let pts = vec![
            dj_brain_core::AutoPoint { clip_t_sec: 0.0, param: "gain_db".into(), value: 0.0, tension: 0.5 },
            dj_brain_core::AutoPoint { clip_t_sec: 4.0, param: "gain_db".into(), value: -12.0, tension: 0.0 },
        ];
        assert!((eval_automation_tension(&pts, 0.0, 0.0) - 0.0).abs() < 1e-6);
        assert!((eval_automation_tension(&pts, 4.0, 0.0) - (-12.0)).abs() < 1e-6);
        // Positive tension bows slower at start, so midpoint is closer to start value (0.0) than -6.0.
        let mid = eval_automation_tension(&pts, 2.0, 0.0);
        assert!(mid > -6.0 && mid < 0.0, "Expected curved midpoint in (-6, 0), got {mid}");
    }
}
