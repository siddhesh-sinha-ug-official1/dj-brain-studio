import 'package:flutter/material.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';

class LibraryView extends StatefulWidget {
  const LibraryView({
    super.key,
    required this.engine,
    required this.snapshot,
    required this.tracks,
    required this.onRefreshTracks,
    required this.onLoadToDeck,
  });

  final StudioEngineService engine;
  final EngineSnapshotView snapshot;
  final List<TrackRecord> tracks;
  final ValueChanged<String> onRefreshTracks;
  final void Function(int deck, TrackRecord track) onLoadToDeck;

  @override
  State<LibraryView> createState() => _LibraryViewState();
}

class _LibraryViewState extends State<LibraryView> {
  final TextEditingController _searchCtrl = TextEditingController();
  bool _onlyDups = false;
  bool _onlyUpgrades = false;

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  Future<void> _pickAndScan() async {
    final picked = widget.engine.invoke({
      'cmd': 'pick_folder',
      'title': 'Select Music Library Folder',
    });
    final folder = picked['path'] as String?;
    if (folder == null || folder.isEmpty) return;
    widget.engine.invoke({'cmd': 'scan_folder', 'folder': folder});
  }

  void _reanalyzeGrids() {
    var folder = widget.snapshot.libraryRoot;
    if (folder.isEmpty) {
      final picked = widget.engine.invoke({
        'cmd': 'pick_folder',
        'title': 'Select Music Library Folder to Re-analyze Grids',
      });
      folder = (picked['path'] as String?) ?? '';
    }
    if (folder.isEmpty) return;
    widget.engine.invoke({'cmd': 'scan_folder', 'folder': folder, 'force_reanalyze': true});
  }

  void _importLegacyDb() {
    final picked = widget.engine.invoke({
      'cmd': 'pick_open_file',
      'title': 'Select Legacy dj_brain.db (Read-Only Import)',
    });
    final path = picked['path'] as String?;
    if (path == null || path.isEmpty) return;
    widget.engine.invoke({'cmd': 'import_legacy_db', 'legacy_db_path': path});
    widget.onRefreshTracks(_searchCtrl.text);
  }

  @override
  Widget build(BuildContext context) {
    final filtered = widget.tracks.where((t) {
      if (_onlyDups && t.dupGroup.isEmpty) return false;
      if (_onlyUpgrades && !t.qualityTier.contains('Upgrade')) return false;
      return true;
    }).toList();

    final scanFrac = widget.snapshot.scanTotal > 0
        ? (widget.snapshot.scanDone / widget.snapshot.scanTotal).clamp(0.0, 1.0)
        : 0.0;

    return Padding(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Action toolbar
          Wrap(
            spacing: 10,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              FilledButton.icon(
                onPressed: widget.snapshot.scanRunning ? null : _pickAndScan,
                icon: const Icon(Icons.folder_open_rounded, size: 18),
                label: const Text('Scan Music Folder'),
              ),
              OutlinedButton.icon(
                onPressed: widget.snapshot.scanRunning ? null : _reanalyzeGrids,
                icon: const Icon(Icons.grid_on_rounded, size: 16),
                label: const Text('Re-analyze Grids'),
              ),
              if (widget.snapshot.scanRunning)
                OutlinedButton.icon(
                  onPressed: () => widget.engine.invoke({'cmd': 'cancel_scan'}),
                  icon: const Icon(Icons.stop_circle_outlined, size: 16),
                  label: const Text('Cancel'),
                ),
              OutlinedButton.icon(
                onPressed: _importLegacyDb,
                icon: const Icon(Icons.storage_rounded, size: 16),
                label: const Text('Import Legacy DB'),
              ),
              SizedBox(
                width: 240,
                child: TextField(
                  controller: _searchCtrl,
                  onSubmitted: widget.onRefreshTracks,
                  decoration: InputDecoration(
                    hintText: 'Search title, artist, key...',
                    suffixIcon: IconButton(
                      icon: const Icon(Icons.search_rounded, size: 16),
                      onPressed: () => widget.onRefreshTracks(_searchCtrl.text),
                    ),
                  ),
                ),
              ),
              FilterChip(
                label: const Text('Duplicates Only'),
                selected: _onlyDups,
                onSelected: (v) => setState(() => _onlyDups = v),
              ),
              FilterChip(
                label: const Text('Upgrade Queue'),
                selected: _onlyUpgrades,
                onSelected: (v) => setState(() => _onlyUpgrades = v),
              ),
            ],
          ),
          const SizedBox(height: 12),

          if (widget.snapshot.scanRunning) ...[
            LinearProgressIndicator(
              value: widget.snapshot.scanTotal > 0 ? scanFrac : null,
              color: StudioColors.cyan,
              backgroundColor: StudioColors.card,
              minHeight: 6,
            ),
            const SizedBox(height: 6),
            Text(
              'Analyzing ${widget.snapshot.scanDone}/${widget.snapshot.scanTotal} (${widget.snapshot.scanErrors} errors) — ${widget.snapshot.scanCurrent}',
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(color: StudioColors.cyan, fontSize: 12),
            ),
            const SizedBox(height: 10),
          ],

          // Header row
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            decoration: const BoxDecoration(
              color: StudioColors.chassis,
              borderRadius: BorderRadius.vertical(top: Radius.circular(8)),
              border: Border(bottom: BorderSide(color: StudioColors.border)),
            ),
            child: const Row(
              children: [
                Expanded(flex: 3, child: Text('TITLE / ARTIST', style: _hdrStyle)),
                SizedBox(width: 68, child: Text('BPM', style: _hdrStyle)),
                SizedBox(width: 64, child: Text('KEY', style: _hdrStyle)),
                SizedBox(width: 56, child: Text('SUB', style: _hdrStyle)),
                SizedBox(width: 70, child: Text('LUFS', style: _hdrStyle)),
                SizedBox(width: 125, child: Text('DJ BIN', style: _hdrStyle)),
                SizedBox(width: 130, child: Text('QUALITY', style: _hdrStyle)),
                SizedBox(width: 132, child: Text('LOAD DECK', style: _hdrStyle)),
              ],
            ),
          ),

