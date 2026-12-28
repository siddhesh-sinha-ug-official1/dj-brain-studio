import 'package:flutter/material.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';

class SonicDnaView extends StatefulWidget {
  const SonicDnaView({
    super.key,
    required this.engine,
    required this.tracks,
    required this.dna,
    required this.onLoadToDeck,
  });

  final StudioEngineService engine;
  final List<TrackRecord> tracks;
  final SonicDnaSummaryView? dna;
  final void Function(int deck, TrackRecord track) onLoadToDeck;

  @override
  State<SonicDnaView> createState() => _SonicDnaViewState();
}

class _SonicDnaViewState extends State<SonicDnaView> {
  String _selectedBin = '';
  String _selectedTrackId = '';
  List<SynergyMatchView> _matches = const [];

  static const _bins = [
    '',
    'Warm-Up',
    'Groove Builders',
    'Peak-Time Weapons',
    'Vocal Anthems',
    'Deep Hypnotic',
    'High-Sub Bass',
    'Closers',
  ];

  void _selectSeed(TrackRecord tr) {
    final m = widget.engine.findSynergy(tr.trackId, top: 12);
    setState(() {
      _selectedTrackId = tr.trackId;
      _matches = m;
    });
  }

  @override
  Widget build(BuildContext context) {
    final dna = widget.dna;
    final visible = _selectedBin.isEmpty
        ? widget.tracks
        : widget.tracks.where((t) => t.djBin == _selectedBin).toList();

    return Padding(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // KPI Summary Strip
          Row(
            children: [
              _statCard('TRACKS', '${dna?.totalTracks ?? widget.tracks.length}', StudioColors.cyan),
              const SizedBox(width: 10),
              _statCard('AVG BPM', dna != null ? dna.avgBpm.toStringAsFixed(1) : '--', StudioColors.amber),
              const SizedBox(width: 10),
              _statCard('AVG LUFS', dna != null ? '${dna.avgLufs.toStringAsFixed(1)} dB' : '--', StudioColors.emerald),
              const SizedBox(width: 10),
              _statCard('RUNTIME', dna != null ? '${dna.totalDurationHours.toStringAsFixed(2)} hr' : '--', StudioColors.textPrimary),
              const SizedBox(width: 10),
              _statCard('DUP GROUPS', '${dna?.duplicateGroups ?? 0}', (dna?.duplicateGroups ?? 0) > 0 ? StudioColors.coral : StudioColors.emerald),
              const SizedBox(width: 10),
              _statCard('UPGRADES', '${dna?.upgradeCandidates ?? 0}', (dna?.upgradeCandidates ?? 0) > 0 ? StudioColors.amber : StudioColors.emerald),
            ],
          ),
          const SizedBox(height: 12),

          // BPM Histogram & Camelot Coverage Row
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                flex: 3,
                child: Container(
                  height: 150,
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: StudioColors.card,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: StudioColors.border),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const Text('BPM DISTRIBUTION', style: _labelStyle),
                      const SizedBox(height: 8),
                      Expanded(child: _buildBpmBars(dna)),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                flex: 4,
                child: Container(
                  height: 150,
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: StudioColors.card,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: StudioColors.border),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const Text('CAMELOT WHEEL COVERAGE (1A–12B)', style: _labelStyle),
                      const SizedBox(height: 8),
                      Expanded(child: _buildCamelotGrid(dna)),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 12),

          // DJ Bins chips
          Wrap(
            spacing: 8,
            runSpacing: 6,
            children: _bins.map((b) {
              final label = b.isEmpty ? 'All Bins' : b;
              final count = b.isEmpty ? widget.tracks.length : (dna?.binCounts[b] ?? 0);
              return ChoiceChip(
                label: Text('$label ($count)', style: const TextStyle(fontSize: 11.5)),
                selected: _selectedBin == b,
                onSelected: (_) => setState(() => _selectedBin = b),
              );
            }).toList(),
          ),
          const SizedBox(height: 10),

          // Seed Track List + Synergy Matches Split
          Expanded(
            child: Row(
              children: [
                Expanded(
                  flex: 2,
                  child: Material(
                    color: StudioColors.card,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(10),
                      side: const BorderSide(color: StudioColors.border),
                    ),
                    clipBehavior: Clip.antiAlias,
                    child: visible.isEmpty
                        ? const Center(child: Text('No tracks in this bin', style: TextStyle(color: StudioColors.textMuted)))
                        : ListView.separated(
                            itemCount: visible.length,
                            separatorBuilder: (_, _) => const Divider(height: 1, color: StudioColors.border),
                            itemBuilder: (_, i) {
                              final t = visible[i];
                              final sel = t.trackId == _selectedTrackId;
                              return ListTile(
                                dense: true,
                                selected: sel,
                                selectedTileColor: StudioColors.cyan.withValues(alpha: 0.12),
                                onTap: () => _selectSeed(t),
                                title: Text(t.title, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600)),
                                subtitle: Text('${t.artist} · ${t.bpm.toStringAsFixed(1)} BPM · ${t.camelotKey}', overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 11, color: StudioColors.textSecondary)),
                                trailing: const Icon(Icons.chevron_right_rounded, size: 18, color: StudioColors.textMuted),
                              );
                            },
                          ),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  flex: 3,
                  child: Container(
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: StudioColors.card,
                      borderRadius: BorderRadius.circular(10),
                      border: Border.all(color: StudioColors.border),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        const Text('SYNERGY MATCHES (HARMONIC · TEMPO · SUB-BASS · VOCAL · TIMBRAL)', style: _labelStyle),
                        const SizedBox(height: 8),
                        Expanded(
                          child: _matches.isEmpty
                              ? const Center(
                                  child: Text(
                                    'Select a seed track on the left to rank compatible transitions.',
                                    style: TextStyle(color: StudioColors.textMuted, fontSize: 12),
                                  ),
                                )
                              : ListView.separated(
                                  itemCount: _matches.length,
                                  separatorBuilder: (_, _) => const Divider(height: 1, color: StudioColors.border),
                                  itemBuilder: (_, i) {
                                    final m = _matches[i];
                                    final s = m.score;
                                    final pct = (s.total * 100).round();
                                    return Padding(
                                      padding: const EdgeInsets.symmetric(vertical: 6),
                                      child: Row(
                                        children: [
                                          Container(
                                            width: 44,
                                            height: 28,
                                            alignment: Alignment.center,
                                            decoration: BoxDecoration(
                                              color: (pct >= 78 ? StudioColors.emerald : StudioColors.amber).withValues(alpha: 0.16),
                                              borderRadius: BorderRadius.circular(6),
                                            ),
                                            child: Text(
                                              '$pct%',
                                              style: kMonoStat.copyWith(color: pct >= 78 ? StudioColors.emerald : StudioColors.amber),
                                            ),
                                          ),
                                          const SizedBox(width: 10),
                                          Expanded(
                                            child: Column(
                                              crossAxisAlignment: CrossAxisAlignment.start,
                                              children: [
                                                Text(m.track.title, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600)),
                                                Text(
                                                  '${m.track.camelotKey} (${s.harmonicLabel}) · ${m.track.bpm.toStringAsFixed(1)} BPM (×${s.bpmRatio.toStringAsFixed(2)}) · Sub: ${s.subLabel} · Vocal clear: ${(s.vocalClearance * 100).round()}%',
                                                  overflow: TextOverflow.ellipsis,
                                                  style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11),
                                                ),
                                              ],
                                            ),
                                          ),
                                          IconButton(
                                            tooltip: 'Load on Deck 2',
                                            onPressed: () => widget.onLoadToDeck(1, m.track),
                                            icon: const Icon(Icons.playlist_add_rounded, color: StudioColors.amber, size: 20),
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
          ),
        ],
      ),
    );
  }

  Widget _statCard(String label, String value, Color accent) {
    return Expanded(
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        decoration: BoxDecoration(
          color: StudioColors.card,
          borderRadius: BorderRadius.circular(10),
          border: Border.all(color: StudioColors.border),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(label, style: _labelStyle),
            const SizedBox(height: 4),
            Text(value, style: kMonoStat.copyWith(fontSize: 16, color: accent)),
          ],
        ),
      ),
    );
  }

  Widget _buildBpmBars(SonicDnaSummaryView? dna) {
    final hist = dna?.bpmHistogram ?? const [];
    if (hist.isEmpty) {
      return const Center(child: Text('Scan tracks to build BPM histogram', style: TextStyle(color: StudioColors.textMuted, fontSize: 12)));
    }
    var maxV = 1;
    for (final e in hist) {
      if (e.value > maxV) maxV = e.value;
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: hist.map((e) {
        final hFrac = (e.value / maxV).clamp(0.04, 1.0);
        return Expanded(
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.end,
              children: [
                Text('${e.value}', style: const TextStyle(color: StudioColors.textSecondary, fontSize: 10)),
                const SizedBox(height: 3),
                Expanded(
                  child: Align(
                    alignment: Alignment.bottomCenter,
                    child: FractionallySizedBox(
                      heightFactor: hFrac,
                      child: Container(
                        decoration: BoxDecoration(
                          color: StudioColors.cyan.withValues(alpha: 0.78),
                          borderRadius: const BorderRadius.vertical(top: Radius.circular(4)),
                        ),
                      ),
                    ),
                  ),
                ),
                const SizedBox(height: 4),
                Text(e.key, style: const TextStyle(color: StudioColors.textMuted, fontSize: 9.5)),
              ],
            ),
          ),
        );
      }).toList(),
    );
  }

