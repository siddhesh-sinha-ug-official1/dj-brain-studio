import 'dart:convert';
import 'dart:ffi' as ffi;
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';
import 'package:path/path.dart' as p;

import '../../domain/models/track_models.dart';
import '../ffi/dj_brain_abi.dart';

class WaveformData {
  const WaveformData({required this.bins, required this.colMajor16});
  final int bins;
  final Uint8List colMajor16;
}

class StudioEngineService {
  StudioEngineService({this.explicitLibPath});

  final String? explicitLibPath;
  DjBrainNativeBindings? _bindings;
  ffi.Pointer<DjBrainEngineHandle>? _handle;
  ffi.Pointer<DjBrainEngineSnapshotC>? _snapBuf;

  bool get isConnected => _bindings != null && _handle != null && _handle != ffi.nullptr;

  String? _resolveLibraryPath() {
    if (explicitLibPath != null && File(explicitLibPath!).existsSync()) {
      return explicitLibPath;
    }
    final exeDir = p.dirname(Platform.resolvedExecutable);
    final candidates = <String>[
      if (Platform.isWindows) ...[
        p.join(exeDir, 'dj_brain_engine.dll'),
        p.join(Directory.current.path, 'native', 'target', 'release', 'dj_brain_engine.dll'),
      ] else if (Platform.isMacOS) ...[
        p.join(exeDir, 'libdj_brain_engine.dylib'),
        p.join(Directory.current.path, 'native', 'target', 'release', 'libdj_brain_engine.dylib'),
      ] else ...[
        p.join(exeDir, 'libdj_brain_engine.so'),
        p.join(Directory.current.path, 'native', 'target', 'release', 'libdj_brain_engine.so'),
      ],
    ];
    for (final c in candidates) {
      if (File(c).existsSync()) return c;
    }
    return null;
  }

  String resolveCliPath() {
    final exeDir = p.dirname(Platform.resolvedExecutable);
    final name = Platform.isWindows ? 'dj-brain.exe' : 'dj-brain';
    final beside = p.join(exeDir, name);
    if (File(beside).existsSync()) return beside;
    return p.join(Directory.current.path, 'native', 'target', 'release', name);
  }

  bool start() {
    if (isConnected) return true;
    final libPath = _resolveLibraryPath();
    if (libPath == null) return false;
    final dylib = ffi.DynamicLibrary.open(libPath);
    final b = DjBrainNativeBindings(dylib);
    if (b.abiVersion() != kDjBrainAbiVersion) {
      throw StateError(
        'DJ Brain ABI mismatch: expected v$kDjBrainAbiVersion, got v${b.abiVersion()}',
      );
    }
    final expectedSnap = ffi.sizeOf<DjBrainEngineSnapshotC>();
    final expectedDeck = ffi.sizeOf<DjBrainDeckSnapshotC>();
    if (b.snapshotSize() != expectedSnap || b.deckSize() != expectedDeck) {
      throw StateError(
        'DJ Brain struct size mismatch: snap=${b.snapshotSize()}/$expectedSnap deck=${b.deckSize()}/$expectedDeck',
      );
    }
    final handle = b.engineCreate();
    if (handle == ffi.nullptr) return false;
    _bindings = b;
    _handle = handle;
    _snapBuf = calloc<DjBrainEngineSnapshotC>();
    return true;
  }

  void dispose() {
    final b = _bindings;
    final h = _handle;
    if (b != null && h != null && h != ffi.nullptr) {
      b.engineDestroy(h);
    }
    if (_snapBuf != null) {
      calloc.free(_snapBuf!);
      _snapBuf = null;
    }
    _handle = null;
    _bindings = null;
  }

  String _decodeUtf8Array(ffi.Array<ffi.Uint8> arr, int maxLen) {
    final bytes = <int>[];
    for (var i = 0; i < maxLen; i++) {
      final v = arr[i];
      if (v == 0) break;
      bytes.add(v);
    }
    return utf8.decode(bytes, allowMalformed: true);
  }

