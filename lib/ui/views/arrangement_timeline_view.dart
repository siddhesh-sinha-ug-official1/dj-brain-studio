import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/mix_project.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';

/// FL Studio-style 4-lane Arrangement Timeline with drag-to-move/trim clips,
/// Automation Clip Lanes with curve tension handles, live playback, and WAV export.
class ArrangementTimelineView extends StatefulWidget {
  const ArrangementTimelineView({
    super.key,
    required this.engine,
    required this.snapshot,
    required this.tracks,
    required this.project,
    required this.onProjectChanged,
  });

  final StudioEngineService engine;
  final EngineSnapshotView snapshot;
  final List<TrackRecord> tracks;
  final MixProjectModel? project;
  final ValueChanged<MixProjectModel> onProjectChanged;

  @override
  State<ArrangementTimelineView> createState() => _ArrangementTimelineViewState();
}

class _ArrangementTimelineViewState extends State<ArrangementTimelineView> {
  double _pxPerSec = 10.0;
  String? _selectedClipId;
  String _autoParam = 'gain_db';
  int? _draggingPointIdx;
  bool _showAutomation = true;

  static const _autoParams = [
    ('gain_db', 'Gain (dB)', -24.0, 6.0, 0.0),
    ('eq_low_db', 'Low EQ (dB)', -24.0, 6.0, 0.0),
    ('hpf_hz', 'HPF (Hz)', 20.0, 4000.0, 20.0),
    ('echo_wet', 'Echo Wet', 0.0, 1.0, 0.0),
  ];

  (String, String, double, double, double) get _curParamMeta =>
      _autoParams.firstWhere((e) => e.$1 == _autoParam, orElse: () => _autoParams.first);

  MixClip? _selectedClip(MixProjectModel proj) {
    if (_selectedClipId == null) {
      return proj.clips.isNotEmpty ? proj.clips.first : null;
    }
    for (final c in proj.clips) {
      if (c.clipId == _selectedClipId) return c;
    }
    return proj.clips.isNotEmpty ? proj.clips.first : null;
  }

  void _updateClip(MixProjectModel proj, MixClip updated) {
    final nextClips = proj.clips.map((c) => c.clipId == updated.clipId ? updated : c).toList();
    widget.onProjectChanged(proj.copyWith(clips: nextClips));
  }

  void _loadTimelineToEngine(MixProjectModel proj) {
    widget.engine.invoke({'cmd': 'timeline_load', 'project': proj.toJson()});
  }

  void _saveProjectFile(MixProjectModel proj) {
    final picked = widget.engine.invoke({
      'cmd': 'pick_save_file',
      'title': 'Save DJ Brain Arrangement',
      'default_name': '${proj.projectId}.djmix.json',
    });
    final path = picked['path'] as String?;
    if (path == null || path.isEmpty) return;
    widget.engine.invoke({'cmd': 'save_project_file', 'path': path, 'project': proj.toJson()});
  }

  void _openProjectFile() {
    final picked = widget.engine.invoke({
      'cmd': 'pick_open_file',
      'title': 'Open DJ Brain Arrangement (.djmix.json)',
    });
    final path = picked['path'] as String?;
    if (path == null || path.isEmpty) return;
    final res = widget.engine.invoke({'cmd': 'open_project_file', 'path': path});
    if (res['ok'] == true && res['project'] is Map<String, dynamic>) {
      final loaded = MixProjectModel.fromJson(res['project'] as Map<String, dynamic>);
      widget.onProjectChanged(loaded);
      _loadTimelineToEngine(loaded);
    }
  }

  void _renderMasterWav(MixProjectModel proj) {
    final picked = widget.engine.invoke({
      'cmd': 'pick_save_file',
      'title': 'Render Master Mix WAV',
      'default_name': 'master_mix.wav',
    });
    final path = picked['path'] as String?;
    if (path == null || path.isEmpty) return;
    widget.engine.invoke({'cmd': 'render_mix', 'project': proj.toJson(), 'out_path': path});
  }

