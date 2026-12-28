import 'dart:ffi' as ffi;

/// Canonical ABI version mirrored from `native/include/dj_brain_abi.h` (ABI v2).
const int kDjBrainAbiVersion = 2;
const int kDjBrainMaxDecks = 4;

final class DjBrainEngineHandle extends ffi.Opaque {}

final class DjBrainDeckSnapshotC extends ffi.Struct {
  @ffi.Uint8()
  external int loaded;

  @ffi.Uint8()
  external int loading;

  @ffi.Uint8()
  external int playing;

  @ffi.Uint8()
  external int keyLock;

  @ffi.Uint8()
  external int muted;

  @ffi.Uint8()
  external int solo;

  @ffi.Uint8()
  external int syncEnabled;

  @ffi.Uint8()
  external int quantize;

  @ffi.Uint8()
  external int eqKillBits;

  @ffi.Uint8()
  external int cfAssign;

  @ffi.Uint8()
  external int loopEnabled;

  @ffi.Uint8()
  external int barBeat;

  @ffi.Float()
  external double playheadSec;

  @ffi.Float()
  external double durationSec;

  @ffi.Float()
  external double bpm;

  @ffi.Float()
  external double firstBeatSec;

  @ffi.Float()
  external double firstDownbeatSec;

  @ffi.Float()
  external double rate;

  @ffi.Float()
  external double keyShiftSemitones;

  @ffi.Float()
  external double gainDb;

  @ffi.Float()
  external double eqLowDb;

  @ffi.Float()
  external double eqMidDb;

  @ffi.Float()
  external double eqHighDb;

  @ffi.Float()
  external double filterVal;

  @ffi.Float()
  external double fxSend;

  @ffi.Float()
  external double loopStartSec;

  @ffi.Float()
  external double loopEndSec;

  @ffi.Float()
  external double loopBeats;

  @ffi.Float()
  external double beatPhase;

  @ffi.Float()
  external double phaseOffsetBeats;

  @ffi.Float()
  external double stemVoc;

  @ffi.Float()
  external double stemMel;

  @ffi.Float()
  external double stemBas;

  @ffi.Float()
  external double stemDrm;

  @ffi.Float()
  external double peakL;

  @ffi.Float()
  external double peakR;

  @ffi.Float()
  external double rmsL;

  @ffi.Float()
  external double rmsR;

  @ffi.Array<ffi.Uint8>(64)
  external ffi.Array<ffi.Uint8> trackIdUtf8;

  @ffi.Array<ffi.Uint8>(96)
  external ffi.Array<ffi.Uint8> titleUtf8;

  @ffi.Array<ffi.Uint8>(64)
  external ffi.Array<ffi.Uint8> artistUtf8;

  @ffi.Array<ffi.Uint8>(8)
  external ffi.Array<ffi.Uint8> camelotUtf8;

  @ffi.Array<ffi.Uint8>(8)
  external ffi.Array<ffi.Uint8> subRootUtf8;
}

final class DjBrainEngineSnapshotC extends ffi.Struct {
  @ffi.Uint32()
  external int abiVersion;

  @ffi.Uint8()
  external int audioReady;

  @ffi.Uint8()
  external int audioHeadless;

  @ffi.Uint8()
  external int scanRunning;

  @ffi.Uint8()
  external int renderRunning;

  @ffi.Uint8()
  external int timelineLoaded;

  @ffi.Uint8()
  external int timelinePlaying;

  @ffi.Uint8()
  external int auditionPlaying;

  @ffi.Uint8()
  external int cfMode;

  @ffi.Int8()
  external int masterDeck;

  @ffi.Uint8()
  external int fxMode;

  @ffi.Uint8()
  external int pad0;

  @ffi.Uint8()
  external int pad1;

  @ffi.Float()
  external double masterBpm;

  @ffi.Float()
  external double masterGainDb;

  @ffi.Float()
  external double masterPeakL;

  @ffi.Float()
  external double masterPeakR;

  @ffi.Float()
  external double crossfader;

  @ffi.Float()
  external double fxBeats;

  @ffi.Float()
  external double fxWet;

  @ffi.Float()
  external double timelinePosSec;

  @ffi.Float()
  external double timelineDurationSec;

  @ffi.Uint32()
  external int trackCount;

  @ffi.Uint32()
  external int scanDone;

  @ffi.Uint32()
  external int scanTotal;

  @ffi.Uint32()
  external int scanErrors;

  @ffi.Float()
  external double renderProgressPct;

  @ffi.Uint32()
  external int dbRevision;

  @ffi.Uint32()
  external int audioSampleRate;

  @ffi.Array<ffi.Uint8>(260)
  external ffi.Array<ffi.Uint8> dbPathUtf8;

  @ffi.Array<ffi.Uint8>(260)
  external ffi.Array<ffi.Uint8> libraryRootUtf8;

  @ffi.Array<ffi.Uint8>(128)
  external ffi.Array<ffi.Uint8> scanCurrentUtf8;

  @ffi.Array<ffi.Uint8>(160)
  external ffi.Array<ffi.Uint8> statusMsgUtf8;