  EngineSnapshotView pollSnapshot() {
    if (!isConnected || _snapBuf == null) {
      return const EngineSnapshotView(statusMessage: 'Engine offline (native DLL not loaded)');
    }
    final rc = _bindings!.pollSnapshot(_handle!, _snapBuf!, ffi.sizeOf<DjBrainEngineSnapshotC>());
    if (rc != 0) {
      return EngineSnapshotView(statusMessage: 'Snapshot error ($rc)');
    }
    final s = _snapBuf!.ref;
    final decks = List<DeckSnapshotView>.generate(kDjBrainMaxDecks, (i) {
      final d = s.decks[i];
      return DeckSnapshotView(
        loaded: d.loaded != 0,
        loading: d.loading != 0,
        playing: d.playing != 0,
        keyLock: d.keyLock != 0,
        muted: d.muted != 0,
        solo: d.solo != 0,
        syncEnabled: d.syncEnabled != 0,
        quantize: d.quantize != 0,
        eqKillBits: d.eqKillBits,
        cfAssign: d.cfAssign,
        loopEnabled: d.loopEnabled != 0,
        barBeat: d.barBeat == 0 ? 1 : d.barBeat,
        playheadSec: d.playheadSec,
        durationSec: d.durationSec,
        bpm: d.bpm,
        firstBeatSec: d.firstBeatSec,
        firstDownbeatSec: d.firstDownbeatSec,
        rate: d.rate,
        keyShiftSemitones: d.keyShiftSemitones,
        gainDb: d.gainDb,
        eqLowDb: d.eqLowDb,
        eqMidDb: d.eqMidDb,
        eqHighDb: d.eqHighDb,
        filterVal: d.filterVal,
        fxSend: d.fxSend,
        loopStartSec: d.loopStartSec,
        loopEndSec: d.loopEndSec,
        loopBeats: d.loopBeats,
        beatPhase: d.beatPhase,
        phaseOffsetBeats: d.phaseOffsetBeats,
        stemVoc: d.stemVoc,
        stemMel: d.stemMel,
        stemBas: d.stemBas,
        stemDrm: d.stemDrm,
        peakL: d.peakL,
        peakR: d.peakR,
        trackId: _decodeUtf8Array(d.trackIdUtf8, 64),
        title: _decodeUtf8Array(d.titleUtf8, 96),
        artist: _decodeUtf8Array(d.artistUtf8, 64),
        camelotKey: _decodeUtf8Array(d.camelotUtf8, 8),
        subRootNote: _decodeUtf8Array(d.subRootUtf8, 8),
      );
    });
    return EngineSnapshotView(
      connected: true,
      audioReady: s.audioReady != 0,
      audioHeadless: s.audioHeadless != 0,
      scanRunning: s.scanRunning != 0,
      renderRunning: s.renderRunning != 0,
      timelineLoaded: s.timelineLoaded != 0,
      timelinePlaying: s.timelinePlaying != 0,
      auditionPlaying: s.auditionPlaying != 0,
      cfMode: s.cfMode,
      masterDeck: s.masterDeck,
      fxMode: s.fxMode,
      masterBpm: s.masterBpm,
      masterGainDb: s.masterGainDb,
      masterPeakL: s.masterPeakL,
      masterPeakR: s.masterPeakR,
      crossfader: s.crossfader,
      fxBeats: s.fxBeats,
      fxWet: s.fxWet,
      timelinePosSec: s.timelinePosSec,
      timelineDurationSec: s.timelineDurationSec,
      trackCount: s.trackCount,
      scanDone: s.scanDone,
      scanTotal: s.scanTotal,
      scanErrors: s.scanErrors,
      renderProgressPct: s.renderProgressPct,
      dbRevision: s.dbRevision,
      audioSampleRate: s.audioSampleRate,
      dbPath: _decodeUtf8Array(s.dbPathUtf8, 260),
      libraryRoot: _decodeUtf8Array(s.libraryRootUtf8, 260),
      scanCurrent: _decodeUtf8Array(s.scanCurrentUtf8, 128),
      statusMessage: _decodeUtf8Array(s.statusMsgUtf8, 160),
      decks: decks,
    );
  }