  void _auditionDoubleDrop(MixProjectModel proj) {
    if (proj.clips.length < 2) return;
    if (widget.snapshot.auditionPlaying) {
      widget.engine.invoke({'cmd': 'stop_audition_preview'});
      return;
    }
    final a = proj.clips[0];
    final b = proj.clips[1];
    widget.engine.invoke({
      'cmd': 'play_audition_preview',
      'track_a': a.trackId,
      'track_b': b.trackId,
      'start_a': a.sourceInSec,
      'start_b': b.sourceInSec,
      'bars': 8,
    });
  }

  void _createQuickDemo() {
    if (widget.tracks.isEmpty) return;
    final chosen = widget.tracks.take(4).toList();
    final refs = <MixTrackRef>[];
    final clips = <MixClip>[];
    var tCursor = 0.0;
    for (var i = 0; i < chosen.length; i++) {
      final t = chosen[i];
      refs.add(MixTrackRef(
        trackId: t.trackId,
        libraryRelativePath: t.relPath,
        durationSec: t.durationSec,
        title: t.title,
        artist: t.artist,
        bpm: t.bpm,
        camelotKey: t.camelotKey,
        hotCues: t.hotCues,
      ));
      final dur = t.durationSec.clamp(16.0, 96.0);
      clips.add(MixClip(
        clipId: 'clip-${i + 1}',
        trackId: t.trackId,
        deck: i % 4,
        timelineStartSec: tCursor,
        sourceInSec: 0,
        sourceOutSec: dur,
        automation: [
          const AutoPoint(clipTSec: 0, param: 'gain_db', value: -6.0, tension: 0.35),
          AutoPoint(clipTSec: math.min(12.0, dur * 0.25), param: 'gain_db', value: 0.0, tension: 0.0),
          AutoPoint(clipTSec: math.max(12.0, dur - 12.0), param: 'gain_db', value: 0.0, tension: -0.35),
          AutoPoint(clipTSec: dur, param: 'gain_db', value: -12.0, tension: 0.0),
        ],
      ));
      tCursor += math.max(8.0, dur - 16.0);
    }
    final proj = MixProjectModel(
      schemaVersion: 1,
      projectId: 'studio-arrangement-1',
      title: 'Live Studio Arrangement',
      sampleRate: 44100,
      bpmNominal: chosen.first.bpm.clamp(60, 180),
      tracks: refs,
      clips: clips,
      rawJson: {
        'schema_version': 1,
        'project_id': 'studio-arrangement-1',
        'title': 'Live Studio Arrangement',
        'sample_rate': 44100,
        'bpm_nominal': chosen.first.bpm.clamp(60, 180),
        'master': {'gain_db': 0.0, 'limiter_ceiling_dbtp': -1.0},
        'tracks': refs
            .map((r) => {
                  'track_id': r.trackId,
                  'library_relative_path': r.libraryRelativePath,
                  'title': r.title,
                  'artist': r.artist,
                  'bpm': r.bpm,
                  'camelot_key': r.camelotKey,
                  'duration_sec': r.durationSec,
                  'hot_cues': r.hotCues,
                })
            .toList(),
        'clips': clips.map((c) => c.toJson()).toList(),
      },
    );
    widget.onProjectChanged(proj);
    _loadTimelineToEngine(proj);
  }

