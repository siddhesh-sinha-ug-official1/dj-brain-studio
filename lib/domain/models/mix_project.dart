/// Pure Dart MixProject v1 models and cross-language `flattenClips` parity engine.
class RatePoint {
  const RatePoint({required this.clipTSec, required this.rate});
  final double clipTSec;
  final double rate;

  factory RatePoint.fromJson(Map<String, dynamic> j) => RatePoint(
    clipTSec: (j['clip_t_sec'] as num).toDouble(),
    rate: (j['rate'] as num).toDouble(),
  );

  Map<String, dynamic> toJson() => {'clip_t_sec': clipTSec, 'rate': rate};
}

class AutoPoint {
  const AutoPoint({
    required this.clipTSec,
    required this.param,
    required this.value,
    this.tension = 0.0,
  });

  final double clipTSec;
  final String param;
  final double value;
  final double tension;

  factory AutoPoint.fromJson(Map<String, dynamic> j) => AutoPoint(
    clipTSec: (j['clip_t_sec'] as num).toDouble(),
    param: j['param'] as String,
    value: (j['value'] as num).toDouble(),
    tension: (j['tension'] as num? ?? 0.0).toDouble(),
  );

  Map<String, dynamic> toJson() => {
    'clip_t_sec': clipTSec,
    'param': param,
    'value': value,
    'tension': tension,
  };
}

class CueJump {
  const CueJump({
    required this.triggerSourceSec,
    required this.targetSlot,
    required this.maxFires,
    required this.xfadeMs,
  });

  final double triggerSourceSec;
  final String targetSlot;
  final int maxFires;
  final double xfadeMs;

  factory CueJump.fromJson(Map<String, dynamic> j) => CueJump(
    triggerSourceSec: (j['trigger_source_sec'] as num).toDouble(),
    targetSlot: j['target_slot'] as String,
    maxFires: (j['max_fires'] as num).toInt(),
    xfadeMs: (j['xfade_ms'] as num).toDouble(),
  );
}

class MixTrackRef {
  const MixTrackRef({
    required this.trackId,
    required this.libraryRelativePath,
    required this.durationSec,
    this.title,
    this.artist,
    this.bpm,
    this.camelotKey,
    this.hotCues = const {},
  });

  final String trackId;
  final String libraryRelativePath;
  final double durationSec;
  final String? title;
  final String? artist;
  final double? bpm;
  final String? camelotKey;
  final Map<String, double> hotCues;

  factory MixTrackRef.fromJson(Map<String, dynamic> j) {
    final cuesRaw = j['hot_cues'] as Map<String, dynamic>? ?? const {};
    return MixTrackRef(
      trackId: j['track_id'] as String,
      libraryRelativePath: j['library_relative_path'] as String,
      durationSec: (j['duration_sec'] as num).toDouble(),
      title: j['title'] as String?,
      artist: j['artist'] as String?,
      bpm: (j['bpm'] as num?)?.toDouble(),
      camelotKey: j['camelot_key'] as String?,
      hotCues: cuesRaw.map((k, v) => MapEntry(k, (v as num).toDouble())),
    );
  }
}

class MixClip {
  const MixClip({
    required this.clipId,
    required this.trackId,
    required this.deck,
    required this.timelineStartSec,
    required this.sourceInSec,
    required this.sourceOutSec,
    this.keyLock = true,
    this.keyShiftSemitones = 0.0,
    this.rateCurve = const [],
    this.automation = const [],
    this.cueJumps = const [],
  });

  final String clipId;
  final String trackId;
  final int deck;
  final double timelineStartSec;
  final double sourceInSec;
  final double sourceOutSec;
  final bool keyLock;
  final double keyShiftSemitones;
  final List<RatePoint> rateCurve;
  final List<AutoPoint> automation;
  final List<CueJump> cueJumps;

  factory MixClip.fromJson(Map<String, dynamic> j) {
    final rc = (j['rate_curve'] as List<dynamic>? ?? const [])
        .map((e) => RatePoint.fromJson(e as Map<String, dynamic>))
        .toList();
    final auto = (j['automation'] as List<dynamic>? ?? const [])
        .map((e) => AutoPoint.fromJson(e as Map<String, dynamic>))
        .toList();
    final cj = (j['cue_jumps'] as List<dynamic>? ?? const [])
        .map((e) => CueJump.fromJson(e as Map<String, dynamic>))
        .toList();
    return MixClip(
      clipId: j['clip_id'] as String,
      trackId: j['track_id'] as String,
      deck: (j['deck'] as num).toInt(),
      timelineStartSec: (j['timeline_start_sec'] as num).toDouble(),
      sourceInSec: (j['source_in_sec'] as num).toDouble(),
      sourceOutSec: (j['source_out_sec'] as num).toDouble(),
      keyLock: (j['key_lock'] as bool?) ?? true,
      keyShiftSemitones: (j['key_shift_semitones'] as num? ?? 0.0).toDouble(),
      rateCurve: rc,
      automation: auto,
      cueJumps: cj,
    );
  }

