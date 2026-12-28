//! Craft scoring, DJ Bins, Sonic DNA summary, 20-song Taste Palette, and Set Architect.

use crate::models::{Clip, MixProject, RatePoint, TrackRef, TrackSummary};
use crate::theory::{all_camelot_keys, best_bpm_ratio, camelot_relation, sub_bass_relation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionScore {
    pub src_id: String,
    pub dst_id: String,
    pub total: f64,
    pub harmonic: f64,
    pub harmonic_label: String,
    pub tempo: f64,
    pub bpm_ratio: f64,
    pub sub_bass: f64,
    pub sub_label: String,
    pub vocal_clearance: f64,
    pub timbral: f64,
    pub energy_flow: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayScore {
    pub total: f64,
    pub harmonic: f64,
    pub sub_bass: f64,
    pub vocal_clash: f64,
    pub perc_complement: f64,
    pub safe_double_drop: bool,
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.5;
    }
    let n = a.len().min(b.len());
    let (mut dot, mut na, mut nb) = (0.0_f64, 0.0_f64, 0.0_f64);
    for i in 0..n {
        let x = a[i] as f64;
        let y = b[i] as f64;
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = (na * nb).sqrt();
    if denom < 1e-12 {
        0.5
    } else {
        (dot / denom).clamp(-1.0, 1.0) * 0.5 + 0.5
    }
}

pub fn score_transition(src: &TrackSummary, dst: &TrackSummary) -> TransitionScore {
    let harm = camelot_relation(&src.camelot_key, &dst.camelot_key);
    let (ratio, _) = best_bpm_ratio(src.bpm, dst.bpm);
    let tempo = if ratio <= 1.02 {
        1.0
    } else if ratio <= 1.06 {
        1.0 - (ratio - 1.02) / 0.04 * 0.25
    } else if ratio <= 1.12 {
        0.75 - (ratio - 1.06) / 0.06 * 0.45
    } else {
        (0.30 - (ratio - 1.12) * 1.5).max(0.0)
    };
    let sub = sub_bass_relation(&src.sub_root_note, &dst.sub_root_note);
    let vocal_overlap = (src.vocal_overall * dst.vocal_overall).clamp(0.0, 1.0);
    let vocal_clearance = (1.0 - vocal_overlap * 1.2).clamp(0.0, 1.0);
    let timbral = cosine_similarity(&src.timbral_vec, &dst.timbral_vec);
    let ed = (dst.energy_score - src.energy_score).abs();
    let energy_flow = (1.0 - ed * 1.4).clamp(0.1, 1.0);

    let total = (0.30 * harm.score
        + 0.24 * tempo
        + 0.14 * sub.score
        + 0.12 * vocal_clearance
        + 0.12 * timbral
        + 0.08 * energy_flow)
        .clamp(0.0, 1.0);

    TransitionScore {
        src_id: src.track_id.clone(),
        dst_id: dst.track_id.clone(),
        total: round4(total),
        harmonic: round4(harm.score),
        harmonic_label: harm.label.to_string(),
        tempo: round4(tempo),
        bpm_ratio: round4(ratio),
        sub_bass: round4(sub.score),
        sub_label: sub.label.to_string(),
        vocal_clearance: round4(vocal_clearance),
        timbral: round4(timbral),
        energy_flow: round4(energy_flow),
    }
}

pub fn score_overlay(a: &TrackSummary, b: &TrackSummary) -> OverlayScore {
    let harm = camelot_relation(&a.camelot_key, &b.camelot_key);
    let sub = sub_bass_relation(&a.sub_root_note, &b.sub_root_note);
    let vocal_clash = (a.vocal_overall * b.vocal_overall * 1.4).clamp(0.0, 1.0);
    let perc_complement = (1.0 - (a.perc_ratio - b.perc_ratio).abs()).clamp(0.0, 1.0);
    let total = (0.32 * harm.score
        + 0.28 * sub.score
        + 0.22 * (1.0 - vocal_clash)
        + 0.18 * perc_complement)
        .clamp(0.0, 1.0);
    OverlayScore {
        total: round4(total),
        harmonic: round4(harm.score),
        sub_bass: round4(sub.score),
        vocal_clash: round4(vocal_clash),
        perc_complement: round4(perc_complement),
        safe_double_drop: total >= 0.72 && sub.score >= 0.60 && vocal_clash <= 0.40,
    }
}

/// Automatically assign a track to one canonical DJ Bin based on acoustic DNA.
pub fn classify_dj_bin(
    energy: f64,
    bpm: f64,
    vocal: f64,
    sub_ratio: f64,
    perc_ratio: f64,
) -> &'static str {
    if energy >= 0.76 && bpm >= 124.0 {
        "Peak-Time Weapons"
    } else if vocal >= 0.45 && energy >= 0.48 {
        "Vocal Anthems"
    } else if sub_ratio >= 0.34 {
        "High-Sub Bass"
    } else if energy <= 0.34 {
        "Warm-Up"
    } else if energy >= 0.48 && perc_ratio >= 0.40 {
        "Groove Builders"
    } else if energy < 0.48 && bpm >= 116.0 {
        "Deep Hypnotic"
    } else {
        "Closers"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonicDnaSummary {
    pub total_tracks: usize,
    pub total_duration_hours: f64,
    pub avg_bpm: f64,
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub avg_lufs: f64,
    pub avg_energy: f64,
    pub avg_vocal: f64,
    pub duplicate_groups: usize,
    pub upgrade_candidates: usize,
    pub bpm_histogram: Vec<(String, usize)>,
    pub camelot_counts: BTreeMap<String, usize>,
    pub bin_counts: BTreeMap<String, usize>,
    pub quality_counts: BTreeMap<String, usize>,
}

pub fn compute_sonic_dna(tracks: &[TrackSummary]) -> SonicDnaSummary {
    let mut camelot_counts: BTreeMap<String, usize> = all_camelot_keys()
        .iter()
        .map(|k| ((*k).to_string(), 0usize))
        .collect();
    let mut bin_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut quality_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut bpm_buckets = [0usize; 7]; // <90, 90-104, 105-119, 120-127, 128-134, 135-149, 150+
    let labels = [
        "<90", "90-104", "105-119", "120-127", "128-134", "135-149", "150+",
    ];
    let mut dup_groups: HashSet<&str> = HashSet::new();
    let mut upgrade_candidates = 0usize;

    let mut total_dur = 0.0;
    let mut bpm_sum = 0.0;
    let mut min_bpm = f64::MAX;
    let mut max_bpm = 0.0_f64;
    let mut lufs_sum = 0.0;
    let mut energy_sum = 0.0;
    let mut vocal_sum = 0.0;

    for t in tracks {
        total_dur += t.duration_sec;
        bpm_sum += t.bpm;
        if t.bpm > 0.0 {
            min_bpm = min_bpm.min(t.bpm);
            max_bpm = max_bpm.max(t.bpm);
        }
        lufs_sum += t.lufs_integrated;
        energy_sum += t.energy_score;
        vocal_sum += t.vocal_overall;

        let b_idx = if t.bpm < 90.0 {
            0
        } else if t.bpm < 105.0 {
            1
        } else if t.bpm < 120.0 {
            2
        } else if t.bpm < 128.0 {
            3
        } else if t.bpm < 135.0 {
            4
        } else if t.bpm < 150.0 {
            5
        } else {
            6
        };
        bpm_buckets[b_idx] += 1;

        if !t.camelot_key.is_empty() {
            *camelot_counts.entry(t.camelot_key.clone()).or_insert(0) += 1;
        }
        *bin_counts.entry(t.dj_bin.clone()).or_insert(0) += 1;
        *quality_counts.entry(t.quality_tier.clone()).or_insert(0) += 1;
        if t.quality_tier.contains("Upgrade") {
            upgrade_candidates += 1;
        }
        if !t.dup_group.is_empty() {
            dup_groups.insert(t.dup_group.as_str());
        }
    }

    let n = tracks.len().max(1) as f64;
    SonicDnaSummary {
        total_tracks: tracks.len(),
        total_duration_hours: round4(total_dur / 3600.0),
        avg_bpm: round4(bpm_sum / n),
        min_bpm: if tracks.is_empty() { 0.0 } else { round4(min_bpm) },
        max_bpm: round4(max_bpm),
        avg_lufs: round4(lufs_sum / n),
        avg_energy: round4(energy_sum / n),
        avg_vocal: round4(vocal_sum / n),
        duplicate_groups: dup_groups.len(),
        upgrade_candidates,
        bpm_histogram: labels
            .iter()
            .zip(bpm_buckets.iter())
            .map(|(l, c)| ((*l).to_string(), *c))
            .collect(),
        camelot_counts,
        bin_counts,
        quality_counts,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveStats {
    pub mean_energy: f64,
    pub peak_energy: f64,
    pub energy_range: f64,
    pub smoothness: f64,
}

pub fn compute_wave_stats(energy_seq: &[f64]) -> WaveStats {
    if energy_seq.is_empty() {
        return WaveStats {
            mean_energy: 0.0,
            peak_energy: 0.0,
            energy_range: 0.0,
            smoothness: 1.0,
        };
    }
    let sum: f64 = energy_seq.iter().sum();
    let mean = sum / energy_seq.len() as f64;
    let min_e = energy_seq.iter().copied().fold(f64::INFINITY, f64::min);
    let max_e = energy_seq.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let diff_sum: f64 = energy_seq.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
    let avg_step = if energy_seq.len() > 1 {
        diff_sum / (energy_seq.len() - 1) as f64
    } else {
        0.0
    };
    WaveStats {
        mean_energy: round4(mean),
        peak_energy: round4(max_e),
        energy_range: round4(max_e - min_e),
        smoothness: round4((1.0 - avg_step * 2.0).clamp(0.0, 1.0)),
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ArchetypePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub dwell_ratio: f64,
    pub overlap_sec: f64,
}

pub const ARCHETYPES: &[ArchetypePreset] = &[
    ArchetypePreset {
        id: "balanced",
        label: "Balanced Arc",
        description: "Smooth progression from warm-up through sustained peak and soft close.",
        dwell_ratio: 0.65,
        overlap_sec: 16.0,
    },
    ArchetypePreset {
        id: "warmup_peak_cooldown",
        label: "Warm-Up → Peak → Cooldown",
        description: "Classic club curve peaking at 65% runtime before a controlled landing.",
        dwell_ratio: 0.68,
        overlap_sec: 18.0,
    },
    ArchetypePreset {
        id: "festival_rollercoaster",
        label: "Festival Rollercoaster",
        description: "Faster cuts with alternating peak bursts and brief breather valleys.",
        dwell_ratio: 0.50,
        overlap_sec: 14.0,
    },
    ArchetypePreset {
        id: "hypnotic_tunnel",
        label: "Hypnotic Tunnel",
        description: "Long, locked harmonic blends with tight BPM drift and low vocal clash.",
        dwell_ratio: 0.78,
        overlap_sec: 24.0,
    },
    ArchetypePreset {
        id: "open_format",
        label: "Open-Format Showcase",
        description: "Dynamic BPM/genre pivots using octave folding and energetic phrasing.",
        dwell_ratio: 0.52,
        overlap_sec: 10.0,
    },
];

pub fn target_energy_at(archetype: &str, u: f64) -> f64 {
    let x = u.clamp(0.0, 1.0);
    match archetype {
        "warmup_peak_cooldown" => {
            if x < 0.65 {
                0.30 + (x / 0.65) * 0.62
            } else {
                0.92 - ((x - 0.65) / 0.35) * 0.55
            }
        }
        "festival_rollercoaster" => (0.68 + 0.24 * (x * std::f64::consts::TAU * 2.0 - 0.6).sin())
            .clamp(0.35, 0.96),
        "hypnotic_tunnel" => (0.52 + 0.16 * (x * std::f64::consts::PI).sin()).clamp(0.40, 0.75),
        "open_format" => (0.56 + 0.30 * (x * std::f64::consts::PI * 3.0).sin().abs())
            .clamp(0.38, 0.95),
        _ => (0.38 + 0.48 * (x * std::f64::consts::PI).sin()).clamp(0.32, 0.90),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetStep {
    pub index: usize,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub bpm: f64,
    pub camelot_key: String,
    pub energy_score: f64,
    pub target_energy: f64,
    pub deck: u8,
    pub timeline_start_sec: f64,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    pub transition_score: Option<f64>,
    pub harmonic_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetPlan {
    pub archetype: String,
    pub target_minutes: f64,
    pub achieved_minutes: f64,
    pub seed: u64,
    pub avg_transition_score: f64,
    pub wave_stats: WaveStats,
    pub steps: Vec<SetStep>,
    pub project: MixProject,
}

/// Select up to 20 maximally diverse tracks for the Taste Palette calibration quiz.
pub fn select_palette_candidates(tracks: &[TrackSummary], limit: usize) -> Vec<TrackSummary> {
    if tracks.len() <= limit {
        return tracks.to_vec();
    }
    let mut ordered = tracks.to_vec();
    ordered.sort_by(|a, b| a.energy_score.total_cmp(&b.energy_score));
    let mut chosen = Vec::with_capacity(limit);
    let step = (ordered.len() as f64) / (limit as f64);
    for i in 0..limit {
        let idx = ((i as f64 * step) as usize).min(ordered.len() - 1);
        chosen.push(ordered[idx].clone());
    }
    chosen
}

/// Compute a 32-dim weighted preference vector from user ratings (`1.0..=5.0` or `-1.0..=1.0`).
pub fn score_palette_preferences(
    tracks: &[TrackSummary],
    ratings: &BTreeMap<String, f64>,
) -> BTreeMap<String, f64> {
    let mut acc: Vec<f32> = Vec::new();
    let mut weight_sum = 0.0_f64;
    for t in tracks {
        let Some(&raw_r) = ratings.get(&t.track_id) else {
            continue;
        };
        if t.timbral_vec.is_empty() {
            continue;
        }
        if acc.is_empty() {
            acc.resize(t.timbral_vec.len(), 0.0);
        }
        let w = (raw_r - 3.0) / 2.0; // maps 1..5 -> -1..+1
        weight_sum += w.abs();
        for (slot, val) in acc.iter_mut().zip(t.timbral_vec.iter()) {
            *slot += (w as f32) * val;
        }
    }
    let mut scores = BTreeMap::new();
    if weight_sum < 1e-6 || acc.is_empty() {
        for t in tracks {
            scores.insert(t.track_id.clone(), 0.5);
        }
        return scores;
    }
    for t in tracks {
        scores.insert(t.track_id.clone(), round4(cosine_similarity(&acc, &t.timbral_vec)));
    }
    scores
}

/// Generate a craft-aware multi-deck setlist and paired MixProject v1.
pub fn generate_set(
    tracks: &[TrackSummary],
    target_minutes: f64,
    archetype: &str,
    seed: u64,
    palette_scores: Option<&BTreeMap<String, f64>>,
) -> SetPlan {
    let preset = ARCHETYPES
        .iter()
        .find(|p| p.id == archetype)
        .unwrap_or(&ARCHETYPES[0]);
    let target_sec = (target_minutes.max(3.0)) * 60.0;
    if tracks.is_empty() {
        return SetPlan {
            archetype: preset.id.to_string(),
            target_minutes,
            achieved_minutes: 0.0,
            seed,
            avg_transition_score: 0.0,
            wave_stats: compute_wave_stats(&[]),
            steps: Vec::new(),
            project: MixProject {
                schema_version: 1,
                project_id: format!("set-{}-{seed}", preset.id),
                title: format!("{} Set", preset.label),
                sample_rate: 44100,
                bpm_nominal: 124.0,
                created_utc: Some(chrono::Utc::now().to_rfc3339()),
                notes: None,
                master: Default::default(),
                tracks: Vec::new(),
                clips: Vec::new(),
            },
        };
    }

    let mut used = HashSet::new();
    let start_e = target_energy_at(preset.id, 0.0);
    let mut pool_indices: Vec<usize> = (0..tracks.len()).collect();
    pool_indices.sort_by(|&a, &b| {
        let da = (tracks[a].energy_score - start_e).abs();
        let db = (tracks[b].energy_score - start_e).abs();
        da.total_cmp(&db)
    });
    let first_idx = pool_indices[(seed as usize) % pool_indices.len().clamp(1, 5)];
    used.insert(first_idx);

    let mut chosen: Vec<(usize, Option<TransitionScore>)> = vec![(first_idx, None)];
    let mut timeline_cursor = 0.0_f64;
    let mut steps = Vec::new();
    let mut clips = Vec::new();
    let mut track_refs = Vec::new();
    let mut energies = Vec::new();
    let mut trans_scores = Vec::new();

    for i in 0..tracks.len() {
        let (idx, ref t_score) = chosen[i];
        let tr = &tracks[idx];
        let dwell = (tr.duration_sec * preset.dwell_ratio)
            .clamp(35.0_f64.min(tr.duration_sec), tr.duration_sec);
        let src_in = tr
            .hot_cues
            .get("A")
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, (tr.duration_sec - 1.0).max(0.0));
        let src_out = (src_in + dwell).min(tr.duration_sec).max(src_in + 0.5);
        let overlap = preset.overlap_sec.min((src_out - src_in) * 0.4);
        let deck = (i % 4) as u8;
        let u = (timeline_cursor / target_sec).clamp(0.0, 1.0);
        let target_e = target_energy_at(preset.id, u);

        steps.push(SetStep {
            index: i,
            track_id: tr.track_id.clone(),
            title: tr.title.clone(),
            artist: tr.artist.clone(),
            bpm: tr.bpm,
            camelot_key: tr.camelot_key.clone(),
            energy_score: round4(tr.energy_score),
            target_energy: round4(target_e),
            deck,
            timeline_start_sec: round4(timeline_cursor),
            source_in_sec: round4(src_in),
            source_out_sec: round4(src_out),
            transition_score: t_score.as_ref().map(|s| s.total),
            harmonic_label: t_score.as_ref().map(|s| s.harmonic_label.clone()),
        });
        energies.push(tr.energy_score);
        if let Some(ts) = t_score {
            trans_scores.push(ts.total);
        }

        track_refs.push(TrackRef {
            track_id: tr.track_id.clone(),
            sha256_16: if tr.sha256_16.len() == 16 {
                Some(tr.sha256_16.clone())
            } else {
                None
            },
            library_relative_path: tr.rel_path.clone(),
            title: Some(tr.title.clone()),
            artist: Some(tr.artist.clone()),
            bpm: Some(tr.bpm.clamp(20.1, 299.9)),
            camelot_key: Some(tr.camelot_key.clone()),
            duration_sec: tr.duration_sec.max(0.5),
            hot_cues: tr.hot_cues.clone(),
        });
        clips.push(Clip {
            clip_id: format!("clip-{}", i + 1),
            track_id: tr.track_id.clone(),
            deck,
            timeline_start_sec: round4(timeline_cursor),
            source_in_sec: round4(src_in),
            source_out_sec: round4(src_out),
            key_lock: true,
            key_shift_semitones: 0.0,
            rate_curve: vec![RatePoint {
                clip_t_sec: 0.0,
                rate: 1.0,
            }],
            band_trim_16_db: None,
            automation: Vec::new(),
            cue_jumps: Vec::new(),
        });

        timeline_cursor += (src_out - src_in - overlap).max(1.0);
        if timeline_cursor >= target_sec || used.len() == tracks.len() {
            break;
        }

        let next_u = (timeline_cursor / target_sec).clamp(0.0, 1.0);
        let next_target_e = target_energy_at(preset.id, next_u);
        let mut best: Option<(usize, TransitionScore, f64)> = None;
        for (cand_idx, cand) in tracks.iter().enumerate() {
            if used.contains(&cand_idx) {
                continue;
            }
            let ts = score_transition(tr, cand);
            let e_fit = (1.0 - (cand.energy_score - next_target_e).abs()).clamp(0.0, 1.0);
            let taste = palette_scores
                .and_then(|m| m.get(&cand.track_id))
                .copied()
                .unwrap_or(0.5);
            let combined = 0.62 * ts.total + 0.25 * e_fit + 0.13 * taste;
            if best.as_ref().is_none_or(|b| combined > b.2) {
                best = Some((cand_idx, ts, combined));
            }
        }
        if let Some((next_idx, ts, _)) = best {
            used.insert(next_idx);
            chosen.push((next_idx, Some(ts)));
        } else {
            break;
        }
    }

    let nominal_bpm = tracks[first_idx].bpm.clamp(20.1, 299.9);
    let avg_trans = if trans_scores.is_empty() {
        0.0
    } else {
        trans_scores.iter().sum::<f64>() / trans_scores.len() as f64
    };
    let last_end = steps
        .last()
        .map(|s| s.timeline_start_sec + (s.source_out_sec - s.source_in_sec))
        .unwrap_or(0.0);

    SetPlan {
        archetype: preset.id.to_string(),
        target_minutes,
        achieved_minutes: round4(last_end / 60.0),
        seed,
        avg_transition_score: round4(avg_trans),
        wave_stats: compute_wave_stats(&energies),
        steps,
        project: MixProject {
            schema_version: 1,
            project_id: format!("set-{}-{seed}", preset.id),
            title: format!("{} Set", preset.label),
            sample_rate: 44100,
            bpm_nominal: nominal_bpm,
            created_utc: Some(chrono::Utc::now().to_rfc3339()),
            notes: Some(format!("Generated by DJ Brain Studio ({})", preset.label)),
            master: Default::default(),
            tracks: track_refs,
            clips,
        },
    }
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}
