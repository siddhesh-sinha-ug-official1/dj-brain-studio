import 'package:flutter/material.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';
import '../widgets/studio_charts.dart';

class DecksTimelineView extends StatefulWidget {
  const DecksTimelineView({
    super.key,
    required this.engine,
    required this.snapshot,
    required this.tracks,
    required this.waveforms,
    required this.onRefreshTracks,
  });

  final StudioEngineService engine;
  final EngineSnapshotView snapshot;
  final List<TrackRecord> tracks;
  final Map<String, WaveformData> waveforms;
  final VoidCallback onRefreshTracks;

  @override
  State<DecksTimelineView> createState() => _DecksTimelineViewState();
}

class _DecksTimelineViewState extends State<DecksTimelineView> {
  AuditionResultView? _audition;
  bool _auditioning = false;
  int _audDeckA = 0;
  int _audDeckB = 1;

  TrackRecord? _findTrack(String trackId) {
    for (final t in widget.tracks) {
      if (t.trackId == trackId) return t;
    }
    return null;
  }

  String _fmtSec(double s) {
    final total = s.max(0).round();
    final m = total ~/ 60;
    final rem = total % 60;
    return '${m.toString().padLeft(2, '0')}:${rem.toString().padLeft(2, '0')}';
  }

  void _runAudition() {
    final aId = widget.snapshot.decks[_audDeckA].trackId;
    final bId = widget.snapshot.decks[_audDeckB].trackId;
    if (aId.isEmpty || bId.isEmpty) return;
    setState(() => _auditioning = true);
    final res = widget.engine.invoke({
      'cmd': 'audition_tracks',
      'track_a': aId,
      'track_b': bId,
      'start_a': widget.snapshot.decks[_audDeckA].playheadSec,
      'start_b': widget.snapshot.decks[_audDeckB].playheadSec,
      'bars': 8,
    });
    setState(() {
      _auditioning = false;
      if (res['ok'] == true && res['audition'] is Map<String, dynamic>) {
        _audition = AuditionResultView.fromJson(res['audition'] as Map<String, dynamic>);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        // 4 hardware deck strips
        Expanded(
          child: ListView.separated(
            padding: const EdgeInsets.all(14),
            itemCount: 4,
            separatorBuilder: (_, _) => const SizedBox(height: 10),
            itemBuilder: (_, idx) => _buildDeckStrip(idx),
          ),
        ),
        // Inline Double-Drop ±15 ms Audition Footer
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          decoration: const BoxDecoration(
            color: StudioColors.chassis,
            border: Border(top: BorderSide(color: StudioColors.border)),
          ),
          child: Row(
            children: [
              const Icon(Icons.layers_rounded, color: StudioColors.amber, size: 18),
              const SizedBox(width: 8),
              const Text(
                'DOUBLE-DROP AUDITOR (±15 ms)',
                style: TextStyle(
                  color: StudioColors.textPrimary,
                  fontSize: 11,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.7,
                ),
              ),
              const SizedBox(width: 14),
              _deckPicker(_audDeckA, (v) => setState(() => _audDeckA = v)),
              const Padding(
                padding: EdgeInsets.symmetric(horizontal: 6),
                child: Text('×', style: TextStyle(color: StudioColors.textMuted)),
              ),
              _deckPicker(_audDeckB, (v) => setState(() => _audDeckB = v)),
              const SizedBox(width: 12),
              FilledButton.tonalIcon(
                onPressed: _auditioning ? null : _runAudition,
                icon: const Icon(Icons.analytics_outlined, size: 16),
                label: Text(_auditioning ? 'Auditing...' : 'Audit Blend'),
              ),
              const SizedBox(width: 16),
              Expanded(
                child: _audition == null
                    ? const Text(
                        'Load tracks on two decks to sweep sub-bass phase alignment and mid-band clash.',
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(color: StudioColors.textSecondary, fontSize: 12),
                      )
                    : Wrap(
                        spacing: 14,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            '${_audition!.rating.toStringAsFixed(1)}/100  ${_audition!.verdict}',
                            style: TextStyle(
                              color: _audition!.rating >= 74
                                  ? StudioColors.emerald
                                  : (_audition!.rating >= 55 ? StudioColors.amber : StudioColors.coral),
                              fontWeight: FontWeight.w700,
                              fontSize: 12,
                            ),
                          ),
                          Text(
                            'Offset: ${_audition!.optimalOffsetMs >= 0 ? "+" : ""}${_audition!.optimalOffsetMs.toStringAsFixed(0)} ms',
                            style: kMonoStat.copyWith(color: StudioColors.cyan),
                          ),
                          Text(
                            'Sub corr: ${_audition!.subBassCorrelation.toStringAsFixed(2)}  ·  Mid clash: ${_audition!.midClashRatio.toStringAsFixed(2)}',
                            style: const TextStyle(color: StudioColors.textSecondary, fontSize: 12),
                          ),
                        ],
                      ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _deckPicker(int current, ValueChanged<int> onChanged) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: BoxDecoration(
        color: StudioColors.bg,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: StudioColors.border),
      ),
      child: DropdownButtonHideUnderline(
        child: DropdownButton<int>(
          value: current,
          isDense: true,
          dropdownColor: StudioColors.card,
          style: const TextStyle(color: StudioColors.textPrimary, fontSize: 12),
          items: [0, 1, 2, 3]
              .map((i) => DropdownMenuItem(value: i, child: Text('Deck ${i + 1}')))
              .toList(),
          onChanged: (v) {
            if (v != null) onChanged(v);
          },
        ),
      ),
    );
  }

  Widget _buildDeckStrip(int idx) {
    final deck = widget.snapshot.decks[idx];
    final accent = StudioColors.deckAccents[idx];
    final tr = _findTrack(deck.trackId);
    final wf = widget.waveforms[deck.trackId]?.colMajor16;
    final dur = deck.durationSec > 0 ? deck.durationSec : (tr?.durationSec ?? 0);

    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: StudioColors.card,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(
          color: deck.playing ? accent.withValues(alpha: 0.7) : StudioColors.border,
          width: deck.playing ? 1.4 : 1.0,
        ),
      ),
      child: Column(
        children: [
          Row(
            children: [
              // Deck badge & play button
              Container(
                width: 30,
                height: 30,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  color: accent.withValues(alpha: 0.16),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: accent.withValues(alpha: 0.5)),
                ),
                child: Text(
                  '${idx + 1}',
                  style: TextStyle(color: accent, fontWeight: FontWeight.w800, fontSize: 14),
                ),
              ),
              const SizedBox(width: 8),
              IconButton.filled(
                style: IconButton.styleFrom(
                  backgroundColor: deck.playing ? accent : StudioColors.bg,
                  foregroundColor: deck.playing ? Colors.black : StudioColors.textPrimary,
                  minimumSize: const Size(34, 34),
                  padding: EdgeInsets.zero,
                ),
                onPressed: deck.loaded
                    ? () => widget.engine.invoke({
                        'cmd': 'deck_play',
                        'deck': idx,
                        'playing': !deck.playing,
                      })
                    : null,
                icon: Icon(deck.playing ? Icons.pause_rounded : Icons.play_arrow_rounded, size: 20),
              ),
              const SizedBox(width: 10),
              // Title / metadata
              SizedBox(
                width: 210,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      deck.loaded ? deck.title : 'Empty Deck — load from Library',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        color: deck.loaded ? StudioColors.textPrimary : StudioColors.textMuted,
                        fontWeight: FontWeight.w700,
                        fontSize: 13,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      deck.loaded
                          ? '${deck.artist}  ·  ${deck.camelotKey}  ·  Sub ${deck.subRootNote}'
                          : 'Drag-free one-click load in Library tab',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 8),
              // BPM / Time readout
              SizedBox(
                width: 110,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    Text(
                      deck.bpm > 0 ? '${(deck.bpm * deck.rate).toStringAsFixed(1)} BPM' : '--.- BPM',
                      style: kMonoStat.copyWith(color: accent, fontSize: 12),
                    ),
                    Text(
                      '${_fmtSec(deck.playheadSec)} / ${_fmtSec(dur)}',
                      style: kMonoStat.copyWith(color: StudioColors.textSecondary, fontSize: 11),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 12),
              // Interactive Waveform
              Expanded(
                child: LayoutBuilder(
                  builder: (_, constraints) {
                    final wfWidth = constraints.maxWidth > 1 ? constraints.maxWidth : 1.0;
                    return GestureDetector(
                      onTapDown: (d) {
                        if (!deck.loaded || dur <= 0) return;
                        final frac = (d.localPosition.dx / wfWidth).clamp(0.0, 1.0);
                        widget.engine.invoke({
                          'cmd': 'deck_seek',
                          'deck': idx,
                          'sec': frac * dur,
                        });
                      },
                      child: SizedBox(
                        width: wfWidth,
                        height: 58,
                        child: CustomPaint(
                          painter: WaveformPainter(
                            waveform: wf,
                            phrases: tr?.phrases ?? const [],
                            hotCues: tr?.hotCues ?? const {},
                            durationSec: dur,
                            playheadSec: deck.playheadSec,
                            bpm: deck.bpm,
                            accent: accent,
                          ),
                        ),
                      ),
                    );
                  },
                ),
              ),
              const SizedBox(width: 12),
              LedMeter(peakL: deck.peakL, peakR: deck.peakR, height: 56),
            ],
          ),
          const SizedBox(height: 8),
          // Channel EQ, Filter, Gain, Mute/Solo & Hot Cue strip
          Row(
            children: [
              _miniSlider('LOW', deck.eqLowDb, -18, 6, (v) {
                widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_low_db', 'value': v});
              }),
              _miniSlider('MID', deck.eqMidDb, -18, 6, (v) {
                widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_mid_db', 'value': v});
              }),
              _miniSlider('HI', deck.eqHighDb, -18, 6, (v) {
                widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_high_db', 'value': v});
              }),
              _miniSlider('GAIN', deck.gainDb, -24, 6, (v) {
                widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'gain_db', 'value': v});
              }),
              const SizedBox(width: 8),
              _toggleChip('M', deck.muted, StudioColors.coral, () {
                widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'muted', 'value': deck.muted ? 0 : 1});
              }),
              const SizedBox(width: 4),
              _toggleChip('S', deck.solo, StudioColors.amber, () {
                widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'solo', 'value': deck.solo ? 0 : 1});
              }),
              const SizedBox(width: 4),
              _toggleChip('SYNC', false, StudioColors.emerald, () {
                if (deck.bpm > 20 && widget.snapshot.masterBpm > 20) {
                  final r = (widget.snapshot.masterBpm / deck.bpm).clamp(0.5, 2.0);
                  widget.engine.invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'rate', 'value': r});
                }
              }),
              const Spacer(),
              // 8 visible cue pads (A-H) + tooltip for I-P performance cues
              if (tr != null)
                Wrap(
                  spacing: 4,
                  children: ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'].map((slot) {
                    final tSec = tr.hotCues[slot];
                    return InkWell(
                      onTap: tSec == null
                          ? null
                          : () => widget.engine.invoke({
                              'cmd': 'deck_seek',
                              'deck': idx,
                              'sec': tSec,
                            }),
                      child: Container(
                        width: 24,
                        height: 22,
                        alignment: Alignment.center,
                        decoration: BoxDecoration(
                          color: tSec != null
                              ? StudioColors.amber.withValues(alpha: 0.16)
                              : StudioColors.bg,
                          borderRadius: BorderRadius.circular(4),
                          border: Border.all(
                            color: tSec != null ? StudioColors.amber.withValues(alpha: 0.5) : StudioColors.border,
                          ),
                        ),
                        child: Text(
                          slot,
                          style: TextStyle(
                            color: tSec != null ? StudioColors.amber : StudioColors.textMuted,
                            fontSize: 10,
                            fontWeight: FontWeight.w800,
                          ),
                        ),
                      ),
                    );
                  }).toList(),
                ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _miniSlider(String label, double value, double min, double max, ValueChanged<double> onChanged) {
    return SizedBox(
      width: 112,
      child: Row(
        children: [
          SizedBox(
            width: 30,
            child: Text(label, style: const TextStyle(color: StudioColors.textMuted, fontSize: 10, fontWeight: FontWeight.w700)),
          ),
          Expanded(
            child: SliderTheme(
              data: const SliderThemeData(
                trackHeight: 2,
                thumbShape: RoundSliderThumbShape(enabledThumbRadius: 5),
                overlayShape: RoundSliderOverlayShape(overlayRadius: 10),
              ),
              child: Slider(
                value: value.clamp(min, max),
                min: min,
                max: max,
                onChanged: onChanged,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _toggleChip(String label, bool active, Color color, VoidCallback onTap) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(5),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 4),
        decoration: BoxDecoration(
          color: active ? color.withValues(alpha: 0.25) : StudioColors.bg,
          borderRadius: BorderRadius.circular(5),
          border: Border.all(color: active ? color : StudioColors.border),
        ),
        child: Text(
          label,
          style: TextStyle(
            color: active ? color : StudioColors.textSecondary,
            fontSize: 10,
            fontWeight: FontWeight.w800,
          ),
        ),
      ),
    );
  }
}

extension on double {
  double max(double other) => this > other ? this : other;
}
