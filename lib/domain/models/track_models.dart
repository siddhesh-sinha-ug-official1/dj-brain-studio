import 'mix_project.dart';

class PhraseSegment {
  const PhraseSegment({
    required this.startSec,
    required this.endSec,
    required this.label,
    required this.energy,
  });

  final double startSec;
  final double endSec;
  final String label;
  final double energy;

  factory PhraseSegment.fromJson(Map<String, dynamic> j) => PhraseSegment(
    startSec: (j['start_sec'] as num? ?? 0).toDouble(),
    endSec: (j['end_sec'] as num? ?? 0).toDouble(),
    label: (j['label'] as String?) ?? 'verse',
    energy: (j['energy'] as num? ?? 0.5).toDouble(),
  );
}

class TrackRecord {
  const TrackRecord({
    required this.trackId,
    required this.sha25616,
    required this.relPath,
    required this.absPath,
    required this.title,
    required this.artist,
    required this.album,
    required this.genre,
    required this.codec,
    required this.bitrateKbps,
    required this.sampleRate,
    required this.qualityTier,
    required this.durationSec,
    required this.bpm,
    this.firstBeatSec = 0,
    this.firstDownbeatSec = 0,
    required this.camelotKey,
    required this.subRootNote,
    required this.energyScore,
    required this.lufsIntegrated,
    required this.truePeakDbtp,
    required this.vocalOverall,
    required this.subRatio,
    required this.percRatio,
    required this.dupGroup,
    required this.djBin,
    required this.hotCues,
    required this.phrases,
  });

  final String trackId;
  final String sha25616;
  final String relPath;
  final String absPath;
  final String title;
  final String artist;
  final String album;
  final String genre;
  final String codec;
  final int bitrateKbps;
  final int sampleRate;
  final String qualityTier;
  final double durationSec;
  final double bpm;
  final double firstBeatSec;
  final double firstDownbeatSec;
  final String camelotKey;
  final String subRootNote;
  final double energyScore;
  final double lufsIntegrated;
  final double truePeakDbtp;
  final double vocalOverall;
  final double subRatio;
  final double percRatio;
  final String dupGroup;
  final String djBin;
  final Map<String, double> hotCues;
  final List<PhraseSegment> phrases;

  factory TrackRecord.fromJson(Map<String, dynamic> j) {
    final cuesRaw = j['hot_cues'] as Map<String, dynamic>? ?? const {};
    final phrRaw = j['phrases'] as List<dynamic>? ?? const [];
    return TrackRecord(
      trackId: (j['track_id'] as String?) ?? '',
      sha25616: (j['sha256_16'] as String?) ?? '',
      relPath: (j['rel_path'] as String?) ?? '',
      absPath: (j['abs_path'] as String?) ?? '',
      title: (j['title'] as String?) ?? 'Untitled',
      artist: (j['artist'] as String?) ?? 'Unknown Artist',
      album: (j['album'] as String?) ?? '',
      genre: (j['genre'] as String?) ?? '',
      codec: (j['codec'] as String?) ?? '',
      bitrateKbps: (j['bitrate_kbps'] as num? ?? 0).toInt(),
      sampleRate: (j['sample_rate'] as num? ?? 44100).toInt(),
      qualityTier: (j['quality_tier'] as String?) ?? '',
      durationSec: (j['duration_sec'] as num? ?? 0).toDouble(),
      bpm: (j['bpm'] as num? ?? 120).toDouble(),
      firstBeatSec: (j['first_beat_sec'] as num? ?? 0).toDouble(),
      firstDownbeatSec: (j['first_downbeat_sec'] as num? ?? 0).toDouble(),
      camelotKey: (j['camelot_key'] as String?) ?? '',
      subRootNote: (j['sub_root_note'] as String?) ?? '',
      energyScore: (j['energy_score'] as num? ?? 0.5).toDouble(),
      lufsIntegrated: (j['lufs_integrated'] as num? ?? -12).toDouble(),
      truePeakDbtp: (j['true_peak_dbtp'] as num? ?? -1).toDouble(),
      vocalOverall: (j['vocal_overall'] as num? ?? 0.2).toDouble(),
      subRatio: (j['sub_ratio'] as num? ?? 0.2).toDouble(),
      percRatio: (j['perc_ratio'] as num? ?? 0.3).toDouble(),
      dupGroup: (j['dup_group'] as String?) ?? '',
      djBin: (j['dj_bin'] as String?) ?? 'Groove Builders',
      hotCues: cuesRaw.map((k, v) => MapEntry(k, (v as num).toDouble())),
      phrases: phrRaw
          .map((e) => PhraseSegment.fromJson(e as Map<String, dynamic>))
          .toList(),
    );
  }
}