  Map<String, dynamic> toJson() => {
    'clip_id': clipId,
    'track_id': trackId,
    'deck': deck,
    'timeline_start_sec': timelineStartSec,
    'source_in_sec': sourceInSec,
    'source_out_sec': sourceOutSec,
    'key_lock': keyLock,
    'key_shift_semitones': keyShiftSemitones,
    if (rateCurve.isNotEmpty) 'rate_curve': rateCurve.map((e) => e.toJson()).toList(),
    if (automation.isNotEmpty) 'automation': automation.map((e) => e.toJson()).toList(),
    if (cueJumps.isNotEmpty)
      'cue_jumps': cueJumps
          .map(
            (e) => {
              'trigger_source_sec': e.triggerSourceSec,
              'target_slot': e.targetSlot,
              'max_fires': e.maxFires,
              'xfade_ms': e.xfadeMs,
            },
          )
          .toList(),
  };

  MixClip copyWith({
    int? deck,
    double? timelineStartSec,
    double? sourceInSec,
    double? sourceOutSec,
    List<AutoPoint>? automation,
  }) => MixClip(
    clipId: clipId,
    trackId: trackId,
    deck: deck ?? this.deck,
    timelineStartSec: timelineStartSec ?? this.timelineStartSec,
    sourceInSec: sourceInSec ?? this.sourceInSec,
    sourceOutSec: sourceOutSec ?? this.sourceOutSec,
    keyLock: keyLock,
    keyShiftSemitones: keyShiftSemitones,
    rateCurve: rateCurve,
    automation: automation ?? this.automation,
    cueJumps: cueJumps,
  );
}

class MixProjectModel {
  const MixProjectModel({
    required this.schemaVersion,
    required this.projectId,
    required this.title,
    required this.sampleRate,
    required this.bpmNominal,
    required this.tracks,
    required this.clips,
    required this.rawJson,
  });

  final int schemaVersion;
  final String projectId;
  final String title;
  final int sampleRate;
  final double bpmNominal;
  final List<MixTrackRef> tracks;
  final List<MixClip> clips;
  final Map<String, dynamic> rawJson;

  factory MixProjectModel.fromJson(Map<String, dynamic> j) => MixProjectModel(
    schemaVersion: (j['schema_version'] as num).toInt(),
    projectId: j['project_id'] as String,
    title: j['title'] as String,
    sampleRate: (j['sample_rate'] as num).toInt(),
    bpmNominal: (j['bpm_nominal'] as num).toDouble(),
    tracks: (j['tracks'] as List<dynamic>? ?? const [])
        .map((e) => MixTrackRef.fromJson(e as Map<String, dynamic>))
        .toList(),
    clips: (j['clips'] as List<dynamic>? ?? const [])
        .map((e) => MixClip.fromJson(e as Map<String, dynamic>))
        .toList(),
    rawJson: j,
  );

  Map<String, dynamic> toJson() {
    final base = Map<String, dynamic>.from(rawJson);
    base['schema_version'] = schemaVersion;
    base['project_id'] = projectId;
    base['title'] = title;
    base['sample_rate'] = sampleRate;
    base['bpm_nominal'] = bpmNominal;
    base['clips'] = clips.map((c) => c.toJson()).toList();
    return base;
  }

  MixProjectModel copyWith({List<MixClip>? clips, String? title, double? bpmNominal}) =>
      MixProjectModel(
        schemaVersion: schemaVersion,
        projectId: projectId,
        title: title ?? this.title,
        sampleRate: sampleRate,
        bpmNominal: bpmNominal ?? this.bpmNominal,
        tracks: tracks,
        clips: clips ?? this.clips,
        rawJson: rawJson,
      );
}

class FlattenedSegment {
  const FlattenedSegment({
    required this.clipId,
    required this.trackId,
    required this.deck,
    required this.timelineStartSec,
    required this.timelineEndSec,
    required this.sourceInSec,
    required this.sourceOutSec,
    required this.xfadeInMs,
  });

