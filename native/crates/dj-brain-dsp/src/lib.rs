pub mod analyzer;
pub mod decoder;
pub mod mixer;
pub mod scanner;

pub use analyzer::{ANALYSIS_SR, Biquad, HOP_SAMPLES, analyze_track, measure_loudness};
pub use decoder::{
    AudioMetadata, DecodeError, DecodedAudio, classify_quality_tier, decode_stereo_f32,
    read_metadata, resample_stereo, sha256_prefix_16,
};
pub use mixer::{AuditionResult, RenderReport, apply_limiter, audition_merge, render_mix_project, wsola_stretch_stereo};
pub use scanner::{ScanReport, make_track_id, scan_library_folder};

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{SampleFormat, WavSpec, WavWriter};
    use std::path::Path;

    fn write_synth_wav(path: &Path, sr: u32, secs: f32, freq_hz: f32, bpm: f32) {
        let spec = WavSpec {
            channels: 2,
            sample_rate: sr,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut w = WavWriter::create(path, spec).unwrap();
        let total = (sr as f32 * secs) as usize;
        let beat_samples = (sr as f32 * 60.0 / bpm) as usize;
        for i in 0..total {
            let t = i as f32 / sr as f32;
            let beat_pos = (i % beat_samples.max(1)) as f32 / beat_samples.max(1) as f32;
            let kick = (-beat_pos * 18.0).exp() * (std::f32::consts::TAU * 55.0 * t).sin() * 0.65;
            let tone = (std::f32::consts::TAU * freq_hz * t).sin() * 0.25;
            let s = ((kick + tone).clamp(-0.98, 0.98) * 32767.0) as i16;
            w.write_sample(s).unwrap();
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn analyzes_and_auditions_synthetic_wavs() {
        let dir = std::env::temp_dir().join(format!("djbrain-dsp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("track_a.wav");
        let b = dir.join("track_b.wav");
        write_synth_wav(&a, 44100, 10.0, 220.0, 128.0);
        write_synth_wav(&b, 44100, 10.0, 220.0, 128.0);

        let bundle = analyze_track(&a, "TRK-A", "track_a.wav", -9.0).unwrap();
        assert!(bundle.summary.duration_sec > 9.9);
        assert!(bundle.mip0_bins > 500);
        assert_eq!(bundle.summary.hot_cues.len(), 16);
        assert_eq!(bundle.summary.timbral_vec.len(), 32);
        assert!(bundle.summary.lufs_integrated > -30.0);

        let aud = audition_merge(&a, &b, 0.0, 0.0, 128.0, 128.0, 4).unwrap();
        assert!(aud.rating_0_100 > 0.0 && aud.rating_0_100 <= 100.0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
