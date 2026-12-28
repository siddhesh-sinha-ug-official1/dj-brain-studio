#ifndef DJ_BRAIN_ABI_H_
#define DJ_BRAIN_ABI_H_

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define DJBRAIN_ABI_VERSION 1u
#define DJBRAIN_MAX_DECKS 4u

typedef struct DjBrainEngineHandle DjBrainEngineHandle;

typedef struct DjBrainDeckSnapshotC {
  uint8_t loaded;
  uint8_t playing;
  uint8_t key_lock;
  uint8_t muted;
  uint8_t solo;
  uint8_t pad0;
  uint16_t pad1;
  float playhead_sec;
  float duration_sec;
  float bpm;
  float rate;
  float gain_db;
  float eq_low_db;
  float eq_mid_db;
  float eq_high_db;
  float hpf_hz;
  float lpf_hz;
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
  float master_bpm;
  float master_gain_db;
  float master_peak_l;
  float master_peak_r;
  uint32_t track_count;
  uint32_t scan_done;
  uint32_t scan_total;
  uint32_t scan_errors;
  float render_progress_pct;
  uint32_t db_revision;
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