class TransitionScoreView {
  const TransitionScoreView({
    required this.total,
    required this.harmonic,
    required this.harmonicLabel,
    required this.tempo,
    required this.bpmRatio,
    required this.subBass,
    required this.subLabel,
    required this.vocalClearance,
    required this.timbral,
  });

  final double total;
  final double harmonic;
  final String harmonicLabel;
  final double tempo;
  final double bpmRatio;
  final double subBass;
  final String subLabel;
  final double vocalClearance;
  final double timbral;

  factory TransitionScoreView.fromJson(Map<String, dynamic> j) =>
      TransitionScoreView(
        total: (j['total'] as num? ?? 0).toDouble(),
        harmonic: (j['harmonic'] as num? ?? 0).toDouble(),
        harmonicLabel: (j['harmonic_label'] as String?) ?? '',
        tempo: (j['tempo'] as num? ?? 0).toDouble(),
        bpmRatio: (j['bpm_ratio'] as num? ?? 1).toDouble(),
        subBass: (j['sub_bass'] as num? ?? 0).toDouble(),
        subLabel: (j['sub_label'] as String?) ?? '',
        vocalClearance: (j['vocal_clearance'] as num? ?? 0).toDouble(),
        timbral: (j['timbral'] as num? ?? 0).toDouble(),
      );
}

class SynergyMatchView {
  const SynergyMatchView({required this.track, required this.score});
  final TrackRecord track;
  final TransitionScoreView score;
}

class SonicDnaSummaryView {
  const SonicDnaSummaryView({
    required this.totalTracks,
    required this.totalDurationHours,
    required this.avgBpm,
    required this.minBpm,
    required this.maxBpm,
    required this.avgLufs,
    required this.avgEnergy,
    required this.avgVocal,
    required this.duplicateGroups,
    required this.upgradeCandidates,
    required this.bpmHistogram,
    required this.camelotCounts,
    required this.binCounts,
    required this.qualityCounts,
  });

  final int totalTracks;
  final double totalDurationHours;
  final double avgBpm;
  final double minBpm;
  final double maxBpm;
  final double avgLufs;
  final double avgEnergy;
  final double avgVocal;
  final int duplicateGroups;
  final int upgradeCandidates;
  final List<MapEntry<String, int>> bpmHistogram;
  final Map<String, int> camelotCounts;
  final Map<String, int> binCounts;
  final Map<String, int> qualityCounts;

  factory SonicDnaSummaryView.fromJson(Map<String, dynamic> j) {
    final histRaw = j['bpm_histogram'] as List<dynamic>? ?? const [];
    final hist = histRaw.map((e) {
      final pair = e as List<dynamic>;
      return MapEntry(pair[0] as String, (pair[1] as num).toInt());
    }).toList();
    Map<String, int> toIntMap(Object? raw) {
      final m = raw as Map<String, dynamic>? ?? const {};
      return m.map((k, v) => MapEntry(k, (v as num).toInt()));
    }

    return SonicDnaSummaryView(
      totalTracks: (j['total_tracks'] as num? ?? 0).toInt(),
      totalDurationHours: (j['total_duration_hours'] as num? ?? 0).toDouble(),
      avgBpm: (j['avg_bpm'] as num? ?? 0).toDouble(),
      minBpm: (j['min_bpm'] as num? ?? 0).toDouble(),
      maxBpm: (j['max_bpm'] as num? ?? 0).toDouble(),
      avgLufs: (j['avg_lufs'] as num? ?? 0).toDouble(),
      avgEnergy: (j['avg_energy'] as num? ?? 0).toDouble(),
      avgVocal: (j['avg_vocal'] as num? ?? 0).toDouble(),
      duplicateGroups: (j['duplicate_groups'] as num? ?? 0).toInt(),
      upgradeCandidates: (j['upgrade_candidates'] as num? ?? 0).toInt(),
      bpmHistogram: hist,
      camelotCounts: toIntMap(j['camelot_counts']),
      binCounts: toIntMap(j['bin_counts']),
      qualityCounts: toIntMap(j['quality_counts']),
    );
  }
}