          Expanded(
            child: Container(
              decoration: BoxDecoration(
                color: StudioColors.card,
                borderRadius: const BorderRadius.vertical(bottom: Radius.circular(8)),
                border: Border.all(color: StudioColors.border),
              ),
              child: filtered.isEmpty
                  ? const Center(
                      child: Padding(
                        padding: EdgeInsets.all(24),
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(Icons.library_music_outlined, size: 42, color: StudioColors.textMuted),
                            SizedBox(height: 10),
                            Text(
                              'No analyzed tracks yet',
                              style: TextStyle(color: StudioColors.textPrimary, fontSize: 15, fontWeight: FontWeight.w700),
                            ),
                            SizedBox(height: 6),
                            Text(
                              'Click "Scan Music Folder" to analyze WAV, FLAC, MP3, M4A/AAC, ALAC, OGG, or AIFF natively offline — zero Python or FFmpeg required.',
                              textAlign: TextAlign.center,
                              style: TextStyle(color: StudioColors.textSecondary, fontSize: 12),
                            ),
                          ],
                        ),
                      ),
                    )
                  : ListView.separated(
                      itemCount: filtered.length,
                      separatorBuilder: (_, _) => const Divider(height: 1, color: StudioColors.border),
                      itemBuilder: (_, i) {
                        final t = filtered[i];
                        return Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
                          child: Row(
                            children: [
                              Expanded(
                                flex: 3,
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Row(
                                      children: [
                                        Flexible(
                                          child: Text(
                                            t.title,
                                            overflow: TextOverflow.ellipsis,
                                            style: const TextStyle(
                                              color: StudioColors.textPrimary,
                                              fontSize: 12.5,
                                              fontWeight: FontWeight.w600,
                                            ),
                                          ),
                                        ),
                                        if (t.dupGroup.isNotEmpty) ...[
                                          const SizedBox(width: 6),
                                          Container(
                                            padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                                            decoration: BoxDecoration(
                                              color: StudioColors.coral.withValues(alpha: 0.2),
                                              borderRadius: BorderRadius.circular(4),
                                            ),
                                            child: Text(
                                              t.dupGroup,
                                              style: const TextStyle(color: StudioColors.coral, fontSize: 9, fontWeight: FontWeight.w700),
                                            ),
                                          ),
                                        ],
                                      ],
                                    ),
                                    Text(
                                      t.artist,
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11),
                                    ),
                                  ],
                                ),
                              ),
                              SizedBox(width: 68, child: Text(t.bpm.toStringAsFixed(1), style: kMonoStat.copyWith(color: StudioColors.cyan))),
                              SizedBox(width: 64, child: Text(t.camelotKey, style: kMonoStat.copyWith(color: StudioColors.amber))),
                              SizedBox(width: 56, child: Text(t.subRootNote, style: kMonoStat.copyWith(color: StudioColors.textSecondary))),
                              SizedBox(width: 70, child: Text('${t.lufsIntegrated.toStringAsFixed(1)} dB', style: kMonoStat.copyWith(fontSize: 11))),
                              SizedBox(
                                width: 125,
                                child: Text(t.djBin, overflow: TextOverflow.ellipsis, style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11.5)),
                              ),
                              SizedBox(
                                width: 130,
                                child: Text(
                                  t.qualityTier,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 11,
                                    color: t.qualityTier.startsWith('S-Tier')
                                        ? StudioColors.emerald
                                        : (t.qualityTier.contains('Upgrade') ? StudioColors.coral : StudioColors.textSecondary),
                                  ),
                                ),
                              ),
                              SizedBox(
                                width: 132,
                                child: Row(
                                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                  children: [0, 1, 2, 3].map((d) {
                                    final acc = StudioColors.deckAccents[d];
                                    return InkWell(
                                      onTap: () => widget.onLoadToDeck(d, t),
                                      borderRadius: BorderRadius.circular(4),
                                      child: Container(
                                        width: 28,
                                        height: 24,
                                        alignment: Alignment.center,
                                        decoration: BoxDecoration(
                                          color: acc.withValues(alpha: 0.14),
                                          borderRadius: BorderRadius.circular(4),
                                          border: Border.all(color: acc.withValues(alpha: 0.45)),
                                        ),
                                        child: Text(
                                          '${d + 1}',
                                          style: TextStyle(color: acc, fontSize: 11, fontWeight: FontWeight.w800),
                                        ),
                                      ),
                                    );
                                  }).toList(),
                                ),
                              ),
                            ],
                          ),
                        );
                      },
                    ),
            ),
          ),
        ],
      ),
    );
  }
}

const TextStyle _hdrStyle = TextStyle(
  color: StudioColors.textMuted,
  fontSize: 10,
  fontWeight: FontWeight.w700,
  letterSpacing: 0.6,
);
