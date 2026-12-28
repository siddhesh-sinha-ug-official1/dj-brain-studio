import 'dart:async';

import 'package:flutter/material.dart';

import 'data/services/studio_engine_service.dart';
import 'domain/models/mix_project.dart';
import 'domain/models/track_models.dart';
import 'ui/theme/studio_theme.dart';
import 'ui/views/architect_view.dart';
import 'ui/views/arrangement_timeline_view.dart';
import 'ui/views/decks_timeline_view.dart';
import 'ui/views/export_mcp_view.dart';
import 'ui/views/library_view.dart';
import 'ui/views/sonic_dna_view.dart';
import 'ui/widgets/studio_charts.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const DjBrainStudioApp());
}

class DjBrainStudioApp extends StatelessWidget {
  const DjBrainStudioApp({
    super.key,
    this.engineOverride,
    this.pollInterval = const Duration(milliseconds: 50),
  });

  final StudioEngineService? engineOverride;
  final Duration? pollInterval;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'DJ Brain Studio',
      debugShowCheckedModeBanner: false,
      theme: buildStudioTheme(),
      home: StudioShell(engineOverride: engineOverride, pollInterval: pollInterval),
    );
  }
}

class StudioShell extends StatefulWidget {
  const StudioShell({super.key, this.engineOverride, this.pollInterval});

  final StudioEngineService? engineOverride;
  final Duration? pollInterval;

  @override
  State<StudioShell> createState() => _StudioShellState();
}

class _StudioShellState extends State<StudioShell> {
  late final StudioEngineService _engine;
  Timer? _pollTimer;
  int _tab = 0;
  int _lastDbRev = -1;
  EngineSnapshotView _snapshot = const EngineSnapshotView();
  List<TrackRecord> _tracks = const [];
  SonicDnaSummaryView? _dna;
  SetPlanView? _activePlan;
  MixProjectModel? _activeProject;
  final Map<String, WaveformData> _waveforms = {};
  bool _ownsEngine = false;

  @override
  void initState() {
    super.initState();
    if (widget.engineOverride != null) {
      _engine = widget.engineOverride!;
    } else {
      _engine = StudioEngineService();
      _ownsEngine = true;
      try {
        _engine.start();
      } catch (e) {
        _snapshot = EngineSnapshotView(statusMessage: 'Engine init warning: $e');
      }
    }
    _tick();
    if (widget.pollInterval != null) {
      _pollTimer = Timer.periodic(widget.pollInterval!, (_) => _tick());
    }
  }

  void _tick() {
    if (!_engine.isConnected) return;
    final next = _engine.pollSnapshot();
    final needReload = next.dbRevision != _lastDbRev;
    if (needReload) {
      _lastDbRev = next.dbRevision;
      final rows = _engine.listTracks();
      final dna = _engine.getSonicDna();
      _waveforms.clear();
      for (final d in next.decks) {
        if (d.loaded && d.trackId.isNotEmpty && !_waveforms.containsKey(d.trackId)) {
          final wf = _engine.fetchWaveformMip0(d.trackId) ?? _engine.fetchWaveformMip1(d.trackId);
          if (wf != null) {
            _waveforms[d.trackId] = wf;
          }
        }
      }
      if (mounted) {
        setState(() {
          _snapshot = next;
          _tracks = rows;
          _dna = dna;
        });
      }
    } else if (mounted) {
      setState(() => _snapshot = next);
    }
  }

  void _refreshTracks(String query) {
    final rows = _engine.listTracks(query: query);
    final dna = _engine.getSonicDna();
    setState(() {
      _tracks = rows;
      _dna = dna;
    });
  }

