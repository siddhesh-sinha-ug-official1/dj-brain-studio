pub mod craft;
pub mod db;
pub mod mcp_install;
pub mod models;
pub mod paths;
pub mod theory;

pub use craft::{
    ARCHETYPES, ArchetypePreset, OverlayScore, SetPlan, SetStep, SonicDnaSummary, TransitionScore,
    WaveStats, classify_dj_bin, compute_sonic_dna, compute_wave_stats, generate_set,
    score_overlay, score_palette_preferences, score_transition, select_palette_candidates,
};
pub use db::{
    DbError, SCHEMA_VERSION, TrackUpsertBundle, count_tracks, existing_file_fingerprint,
    import_legacy_dj_brain_db, load_taste_ratings, load_tracks, load_waveform_blob,
    open_studio_db, refresh_duplicate_groups, save_taste_rating, update_track_grid,
    upsert_track_bundle,
};
pub use mcp_install::{
    McpInstallReport, SUPPORTED_MCP_CLIENTS, client_config_path, client_snippet, install_mcp_client,
};
pub use models::{
    AutoPoint, CUE_SLOTS, Clip, CueJump, FlattenedSegment, MasterConfig, MixProject,
    PHRASE_CLASSES, PhraseSegment, RatePoint, TrackRef, TrackSummary, flatten_clips,
    validate_mix_project,
};
pub use paths::{
    ALLOWED_AUDIO_EXTS, DEFAULT_HIBY_PREFIX, PathError, StudioConfig, app_data_dir,
    atomic_write_bytes, default_config_path, is_allowed_audio_ext, load_config,
    normalize_rel_path, resolve_library_path, save_config, strip_win_verbatim_drive,
    strip_win_verbatim_str, validate_safe_file_path,
};
pub use theory::{
    CamelotKey, CamelotRelation, SubBassRelation, all_camelot_keys, best_bpm_ratio,
    camelot_relation, fold_bpm_strict_octave, note_name_from_pc, parse_note_pitch_class,
    sub_bass_relation,
};