  final String clipId;
  final String trackId;
  final int deck;
  final double timelineStartSec;
  final double timelineEndSec;
  final double sourceInSec;
  final double sourceOutSec;
  final double xfadeInMs;
}

double evalRate(List<RatePoint> curve, double clipTSec) {
  if (curve.isEmpty) return 1.0;
  if (clipTSec <= curve.first.clipTSec) return curve.first.rate.clamp(0.25, 4.0);
  for (var i = 0; i < curve.length - 1; i++) {
    final a = curve[i];
    final b = curve[i + 1];
    if (clipTSec <= b.clipTSec) {
      final span = (b.clipTSec - a.clipTSec) <= 1e-9 ? 1e-9 : (b.clipTSec - a.clipTSec);
      final u = ((clipTSec - a.clipTSec) / span).clamp(0.0, 1.0);
      return (a.rate + u * (b.rate - a.rate)).clamp(0.25, 4.0);
    }
  }
  return curve.last.rate.clamp(0.25, 4.0);
}

double _round6(double v) => (v * 1000000.0).round() / 1000000.0;

List<FlattenedSegment> flattenClips(MixProjectModel project) {
  final trackMap = {for (final t in project.tracks) t.trackId: t};
  final out = <FlattenedSegment>[];
  const stepSec = 0.05;
  const maxWallSec = 7200.0;

  for (final clip in project.clips) {
    final hotCues = trackMap[clip.trackId]?.hotCues ?? const <String, double>{};
    final curve = [...clip.rateCurve]..sort((a, b) => a.clipTSec.compareTo(b.clipTSec));
    final fires = List<int>.filled(clip.cueJumps.length, 0);
    var clipT = 0.0;
    var segTStart = 0.0;
    var srcPos = clip.sourceInSec;
    var segSrcStart = srcPos;
    var pendingXfade = 0.0;
    var safety = 0;

    while (srcPos < clip.sourceOutSec - 1e-6 && clipT < maxWallSec && safety < 200000) {
      safety++;
      final rateNow = evalRate(curve, clipT);
      final dtRaw = (clip.sourceOutSec - srcPos) / (rateNow < 0.25 ? 0.25 : rateNow);
      final dt = (dtRaw < stepSec ? dtRaw : stepSec).clamp(1e-5, stepSec);
      final nextSrc = srcPos + evalRate(curve, clipT + dt * 0.5) * dt;

      var jumped = false;
      for (var i = 0; i < clip.cueJumps.length; i++) {
        final cj = clip.cueJumps[i];
        if (fires[i] >= cj.maxFires) continue;
        if (srcPos < cj.triggerSourceSec && nextSrc >= cj.triggerSourceSec) {
          final denom = (nextSrc - srcPos) < 1e-9 ? 1e-9 : (nextSrc - srcPos);
          final frac = ((cj.triggerSourceSec - srcPos) / denom).clamp(0.0, 1.0);
          final jumpT = clipT + dt * frac;
          out.add(FlattenedSegment(
            clipId: clip.clipId,
            trackId: clip.trackId,
            deck: clip.deck,
            timelineStartSec: _round6(clip.timelineStartSec + segTStart),
            timelineEndSec: _round6(clip.timelineStartSec + jumpT),
            sourceInSec: _round6(segSrcStart),
            sourceOutSec: _round6(cj.triggerSourceSec),
            xfadeInMs: pendingXfade,
          ));
          fires[i]++;
          final target = hotCues[cj.targetSlot] ?? clip.sourceInSec;
          srcPos = target.clamp(0.0, clip.sourceOutSec);
          clipT = jumpT;
          segTStart = clipT;
          segSrcStart = srcPos;
          pendingXfade = cj.xfadeMs;
          jumped = true;
          break;
        }
      }
      if (!jumped) {
        srcPos = nextSrc > clip.sourceOutSec ? clip.sourceOutSec : nextSrc;
        clipT += dt;
      }
    }

    if (srcPos > segSrcStart + 1e-6 || clipT > segTStart + 1e-6) {
      out.add(FlattenedSegment(
        clipId: clip.clipId,
        trackId: clip.trackId,
        deck: clip.deck,
        timelineStartSec: _round6(clip.timelineStartSec + segTStart),
        timelineEndSec: _round6(clip.timelineStartSec + clipT),
        sourceInSec: _round6(segSrcStart),
        sourceOutSec: _round6(srcPos),
        xfadeInMs: pendingXfade,
      ));
    }
  }
  out.sort((a, b) {
    final c = a.timelineStartSec.compareTo(b.timelineStartSec);
    return c != 0 ? c : a.deck.compareTo(b.deck);
  });
  return out;
}