  Widget _buildCamelotGrid(SonicDnaSummaryView? dna) {
    final counts = dna?.camelotCounts ?? const {};
    var maxV = 1;
    counts.forEach((_, v) {
      if (v > maxV) maxV = v;
    });
    return Column(
      children: [
        for (final mode in ['A', 'B']) ...[
          Expanded(
            child: Row(
              children: List.generate(12, (i) {
                final key = '${i + 1}$mode';
                final cnt = counts[key] ?? 0;
                final frac = cnt == 0 ? 0.0 : (cnt / maxV).clamp(0.18, 1.0);
                final color = mode == 'A' ? StudioColors.cyan : StudioColors.amber;
                return Expanded(
                  child: Container(
                    margin: const EdgeInsets.all(2),
                    decoration: BoxDecoration(
                      color: cnt == 0 ? StudioColors.bg : color.withValues(alpha: frac * 0.65),
                      borderRadius: BorderRadius.circular(5),
                      border: Border.all(color: StudioColors.border),
                    ),
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        Text(key, style: const TextStyle(color: StudioColors.textPrimary, fontSize: 10, fontWeight: FontWeight.w700)),
                        Text('$cnt', style: const TextStyle(color: StudioColors.textSecondary, fontSize: 9.5)),
                      ],
                    ),
                  ),
                );
              }),
            ),
          ),
        ],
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
