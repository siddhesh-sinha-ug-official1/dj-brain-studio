import 'package:flutter/material.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';
import '../widgets/studio_charts.dart';

class ArchitectView extends StatefulWidget {
  const ArchitectView({
    super.key,
    required this.engine,
    required this.tracks,
    required this.onPlanReady,
    required this.onLoadToDeck,
    this.onOpenInTimeline,
  });

  final StudioEngineService engine;
  final List<TrackRecord> tracks;
  final ValueChanged<SetPlanView> onPlanReady;
  final void Function(int deck, TrackRecord track) onLoadToDeck;
  final VoidCallback? onOpenInTimeline;

  @override
  State<ArchitectView> createState() => _ArchitectViewState();
}

class _ArchitectViewState extends State<ArchitectView> {
  double _minutes = 60;
  String _archetype = 'balanced';
  int _seed = 42;
  SetPlanView? _plan;
  List<TrackRecord> _palette = const [];
  final Map<String, double> _ratings = {};
  bool _paletteLoaded = false;

  static const _archetypes = [
    ('balanced', 'Balanced Arc'),
    ('warmup_peak_cooldown', 'Warm-Up → Peak → Cooldown'),
    ('festival_rollercoaster', 'Festival Rollercoaster'),
    ('hypnotic_tunnel', 'Hypnotic Tunnel'),
    ('open_format', 'Open-Format Showcase'),
  ];

  void _loadPalette() {
    final res = widget.engine.invoke({'cmd': 'get_palette_candidates'});
    if (res['ok'] == true) {
      final rawCands = res['candidates'] as List<dynamic>? ?? const [];
      final rawRatings = res['ratings'] as Map<String, dynamic>? ?? const {};
      setState(() {
        _palette = rawCands.map((e) => TrackRecord.fromJson(e as Map<String, dynamic>)).toList();
        _ratings
          ..clear()
          ..addAll(rawRatings.map((k, v) => MapEntry(k, (v as num).toDouble())));
        _paletteLoaded = true;
      });
    }
  }

  void _setRating(String trackId, double rating) {
    widget.engine.invoke({'cmd': 'save_taste_rating', 'track_id': trackId, 'rating': rating});
    setState(() => _ratings[trackId] = rating);
  }

  void _generateSet() {
    final res = widget.engine.invoke({
      'cmd': 'architect_set',
      'minutes': _minutes,
      'archetype': _archetype,
      'seed': _seed,
    });
    if (res['ok'] == true && res['plan'] is Map<String, dynamic>) {
      final plan = SetPlanView.fromJson(res['plan'] as Map<String, dynamic>);
      setState(() => _plan = plan);
      widget.onPlanReady(plan);
    }
  }

