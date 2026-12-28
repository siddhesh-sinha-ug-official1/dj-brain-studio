#ifndef DJ_BRAIN_ABI_H_
#define DJ_BRAIN_ABI_H_

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define DJBRAIN_ABI_VERSION 2u
#define DJBRAIN_MAX_DECKS 4u

typedef struct DjBrainEngineHandle DjBrainEngineHandle;

typedef struct DjBrainDeckSnapshotC {
  uint8_t loaded;
  uint8_t loading;
  uint8_t playing;
  uint8_t key_lock;
  uint8_t muted;
  uint8_t solo;
  uint8_t sync_enabled;
  uint8_t quantize;
  uint8_t eq_kill_bits;
  uint8_t cf_assign;
  uint8_t loop_enabled;
  uint8_t bar_beat;
  float playhead_sec;
  float duration_sec;
  float bpm;
  float first_beat_sec;
  float first_downbeat_sec;
  float rate;
  float key_shift_semitones;
  float gain_db;
  float eq_low_db;
  float eq_mid_db;
  float eq_high_db;
  float filter_val;
  float fx_send;
  float loop_start_sec;
  float loop_end_sec;
  float loop_beats;
  float beat_phase;
  float phase_offset_beats;
  float stem_voc;
  float stem_mel;
  float stem_bas;
  float stem_drm;
  float peak_l;
  float peak_r;
  float rms_l;
  float rms_r;
  uint8_t track_id_utf8[64];
  uint8_t title_utf8[96];
  uint8_t artist_utf8[64];
  uint8_t camelot_utf8[8];
  uint8_t sub_root_utf8[8];
} DjBrainDeckSnapshotC;

typedef struct DjBrainEngineSnapshotC {
  uint32_t abi_version;
  uint8_t audio_ready;
  uint8_t audio_headless;
  uint8_t scan_running;
  uint8_t render_running;
  uint8_t timeline_loaded;
  uint8_t timeline_playing;
  uint8_t audition_playing;
  uint8_t cf_mode;
  int8_t master_deck;
  uint8_t fx_mode;
  uint8_t pad0;
  uint8_t pad1;
  float master_bpm;
  float master_gain_db;
  float master_peak_l;
  float master_peak_r;
  float crossfader;
  float fx_beats;
  float fx_wet;
  float timeline_pos_sec;
  float timeline_duration_sec;
  uint32_t track_count;
  uint32_t scan_done;
  uint32_t scan_total;
  uint32_t scan_errors;
  float render_progress_pct;
  uint32_t db_revision;
  uint32_t audio_sample_rate;
  uint8_t db_path_utf8[260];
  uint8_t library_root_utf8[260];
  uint8_t scan_current_utf8[128];
  uint8_t status_msg_utf8[160];
  DjBrainDeckSnapshotC decks[DJBRAIN_MAX_DECKS];
} DjBrainEngineSnapshotC;

uint32_t djbrain_abi_version(void);
uint32_t djbrain_snapshot_size(void);
uint32_t djbrain_deck_size(void);
uint32_t djbrain_last_error(uint8_t* out_buf, uint32_t out_cap);

DjBrainEngineHandle* djbrain_engine_create(void);
int32_t djbrain_engine_destroy(DjBrainEngineHandle* handle);
int32_t djbrain_emergency_shutdown(void);

int32_t djbrain_poll_snapshot(DjBrainEngineHandle* handle,
                              DjBrainEngineSnapshotC* out_snap,
                              uint32_t snap_size);

int32_t djbrain_invoke_json(DjBrainEngineHandle* handle,
                            const uint8_t* req_utf8,
                            uint32_t req_len,
                            uint8_t* resp_buf,
                            uint32_t resp_cap,
                            uint32_t* out_resp_len);

int32_t djbrain_get_waveform_mip(DjBrainEngineHandle* handle,
                                 const uint8_t* track_id_utf8,
                                 uint32_t track_id_len,
                                 uint32_t mip_level,
                                 uint8_t* out_buf,
                                 uint32_t out_cap,
                                 uint32_t* out_bins,
                                 uint32_t* out_len);

#ifdef __cplusplus
}
#endif

#endif  // DJ_BRAIN_ABI_H_
