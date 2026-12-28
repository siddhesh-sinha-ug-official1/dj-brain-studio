pub mod analyzer;
pub mod decoder;
pub mod mixer;
pub mod scanner;
pub mod zip_extract;

pub use analyzer::{ANALYSIS_SR, Biquad, HOP_ONSET, HOP_SAMPLES, analyze_track, measure_loudness};
pub use decoder::{
    AudioMetadata, DecodeError, DecodedAudio, classify_quality_tier, decode_stereo_f32,
    read_metadata, resample_stereo, sha256_prefix_16,
};
pub use mixer::{
    AuditionResult, RenderReport, apply_limiter, audition_merge, audition_merge_with_preview,
    render_mix_project, wsola_stretch_stereo,
};
pub use scanner::{ScanReport, make_track_id, scan_library_folder};
pub use zip_extract::{
    MAX_SINGLE_FILE_BYTES, MAX_TOTAL_BYTES, MAX_ZIP_FILES, ZipExtractReport, extract_audio_zip,
};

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

    fn write_synth_wav_offset(path: &Path, sr: u32, secs: f32, freq_hz: f32, bpm: f32, lead_in_sec: f32) {
        let spec = WavSpec {
            channels: 2,
            sample_rate: sr,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut w = WavWriter::create(path, spec).unwrap();
        let total = (sr as f32 * secs) as usize;
        let beat_samples = (sr as f32 * 60.0 / bpm) as f64;
        let lead_samples = (sr as f32 * lead_in_sec) as f64;
        for i in 0..total {
            let t = i as f32 / sr as f32;
            let kick = if (i as f64) >= lead_samples {
                let rel = (i as f64) - lead_samples;
                let beat_pos = (rel % beat_samples.max(1.0)) / beat_samples.max(1.0);
                let beat_idx = (rel / beat_samples.max(1.0)).floor() as usize;
                let accent = if beat_idx.is_multiple_of(4) { 1.0_f32 } else { 0.85_f32 };
                ((-beat_pos as f32 * 22.0).exp() * (std::f32::consts::TAU * 60.0 * t).sin() * 0.72 * accent)
                    + ((-beat_pos as f32 * 65.0).exp() * (std::f32::consts::TAU * 1200.0 * t).sin() * 0.20)
            } else {
                0.0
            };
            let tone = (std::f32::consts::TAU * freq_hz * t).sin() * 0.12;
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

    #[test]
    fn precision_bpm_and_first_beat_accuracy() {
        let dir = std::env::temp_dir().join(format!("djbrain-bpm-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for target_bpm in [128.0_f32, 134.5_f32] {
            let p = dir.join(format!("bpm_{target_bpm}.wav"));
            write_synth_wav_offset(&p, 44100, 18.0, 220.0, target_bpm, 0.35);
            let bundle = analyze_track(&p, "TRK-BPM", "bpm.wav", -9.0).unwrap();
            assert!(
                (bundle.summary.bpm - target_bpm as f64).abs() <= 0.3,
                "Expected BPM ~{target_bpm}, got {}",
                bundle.summary.bpm
            );
            assert!(
                (bundle.summary.first_beat_sec - 0.35).abs() <= 0.025,
                "Expected first_beat_sec ~0.35 for {target_bpm} BPM, got {}",
                bundle.summary.first_beat_sec
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn build_test_zip(zip_path: &Path, entries: &[(&str, &[u8], u16)]) {
        use flate2::Compression;
        use flate2::write::DeflateEncoder;
        use std::io::Write;
        let mut out = Vec::<u8>::new();
        let mut cd = Vec::<u8>::new();
        for &(name, raw, method) in entries {
            let local_off = out.len() as u32;
            let comp = if method == 8 {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(raw).unwrap();
                enc.finish().unwrap()
            } else {
                raw.to_vec()
            };
            let nb = name.as_bytes();
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(nb);
            out.extend_from_slice(&comp);

            cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&local_off.to_le_bytes());
            cd.extend_from_slice(nb);
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        std::fs::write(zip_path, out).unwrap();
    }

    #[test]
    fn scans_zip_archive_and_blocks_zip_slip_and_macosx() {
        let dir = std::env::temp_dir().join(format!("djbrain-zip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("drop");
        std::fs::create_dir_all(&sub).unwrap();
        let wav_p = dir.join("ok.wav");
        write_synth_wav(&wav_p, 44100, 3.0, 220.0, 128.0);
        let wav_bytes = std::fs::read(&wav_p).unwrap();

        let zip_p = sub.join("pack.zip");
        build_test_zip(
            &zip_p,
            &[
                ("album/song.wav", &wav_bytes, 8),
                ("__MACOSX/._junk.wav", &wav_bytes, 8),
                ("../../evil.wav", &wav_bytes, 0),
                ("notes.txt", b"hello", 0),
            ],
        );

        let db_p = dir.join("studio.db");
        let rep = scan_library_folder(&zip_p, &db_p, -9.0, false, None, |_, _, _, _| {}).unwrap();
        assert_eq!(rep.total_found, 1);
        assert_eq!(rep.errors, 0);
        assert!(!dir.join("evil.wav").exists());
        assert!(!dir.parent().unwrap().join("evil.wav").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