class SetStepView {
  const SetStepView({
    required this.index,
    required this.trackId,
    required this.title,
    required this.artist,
    required this.bpm,
    required this.camelotKey,
    required this.energyScore,
    required this.targetEnergy,
    required this.deck,
    required this.timelineStartSec,
    required this.transitionScore,
    required this.harmonicLabel,
  });

  final int index;
  final String trackId;
  final String title;
  final String artist;
  final double bpm;
  final String camelotKey;
  final double energyScore;
  final double targetEnergy;
  final int deck;
  final double timelineStartSec;
  final double? transitionScore;
  final String? harmonicLabel;

  factory SetStepView.fromJson(Map<String, dynamic> j) => SetStepView(
    index: (j['index'] as num? ?? 0).toInt(),
    trackId: (j['track_id'] as String?) ?? '',
    title: (j['title'] as String?) ?? '',
    artist: (j['artist'] as String?) ?? '',
    bpm: (j['bpm'] as num? ?? 120).toDouble(),
    camelotKey: (j['camelot_key'] as String?) ?? '',
    energyScore: (j['energy_score'] as num? ?? 0.5).toDouble(),
    targetEnergy: (j['target_energy'] as num? ?? 0.5).toDouble(),
    deck: (j['deck'] as num? ?? 0).toInt(),
    timelineStartSec: (j['timeline_start_sec'] as num? ?? 0).toDouble(),
    transitionScore: (j['transition_score'] as num?)?.toDouble(),
    harmonicLabel: j['harmonic_label'] as String?,
  );
}

class SetPlanView {
  const SetPlanView({
    required this.archetype,
    required this.targetMinutes,
    required this.achievedMinutes,
    required this.avgTransitionScore,
    required this.steps,
    required this.project,
  });

  final String archetype;
  final double targetMinutes;
  final double achievedMinutes;
  final double avgTransitionScore;
  final List<SetStepView> steps;
  final MixProjectModel project;

  factory SetPlanView.fromJson(Map<String, dynamic> j) => SetPlanView(
    archetype: (j['archetype'] as String?) ?? 'balanced',
    targetMinutes: (j['target_minutes'] as num? ?? 60).toDouble(),
    achievedMinutes: (j['achieved_minutes'] as num? ?? 0).toDouble(),
    avgTransitionScore: (j['avg_transition_score'] as num? ?? 0).toDouble(),
    steps: (j['steps'] as List<dynamic>? ?? const [])
        .map((e) => SetStepView.fromJson(e as Map<String, dynamic>))
        .toList(),
    project: MixProjectModel.fromJson(j['project'] as Map<String, dynamic>),
  );
}

class AuditionResultView {
  const AuditionResultView({
    required this.optimalOffsetMs,
    required this.subBassCorrelation,
    required this.midClashRatio,
    required this.rating,
    required this.verdict,
  });

  final double optimalOffsetMs;
  final double subBassCorrelation;
  final double midClashRatio;
  final double rating;
  final String verdict;

  factory AuditionResultView.fromJson(Map<String, dynamic> j) =>
      AuditionResultView(
        optimalOffsetMs: (j['optimal_offset_ms'] as num? ?? 0).toDouble(),
        subBassCorrelation: (j['sub_bass_correlation'] as num? ?? 0).toDouble(),
        midClashRatio: (j['mid_clash_ratio'] as num? ?? 0).toDouble(),
        rating: (j['rating_0_100'] as num? ?? 0).toDouble(),
        verdict: (j['verdict'] as String?) ?? '',
      );
}

