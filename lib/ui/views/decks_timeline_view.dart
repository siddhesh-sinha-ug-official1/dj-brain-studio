import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';
import '../widgets/hardware_controls.dart';
import '../widgets/studio_charts.dart';

class DecksTimelineView extends StatefulWidget {
  const DecksTimelineView({
    super.key,
    required this.engine,
    required this.snapshot,
    required this.tracks,
    required this.waveforms,
    required this.onRefreshTracks,
    required this.onLoadToDeck,
  });

  final StudioEngineService engine;
  final EngineSnapshotView snapshot;
  final List<TrackRecord> tracks;
  final Map<String, WaveformData> waveforms;
  final VoidCallback onRefreshTracks;
  final void Function(int deck, TrackRecord track) onLoadToDeck;

  @override
  State<DecksTimelineView> createState() => _DecksTimelineViewState();
}

class _DecksTimelineViewState extends State<DecksTimelineView> {
  final FocusNode _kbFocus = FocusNode();
  bool _fourDeckMode = false;
  bool _showBrowser = false;
  double _waveWindowSec = 10.0;
  int _focusedDeck = 0;
  final List<int> _padBank = [0, 0, 0, 0]; // 0 = Cues A-H, 1 = Cues I-P, 2 = Stems
  String _browserQuery = '';
  String _synergyTrackId = '';
  int _synergyDbRev = -1;
  List<SynergyMatchView> _synergyMatches = const [];
  AuditionResultView? _audition;
  bool _auditioning = false;

  static const _cfModes = ['Smooth', 'Cut', 'Filter', 'Echo'];
  static const _fxModes = ['OFF', 'ECHO', 'REV', 'FLG'];
  static const _fxBeatOpts = [0.25, 0.5, 1.0, 2.0];

  @override
  void dispose() {
    _kbFocus.dispose();
    super.dispose();
  }

  TrackRecord? _findTrack(String trackId) {
    for (final t in widget.tracks) {
      if (t.trackId == trackId) return t;
    }
    return null;
  }

  String _fmtSec(double s) {
    final total = math.max(0.0, s).round();
    final m = total ~/ 60;
    final rem = total % 60;
    return '${m.toString().padLeft(2, '0')}:${rem.toString().padLeft(2, '0')}';
  }

  void _invoke(Map<String, dynamic> cmd) => widget.engine.invoke(cmd);

  void _runAudition() {
    final a = widget.snapshot.decks[0];
    final b = widget.snapshot.decks[1];
    if (a.trackId.isEmpty || b.trackId.isEmpty) return;
    setState(() => _auditioning = true);
    final res = widget.engine.invoke({
      'cmd': 'play_audition_preview',
      'track_a': a.trackId,
      'track_b': b.trackId,
      'start_a': a.playheadSec,
      'start_b': b.playheadSec,
      'bars': 8,
    });
    setState(() {
      _auditioning = false;
      if (res['ok'] == true && res['audition'] is Map<String, dynamic>) {
        _audition = AuditionResultView.fromJson(res['audition'] as Map<String, dynamic>);
      }
    });
  }