  void _loadToDeck(int deck, TrackRecord tr) {
    _engine.invoke({'cmd': 'load_deck', 'deck': deck, 'track_id': tr.trackId});
    if (!_waveforms.containsKey(tr.trackId)) {
      final wf = _engine.fetchWaveformMip0(tr.trackId) ?? _engine.fetchWaveformMip1(tr.trackId);
      if (wf != null) {
        _waveforms[tr.trackId] = wf;
      }
    }
    setState(() => _tab = 0);
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    if (_ownsEngine) {
      _engine.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final audioLabel = !_snapshot.connected
        ? 'OFFLINE'
        : (_snapshot.audioReady
              ? 'AUDIO LIVE'
              : (_snapshot.audioHeadless ? 'HEADLESS CLOCK' : 'AUDIO INIT'));
    final audioColor = !_snapshot.connected
        ? StudioColors.coral
        : (_snapshot.audioReady ? StudioColors.emerald : StudioColors.amber);

    return Scaffold(
      body: Column(
        children: [
          // Persistent top studio transport bar
          Container(
            height: 54,
            padding: const EdgeInsets.symmetric(horizontal: 14),
            decoration: const BoxDecoration(
              color: StudioColors.chassis,
              border: Border(bottom: BorderSide(color: StudioColors.border)),
            ),
            child: Row(
              children: [
                Image.asset(
                  'assets/icon/dj_brain_icon.png',
                  width: 26,
                  height: 26,
                  errorBuilder: (_, _, _) => const Icon(Icons.graphic_eq, color: StudioColors.cyan),
                ),
                const SizedBox(width: 10),
                const Text(
                  'DJ BRAIN STUDIO',
                  style: TextStyle(
                    color: StudioColors.textPrimary,
                    fontSize: 13.5,
                    fontWeight: FontWeight.w800,
                    letterSpacing: 1.0,
                  ),
                ),
                const SizedBox(width: 12),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                  decoration: BoxDecoration(
                    color: audioColor.withValues(alpha: 0.14),
                    borderRadius: BorderRadius.circular(20),
                    border: Border.all(color: audioColor.withValues(alpha: 0.45)),
                  ),
                  child: Text(
                    audioLabel,
                    style: TextStyle(
                      color: audioColor,
                      fontSize: 10,
                      fontWeight: FontWeight.w800,
                      letterSpacing: 0.5,
                    ),
                  ),
                ),
                const SizedBox(width: 18),
                Text(
                  'MASTER ${_snapshot.masterBpm.toStringAsFixed(1)} BPM',
                  style: kMonoStat.copyWith(color: StudioColors.amber),
                ),
                const SizedBox(width: 8),
                SizedBox(
                  width: 110,
                  child: Slider(
                    value: _snapshot.masterBpm.clamp(60, 180),
                    min: 60,
                    max: 180,
                    onChanged: (v) => _engine.invoke({'cmd': 'master_bpm', 'bpm': v}),
                  ),
                ),
                const Spacer(),
                Flexible(
                  child: Text(
                    _snapshot.statusMessage,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: StudioColors.textSecondary, fontSize: 11.5),
                  ),
                ),
                const SizedBox(width: 14),
                LedMeter(peakL: _snapshot.masterPeakL, peakR: _snapshot.masterPeakR, height: 28),
                const SizedBox(width: 10),
                OutlinedButton.icon(
                  onPressed: () => _engine.invoke({'cmd': 'stop_all'}),
                  icon: const Icon(Icons.stop_rounded, size: 16, color: StudioColors.coral),
                  label: const Text('Stop All', style: TextStyle(fontSize: 11.5)),
                ),
              ],
            ),
          ),

          // Main 6-Tab Rail + Active Workspace
          Expanded(
            child: Row(
              children: [
                NavigationRail(
                  selectedIndex: _tab,
                  backgroundColor: StudioColors.chassis,
                  indicatorColor: StudioColors.cyan.withValues(alpha: 0.18),
                  labelType: NavigationRailLabelType.all,
                  onDestinationSelected: (i) => setState(() => _tab = i),
                  destinations: const [
                    NavigationRailDestination(
                      icon: Icon(Icons.tune_rounded),
                      selectedIcon: Icon(Icons.tune_rounded, color: StudioColors.cyan),
                      label: Text('Decks', style: TextStyle(fontSize: 10.5)),
                    ),
                    NavigationRailDestination(
                      icon: Icon(Icons.view_timeline_rounded),
                      selectedIcon: Icon(Icons.view_timeline_rounded, color: StudioColors.cyan),
                      label: Text('Timeline', style: TextStyle(fontSize: 10.5)),
                    ),
                    NavigationRailDestination(
                      icon: Icon(Icons.library_music_rounded),
                      selectedIcon: Icon(Icons.library_music_rounded, color: StudioColors.cyan),
                      label: Text('Library', style: TextStyle(fontSize: 10.5)),
                    ),
                    NavigationRailDestination(
                      icon: Icon(Icons.insights_rounded),
                      selectedIcon: Icon(Icons.insights_rounded, color: StudioColors.cyan),
                      label: Text('DNA', style: TextStyle(fontSize: 10.5)),
                    ),
                    NavigationRailDestination(
                      icon: Icon(Icons.auto_awesome_rounded),
                      selectedIcon: Icon(Icons.auto_awesome_rounded, color: StudioColors.cyan),
                      label: Text('Architect', style: TextStyle(fontSize: 10.5)),
                    ),
                    NavigationRailDestination(
                      icon: Icon(Icons.hub_rounded),
                      selectedIcon: Icon(Icons.hub_rounded, color: StudioColors.cyan),
                      label: Text('Export/MCP', style: TextStyle(fontSize: 10.5)),
                    ),
                  ],
                ),
                const VerticalDivider(width: 1, color: StudioColors.border),
                Expanded(
                  child: IndexedStack(
                    index: _tab,
                    children: [
                      DecksTimelineView(
                        engine: _engine,
                        snapshot: _snapshot,
                        tracks: _tracks,
                        waveforms: _waveforms,
                        onRefreshTracks: () => _refreshTracks(''),
                        onLoadToDeck: _loadToDeck,
                      ),
                      ArrangementTimelineView(
                        engine: _engine,
                        snapshot: _snapshot,
                        tracks: _tracks,
                        project: _activeProject ?? _activePlan?.project,
                        onProjectChanged: (proj) {
                          setState(() => _activeProject = proj);
                        },
                      ),
                      LibraryView(
                        engine: _engine,
                        snapshot: _snapshot,
                        tracks: _tracks,
                        onRefreshTracks: _refreshTracks,
                        onLoadToDeck: _loadToDeck,
                      ),
                      SonicDnaView(
                        engine: _engine,
                        tracks: _tracks,
                        dna: _dna,
                        onLoadToDeck: _loadToDeck,
                      ),
                      ArchitectView(
                        engine: _engine,
                        tracks: _tracks,
                        onPlanReady: (plan) => setState(() {
                          _activePlan = plan;
                          _activeProject = plan.project;
                        }),
                        onLoadToDeck: _loadToDeck,
                        onOpenInTimeline: () {
                          final p = _activeProject ?? _activePlan?.project;
                          if (p != null) {
                            _engine.invoke({'cmd': 'timeline_load', 'project': p.toJson()});
                          }
                          setState(() => _tab = 1);
                        },
                      ),
                      ExportMcpView(
                        engine: _engine,
                        snapshot: _snapshot,
                        activePlan: _activePlan,
                        activeProject: _activeProject ?? _activePlan?.project,
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
