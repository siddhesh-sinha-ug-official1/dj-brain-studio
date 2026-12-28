//! Music theory primitives: Camelot wheel, strict octave BPM folding, and sub-bass pitch relations.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CamelotKey {
    pub num: u8, // 1..=12
    pub mode: char, // 'A' (minor) or 'B' (major)
}

impl CamelotKey {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().to_ascii_uppercase();
        if s.len() < 2 {
            return None;
        }
        let (num_str, mode_str) = s.split_at(s.len() - 1);
        let mode = match mode_str {
            "A" => 'A',
            "B" => 'B',
            _ => return None,
        };
        let num: u8 = num_str.parse().ok()?;
        if (1..=12).contains(&num) {
            Some(Self { num, mode })
        } else {
            None
        }
    }

    pub fn format(self) -> String {
        format!("{}{}", self.num, self.mode)
    }

    /// Map pitch-class (0 = C .. 11 = B) + is_major to Camelot wheel notation.
    pub fn from_pitch_class(pc: usize, is_major: bool) -> Self {
        const MAJOR_TO_CAMELOT: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
        const MINOR_TO_CAMELOT: [u8; 12] = [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10];
        let idx = pc % 12;
        if is_major {
            Self {
                num: MAJOR_TO_CAMELOT[idx],
                mode: 'B',
            }
        } else {
            Self {
                num: MINOR_TO_CAMELOT[idx],
                mode: 'A',
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CamelotRelation {
    pub label: &'static str,
    pub score: f64,
    pub wheel_distance: u8,
}

/// Evaluate harmonic compatibility between two Camelot keys.
pub fn camelot_relation(a_raw: &str, b_raw: &str) -> CamelotRelation {
    let (Some(a), Some(b)) = (CamelotKey::parse(a_raw), CamelotKey::parse(b_raw)) else {
        return CamelotRelation {
            label: "unknown",
            score: 0.45,
            wheel_distance: 6,
        };
    };
    let diff = ((a.num as i16 - b.num as i16).rem_euclid(12)) as u8;
    let dist = diff.min(12 - diff);
    if a == b {
        CamelotRelation {
            label: "same",
            score: 1.0,
            wheel_distance: 0,
        }
    } else if a.mode == b.mode && dist == 1 {
        CamelotRelation {
            label: "adjacent",
            score: 0.94,
            wheel_distance: 1,
        }
    } else if a.num == b.num && a.mode != b.mode {
        CamelotRelation {
            label: "relative",
            score: 0.90,
            wheel_distance: 0,
        }
    } else if a.mode == b.mode && (diff == 2 || diff == 10) {
        CamelotRelation {
            label: "energy_boost",
            score: 0.72,
            wheel_distance: 2,
        }
    } else if a.mode != b.mode && dist == 1 {
        CamelotRelation {
            label: "diagonal",
            score: 0.68,
            wheel_distance: 1,
        }
    } else if dist == 3 {
        CamelotRelation {
            label: "mood_shift",
            score: 0.50,
            wheel_distance: 3,
        }
    } else {
        CamelotRelation {
            label: "clash",
            score: 0.12,
            wheel_distance: dist,
        }
    }
}

/// Fold `bpm` by powers of 2 strictly until `bpm / ref_bpm` lies inside `[sqrt(0.5), sqrt(2.0))`
/// (the nearest octave to `ref_bpm`, guaranteeing `< 2x` jump for half/double-time mixing).
pub fn fold_bpm_strict_octave(bpm: f64, ref_bpm: f64) -> f64 {
    if !bpm.is_finite() || !ref_bpm.is_finite() || bpm <= 0.0 || ref_bpm <= 0.0 {
        return bpm;
    }
    let mut folded = bpm;
    let lo = std::f64::consts::FRAC_1_SQRT_2;
    let hi = std::f64::consts::SQRT_2;
    for _ in 0..8 {
        let ratio = folded / ref_bpm;
        if ratio < lo {
            folded *= 2.0;
        } else if ratio >= hi {
            folded *= 0.5;
        } else {
            break;
        }
    }
    folded
}

/// Best tempo match ratio (`>= 1.0`, e.g., `1.02` means 2% stretch apart) after strict octave folding.
pub fn best_bpm_ratio(bpm_a: f64, bpm_b: f64) -> (f64, f64) {
    if !bpm_a.is_finite() || !bpm_b.is_finite() || bpm_a <= 0.0 || bpm_b <= 0.0 {
        return (1.5, bpm_b);
    }
    let folded_b = fold_bpm_strict_octave(bpm_b, bpm_a);
    let r = folded_b / bpm_a;
    let ratio = if r >= 1.0 { r } else { 1.0 / r };
    (ratio, folded_b)
}

/// Parse note names like `C1`, `F#2`, `Bb1`, `Eb` into pitch class `0..12`.
pub fn parse_note_pitch_class(raw: &str) -> Option<u8> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let mut chars = s.chars();
    let base = match chars.next()?.to_ascii_uppercase() {
        'C' => 0i8,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let acc = match chars.next() {
        Some('#') | Some('♯') => 1i8,
        Some('b') | Some('♭') => -1i8,
        _ => 0,
    };
    Some((base + acc).rem_euclid(12) as u8)
}

pub fn note_name_from_pc(pc: usize) -> &'static str {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    NAMES[pc % 12]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SubBassRelation {
    pub label: &'static str,
    pub score: f64,
    pub semitone_diff: u8,
}

/// Score sub-bass root compatibility to catch muddy semitone/tritone low-end rubs.
pub fn sub_bass_relation(note_a: &str, note_b: &str) -> SubBassRelation {
    let (Some(a), Some(b)) = (parse_note_pitch_class(note_a), parse_note_pitch_class(note_b)) else {
        return SubBassRelation {
            label: "unknown",
            score: 0.65,
            semitone_diff: 0,
        };
    };
    let raw = ((a as i8 - b as i8).rem_euclid(12)) as u8;
    let diff = raw.min(12 - raw);
    match diff {
        0 => SubBassRelation {
            label: "unison",
            score: 1.0,
            semitone_diff: 0,
        },
        5 => SubBassRelation {
            label: "fifth",
            score: 0.92,
            semitone_diff: 5,
        },
        3 | 4 => SubBassRelation {
            label: "third",
            score: 0.78,
            semitone_diff: diff,
        },
        2 => SubBassRelation {
            label: "step",
            score: 0.48,
            semitone_diff: 2,
        },
        6 => SubBassRelation {
            label: "tritone_clash",
            score: 0.25,
            semitone_diff: 6,
        },
        1 => SubBassRelation {
            label: "semitone_clash",
            score: 0.15,
            semitone_diff: 1,
        },
        _ => SubBassRelation {
            label: "neutral",
            score: 0.60,
            semitone_diff: diff,
        },
    }
}

/// Return all 24 canonical Camelot key identifiers in wheel order.
pub fn all_camelot_keys() -> [&'static str; 24] {
    [
        "1A", "2A", "3A", "4A", "5A", "6A", "7A", "8A", "9A", "10A", "11A", "12A", "1B", "2B",
        "3B", "4B", "5B", "6B", "7B", "8B", "9B", "10B", "11B", "12B",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camelot_harmony_scores_match_theory() {
        assert_eq!(camelot_relation("8A", "8A").label, "same");
        assert_eq!(camelot_relation("8A", "9A").label, "adjacent");
        assert_eq!(camelot_relation("12A", "1A").label, "adjacent");
        assert_eq!(camelot_relation("8A", "8B").label, "relative");
        assert_eq!(camelot_relation("8A", "10A").label, "energy_boost");
        assert_eq!(camelot_relation("8A", "2A").label, "clash");
    }

    #[test]
    fn octave_folding_is_strict() {
        let folded = fold_bpm_strict_octave(64.0, 128.0);
        assert!((folded - 128.0).abs() < 1e-9);
        let folded_high = fold_bpm_strict_octave(174.0, 87.0);
        assert!((folded_high - 87.0).abs() < 1e-9);
        let (ratio, _) = best_bpm_ratio(128.0, 65.0);
        assert!(ratio < 1.02);
    }

    #[test]
    fn sub_bass_catches_muddy_semitones() {
        assert_eq!(sub_bass_relation("F1", "F2").label, "unison");
        assert_eq!(sub_bass_relation("C1", "G1").label, "fifth");
        assert_eq!(sub_bass_relation("F#1", "G1").label, "semitone_clash");
        assert_eq!(sub_bass_relation("C1", "F#1").label, "tritone_clash");
    }
}