  Map<String, dynamic> invoke(Map<String, dynamic> payload) {
    if (!isConnected) {
      return {'ok': false, 'error': 'Engine offline'};
    }
    final reqBytes = utf8.encode(jsonEncode(payload));
    final reqPtr = calloc<ffi.Uint8>(reqBytes.length);
    reqPtr.asTypedList(reqBytes.length).setAll(0, reqBytes);
    final outLenPtr = calloc<ffi.Uint32>();
    var cap = 16384;
    var respPtr = calloc<ffi.Uint8>(cap);
    try {
      var rc = _bindings!.invokeJson(_handle!, reqPtr, reqBytes.length, respPtr, cap, outLenPtr);
      if (rc == -2) {
        final needed = outLenPtr.value + 64;
        calloc.free(respPtr);
        cap = needed;
        respPtr = calloc<ffi.Uint8>(cap);
        rc = _bindings!.invokeJson(_handle!, reqPtr, reqBytes.length, respPtr, cap, outLenPtr);
      }
      if (rc != 0) {
        return {'ok': false, 'error': 'Native invoke failed ($rc)'};
      }
      final n = outLenPtr.value;
      final text = utf8.decode(respPtr.asTypedList(n), allowMalformed: true);
      final decoded = jsonDecode(text);
      return decoded is Map<String, dynamic> ? decoded : {'ok': false, 'error': 'Bad JSON'};
    } finally {
      calloc.free(reqPtr);
      calloc.free(outLenPtr);
      calloc.free(respPtr);
    }
  }

  WaveformData? fetchWaveformMip(String trackId, {int mipLevel = 1}) {
    if (!isConnected || trackId.isEmpty) return null;
    final idBytes = utf8.encode(trackId);
    final idPtr = calloc<ffi.Uint8>(idBytes.length);
    idPtr.asTypedList(idBytes.length).setAll(0, idBytes);
    final binsPtr = calloc<ffi.Uint32>();
    final lenPtr = calloc<ffi.Uint32>();
    var cap = mipLevel == 0 ? 262144 : 65536;
    var bufPtr = calloc<ffi.Uint8>(cap);
    try {
      var rc = _bindings!.getWaveformMip(
        _handle!,
        idPtr,
        idBytes.length,
        mipLevel,
        bufPtr,
        cap,
        binsPtr,
        lenPtr,
      );
      if (rc == -2) {
        final needed = lenPtr.value + 64;
        calloc.free(bufPtr);
        cap = needed;
        bufPtr = calloc<ffi.Uint8>(cap);
        rc = _bindings!.getWaveformMip(
          _handle!,
          idPtr,
          idBytes.length,
          mipLevel,
          bufPtr,
          cap,
          binsPtr,
          lenPtr,
        );
      }
      if (rc != 0 || binsPtr.value == 0 || lenPtr.value == 0) return null;
      final compressed = Uint8List.fromList(bufPtr.asTypedList(lenPtr.value));
      final raw = Uint8List.fromList(zlib.decode(compressed));
      return WaveformData(bins: binsPtr.value, colMajor16: raw);
    } catch (_) {
      return null;
    } finally {
      calloc.free(idPtr);
      calloc.free(binsPtr);
      calloc.free(lenPtr);
      calloc.free(bufPtr);
    }
  }

  WaveformData? fetchWaveformMip1(String trackId) => fetchWaveformMip(trackId, mipLevel: 1);
  WaveformData? fetchWaveformMip0(String trackId) => fetchWaveformMip(trackId, mipLevel: 0);

  List<TrackRecord> listTracks({String query = '', String djBin = '', int limit = 500}) {
    final res = invoke({'cmd': 'list_tracks', 'query': query, 'dj_bin': djBin, 'limit': limit});
    if (res['ok'] != true) return const [];
    final raw = res['tracks'] as List<dynamic>? ?? const [];
    return raw.map((e) => TrackRecord.fromJson(e as Map<String, dynamic>)).toList();
  }

  SonicDnaSummaryView? getSonicDna() {
    final res = invoke({'cmd': 'get_sonic_dna'});
    if (res['ok'] != true || res['dna'] == null) return null;
    return SonicDnaSummaryView.fromJson(res['dna'] as Map<String, dynamic>);
  }

  List<SynergyMatchView> findSynergy(String trackId, {int top = 12}) {
    final res = invoke({'cmd': 'find_synergy', 'track_id': trackId, 'top': top});
    if (res['ok'] != true) return const [];
    final raw = res['matches'] as List<dynamic>? ?? const [];
    return raw.map((e) {
      final m = e as Map<String, dynamic>;
      return SynergyMatchView(
        track: TrackRecord.fromJson(m['track'] as Map<String, dynamic>),
        score: TransitionScoreView.fromJson(m['score'] as Map<String, dynamic>),
      );
    }).toList();
  }
}