  void _loadPlanToDecks() {
    final plan = _plan;
    if (plan == null) return;
    for (var i = 0; i < plan.steps.length && i < 4; i++) {
      final tid = plan.steps[i].trackId;
      for (final tr in widget.tracks) {
        if (tr.trackId == tid) {
          widget.onLoadToDeck(i, tr);
          break;
        }
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!_paletteLoaded && widget.engine.isConnected && widget.tracks.isNotEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _loadPalette());
    }
    return Padding(
      padding: const EdgeInsets.all(16),
      child: Row(
        children: [
          // Left: 20-song Taste Palette calibration
          Expanded(
            flex: 2,
            child: Container(
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: StudioColors.card,
                borderRadius: BorderRadius.circular(10),
                border: Border.all(color: StudioColors.border),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      const Expanded(
                        child: Text('TASTE PALETTE (20-TRACK CALIBRATION)', style: _labelStyle),
                      ),
                      TextButton.icon(
                        onPressed: _loadPalette,
                        icon: const Icon(Icons.refresh_rounded, size: 16),
                        label: const Text('Refresh', style: TextStyle(fontSize: 11.5)),
                      ),
                    ],
                  ),
                  const Text(
                    'Rate diverse tracks from 1–5 to bias Set Architect selections toward your sonic taste.',
                    style: TextStyle(color: StudioColors.textSecondary, fontSize: 11.5),
                  ),
                  const SizedBox(height: 10),
                  Expanded(
                    child: _palette.isEmpty
                        ? const Center(
                            child: Text(
                              'Scan tracks in Library to populate the Taste Palette.',
                              textAlign: TextAlign.center,
                              style: TextStyle(color: StudioColors.textMuted, fontSize: 12),
                            ),
                          )
                        : ListView.separated(
                            itemCount: _palette.length,
                            separatorBuilder: (_, _) => const Divider(height: 1, color: StudioColors.border),
                            itemBuilder: (_, i) {
                              final t = _palette[i];
                              final cur = (_ratings[t.trackId] ?? 0).round();
                              return Padding(
                                padding: const EdgeInsets.symmetric(vertical: 6),
                                child: Row(
                                  children: [
                                    IconButton(
                                      tooltip: 'Preview on Deck 4',
                                      visualDensity: VisualDensity.compact,
                                      onPressed: () => widget.onLoadToDeck(3, t),
                                      icon: const Icon(Icons.headphones_rounded, size: 16, color: StudioColors.cyan),
                                    ),
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: [
                                          Text(t.title, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600)),
                                          Text('${t.bpm.toStringAsFixed(0)} BPM · ${t.camelotKey} · E ${(t.energyScore * 100).round()}%', style: const TextStyle(color: StudioColors.textMuted, fontSize: 10.5)),
                                        ],
                                      ),
                                    ),
                                    Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: List.generate(5, (s) {
                                        final star = s + 1;
                                        return InkWell(
                                          onTap: () => _setRating(t.trackId, star.toDouble()),
                                          child: Icon(
                                            star <= cur ? Icons.star_rounded : Icons.star_border_rounded,
                                            size: 16,
                                            color: star <= cur ? StudioColors.amber : StudioColors.textMuted,
                                          ),
                                        );
                                      }),
                                    ),
                                  ],
                                ),
                              );
                            },
                          ),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(width: 14),
          // Right: Craft Set Architect
          Expanded(
            flex: 3,
            child: Container(
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: StudioColors.card,
                borderRadius: BorderRadius.circular(10),
                border: Border.all(color: StudioColors.border),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const Text('CRAFT SET ARCHITECT', style: _labelStyle),
                  const SizedBox(height: 10),
                  Wrap(
                    spacing: 10,
                    runSpacing: 8,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      DropdownButton<String>(
                        value: _archetype,
                        dropdownColor: StudioColors.chassis,
                        style: const TextStyle(color: StudioColors.textPrimary, fontSize: 12.5),
                        items: _archetypes
                            .map((a) => DropdownMenuItem(value: a.$1, child: Text(a.$2)))
                            .toList(),
                        onChanged: (v) {
                          if (v != null) setState(() => _archetype = v);
                        },
                      ),
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Text('${_minutes.round()} min', style: kMonoStat.copyWith(color: StudioColors.amber)),
                          SizedBox(
                            width: 130,
                            child: Slider(
                              value: _minutes,
                              min: 10,
                              max: 180,
                              divisions: 17,
                              onChanged: (v) => setState(() => _minutes = v),
                            ),
                          ),
                        ],
                      ),
                      FilledButton.icon(
                        onPressed: widget.tracks.isEmpty ? null : _generateSet,
                        icon: const Icon(Icons.auto_awesome_rounded, size: 16),
                        label: const Text('Generate Set'),
                      ),
                      OutlinedButton.icon(
                        onPressed: () {
                          setState(() => _seed++);
                          if (widget.tracks.isNotEmpty) _generateSet();
                        },
                        icon: const Icon(Icons.shuffle_rounded, size: 16),
                        label: const Text('Remix'),
                      ),
                      if (_plan != null) ...[
                        FilledButton.tonalIcon(
                          onPressed: _loadPlanToDecks,
                          icon: const Icon(Icons.queue_music_rounded, size: 16),
                          label: const Text('Load Decks 1–4'),
                        ),
                        if (widget.onOpenInTimeline != null)
                          OutlinedButton.icon(
                            onPressed: widget.onOpenInTimeline,
                            icon: const Icon(Icons.view_timeline_rounded, size: 16),
                            label: const Text('Open in Timeline'),
                          ),
                      ],
                    ],
                  ),
                  const SizedBox(height: 10),
                  SizedBox(
                    height: 120,
                    width: double.infinity,
                    child: CustomPaint(
                      painter: EnergyWavePainter(steps: _plan?.steps ?? const []),
                    ),
                  ),
                  const SizedBox(height: 6),
                  Row(
                    children: [
                      const _LegendDot(color: StudioColors.amber, text: 'Target Curve'),
                      const SizedBox(width: 12),
                      const _LegendDot(color: StudioColors.cyan, text: 'Achieved Energy'),
                      const Spacer(),
                      if (_plan != null)
                        Text(
                          '${_plan!.steps.length} tracks · ${_plan!.achievedMinutes.toStringAsFixed(1)} min · Avg transition ${(_plan!.avgTransitionScore * 100).round()}%',
                          style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11.5),
                        ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Expanded(
                    child: _plan == null || _plan!.steps.isEmpty
                        ? const Center(
                            child: Text(
                              'Choose an energy-wave archetype and click "Generate Set".',
                              style: TextStyle(color: StudioColors.textMuted, fontSize: 12),
                            ),
                          )
                        : ListView.separated(
                            itemCount: _plan!.steps.length,
                            separatorBuilder: (_, _) => const Divider(height: 1, color: StudioColors.border),
                            itemBuilder: (_, i) {
                              final st = _plan!.steps[i];
                              final acc = StudioColors.deckAccents[st.deck % 4];
                              return Padding(
                                padding: const EdgeInsets.symmetric(vertical: 6, horizontal: 4),
                                child: Row(
                                  children: [
                                    SizedBox(width: 24, child: Text('${i + 1}', style: kMonoStat.copyWith(color: StudioColors.textMuted))),
                                    Container(
                                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                                      decoration: BoxDecoration(
                                        color: acc.withValues(alpha: 0.16),
                                        borderRadius: BorderRadius.circular(4),
                                      ),
                                      child: Text('D${st.deck + 1}', style: TextStyle(color: acc, fontSize: 10, fontWeight: FontWeight.w800)),
                                    ),
                                    const SizedBox(width: 10),
                                    Expanded(
                                      child: Text('${st.title} — ${st.artist}', overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12)),
                                    ),
                                    SizedBox(width: 60, child: Text(st.bpm.toStringAsFixed(1), style: kMonoStat.copyWith(color: StudioColors.cyan))),
                                    SizedBox(width: 44, child: Text(st.camelotKey, style: kMonoStat.copyWith(color: StudioColors.amber))),
                                    SizedBox(
                                      width: 112,
                                      child: Text(
                                        st.transitionScore != null
                                            ? '${(st.transitionScore! * 100).round()}% (${st.harmonicLabel ?? ""})'
                                            : 'Opener',
                                        overflow: TextOverflow.ellipsis,
                                        textAlign: TextAlign.right,
                                        style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11),
                                      ),
                                    ),
                                  ],
                                ),
                              );
                            },
                          ),
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _LegendDot extends StatelessWidget {
  const _LegendDot({required this.color, required this.text});
  final Color color;
  final String text;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Container(width: 8, height: 8, decoration: BoxDecoration(color: color, shape: BoxShape.circle)),
        const SizedBox(width: 5),
        Text(text, style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11)),
      ],
    );
  }
}

const TextStyle _labelStyle = TextStyle(
  color: StudioColors.textMuted,
  fontSize: 10,
  fontWeight: FontWeight.w700,
  letterSpacing: 0.6,
);