  @override
  Widget build(BuildContext context) {
    final proj = widget.project;
    if (proj == null || proj.clips.isEmpty) {
      return Center(
        child: Container(
          constraints: const BoxConstraints(maxWidth: 520),
          padding: const EdgeInsets.all(24),
          decoration: BoxDecoration(
            color: StudioColors.card,
            borderRadius: BorderRadius.circular(12),
            border: Border.all(color: StudioColors.border),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.view_timeline_rounded, size: 46, color: StudioColors.cyan),
              const SizedBox(height: 12),
              const Text(
                'FL Studio-Style Arrangement Timeline',
                style: TextStyle(color: StudioColors.textPrimary, fontSize: 16, fontWeight: FontWeight.w800),
              ),
              const SizedBox(height: 8),
              const Text(
                'Generate a set in the Architect tab and click "Open in Timeline", open a saved .djmix.json file, or build a 4-lane demo arrangement straight from your library.',
                textAlign: TextAlign.center,
                style: TextStyle(color: StudioColors.textSecondary, fontSize: 12),
              ),
              const SizedBox(height: 16),
              Wrap(
                spacing: 10,
                runSpacing: 8,
                alignment: WrapAlignment.center,
                children: [
                  FilledButton.icon(
                    onPressed: widget.tracks.isEmpty ? null : _createQuickDemo,
                    icon: const Icon(Icons.add_box_rounded, size: 16),
                    label: const Text('Build Demo Arrangement'),
                  ),
                  OutlinedButton.icon(
                    onPressed: _openProjectFile,
                    icon: const Icon(Icons.folder_open_rounded, size: 16),
                    label: const Text('Open .djmix.json'),
                  ),
                ],
              ),
            ],
          ),
        ),
      );
    }

    final trackMeta = {for (final t in proj.tracks) t.trackId: t};
    var totalDur = widget.snapshot.timelineDurationSec.toDouble();
    for (final c in proj.clips) {
      final end = c.timelineStartSec + (c.sourceOutSec - c.sourceInSec);
      if (end > totalDur) totalDur = end;
    }
    totalDur = math.max(totalDur + 16.0, 60.0);
    final canvasW = math.max(960.0, totalDur * _pxPerSec);
    final selClip = _selectedClip(proj);

    return Column(
      children: [
        // Arrangement Transport & File Toolbar
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
          decoration: const BoxDecoration(
            color: StudioColors.chassis,
            border: Border(bottom: BorderSide(color: StudioColors.border)),
          ),
          child: Wrap(
            spacing: 8,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              FilledButton.icon(
                style: FilledButton.styleFrom(
                  backgroundColor: widget.snapshot.timelinePlaying ? StudioColors.coral : StudioColors.emerald,
                  foregroundColor: Colors.black,
                ),
                onPressed: () {
                  if (!widget.snapshot.timelineLoaded) {
                    _loadTimelineToEngine(proj);
                  }
                  widget.engine.invoke({
                    'cmd': 'timeline_play',
                    'playing': !widget.snapshot.timelinePlaying,
                  });
                },
                icon: Icon(widget.snapshot.timelinePlaying ? Icons.pause_rounded : Icons.play_arrow_rounded, size: 18),
                label: Text(widget.snapshot.timelinePlaying ? 'Pause' : 'Play Live'),
              ),
              OutlinedButton.icon(
                onPressed: () => _loadTimelineToEngine(proj),
                icon: const Icon(Icons.sync_rounded, size: 15),
                label: const Text('Sync Engine'),
              ),
              OutlinedButton.icon(
                onPressed: () => _auditionDoubleDrop(proj),
                icon: Icon(widget.snapshot.auditionPlaying ? Icons.stop_rounded : Icons.hearing_rounded, size: 15),
                label: Text(widget.snapshot.auditionPlaying ? 'Stop Audition' : 'Audition Drop'),
              ),
              const SizedBox(width: 4),
              Text(
                '${widget.snapshot.timelinePosSec.toStringAsFixed(1)}s / ${totalDur.toStringAsFixed(0)}s',
                style: kMonoStat.copyWith(color: StudioColors.amber),
              ),
              const SizedBox(width: 4),
              Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Text('ZOOM', style: TextStyle(color: StudioColors.textMuted, fontSize: 10, fontWeight: FontWeight.w700)),
                  SizedBox(
                    width: 90,
                    child: Slider(
                      value: _pxPerSec.clamp(4, 32),
                      min: 4,
                      max: 32,
                      onChanged: (v) => setState(() => _pxPerSec = v),
                    ),
                  ),
                ],
              ),
              FilterChip(
                label: const Text('Automation'),
                selected: _showAutomation,
                onSelected: (v) => setState(() => _showAutomation = v),
              ),
              OutlinedButton.icon(
                onPressed: _openProjectFile,
                icon: const Icon(Icons.folder_open_rounded, size: 15),
                label: const Text('Open'),
              ),
              OutlinedButton.icon(
                onPressed: () => _saveProjectFile(proj),
                icon: const Icon(Icons.save_rounded, size: 15),
                label: const Text('Save'),
              ),
              FilledButton.tonalIcon(
                onPressed: widget.snapshot.renderRunning ? null : () => _renderMasterWav(proj),
                icon: const Icon(Icons.album_rounded, size: 15),
                label: Text(
                  widget.snapshot.renderRunning
                      ? 'Rendering ${widget.snapshot.renderProgressPct.toStringAsFixed(0)}%'
                      : 'Render WAV',
                ),
              ),
            ],
          ),
        ),

        // 4-Lane Arrangement Canvas
        Expanded(
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: SizedBox(
              width: canvasW + 76,
              child: Column(
                children: [
                  // Time / Bar Ruler
                  GestureDetector(
                    onTapDown: (d) {
                      final sec = ((d.localPosition.dx - 76) / _pxPerSec).clamp(0.0, totalDur);
                      widget.engine.invoke({'cmd': 'timeline_seek', 'sec': sec});
                    },
                    child: Container(
                      height: 28,
                      color: StudioColors.chassis,
                      child: CustomPaint(
                        size: Size(canvasW + 76, 28),
                        painter: _RulerPainter(
                          totalDur: totalDur,
                          pxPerSec: _pxPerSec,
                          bpm: proj.bpmNominal,
                          playheadSec: widget.snapshot.timelinePosSec,
                        ),
                      ),
                    ),
                  ),
                  const Divider(height: 1, color: StudioColors.border),
                  // 4 Deck Track Lanes
                  Expanded(
                    child: Stack(
                      children: [
                        Column(
                          children: List.generate(4, (lane) {
                            final acc = StudioColors.deckAccents[lane];
                            final laneClips = proj.clips.where((c) => c.deck == lane).toList();
                            return Expanded(
                              child: Container(
                                decoration: BoxDecoration(
                                  color: lane.isEven ? StudioColors.bg : const Color(0xFF0E121B),
                                  border: const Border(bottom: BorderSide(color: StudioColors.border)),
                                ),
                                child: Row(
                                  children: [
                                    Container(
                                      width: 76,
                                      alignment: Alignment.center,
                                      decoration: BoxDecoration(
                                        color: StudioColors.chassis,
                                        border: Border(
                                          right: BorderSide(color: acc.withValues(alpha: 0.6), width: 2),
                                        ),
                                      ),
                                      child: Text(
                                        'DECK ${lane + 1}',
                                        style: TextStyle(color: acc, fontSize: 10.5, fontWeight: FontWeight.w800),
                                      ),
                                    ),
                                    Expanded(
                                      child: Stack(
                                        children: laneClips.map((clip) {
                                          final ref = trackMeta[clip.trackId];
                                          final dur = math.max(1.0, clip.sourceOutSec - clip.sourceInSec);
                                          final left = clip.timelineStartSec * _pxPerSec;
                                          final w = math.max(36.0, dur * _pxPerSec);
                                          final selected = selClip?.clipId == clip.clipId;
                                          return Positioned(
                                            left: left,
                                            top: 6,
                                            bottom: 6,
                                            width: w,
                                            child: GestureDetector(
                                              onTap: () => setState(() => _selectedClipId = clip.clipId),
                                              onHorizontalDragUpdate: (d) {
                                                final nextStart = (clip.timelineStartSec + d.delta.dx / _pxPerSec)
                                                    .clamp(0.0, 3600.0);
                                                _updateClip(proj, clip.copyWith(timelineStartSec: nextStart));
                                              },
                                              child: Container(
                                                decoration: BoxDecoration(
                                                  color: acc.withValues(alpha: selected ? 0.28 : 0.16),
                                                  borderRadius: BorderRadius.circular(6),
                                                  border: Border.all(
                                                    color: selected ? Colors.white : acc.withValues(alpha: 0.8),
                                                    width: selected ? 1.8 : 1.0,
                                                  ),
                                                ),
                                                child: Stack(
                                                  children: [
                                                    Padding(
                                                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                                                      child: Column(
                                                        crossAxisAlignment: CrossAxisAlignment.start,
                                                        mainAxisAlignment: MainAxisAlignment.center,
                                                        children: [
                                                          Text(
                                                            ref?.title ?? clip.trackId,
                                                            maxLines: 1,
                                                            overflow: TextOverflow.ellipsis,
                                                            style: const TextStyle(
                                                              color: StudioColors.textPrimary,
                                                              fontSize: 11,
                                                              fontWeight: FontWeight.w700,
                                                            ),
                                                          ),
                                                          Text(
                                                            '${ref?.bpm?.toStringAsFixed(1) ?? "?"} BPM · ${ref?.camelotKey ?? "?"} · ${dur.toStringAsFixed(0)}s',
                                                            maxLines: 1,
                                                            overflow: TextOverflow.ellipsis,
                                                            style: const TextStyle(color: StudioColors.textSecondary, fontSize: 9.5),
                                                          ),
                                                        ],
                                                      ),
                                                    ),
                                                    // Right trim handle
                                                    Positioned(
                                                      right: 0,
                                                      top: 0,
                                                      bottom: 0,
                                                      width: 10,
                                                      child: GestureDetector(
                                                        behavior: HitTestBehavior.opaque,
                                                        onHorizontalDragUpdate: (d) {
                                                          final maxDur = ref?.durationSec ?? 600.0;
                                                          final nextOut = (clip.sourceOutSec + d.delta.dx / _pxPerSec)
                                                              .clamp(clip.sourceInSec + 2.0, maxDur);
                                                          _updateClip(proj, clip.copyWith(sourceOutSec: nextOut));
                                                        },
                                                        child: Container(
                                                          decoration: BoxDecoration(
                                                            color: acc.withValues(alpha: 0.45),
                                                            borderRadius: const BorderRadius.horizontal(right: Radius.circular(5)),
                                                          ),
                                                        ),
                                                      ),
                                                    ),
                                                  ],
                                                ),
                                              ),
                                            ),
                                          );
                                        }).toList(),
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            );
                          }),
                        ),
                        // Live playhead cursor across all 4 lanes
                        Positioned(
                          left: 76 + widget.snapshot.timelinePosSec * _pxPerSec,
                          top: 0,
                          bottom: 0,
                          child: IgnorePointer(
                            child: Container(width: 2, color: StudioColors.amber),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),

        // Expandable FL Studio Automation Clip Lane for Selected Clip
        if (_showAutomation && selClip != null) _buildAutomationPanel(proj, selClip),
      ],
    );
  }

  Widget _buildAutomationPanel(MixProjectModel proj, MixClip clip) {
    final (_, label, minV, maxV, defV) = _curParamMeta;
    final clipDur = math.max(1.0, clip.sourceOutSec - clip.sourceInSec);
    final pts = clip.automation.where((p) => p.param == _autoParam).toList()
      ..sort((a, b) => a.clipTSec.compareTo(b.clipTSec));

    void commitPoints(List<AutoPoint> nextLane) {
      final others = clip.automation.where((p) => p.param != _autoParam).toList();
      _updateClip(proj, clip.copyWith(automation: [...others, ...nextLane]));
    }

    return Container(
      height: 148,
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      decoration: const BoxDecoration(
        color: StudioColors.chassis,
        border: Border(top: BorderSide(color: StudioColors.border)),
      ),
      child: Column(
        children: [
          Row(
            children: [
              const Icon(Icons.show_chart_rounded, color: StudioColors.violet, size: 16),
              const SizedBox(width: 6),
              Text(
                'AUTOMATION CLIP — ${clip.clipId.toUpperCase()}',
                style: const TextStyle(color: StudioColors.textPrimary, fontSize: 10.5, fontWeight: FontWeight.w800),
              ),
              const SizedBox(width: 12),
              DropdownButton<String>(
                value: _autoParam,
                isDense: true,
                dropdownColor: StudioColors.card,
                style: const TextStyle(color: StudioColors.cyan, fontSize: 11.5, fontWeight: FontWeight.w700),
                items: _autoParams
                    .map((p) => DropdownMenuItem(value: p.$1, child: Text(p.$2)))
                    .toList(),
                onChanged: (v) {
                  if (v != null) setState(() => _autoParam = v);
                },
              ),
              const SizedBox(width: 12),
              const Text(
                'Click lane to add node · Drag nodes · Double-click curve tension slider below',
                style: TextStyle(color: StudioColors.textMuted, fontSize: 10.5),
              ),
              const Spacer(),
              TextButton(
                onPressed: () {
                  commitPoints([
                    AutoPoint(clipTSec: 0, param: _autoParam, value: defV, tension: 0),
                    AutoPoint(clipTSec: clipDur, param: _autoParam, value: defV, tension: 0),
                  ]);
                },
                child: const Text('Reset Lane', style: TextStyle(fontSize: 11)),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Expanded(
            child: LayoutBuilder(
              builder: (_, box) {
                final w = math.max(100.0, box.maxWidth);
                final h = math.max(60.0, box.maxHeight);
                return GestureDetector(
                  onTapDown: (d) {
                    final t = ((d.localPosition.dx / w) * clipDur).clamp(0.0, clipDur);
                    final valNorm = (1.0 - d.localPosition.dy / h).clamp(0.0, 1.0);
                    final v = minV + valNorm * (maxV - minV);
                    final next = [...pts, AutoPoint(clipTSec: t, param: _autoParam, value: v, tension: 0.0)]
                      ..sort((a, b) => a.clipTSec.compareTo(b.clipTSec));
                    commitPoints(next);
                  },
                  onPanStart: (d) {
                    int? nearest;
                    double bestD = 18.0;
                    for (var i = 0; i < pts.length; i++) {
                      final px = (pts[i].clipTSec / clipDur) * w;
                      final py = (1.0 - (pts[i].value - minV) / (maxV - minV)) * h;
                      final dist = (Offset(px, py) - d.localPosition).distance;
                      if (dist < bestD) {
                        bestD = dist;
                        nearest = i;
                      }
                    }
                    _draggingPointIdx = nearest;
                  },
                  onPanUpdate: (d) {
                    final idx = _draggingPointIdx;
                    if (idx == null || idx >= pts.length) return;
                    final t = ((d.localPosition.dx / w) * clipDur).clamp(0.0, clipDur);
                    final v = minV + (1.0 - d.localPosition.dy / h).clamp(0.0, 1.0) * (maxV - minV);
                    final next = [...pts];
                    next[idx] = AutoPoint(clipTSec: t, param: _autoParam, value: v, tension: pts[idx].tension);
                    commitPoints(next);
                  },
                  onPanEnd: (_) => _draggingPointIdx = null,
                  child: Container(
                    decoration: BoxDecoration(
                      color: StudioColors.bg,
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(color: StudioColors.border),
                    ),
                    child: CustomPaint(
                      size: Size(w, h),
                      painter: _AutomationPainter(
                        points: pts,
                        clipDur: clipDur,
                        minV: minV,
                        maxV: maxV,
                        label: label,
                      ),
                    ),
                  ),
                );
              },
            ),
          ),
          if (pts.length >= 2)
            SizedBox(
              height: 22,
              child: Row(
                children: [
                  const Text('Curve Tension', style: TextStyle(color: StudioColors.textMuted, fontSize: 10)),
                  SizedBox(
                    width: 160,
                    child: Slider(
                      value: pts.first.tension.clamp(-1.0, 1.0),
                      min: -1.0,
                      max: 1.0,
                      onChanged: (v) {
                        final next = [...pts];
                        next[0] = AutoPoint(
                          clipTSec: pts[0].clipTSec,
                          param: pts[0].param,
                          value: pts[0].value,
                          tension: v,
                        );
                        commitPoints(next);
                      },
                    ),
                  ),
                  Text(
                    pts.first.tension.toStringAsFixed(2),
                    style: kMonoStat.copyWith(fontSize: 10, color: StudioColors.violet),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _RulerPainter extends CustomPainter {
  const _RulerPainter({
    required this.totalDur,
    required this.pxPerSec,
    required this.bpm,
    required this.playheadSec,
  });

  final double totalDur;
  final double pxPerSec;
  final double bpm;
  final double playheadSec;

  @override
  void paint(Canvas canvas, Size size) {
    final barSec = 240.0 / bpm.clamp(40.0, 240.0);
    final bars = (totalDur / barSec).ceil();
    final tp = TextPainter(textDirection: TextDirection.ltr);
    for (var b = 0; b <= bars; b++) {
      final sec = b * barSec;
      final x = 76 + sec * pxPerSec;
      if (x > size.width) break;
      final major = b % 4 == 0;
      canvas.drawLine(
        Offset(x, major ? 6 : 16),
        Offset(x, size.height),
        Paint()..color = major ? StudioColors.textMuted : StudioColors.border,
      );
      if (major) {
        tp.text = TextSpan(
          text: '${b + 1}',
          style: const TextStyle(color: StudioColors.textSecondary, fontSize: 9.5, fontWeight: FontWeight.w700),
        );
        tp.layout();
        tp.paint(canvas, Offset(x + 3, 2));
      }
    }
    final px = 76 + playheadSec * pxPerSec;
    canvas.drawPath(
      Path()
        ..moveTo(px - 5, 0)
        ..lineTo(px + 5, 0)
        ..lineTo(px, 8)
        ..close(),
      Paint()..color = StudioColors.amber,
    );
  }

  @override
  bool shouldRepaint(covariant _RulerPainter old) =>
      old.playheadSec != playheadSec || old.pxPerSec != pxPerSec || old.totalDur != totalDur;
}

class _AutomationPainter extends CustomPainter {
  const _AutomationPainter({
    required this.points,
    required this.clipDur,
    required this.minV,
    required this.maxV,
    required this.label,
  });

  final List<AutoPoint> points;
  final double clipDur;
  final double minV;
  final double maxV;
  final String label;

  @override
  void paint(Canvas canvas, Size size) {
    final range = (maxV - minV).clamp(1e-6, 1e9);
    // Horizontal midline
    canvas.drawLine(
      Offset(0, size.height * 0.5),
      Offset(size.width, size.height * 0.5),
      Paint()..color = Colors.white.withValues(alpha: 0.06),
    );
    if (points.isEmpty) {
      final tp = TextPainter(
        text: TextSpan(
          text: 'Click anywhere to add $label automation points',
          style: const TextStyle(color: StudioColors.textMuted, fontSize: 11),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(12, size.height * 0.5 - 7));
      return;
    }

    final path = Path();
    for (var i = 0; i < points.length; i++) {
      final a = points[i];
      final ax = (a.clipTSec / clipDur).clamp(0.0, 1.0) * size.width;
      final ay = (1.0 - (a.value - minV) / range).clamp(0.0, 1.0) * size.height;
      if (i == 0) path.moveTo(ax, ay);
      if (i + 1 < points.length) {
        final b = points[i + 1];
        final bx = (b.clipTSec / clipDur).clamp(0.0, 1.0) * size.width;
        final by = (1.0 - (b.value - minV) / range).clamp(0.0, 1.0) * size.height;
        final tension = a.tension.clamp(-1.0, 1.0);
        final k = tension.abs() < 1e-4 ? 1.0 : math.pow(2.0, tension * 3.0).toDouble();
        for (var s = 1; s <= 18; s++) {
          final u = s / 18.0;
          final cu = math.pow(u, k).toDouble();
          path.lineTo(ax + u * (bx - ax), ay + cu * (by - ay));
        }
      }
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = StudioColors.violet
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.0,
    );
    for (final p in points) {
      final x = (p.clipTSec / clipDur).clamp(0.0, 1.0) * size.width;
      final y = (1.0 - (p.value - minV) / range).clamp(0.0, 1.0) * size.height;
      canvas.drawCircle(Offset(x, y), 5.0, Paint()..color = StudioColors.amber);
      canvas.drawCircle(
        Offset(x, y),
        5.0,
        Paint()..color = Colors.black..style = PaintingStyle.stroke..strokeWidth = 1.2,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _AutomationPainter old) => true;
}