class DeckSnapshotView {
  const DeckSnapshotView({
    this.loaded = false,
    this.loading = false,
    this.playing = false,
    this.keyLock = true,
    this.muted = false,
    this.solo = false,
    this.syncEnabled = false,
    this.quantize = true,
    this.eqKillBits = 0,
    this.cfAssign = 0,
    this.loopEnabled = false,
    this.barBeat = 1,
    this.playheadSec = 0,
    this.durationSec = 0,
    this.bpm = 0,
    this.firstBeatSec = 0,
    this.firstDownbeatSec = 0,
    this.rate = 1,
    this.keyShiftSemitones = 0,
    this.gainDb = 0,
    this.eqLowDb = 0,
    this.eqMidDb = 0,
    this.eqHighDb = 0,
    this.filterVal = 0,
    this.fxSend = 0,
    this.loopStartSec = 0,
    this.loopEndSec = 0,
    this.loopBeats = 16,
    this.beatPhase = 0,
    this.phaseOffsetBeats = 0,
    this.stemVoc = 1,
    this.stemMel = 1,
    this.stemBas = 1,
    this.stemDrm = 1,
    this.peakL = 0,
    this.peakR = 0,
    this.trackId = '',
    this.title = '',
    this.artist = '',
    this.camelotKey = '',
    this.subRootNote = '',
  });

  final bool loaded;
  final bool loading;
  final bool playing;
  final bool keyLock;
  final bool muted;
  final bool solo;
  final bool syncEnabled;
  final bool quantize;
  final int eqKillBits;
  final int cfAssign;
  final bool loopEnabled;
  final int barBeat;
  final double playheadSec;
  final double durationSec;
  final double bpm;
  final double firstBeatSec;
  final double firstDownbeatSec;
  final double rate;
  final double keyShiftSemitones;
  final double gainDb;
  final double eqLowDb;
  final double eqMidDb;
  final double eqHighDb;
  final double filterVal;
  final double fxSend;
  final double loopStartSec;
  final double loopEndSec;
  final double loopBeats;
  final double beatPhase;
  final double phaseOffsetBeats;
  final double stemVoc;
  final double stemMel;
  final double stemBas;
  final double stemDrm;
  final double peakL;
  final double peakR;
  final String trackId;
  final String title;
  final String artist;
  final String camelotKey;
  final String subRootNote;

  bool get killLow => (eqKillBits & 1) != 0;
  bool get killMid => (eqKillBits & 2) != 0;
  bool get killHigh => (eqKillBits & 4) != 0;
  double get effectiveBpm => bpm * rate;
}

class EngineSnapshotView {
  const EngineSnapshotView({
    this.connected = false,
    this.audioReady = false,
    this.audioHeadless = false,
    this.scanRunning = false,
    this.renderRunning = false,
    this.timelineLoaded = false,
    this.timelinePlaying = false,
    this.auditionPlaying = false,
    this.cfMode = 0,
    this.masterDeck = -1,
    this.fxMode = 0,
    this.masterBpm = 124,
    this.masterGainDb = 0,
    this.masterPeakL = 0,
    this.masterPeakR = 0,
    this.crossfader = 0,
    this.fxBeats = 1,
    this.fxWet = 0.35,
    this.timelinePosSec = 0,
    this.timelineDurationSec = 0,
    this.trackCount = 0,
    this.scanDone = 0,
    this.scanTotal = 0,
    this.scanErrors = 0,
    this.renderProgressPct = 0,
    this.dbRevision = 0,
    this.audioSampleRate = 44100,
    this.dbPath = '',
    this.libraryRoot = '',
    this.scanCurrent = '',
    this.statusMessage = 'Standby',
    this.decks = const [
      DeckSnapshotView(),
      DeckSnapshotView(),
      DeckSnapshotView(),
      DeckSnapshotView(),
    ],
  });

  final bool connected;
  final bool audioReady;
  final bool audioHeadless;
  final bool scanRunning;
  final bool renderRunning;
  final bool timelineLoaded;
  final bool timelinePlaying;
  final bool auditionPlaying;
  final int cfMode;
  final int masterDeck;
  final int fxMode;
  final double masterBpm;
  final double masterGainDb;
  final double masterPeakL;
  final double masterPeakR;
  final double crossfader;
  final double fxBeats;
  final double fxWet;
  final double timelinePosSec;
  final double timelineDurationSec;
  final int trackCount;
  final int scanDone;
  final int scanTotal;
  final int scanErrors;
  final double renderProgressPct;
  final int dbRevision;
  final int audioSampleRate;
  final String dbPath;
  final String libraryRoot;
  final String scanCurrent;
  final String statusMessage;
  final List<DeckSnapshotView> decks;
}