  @ffi.Array<DjBrainDeckSnapshotC>(kDjBrainMaxDecks)
  external ffi.Array<DjBrainDeckSnapshotC> decks;
}

typedef DjBrainU32Native = ffi.Uint32 Function();
typedef DjBrainU32Dart = int Function();

typedef DjBrainLastErrorNative =
    ffi.Uint32 Function(ffi.Pointer<ffi.Uint8>, ffi.Uint32);
typedef DjBrainLastErrorDart = int Function(ffi.Pointer<ffi.Uint8>, int);

typedef DjBrainCreateNative = ffi.Pointer<DjBrainEngineHandle> Function();
typedef DjBrainCreateDart = ffi.Pointer<DjBrainEngineHandle> Function();

typedef DjBrainDestroyNative =
    ffi.Int32 Function(ffi.Pointer<DjBrainEngineHandle>);
typedef DjBrainDestroyDart = int Function(ffi.Pointer<DjBrainEngineHandle>);

typedef DjBrainPollSnapshotNative =
    ffi.Int32 Function(
      ffi.Pointer<DjBrainEngineHandle>,
      ffi.Pointer<DjBrainEngineSnapshotC>,
      ffi.Uint32,
    );
typedef DjBrainPollSnapshotDart =
    int Function(
      ffi.Pointer<DjBrainEngineHandle>,
      ffi.Pointer<DjBrainEngineSnapshotC>,
      int,
    );

typedef DjBrainInvokeJsonNative =
    ffi.Int32 Function(
      ffi.Pointer<DjBrainEngineHandle>,
      ffi.Pointer<ffi.Uint8>,
      ffi.Uint32,
      ffi.Pointer<ffi.Uint8>,
      ffi.Uint32,
      ffi.Pointer<ffi.Uint32>,
    );
typedef DjBrainInvokeJsonDart =
    int Function(
      ffi.Pointer<DjBrainEngineHandle>,
      ffi.Pointer<ffi.Uint8>,
      int,
      ffi.Pointer<ffi.Uint8>,
      int,
      ffi.Pointer<ffi.Uint32>,
    );

typedef DjBrainGetWaveformMipNative =
    ffi.Int32 Function(
      ffi.Pointer<DjBrainEngineHandle>,
      ffi.Pointer<ffi.Uint8>,
      ffi.Uint32,
      ffi.Uint32,
      ffi.Pointer<ffi.Uint8>,
      ffi.Uint32,
      ffi.Pointer<ffi.Uint32>,
      ffi.Pointer<ffi.Uint32>,
    );
typedef DjBrainGetWaveformMipDart =
    int Function(
      ffi.Pointer<DjBrainEngineHandle>,
      ffi.Pointer<ffi.Uint8>,
      int,
      int,
      ffi.Pointer<ffi.Uint8>,
      int,
      ffi.Pointer<ffi.Uint32>,
      ffi.Pointer<ffi.Uint32>,
    );

class DjBrainNativeBindings {
  DjBrainNativeBindings(ffi.DynamicLibrary dylib)
    : abiVersion = dylib.lookupFunction<DjBrainU32Native, DjBrainU32Dart>(
        'djbrain_abi_version',
      ),
      snapshotSize = dylib.lookupFunction<DjBrainU32Native, DjBrainU32Dart>(
        'djbrain_snapshot_size',
      ),
      deckSize = dylib.lookupFunction<DjBrainU32Native, DjBrainU32Dart>(
        'djbrain_deck_size',
      ),
      lastError = dylib
          .lookupFunction<DjBrainLastErrorNative, DjBrainLastErrorDart>(
            'djbrain_last_error',
          ),
      engineCreate = dylib
          .lookupFunction<DjBrainCreateNative, DjBrainCreateDart>(
            'djbrain_engine_create',
          ),
      engineDestroy = dylib
          .lookupFunction<DjBrainDestroyNative, DjBrainDestroyDart>(
            'djbrain_engine_destroy',
          ),
      pollSnapshot = dylib
          .lookupFunction<DjBrainPollSnapshotNative, DjBrainPollSnapshotDart>(
            'djbrain_poll_snapshot',
          ),
      invokeJson = dylib
          .lookupFunction<DjBrainInvokeJsonNative, DjBrainInvokeJsonDart>(
            'djbrain_invoke_json',
          ),
      getWaveformMip = dylib
          .lookupFunction<
            DjBrainGetWaveformMipNative,
            DjBrainGetWaveformMipDart
          >('djbrain_get_waveform_mip');

  final DjBrainU32Dart abiVersion;
  final DjBrainU32Dart snapshotSize;
  final DjBrainU32Dart deckSize;
  final DjBrainLastErrorDart lastError;
  final DjBrainCreateDart engineCreate;
  final DjBrainDestroyDart engineDestroy;
  final DjBrainPollSnapshotDart pollSnapshot;
  final DjBrainInvokeJsonDart invokeJson;
  final DjBrainGetWaveformMipDart getWaveformMip;
}