  KeyEventResult _handleKey(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final primary = FocusManager.instance.primaryFocus;
    if (primary != null && primary.context?.widget is EditableText) {
      return KeyEventResult.ignored;
    }
    final k = event.logicalKey;
    final d = widget.snapshot.decks;
    if (k == LogicalKeyboardKey.keyQ && d[0].loaded) {
      _invoke({'cmd': 'deck_play', 'deck': 0, 'playing': !d[0].playing});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.keyP && d[1].loaded) {
      _invoke({'cmd': 'deck_play', 'deck': 1, 'playing': !d[1].playing});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.keyW && d[0].loaded) {
      final cueA = _findTrack(d[0].trackId)?.hotCues['A'] ?? 0.0;
      _invoke({'cmd': 'deck_cue_jump', 'deck': 0, 'sec': cueA});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.keyO && d[1].loaded) {
      final cueA = _findTrack(d[1].trackId)?.hotCues['A'] ?? 0.0;
      _invoke({'cmd': 'deck_cue_jump', 'deck': 1, 'sec': cueA});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.keyS && d[0].loaded) {
      _invoke({'cmd': 'deck_sync', 'deck': 0, 'enabled': !d[0].syncEnabled});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.keyL && d[1].loaded) {
      _invoke({'cmd': 'deck_sync', 'deck': 1, 'enabled': !d[1].syncEnabled});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.space) {
      final target = widget.snapshot.masterDeck >= 0 ? widget.snapshot.masterDeck : _focusedDeck;
      if (d[target].loaded) {
        _invoke({'cmd': 'deck_play', 'deck': target, 'playing': !d[target].playing});
      }
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.bracketLeft) {
      _invoke({'cmd': 'deck_beat_jump', 'deck': _focusedDeck, 'beats': -4.0});
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.bracketRight) {
      _invoke({'cmd': 'deck_beat_jump', 'deck': _focusedDeck, 'beats': 4.0});
      return KeyEventResult.handled;
    }
    final digitMap = <LogicalKeyboardKey, int>{
      LogicalKeyboardKey.digit1: 0,
      LogicalKeyboardKey.digit2: 1,
      LogicalKeyboardKey.digit3: 2,
      LogicalKeyboardKey.digit4: 3,
      LogicalKeyboardKey.digit5: 4,
      LogicalKeyboardKey.digit6: 5,
      LogicalKeyboardKey.digit7: 6,
      LogicalKeyboardKey.digit8: 7,
    };
    final padIdx = digitMap[k];
    if (padIdx != null && d[_focusedDeck].loaded) {
      final bank = _padBank[_focusedDeck];
      final tr = _findTrack(d[_focusedDeck].trackId);
      if (tr != null && bank < 2) {
        final slot = String.fromCharCode('A'.codeUnitAt(0) + bank * 8 + padIdx);
        final sec = tr.hotCues[slot];
        if (sec != null) {
          _invoke({'cmd': 'deck_cue_jump', 'deck': _focusedDeck, 'sec': sec});
          return KeyEventResult.handled;
        }
      }
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final activeWaveDecks = _fourDeckMode ? [0, 1, 2, 3] : [0, 1];
    return Focus(
      focusNode: _kbFocus,
      autofocus: false,
      onKeyEvent: _handleKey,
      child: Column(
        children: [
          // Top Console Control Strip
          Container(
            height: 36,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: const BoxDecoration(
              color: StudioColors.chassis,
              border: Border(bottom: BorderSide(color: StudioColors.border)),
            ),
            child: Row(
              children: [
                _modePill('2-DECK FOCUS', !_fourDeckMode, () => setState(() => _fourDeckMode = false)),
                const SizedBox(width: 4),
                _modePill('4-DECK PRO', _fourDeckMode, () => setState(() => _fourDeckMode = true)),
                const SizedBox(width: 12),
                const Text('ZOOM', style: TextStyle(color: StudioColors.textMuted, fontSize: 9.5, fontWeight: FontWeight.w800)),
                IconButton(
                  tooltip: 'Zoom in waveform',
                  visualDensity: VisualDensity.compact,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints(minWidth: 26, minHeight: 26),
                  onPressed: () => setState(() => _waveWindowSec = (_waveWindowSec * 0.75).clamp(3.0, 28.0)),
                  icon: const Icon(Icons.zoom_in_rounded, size: 16, color: StudioColors.textSecondary),
                ),
                Text('${_waveWindowSec.toStringAsFixed(0)}s', style: kMonoStat.copyWith(fontSize: 10)),
                IconButton(
                  tooltip: 'Zoom out waveform',
                  visualDensity: VisualDensity.compact,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints(minWidth: 26, minHeight: 26),
                  onPressed: () => setState(() => _waveWindowSec = (_waveWindowSec * 1.33).clamp(3.0, 28.0)),
                  icon: const Icon(Icons.zoom_out_rounded, size: 16, color: StudioColors.textSecondary),
                ),
                const SizedBox(width: 8),
                if (_audition != null)
                  Flexible(
                    child: Text(
                      'Blend ${_audition!.rating.toStringAsFixed(0)}/100 · ${_audition!.verdict} (${_audition!.optimalOffsetMs >= 0 ? "+" : ""}${_audition!.optimalOffsetMs.toStringAsFixed(0)}ms)',
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        color: _audition!.rating >= 74 ? StudioColors.emerald : StudioColors.amber,
                        fontSize: 10.5,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  )
                else
                  const Spacer(),
                const SizedBox(width: 8),
                _modePill(
                  _auditioning ? 'Auditing...' : 'Audit D1×D2',
                  widget.snapshot.auditionPlaying,
                  _auditioning ? () {} : _runAudition,
                ),
                const SizedBox(width: 6),
                _modePill(
                  _showBrowser ? 'Hide Browser' : 'Synergy Browser',
                  _showBrowser,
                  () => setState(() => _showBrowser = !_showBrowser),
                ),
              ],
            ),
          ),

          // Stacked Parallel Scrolling RGB Waveforms + Phase Meter
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: const BoxDecoration(
              color: Color(0xFF0E121A),
              border: Border(bottom: BorderSide(color: StudioColors.border)),
            ),
            child: Column(
              children: [
                for (var i = 0; i < activeWaveDecks.length; i++) ...[
                  if (i == (activeWaveDecks.length ~/ 2))
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 2),
                      child: PhaseMeterBar(
                        decks: widget.snapshot.decks,
                        masterDeck: widget.snapshot.masterDeck,
                      ),
                    ),
                  _buildParallelWaveLane(activeWaveDecks[i], _fourDeckMode ? 32 : 46),
                  if (i + 1 < activeWaveDecks.length) const SizedBox(height: 2),
                ],
              ],
            ),
          ),

          // Main Hardware Console: Left Deck(s) + Center Mixer + Right Deck(s)
          Expanded(
            child: Padding(
              padding: const EdgeInsets.all(8),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Expanded(
                    child: _fourDeckMode
                        ? Column(
                            children: [
                              Expanded(child: _buildDeckCard(0, compact: true)),
                              const SizedBox(height: 6),
                              Expanded(child: _buildDeckCard(2, compact: true)),
                            ],
                          )
                        : _buildDeckCard(0, compact: false),
                  ),
                  const SizedBox(width: 8),
                  SizedBox(
                    width: _fourDeckMode ? 286 : 226,
                    child: _buildCentralMixer(activeWaveDecks),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: _fourDeckMode
                        ? Column(
                            children: [
                              Expanded(child: _buildDeckCard(1, compact: true)),
                              const SizedBox(height: 6),
                              Expanded(child: _buildDeckCard(3, compact: true)),
                            ],
                          )
                        : _buildDeckCard(1, compact: false),
                  ),
                ],
              ),
            ),
          ),

          // Collapsible Docked Synergy Browser
          if (_showBrowser) _buildSynergyBrowser(),
        ],
      ),
    );
  }

  Widget _buildParallelWaveLane(int idx, double height) {
    final deck = widget.snapshot.decks[idx];
    final accent = StudioColors.deckAccents[idx];
    final tr = _findTrack(deck.trackId);
    final wfData = widget.waveforms[deck.trackId];
    // High-res MIP0 (64 Hz) vs MIP1 (16 Hz) inferred from duration/bin ratio.
    final wfHz = (wfData != null && deck.durationSec > 1.0 && wfData.bins / deck.durationSec > 32.0)
        ? 64.0
        : 16.0;

    return LayoutBuilder(
      builder: (_, box) {
        final w = math.max(100.0, box.maxWidth);
        return GestureDetector(
          onHorizontalDragUpdate: (d) {
            if (!deck.loaded) return;
            final deltaSec = -(d.delta.dx / w) * _waveWindowSec;
            _invoke({'cmd': 'deck_seek', 'deck': idx, 'sec': math.max(0.0, deck.playheadSec + deltaSec)});
          },
          child: SizedBox(
            height: height,
            width: w,
            child: Stack(
              children: [
                Positioned.fill(
                  child: CustomPaint(
                    painter: ScrollingParallelWaveformPainter(
                      waveform: wfData?.colMajor16,
                      waveformHz: wfHz,
                      playheadSec: deck.playheadSec,
                      windowSec: _waveWindowSec,
                      bpm: deck.bpm,
                      firstBeatSec: deck.firstBeatSec,
                      firstDownbeatSec: deck.firstDownbeatSec,
                      accent: accent,
                      hotCues: tr?.hotCues ?? const {},
                      loopEnabled: deck.loopEnabled,
                      loopStartSec: deck.loopStartSec,
                      loopEndSec: deck.loopEndSec,
                    ),
                  ),
                ),
                Positioned(
                  left: 6,
                  top: 2,
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.65),
                      borderRadius: BorderRadius.circular(3),
                    ),
                    child: Text(
                      deck.loaded
                          ? 'D${idx + 1} ${deck.title}  ·  ${deck.effectiveBpm.toStringAsFixed(1)} BPM  ·  ${deck.barBeat}/4'
                          : 'D${idx + 1} EMPTY',
                      style: TextStyle(color: accent, fontSize: 9.5, fontWeight: FontWeight.w800),
                    ),
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Widget _buildDeckCard(int idx, {required bool compact}) {
    final deck = widget.snapshot.decks[idx];
    final accent = StudioColors.deckAccents[idx];
    final tr = _findTrack(deck.trackId);
    final wf = widget.waveforms[deck.trackId]?.colMajor16;
    final dur = deck.durationSec > 0 ? deck.durationSec : (tr?.durationSec ?? 0);
    final isMaster = widget.snapshot.masterDeck == idx;
    final focused = _focusedDeck == idx;
    final bank = _padBank[idx];

    return GestureDetector(
      onTap: () => setState(() => _focusedDeck = idx),
      child: Container(
        padding: EdgeInsets.all(compact ? 6 : 10),
        decoration: BoxDecoration(
          color: StudioColors.card,
          borderRadius: BorderRadius.circular(10),
          border: Border.all(
            color: deck.playing
                ? accent.withValues(alpha: 0.85)
                : (focused ? accent.withValues(alpha: 0.45) : StudioColors.border),
            width: deck.playing ? 1.5 : 1.0,
          ),
        ),
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              // Header: Track meta + Master/Sync/Quantize/KeyLock
              Row(
                children: [
                  Container(
                    width: 22,
                    height: 22,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      color: accent.withValues(alpha: 0.2),
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(color: accent),
                    ),
                    child: Text(
                      '${idx + 1}',
                      style: TextStyle(color: accent, fontWeight: FontWeight.w900, fontSize: 11),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          deck.loaded ? deck.title : (deck.loading ? 'Decoding audio...' : 'Load track from Library'),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: deck.loaded ? StudioColors.textPrimary : StudioColors.textMuted,
                            fontWeight: FontWeight.w700,
                            fontSize: compact ? 11 : 12.5,
                          ),
                        ),
                        Text(
                          deck.loaded
                              ? '${deck.artist} · ${deck.camelotKey} · Sub ${deck.subRootNote} · ${_fmtSec(deck.playheadSec)}/${_fmtSec(dur)}'
                              : 'Keys: ${idx == 0 ? "Q/W/S" : (idx == 1 ? "P/O/L" : "Click Play")}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(color: StudioColors.textSecondary, fontSize: 9.5),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 4),
                  _tinyBadge('MST', isMaster, StudioColors.amber, () {
                    _invoke({'cmd': 'set_master_deck', 'deck': isMaster ? -1 : idx});
                  }),
                  const SizedBox(width: 3),
                  _tinyBadge('SYNC', deck.syncEnabled, StudioColors.emerald, () {
                    _invoke({'cmd': 'deck_sync', 'deck': idx, 'enabled': !deck.syncEnabled});
                  }),
                  const SizedBox(width: 3),
                  _tinyBadge('Q', deck.quantize, StudioColors.cyan, () {
                    _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'quantize', 'value': deck.quantize ? 0 : 1});
                  }),
                ],
              ),
              SizedBox(height: compact ? 4 : 6),

              // Overview clickable strip
              LayoutBuilder(
                builder: (_, box) {
                  final w = math.max(80.0, box.maxWidth);
                  return GestureDetector(
                    onTapDown: (d) {
                      if (!deck.loaded || dur <= 0) return;
                      final frac = (d.localPosition.dx / w).clamp(0.0, 1.0);
                      _invoke({'cmd': 'deck_seek', 'deck': idx, 'sec': frac * dur});
                    },
                    child: SizedBox(
                      height: compact ? 22 : 30,
                      width: w,
                      child: CustomPaint(
                        painter: OverviewStripPainter(
                          waveform: wf,
                          phrases: tr?.phrases ?? const [],
                          hotCues: tr?.hotCues ?? const {},
                          durationSec: dur,
                          playheadSec: deck.playheadSec,
                          accent: accent,
                          loopEnabled: deck.loopEnabled,
                          loopStartSec: deck.loopStartSec,
                          loopEndSec: deck.loopEndSec,
                        ),
                      ),
                    ),
                  );
                },
              ),
              SizedBox(height: compact ? 6 : 10),

              // Platter + Transport + Tempo/Key controls
              Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  VinylJogwheel(
                    size: compact ? 74 : 114,
                    accent: accent,
                    playing: deck.playing,
                    loading: deck.loading,
                    playheadSec: deck.playheadSec,
                    bpm: deck.bpm,
                    rate: deck.rate,
                    beatPhase: deck.beatPhase,
                    camelotKey: deck.camelotKey,
                    onTogglePlay: () {
                      if (deck.loaded) {
                        _invoke({'cmd': 'deck_play', 'deck': idx, 'playing': !deck.playing});
                      }
                    },
                    onNudge: (delta) => _invoke({'cmd': 'deck_nudge', 'deck': idx, 'delta_rate': delta}),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        // Transport buttons
                        Wrap(
                          spacing: 4,
                          runSpacing: 4,
                          children: [
                            _actionBtn(
                              deck.playing ? 'PAUSE' : 'PLAY',
                              deck.playing ? Icons.pause_rounded : Icons.play_arrow_rounded,
                              accent,
                              deck.loaded,
                              () => _invoke({'cmd': 'deck_play', 'deck': idx, 'playing': !deck.playing}),
                            ),
                            _actionBtn(
                              'CUE',
                              Icons.first_page_rounded,
                              StudioColors.amber,
                              deck.loaded,
                              () {
                                final sec = tr?.hotCues['A'] ?? deck.firstDownbeatSec;
                                _invoke({'cmd': 'deck_cue_jump', 'deck': idx, 'sec': sec});
                              },
                            ),
                            _tinyBadge('KL', deck.keyLock, StudioColors.violet, () {
                              _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'key_lock', 'value': deck.keyLock ? 0 : 1});
                            }),
                            _tinyBadge(
                              'KEY ${deck.keyShiftSemitones >= 0 ? "+" : ""}${deck.keyShiftSemitones.toStringAsFixed(0)}',
                              deck.keyShiftSemitones.abs() > 0.1,
                              StudioColors.cyan,
                              () => _invoke({'cmd': 'deck_key_sync', 'deck': idx}),
                            ),
                          ],
                        ),
                        const SizedBox(height: 6),
                        // Tempo pitch slider
                        Row(
                          children: [
                            const Text('PITCH', style: TextStyle(color: StudioColors.textMuted, fontSize: 9, fontWeight: FontWeight.w800)),
                            Expanded(
                              child: SliderTheme(
                                data: const SliderThemeData(
                                  trackHeight: 2.5,
                                  thumbShape: RoundSliderThumbShape(enabledThumbRadius: 5.5),
                                  overlayShape: RoundSliderOverlayShape(overlayRadius: 9),
                                ),
                                child: Slider(
                                  value: deck.rate.clamp(0.84, 1.16),
                                  min: 0.84,
                                  max: 1.16,
                                  onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'rate', 'value': v}),
                                ),
                              ),
                            ),
                            SizedBox(
                              width: 44,
                              child: Text(
                                '${((deck.rate - 1.0) * 100) >= 0 ? "+" : ""}${((deck.rate - 1.0) * 100).toStringAsFixed(1)}%',
                                textAlign: TextAlign.right,
                                style: kMonoStat.copyWith(fontSize: 9.5, color: accent),
                              ),
                            ),
                          ],
                        ),
                        // Grid Edit quick buttons
                        if (!compact)
                          Wrap(
                            spacing: 4,
                            runSpacing: 3,
                            crossAxisAlignment: WrapCrossAlignment.center,
                            children: [
                              const Text('GRID', style: TextStyle(color: StudioColors.textMuted, fontSize: 8.5, fontWeight: FontWeight.w800)),
                              _gridBtn('½×', () {
                                if (deck.bpm > 40) {
                                  _invoke({
                                    'cmd': 'deck_grid_edit',
                                    'deck': idx,
                                    'track_id': deck.trackId,
                                    'bpm': (deck.bpm * 0.5).clamp(40, 240),
                                    'first_beat_sec': deck.firstBeatSec,
                                    'first_downbeat_sec': deck.firstDownbeatSec,
                                  });
                                }
                              }),
                              _gridBtn('2×', () {
                                if (deck.bpm > 20) {
                                  _invoke({
                                    'cmd': 'deck_grid_edit',
                                    'deck': idx,
                                    'track_id': deck.trackId,
                                    'bpm': (deck.bpm * 2.0).clamp(40, 240),
                                    'first_beat_sec': deck.firstBeatSec,
                                    'first_downbeat_sec': deck.firstDownbeatSec,
                                  });
                                }
                              }),
                              _gridBtn('-5ms', () {
                                _invoke({
                                  'cmd': 'deck_grid_edit',
                                  'deck': idx,
                                  'track_id': deck.trackId,
                                  'bpm': deck.bpm,
                                  'first_beat_sec': math.max(0.0, deck.firstBeatSec - 0.005),
                                  'first_downbeat_sec': math.max(0.0, deck.firstDownbeatSec - 0.005),
                                });
                              }),
                              _gridBtn('+5ms', () {
                                _invoke({
                                  'cmd': 'deck_grid_edit',
                                  'deck': idx,
                                  'track_id': deck.trackId,
                                  'bpm': deck.bpm,
                                  'first_beat_sec': deck.firstBeatSec + 0.005,
                                  'first_downbeat_sec': deck.firstDownbeatSec + 0.005,
                                });
                              }),
                            ],
                          ),
                      ],
                    ),
                  ),
                ],
              ),

              SizedBox(height: compact ? 5 : 8),

              // Auto-Loop & Beat Jump Row
              if (!compact)
                Wrap(
                  spacing: 3,
                  runSpacing: 3,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    const Text('LOOP', style: TextStyle(color: StudioColors.textMuted, fontSize: 8.5, fontWeight: FontWeight.w800)),
                    for (final (label, beats) in [('½', 2.0), ('1', 4.0), ('2', 8.0), ('4', 16.0), ('8', 32.0)])
                      _tinyBadge(
                        label,
                        deck.loopEnabled && (deck.loopBeats - beats).abs() < 0.2,
                        StudioColors.emerald,
                        () => _invoke({'cmd': 'deck_loop', 'deck': idx, 'action': 'set', 'beats': beats}),
                      ),
                    _gridBtn('½L', () => _invoke({'cmd': 'deck_loop', 'deck': idx, 'action': 'halve'})),
                    _gridBtn('2L', () => _invoke({'cmd': 'deck_loop', 'deck': idx, 'action': 'double'})),
                    if (deck.loopEnabled)
                      _tinyBadge('EXIT', true, StudioColors.coral, () => _invoke({'cmd': 'deck_loop', 'deck': idx, 'action': 'exit'})),
                    const SizedBox(width: 6),
                    const Text('JMP', style: TextStyle(color: StudioColors.textMuted, fontSize: 8.5, fontWeight: FontWeight.w800)),
                    for (final bj in [-4.0, -1.0, 1.0, 4.0])
                      _gridBtn(
                        bj > 0 ? '+${bj.toInt()}' : '${bj.toInt()}',
                        () => _invoke({'cmd': 'deck_beat_jump', 'deck': idx, 'beats': bj}),
                      ),
                  ],
                ),

              if (!compact) const SizedBox(height: 8),

              // 8-Pad Performance Bank Switcher: Cues A-H | Cues I-P | Stems
              Row(
                children: [
                  _modePill('A–H', bank == 0, () => setState(() => _padBank[idx] = 0)),
                  const SizedBox(width: 3),
                  _modePill('I–P', bank == 1, () => setState(() => _padBank[idx] = 1)),
                  const SizedBox(width: 3),
                  _modePill('STEMS', bank == 2, () => setState(() => _padBank[idx] = 2)),
                ],
              ),
              const SizedBox(height: 5),
              if (bank < 2)
                Wrap(
                  spacing: 4,
                  runSpacing: 4,
                  children: List.generate(8, (p) {
                    final slot = String.fromCharCode('A'.codeUnitAt(0) + bank * 8 + p);
                    final sec = tr?.hotCues[slot];
                    return InkWell(
                      onTap: sec == null
                          ? null
                          : () => _invoke({'cmd': 'deck_cue_jump', 'deck': idx, 'sec': sec}),
                      borderRadius: BorderRadius.circular(5),
                      child: Container(
                        width: compact ? 38 : 48,
                        height: compact ? 22 : 28,
                        alignment: Alignment.center,
                        decoration: BoxDecoration(
                          color: sec != null ? accent.withValues(alpha: 0.16) : StudioColors.bg,
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(
                            color: sec != null ? accent.withValues(alpha: 0.7) : StudioColors.border,
                          ),
                        ),
                        child: Text(
                          sec != null ? '$slot ${_fmtSec(sec)}' : slot,
                          style: TextStyle(
                            color: sec != null ? StudioColors.textPrimary : StudioColors.textMuted,
                            fontSize: 9,
                            fontWeight: FontWeight.w800,
                          ),
                        ),
                      ),
                    );
                  }),
                )
              else
                Row(
                  children: [
                    _stemToggle('VOC', deck.stemVoc, StudioColors.violet, () {
                      _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'stem_voc', 'value': deck.stemVoc > 0.5 ? 0.0 : 1.0});
                    }),
                    const SizedBox(width: 4),
                    _stemToggle('MEL', deck.stemMel, StudioColors.cyan, () {
                      _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'stem_mel', 'value': deck.stemMel > 0.5 ? 0.0 : 1.0});
                    }),
                    const SizedBox(width: 4),
                    _stemToggle('BAS', deck.stemBas, StudioColors.coral, () {
                      _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'stem_bas', 'value': deck.stemBas > 0.5 ? 0.0 : 1.0});
                    }),
                    const SizedBox(width: 4),
                    _stemToggle('DRM', deck.stemDrm, StudioColors.amber, () {
                      _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'stem_drm', 'value': deck.stemDrm > 0.5 ? 0.0 : 1.0});
                    }),
                  ],
                ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildCentralMixer(List<int> visibleDecks) {
    final s = widget.snapshot;
    return Container(
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: StudioColors.chassis,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: StudioColors.border),
      ),
      child: Column(
        children: [
          // Channel Strips Row
          Expanded(
            child: Row(
              children: [
                for (var i = 0; i < visibleDecks.length; i++) ...[
                  Expanded(child: _buildMixerChannel(visibleDecks[i], visibleDecks.length > 2)),
                  if (i + 1 < visibleDecks.length)
                    Container(width: 1, margin: const EdgeInsets.symmetric(vertical: 4), color: StudioColors.border),
                ],
              ],
            ),
          ),
          const Divider(height: 10, color: StudioColors.border),

          // Tempo-synced Beat FX unit
          Row(
            children: [
              for (var m = 0; m < _fxModes.length; m++) ...[
                Expanded(
                  child: _tinyBadge(_fxModes[m], s.fxMode == m, StudioColors.violet, () {
                    _invoke({'cmd': 'mixer_fx', 'mode': m, 'beats': s.fxBeats, 'wet': s.fxWet});
                  }),
                ),
                if (m + 1 < _fxModes.length) const SizedBox(width: 2),
              ],
            ],
          ),
          const SizedBox(height: 4),
          Row(
            children: [
              DropdownButton<double>(
                value: _fxBeatOpts.contains(s.fxBeats) ? s.fxBeats : 1.0,
                isDense: true,
                underline: const SizedBox.shrink(),
                dropdownColor: StudioColors.card,
                style: const TextStyle(color: StudioColors.amber, fontSize: 10, fontWeight: FontWeight.w700),
                items: const [
                  DropdownMenuItem(value: 0.25, child: Text('1/4 b')),
                  DropdownMenuItem(value: 0.5, child: Text('1/2 b')),
                  DropdownMenuItem(value: 1.0, child: Text('1 b')),
                  DropdownMenuItem(value: 2.0, child: Text('2 b')),
                ],
                onChanged: (v) {
                  if (v != null) _invoke({'cmd': 'mixer_fx', 'mode': s.fxMode, 'beats': v, 'wet': s.fxWet});
                },
              ),
              Expanded(
                child: SliderTheme(
                  data: const SliderThemeData(
                    trackHeight: 2,
                    thumbShape: RoundSliderThumbShape(enabledThumbRadius: 4.5),
                    overlayShape: RoundSliderOverlayShape(overlayRadius: 8),
                  ),
                  child: Slider(
                    value: s.fxWet.clamp(0.0, 1.0),
                    min: 0,
                    max: 1,
                    onChanged: (v) => _invoke({'cmd': 'mixer_fx', 'mode': s.fxMode, 'beats': s.fxBeats, 'wet': v}),
                  ),
                ),
              ),
            ],
          ),
          const Divider(height: 8, color: StudioColors.border),

          // Crossfader & Mode Selector
          Row(
            children: [
              for (var m = 0; m < _cfModes.length; m++) ...[
                Expanded(
                  child: _tinyBadge(_cfModes[m], s.cfMode == m, StudioColors.cyan, () {
                    _invoke({'cmd': 'mixer_crossfader', 'pos': s.crossfader, 'mode': m});
                  }),
                ),
                if (m + 1 < _cfModes.length) const SizedBox(width: 2),
              ],
            ],
          ),
          Row(
            children: [
              const Text('A', style: TextStyle(color: StudioColors.cyan, fontSize: 10, fontWeight: FontWeight.w900)),
              Expanded(
                child: SliderTheme(
                  data: const SliderThemeData(
                    trackHeight: 3,
                    thumbShape: RoundSliderThumbShape(enabledThumbRadius: 6),
                    overlayShape: RoundSliderOverlayShape(overlayRadius: 10),
                  ),
                  child: Slider(
                    value: s.crossfader.clamp(-1.0, 1.0),
                    min: -1.0,
                    max: 1.0,
                    onChanged: (v) => _invoke({'cmd': 'mixer_crossfader', 'pos': v}),
                  ),
                ),
              ),
              const Text('B', style: TextStyle(color: StudioColors.amber, fontSize: 10, fontWeight: FontWeight.w900)),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildMixerChannel(int idx, bool narrow) {
    final d = widget.snapshot.decks[idx];
    final accent = StudioColors.deckAccents[idx];
    final knobSz = narrow ? 28.0 : 34.0;

    return SingleChildScrollView(
      child: Column(
        children: [
          Text('CH ${idx + 1}', style: TextStyle(color: accent, fontSize: 9.5, fontWeight: FontWeight.w900)),
          const SizedBox(height: 2),
          RotaryKnob(
            label: 'HI',
            value: d.eqHighDb,
            min: -24,
            max: 6,
            size: knobSz,
            accent: accent,
            killed: d.killHigh,
            onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_high_db', 'value': v}),
          ),
          _killBtn('K', d.killHigh, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_kill_high', 'value': d.killHigh ? 0 : 1})),
          RotaryKnob(
            label: 'MID',
            value: d.eqMidDb,
            min: -24,
            max: 6,
            size: knobSz,
            accent: accent,
            killed: d.killMid,
            onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_mid_db', 'value': v}),
          ),
          _killBtn('K', d.killMid, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_kill_mid', 'value': d.killMid ? 0 : 1})),
          RotaryKnob(
            label: 'LOW',
            value: d.eqLowDb,
            min: -24,
            max: 6,
            size: knobSz,
            accent: accent,
            killed: d.killLow,
            onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_low_db', 'value': v}),
          ),
          _killBtn('K', d.killLow, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'eq_kill_low', 'value': d.killLow ? 0 : 1})),
          RotaryKnob(
            label: 'FLT',
            value: d.filterVal,
            min: -1.0,
            max: 1.0,
            size: knobSz,
            accent: StudioColors.amber,
            onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'filter', 'value': v}),
          ),
          RotaryKnob(
            label: 'FX',
            value: d.fxSend,
            min: 0.0,
            max: 1.0,
            defaultValue: 0.0,
            bipolar: false,
            size: knobSz - 4,
            accent: StudioColors.violet,
            onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'fx_send', 'value': v}),
          ),
          const SizedBox(height: 3),
          // Crossfader Assign A / THRU / B
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              _cfAssignBtn('A', d.cfAssign == 1, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'cf_assign', 'value': 1})),
              _cfAssignBtn('T', d.cfAssign == 0, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'cf_assign', 'value': 0})),
              _cfAssignBtn('B', d.cfAssign == 2, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'cf_assign', 'value': 2})),
            ],
          ),
          const SizedBox(height: 3),
          // VU meter + channel gain fader
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              LedMeter(peakL: d.peakL, peakR: d.peakR, height: 50),
              const SizedBox(width: 2),
              RotatedBox(
                quarterTurns: 3,
                child: SizedBox(
                  width: 52,
                  child: SliderTheme(
                    data: const SliderThemeData(
                      trackHeight: 2.5,
                      thumbShape: RoundSliderThumbShape(enabledThumbRadius: 4.5),
                      overlayShape: RoundSliderOverlayShape(overlayRadius: 7),
                    ),
                    child: Slider(
                      value: d.gainDb.clamp(-36.0, 6.0),
                      min: -36,
                      max: 6,
                      onChanged: (v) => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'gain_db', 'value': v}),
                    ),
                  ),
                ),
              ),
            ],
          ),
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              _tinyBadge('M', d.muted, StudioColors.coral, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'muted', 'value': d.muted ? 0 : 1})),
              const SizedBox(width: 3),
              _tinyBadge('S', d.solo, StudioColors.amber, () => _invoke({'cmd': 'deck_param', 'deck': idx, 'param': 'solo', 'value': d.solo ? 0 : 1})),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildSynergyBrowser() {
    final masterIdx = widget.snapshot.masterDeck >= 0 ? widget.snapshot.masterDeck : 0;
    final masterTrack = _findTrack(widget.snapshot.decks[masterIdx].trackId);
    if (masterTrack == null) {
      _synergyTrackId = '';
      _synergyMatches = const [];
    } else if (masterTrack.trackId != _synergyTrackId || widget.snapshot.dbRevision != _synergyDbRev) {
      _synergyTrackId = masterTrack.trackId;
      _synergyDbRev = widget.snapshot.dbRevision;
      _synergyMatches = widget.engine.findSynergy(masterTrack.trackId, top: 15);
    }
    final matches = _synergyMatches;
    final items = matches.isNotEmpty
        ? matches.map((m) => (m.track, (m.score.total * 100).round())).toList()
        : widget.tracks
            .where((t) =>
                _browserQuery.isEmpty ||
                t.title.toLowerCase().contains(_browserQuery.toLowerCase()) ||
                t.artist.toLowerCase().contains(_browserQuery.toLowerCase()))
            .take(20)
            .map((t) => (t, -1))
            .toList();

    return Container(
      height: 150,
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: const BoxDecoration(
        color: StudioColors.chassis,
        border: Border(top: BorderSide(color: StudioColors.border)),
      ),
      child: Column(
        children: [
          Row(
            children: [
              const Icon(Icons.bolt_rounded, color: StudioColors.amber, size: 14),
              const SizedBox(width: 5),
              Text(
                masterTrack != null
                    ? 'SYNERGY BROWSER — Compatible with "${masterTrack.title}" (${masterTrack.bpm.toStringAsFixed(1)} BPM · ${masterTrack.camelotKey})'
                    : 'QUICK LIBRARY BROWSER',
                style: const TextStyle(color: StudioColors.textPrimary, fontSize: 10.5, fontWeight: FontWeight.w800),
              ),
              const Spacer(),
              SizedBox(
                width: 180,
                height: 26,
                child: TextField(
                  style: const TextStyle(fontSize: 11),
                  onChanged: (v) => setState(() => _browserQuery = v),
                  decoration: const InputDecoration(hintText: 'Filter tracks...', contentPadding: EdgeInsets.symmetric(horizontal: 8, vertical: 4)),
                ),
              ),
            ],
          ),
          const SizedBox(height: 4),
          Expanded(
            child: ListView.separated(
              itemCount: items.length,
              separatorBuilder: (_, _) => const Divider(height: 1, color: StudioColors.border),
              itemBuilder: (_, i) {
                final (tr, score) = items[i];
                return Padding(
                  padding: const EdgeInsets.symmetric(vertical: 3),
                  child: Row(
                    children: [
                      if (score >= 0)
                        SizedBox(
                          width: 38,
                          child: Text(
                            '$score%',
                            style: kMonoStat.copyWith(
                              fontSize: 10,
                              color: score >= 75 ? StudioColors.emerald : StudioColors.amber,
                            ),
                          ),
                        ),
                      Expanded(
                        child: Text(
                          '${tr.title} — ${tr.artist}',
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontSize: 11, color: StudioColors.textPrimary),
                        ),
                      ),
                      SizedBox(width: 54, child: Text(tr.bpm.toStringAsFixed(1), style: kMonoStat.copyWith(fontSize: 10, color: StudioColors.cyan))),
                      SizedBox(width: 34, child: Text(tr.camelotKey, style: kMonoStat.copyWith(fontSize: 10, color: StudioColors.amber))),
                      for (final d in [0, 1, 2, 3]) ...[
                        InkWell(
                          onTap: () => widget.onLoadToDeck(d, tr),
                          child: Container(
                            width: 22,
                            height: 18,
                            margin: const EdgeInsets.only(left: 3),
                            alignment: Alignment.center,
                            decoration: BoxDecoration(
                              color: StudioColors.deckAccents[d].withValues(alpha: 0.16),
                              borderRadius: BorderRadius.circular(3),
                              border: Border.all(color: StudioColors.deckAccents[d].withValues(alpha: 0.6)),
                            ),
                            child: Text('${d + 1}', style: TextStyle(color: StudioColors.deckAccents[d], fontSize: 9, fontWeight: FontWeight.w900)),
                          ),
                        ),
                      ],
                    ],
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }

  Widget _modePill(String label, bool active, VoidCallback onTap) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
        decoration: BoxDecoration(
          color: active ? StudioColors.cyan.withValues(alpha: 0.22) : StudioColors.bg,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: active ? StudioColors.cyan : StudioColors.border),
        ),
        child: Text(
          label,
          style: TextStyle(
            color: active ? StudioColors.cyan : StudioColors.textSecondary,
            fontSize: 9,
            fontWeight: FontWeight.w800,
          ),
        ),
      ),
    );
  }

  Widget _tinyBadge(String label, bool active, Color color, VoidCallback onTap) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 2.5),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: active ? color.withValues(alpha: 0.28) : StudioColors.bg,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: active ? color : StudioColors.border),
        ),
        child: Text(
          label,
          maxLines: 1,
          overflow: TextOverflow.clip,
          style: TextStyle(
            color: active ? color : StudioColors.textSecondary,
            fontSize: 8.5,
            fontWeight: FontWeight.w900,
          ),
        ),
      ),
    );
  }

  Widget _actionBtn(String label, IconData icon, Color color, bool enabled, VoidCallback onTap) {
    return InkWell(
      onTap: enabled ? onTap : null,
      borderRadius: BorderRadius.circular(5),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
        decoration: BoxDecoration(
          color: enabled ? color.withValues(alpha: 0.18) : StudioColors.bg,
          borderRadius: BorderRadius.circular(5),
          border: Border.all(color: enabled ? color : StudioColors.border),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 13, color: enabled ? color : StudioColors.textMuted),
            const SizedBox(width: 3),
            Text(label, style: TextStyle(color: enabled ? color : StudioColors.textMuted, fontSize: 9, fontWeight: FontWeight.w900)),
          ],
        ),
      ),
    );
  }

  Widget _gridBtn(String label, VoidCallback onTap) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(3),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 2),
        decoration: BoxDecoration(
          color: StudioColors.bg,
          borderRadius: BorderRadius.circular(3),
          border: Border.all(color: StudioColors.border),
        ),
        child: Text(label, style: const TextStyle(color: StudioColors.textSecondary, fontSize: 8.5, fontWeight: FontWeight.w800)),
      ),
    );
  }

  Widget _killBtn(String label, bool active, VoidCallback onTap) {
    return GestureDetector(
      onTap: onTap,
      child: Container(
        margin: const EdgeInsets.only(bottom: 2),
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
        decoration: BoxDecoration(
          color: active ? StudioColors.coral.withValues(alpha: 0.3) : StudioColors.bg,
          borderRadius: BorderRadius.circular(3),
          border: Border.all(color: active ? StudioColors.coral : StudioColors.border),
        ),
        child: Text(
          label,
          style: TextStyle(color: active ? StudioColors.coral : StudioColors.textMuted, fontSize: 7.5, fontWeight: FontWeight.w900),
        ),
      ),
    );
  }

  Widget _cfAssignBtn(String label, bool active, VoidCallback onTap) {
    return InkWell(
      onTap: onTap,
      child: Container(
        width: 17,
        height: 15,
        margin: const EdgeInsets.symmetric(horizontal: 1),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: active ? StudioColors.cyan.withValues(alpha: 0.25) : StudioColors.bg,
          borderRadius: BorderRadius.circular(2),
          border: Border.all(color: active ? StudioColors.cyan : StudioColors.border),
        ),
        child: Text(label, style: TextStyle(color: active ? StudioColors.cyan : StudioColors.textMuted, fontSize: 7.5, fontWeight: FontWeight.w900)),
      ),
    );
  }

  Widget _stemToggle(String label, double gain, Color color, VoidCallback onTap) {
    final active = gain > 0.5;
    return Expanded(
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(5),
        child: Container(
          height: 28,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: active ? color.withValues(alpha: 0.22) : StudioColors.bg,
            borderRadius: BorderRadius.circular(5),
            border: Border.all(color: active ? color : StudioColors.border),
          ),
          child: Text(
            active ? label : '$label OFF',
            style: TextStyle(color: active ? color : StudioColors.textMuted, fontSize: 9, fontWeight: FontWeight.w900),
          ),
        ),
      ),
    );
  }
}
