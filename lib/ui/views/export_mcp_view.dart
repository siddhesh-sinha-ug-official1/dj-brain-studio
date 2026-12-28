import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../data/services/studio_engine_service.dart';
import '../../domain/models/mix_project.dart';
import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';

class ExportMcpView extends StatefulWidget {
  const ExportMcpView({
    super.key,
    required this.engine,
    required this.snapshot,
    required this.activePlan,
    this.activeProject,
  });

  final StudioEngineService engine;
  final EngineSnapshotView snapshot;
  final SetPlanView? activePlan;
  final MixProjectModel? activeProject;

  @override
  State<ExportMcpView> createState() => _ExportMcpViewState();
}

class _ExportMcpViewState extends State<ExportMcpView> {
  final TextEditingController _hibyCtrl = TextEditingController(text: r'a:\Tracks\');
  bool _perf16Cue = true;
  String _selectedClient = 'antigravity';
  bool _includeDbArg = false;
  String _feedback = '';

  static const _clients = [
    ('antigravity', 'Antigravity', 'Global mcp_config.json'),
    ('claude-code', 'Claude Code', '~/.claude.json'),
    ('claude-desktop', 'Claude Desktop', 'claude_desktop_config.json'),
    ('codex', 'Codex CLI', '~/.codex/config.toml'),
    ('cursor', 'Cursor', '~/.cursor/mcp.json'),
  ];

  @override
  void dispose() {
    _hibyCtrl.dispose();
    super.dispose();
  }

  void _runExport(String format, String defaultName) {
    final picked = widget.engine.invoke({
      'cmd': 'pick_save_file',
      'title': 'Export $format',
      'default_name': defaultName,
    });
    final outPath = picked['path'] as String?;
    if (outPath == null || outPath.isEmpty) return;
    final res = widget.engine.invoke({
      'cmd': 'export_library',
      'format': format,
      'out_path': outPath,
      'performance_16cue': _perf16Cue,
      'hiby_prefix': _hibyCtrl.text.trim(),
    });
    setState(() {
      _feedback = res['ok'] == true
          ? 'Exported $format -> $outPath'
          : 'Export failed: ${res['error'] ?? 'unknown error'}';
    });
  }

  void _renderMix() {
    final proj = widget.activeProject ?? widget.activePlan?.project;
    if (proj == null) return;
    final picked = widget.engine.invoke({
      'cmd': 'pick_save_file',
      'title': 'Render Master Mix WAV',
      'default_name': 'dj_brain_mix.wav',
    });
    final outPath = picked['path'] as String?;
    if (outPath == null || outPath.isEmpty) return;
    final res = widget.engine.invoke({
      'cmd': 'render_mix',
      'project': proj.toJson(),
      'out_path': outPath,
    });
    setState(() {
      _feedback = res['ok'] == true
          ? 'Offline render started -> $outPath'
          : 'Render error: ${res['error'] ?? 'unknown error'}';
    });
  }

  void _installMcp(String client) {
    final res = widget.engine.invoke({
      'cmd': 'install_mcp',
      'client': client,
      'dry_run': false,
      'use_db': _includeDbArg,
    });
    if (res['ok'] == true) {
      final reports = res['reports'] as List<dynamic>? ?? const [];
      final targetPath = reports.isNotEmpty
          ? ((reports.first as Map<String, dynamic>)['config_path'] ?? '')
          : '';
      setState(() {
        _feedback =
            'Connected dj-brain MCP to $client ($targetPath). Refresh or restart $client to load all 11 tools.';
      });
    } else {
      setState(() => _feedback = 'Install failed: ${res['error'] ?? 'unknown error'}');
    }
  }

  String _tomlEscape(String s) => s.replaceAll(r'\', r'\\').replaceAll('"', r'\"');

  String _buildClientSnippet(String cliPath, String dbPath) {
    final args = <String>[
      'mcp',
      if (_includeDbArg && dbPath.isNotEmpty) ...['--db', dbPath],
    ];
    if (_selectedClient == 'codex') {
      final argsToml = args.map((a) => '"${_tomlEscape(a)}"').join(', ');
      return '[mcp_servers.dj-brain]\ncommand = "${_tomlEscape(cliPath)}"\nargs = [$argsToml]';
    }
    return const JsonEncoder.withIndent('  ').convert({
      'mcpServers': {
        'dj-brain': {
          'command': cliPath,
          'args': args,
        },
      },
    });
  }

  void _copy(String label, String text) {
    Clipboard.setData(ClipboardData(text: text));
    setState(() => _feedback = 'Copied $label config to clipboard.');
  }

  @override
  Widget build(BuildContext context) {
    final cliPath = widget.engine.resolveCliPath();
    final dbPath = widget.snapshot.dbPath;
    final activeProj = widget.activeProject ?? widget.activePlan?.project;
    final snippet = _buildClientSnippet(cliPath, dbPath);
    final clientMeta = _clients.firstWhere((c) => c.$1 == _selectedClient);
    final cliSnippet =
        '"$cliPath" scan "<folder-or-tracks.zip>"\n"$cliPath" architect --minutes 60 --archetype balanced\n"$cliPath" install-mcp --client $_selectedClient';

    return SingleChildScrollView(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (_feedback.isNotEmpty)
            Container(
              width: double.infinity,
              margin: const EdgeInsets.only(bottom: 12),
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              decoration: BoxDecoration(
                color: StudioColors.cyan.withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: StudioColors.cyan.withValues(alpha: 0.4)),
              ),
              child: Text(_feedback, style: const TextStyle(color: StudioColors.textPrimary, fontSize: 12)),
            ),

          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // Exporters & Offline Render
              Expanded(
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
                      const Text('LIBRARY EXPORTERS & OFFLINE RENDER', style: _labelStyle),
                      const SizedBox(height: 10),
                      Material(
                        type: MaterialType.transparency,
                        child: SwitchListTile(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: const Text('Export full 16 performance cues (A–P)', style: TextStyle(fontSize: 12.5)),
                          subtitle: const Text(
                            'Turn off for standard 8 hot cues (A–H).',
                            style: TextStyle(fontSize: 11, color: StudioColors.textSecondary),
                          ),
                          value: _perf16Cue,
                          onChanged: (v) => setState(() => _perf16Cue = v),
                        ),
                      ),
                      const SizedBox(height: 6),
                      Row(
                        children: [
                          const Text('HiBy / DAP prefix:', style: TextStyle(color: StudioColors.textSecondary, fontSize: 12)),
                          const SizedBox(width: 10),
                          Expanded(
                            child: TextField(
                              controller: _hibyCtrl,
                              style: const TextStyle(fontSize: 12),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 12),
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: [
                          FilledButton.icon(
                            onPressed: () => _runExport('rekordbox-xml', 'rekordbox_export.xml'),
                            icon: const Icon(Icons.code_rounded, size: 16),
                            label: const Text('Rekordbox / djay XML'),
                          ),
                          OutlinedButton.icon(
                            onPressed: () => _runExport('xlsx', 'DJ_Synergy_Matrix.xlsx'),
                            icon: const Icon(Icons.grid_on_rounded, size: 16),
                            label: const Text('Synergy Excel (.xlsx)'),
                          ),
                          OutlinedButton.icon(
                            onPressed: () => _runExport('m3u8', 'dj_playlist.m3u8'),
                            icon: const Icon(Icons.queue_music_rounded, size: 16),
                            label: const Text('M3U8 Playlist'),
                          ),
                          OutlinedButton.icon(
                            onPressed: () => _runExport('hiby', 'hiby_library.m3u'),
                            icon: const Icon(Icons.sd_card_rounded, size: 16),
                            label: const Text('HiBy DAP (.m3u)'),
                          ),
                          OutlinedButton.icon(
                            onPressed: () => _runExport('csv', 'dj_catalog.csv'),
                            icon: const Icon(Icons.table_rows_rounded, size: 16),
                            label: const Text('CSV Catalog'),
                          ),
                        ],
                      ),
                      const Divider(height: 24, color: StudioColors.border),
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              activeProj == null
                                  ? 'Generate a set in Architect or build one in Timeline to render WAV.'
                                  : 'Active project ready: "${activeProj.title}" (${activeProj.clips.length} clips)',
                              style: const TextStyle(color: StudioColors.textSecondary, fontSize: 12),
                            ),
                          ),
                          FilledButton.tonalIcon(
                            onPressed: (activeProj == null || widget.snapshot.renderRunning) ? null : _renderMix,
                            icon: const Icon(Icons.album_rounded, size: 16),
                            label: Text(widget.snapshot.renderRunning ? 'Rendering...' : 'Render Mix WAV'),
                          ),
                        ],
                      ),
                      if (widget.snapshot.renderRunning) ...[
                        const SizedBox(height: 8),
                        LinearProgressIndicator(
                          value: (widget.snapshot.renderProgressPct / 100.0).clamp(0.0, 1.0),
                          color: StudioColors.amber,
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 14),
              // MCP & CLI Connect Card
              Expanded(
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
                      const Text(
                        'MCP SERVER & AGENT CONNECT (11 TOOLS · FOLDERS & .ZIP)',
                        style: _labelStyle,
                      ),
                      const SizedBox(height: 8),
                      const Text(
                        'dj-brain.exe ships beside this studio as a standalone CLI and stdio MCP server exposing 11 DJ tools (scan folder/.zip, search, sonic DNA, synergy, architect, edit grid, audition, read/save MixProject, render WAV, export).',
                        style: TextStyle(color: StudioColors.textSecondary, fontSize: 12),
                      ),
                      const SizedBox(height: 10),
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: _clients.map((c) {
                          final active = c.$1 == _selectedClient;
                          return ChoiceChip(
                            label: Text(c.$2, style: const TextStyle(fontSize: 11)),
                            selected: active,
                            onSelected: (_) => setState(() => _selectedClient = c.$1),
                          );
                        }).toList(),
                      ),
                      const SizedBox(height: 6),
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              'Target: ${clientMeta.$3}',
                              style: const TextStyle(color: StudioColors.textMuted, fontSize: 11),
                            ),
                          ),
                          Material(
                            type: MaterialType.transparency,
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Checkbox(
                                  value: _includeDbArg,
                                  visualDensity: VisualDensity.compact,
                                  onChanged: (v) => setState(() => _includeDbArg = v ?? false),
                                ),
                                const Text(
                                  'Pin active DB',
                                  style: TextStyle(color: StudioColors.textSecondary, fontSize: 11),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                      Container(
                        width: double.infinity,
                        padding: const EdgeInsets.all(10),
                        decoration: BoxDecoration(
                          color: StudioColors.bg,
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(color: StudioColors.border),
                        ),
                        child: SelectableText(
                          snippet,
                          style: const TextStyle(fontFamily: 'monospace', fontSize: 11, color: StudioColors.cyan),
                        ),
                      ),
                      const SizedBox(height: 8),
                      Wrap(
                        spacing: 8,
                        runSpacing: 6,
                        children: [
                          FilledButton.icon(
                            onPressed: widget.snapshot.connected ? () => _installMcp(_selectedClient) : null,
                            icon: const Icon(Icons.cable_rounded, size: 15),
                            label: Text('Connect ${clientMeta.$2}'),
                          ),
                          FilledButton.tonalIcon(
                            onPressed: () => _copy('${clientMeta.$2} MCP', snippet),
                            icon: const Icon(Icons.copy_rounded, size: 15),
                            label: const Text('Copy Config'),
                          ),
                          OutlinedButton.icon(
                            onPressed: () => _copy('CLI', cliSnippet),
                            icon: const Icon(Icons.terminal_rounded, size: 15),
                            label: const Text('Copy CLI Quick Start'),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 14),
          // License & Legal Notice
          Container(
            width: double.infinity,
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              color: StudioColors.card,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: StudioColors.border),
            ),
            child: const Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('LICENSE & OWNERSHIP', style: _labelStyle),
                SizedBox(height: 6),
                Text(
                  'DJ Brain Studio v1.0.0 — Copyright (C) 2026 Siddhesh Sinha (@siddhesh-sinha-ug-official1). '
                  'Dual-licensed under GNU AGPL-3.0 with the User Music, Mix & Playlist Output Exception (LICENSE-EXCEPTIONS.md) '
                  'or a Commercial License. All music files, rendered mixes, XML/M3U/XLSX exports, and local SQLite databases remain 100% yours.',
                  style: TextStyle(color: StudioColors.textSecondary, fontSize: 11.5),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

const TextStyle _labelStyle = TextStyle(
  color: StudioColors.textMuted,
  fontSize: 10,
  fontWeight: FontWeight.w700,
  letterSpacing: 0.6,
);
