import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';

/// Vertical-drag hardware rotary knob with center detent, double-tap reset, and LED arc.
class RotaryKnob extends StatelessWidget {
  const RotaryKnob({
    super.key,
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.onChanged,
    this.defaultValue = 0.0,
    this.accent = StudioColors.cyan,
    this.size = 38,
    this.bipolar = true,
    this.killed = false,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final double defaultValue;
  final Color accent;
  final double size;
  final bool bipolar;
  final bool killed;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    final norm = ((value - min) / (max - min).clamp(1e-6, 1e9)).clamp(0.0, 1.0);
    return GestureDetector(
      onVerticalDragUpdate: (d) {
        final range = max - min;
        final next = (value - (d.delta.dy / 110.0) * range).clamp(min, max);
        onChanged(next);
      },
      onDoubleTap: () => onChanged(defaultValue),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox(
            width: size,
            height: size,
            child: CustomPaint(
              painter: _KnobPainter(
                norm: norm,
                accent: killed ? StudioColors.coral : accent,
                bipolar: bipolar,
                killed: killed,
              ),
            ),
          ),
          const SizedBox(height: 2),
          Text(
            label,
            style: TextStyle(
              color: killed ? StudioColors.coral : StudioColors.textMuted,
              fontSize: 8.5,
              fontWeight: FontWeight.w800,
              letterSpacing: 0.4,
            ),
          ),
        ],
      ),
    );
  }
}

class _KnobPainter extends CustomPainter {
  const _KnobPainter({
    required this.norm,
    required this.accent,
    required this.bipolar,
    required this.killed,
  });

  final double norm;
  final Color accent;
  final bool bipolar;
  final bool killed;

  @override
  void paint(Canvas canvas, Size size) {
    final c = Offset(size.width / 2, size.height / 2);
    final r = math.min(size.width, size.height) * 0.44;
    const startAng = math.pi * 0.75; // 135°
    const sweep = math.pi * 1.5; // 270°
    final arcRect = Rect.fromCircle(center: c, radius: r);

    // Track groove
    canvas.drawArc(
      arcRect,
      startAng,
      sweep,
      false,
      Paint()
        ..color = StudioColors.bg
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3.2
        ..strokeCap = StrokeCap.round,
    );

    // Active arc
    final valAng = startAng + norm * sweep;
    if (bipolar) {
      const midAng = startAng + sweep * 0.5;
      canvas.drawArc(
        arcRect,
        midAng,
        valAng - midAng,
        false,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3.2
          ..strokeCap = StrokeCap.round,
      );
    } else {
      canvas.drawArc(
        arcRect,
        startAng,
        norm * sweep,
        false,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3.2
          ..strokeCap = StrokeCap.round,
      );
    }

    // Metallic cap
    final capR = r * 0.72;
    canvas.drawCircle(
      c,
      capR,
      Paint()
        ..shader = const RadialGradient(
          colors: [Color(0xFF2D384F), Color(0xFF141924)],
          center: Alignment(-0.3, -0.3),
        ).createShader(Rect.fromCircle(center: c, radius: capR)),
    );
    canvas.drawCircle(
      c,
      capR,
      Paint()
        ..color = killed ? StudioColors.coral.withValues(alpha: 0.7) : StudioColors.border
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0,
    );

    // Pointer indicator
    final tip = c + Offset(math.cos(valAng) * (capR - 2), math.sin(valAng) * (capR - 2));
    final inner = c + Offset(math.cos(valAng) * (capR * 0.25), math.sin(valAng) * (capR * 0.25));
    canvas.drawLine(
      inner,
      tip,
      Paint()
        ..color = killed ? StudioColors.coral : StudioColors.textPrimary
        ..strokeWidth = 2.0
        ..strokeCap = StrokeCap.round,
    );
  }

  @override
  bool shouldRepaint(covariant _KnobPainter old) =>
      old.norm != norm || old.accent != accent || old.killed != killed;
}

/// Spinning CDJ / vinyl jogwheel with beat-phase strobe rim, grooves, and nudge drag.
class VinylJogwheel extends StatelessWidget {
  const VinylJogwheel({
    super.key,
    required this.size,
    required this.accent,
    required this.playing,
    required this.loading,
    required this.playheadSec,
    required this.bpm,
    required this.rate,
    required this.beatPhase,
    required this.camelotKey,
    required this.onTogglePlay,
    required this.onNudge,
  });

  final double size;
  final Color accent;
  final bool playing;
  final bool loading;
  final double playheadSec;
  final double bpm;
  final double rate;
  final double beatPhase;
  final String camelotKey;
  final VoidCallback onTogglePlay;
  final ValueChanged<double> onNudge;

  @override
  Widget build(BuildContext context) {
    // 33 1/3 RPM platter angle synchronized to playhead position.
    final angleRad = playheadSec * (33.333 / 60.0) * math.pi * 2.0 * rate;
    return GestureDetector(
      onTap: onTogglePlay,
      onHorizontalDragUpdate: (d) => onNudge((d.delta.dx * 0.004).clamp(-0.06, 0.06)),
      onHorizontalDragEnd: (_) => onNudge(0.0),
      onHorizontalDragCancel: () => onNudge(0.0),
      child: SizedBox(
        width: size,
        height: size,
        child: CustomPaint(
          painter: _JogPainter(
            angleRad: angleRad,
            accent: accent,
            playing: playing,
            beatPhase: beatPhase,
          ),
          child: Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (loading)
                  SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(strokeWidth: 2, color: accent),
                  )
                else ...[
                  Text(
                    bpm > 0 ? (bpm * rate).toStringAsFixed(1) : '--.-',
                    style: kMonoStat.copyWith(
                      color: playing ? accent : StudioColors.textPrimary,
                      fontSize: size * 0.145,
                      fontWeight: FontWeight.w800,
                    ),
                  ),
                  Text(
                    camelotKey.isEmpty ? 'BPM' : camelotKey,
                    style: TextStyle(
                      color: StudioColors.textSecondary,
                      fontSize: size * 0.09,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _JogPainter extends CustomPainter {
  const _JogPainter({
    required this.angleRad,
    required this.accent,
    required this.playing,
    required this.beatPhase,
  });

  final double angleRad;
  final Color accent;
  final bool playing;
  final double beatPhase;

  @override
  void paint(Canvas canvas, Size size) {
    final c = Offset(size.width / 2, size.height / 2);
    final r = math.min(size.width, size.height) * 0.48;

    // Outer LED ring
    canvas.drawCircle(
      c,
      r,
      Paint()
        ..color = StudioColors.bg
        ..style = PaintingStyle.fill,
    );
    canvas.drawCircle(
      c,
      r,
      Paint()
        ..color = playing ? accent.withValues(alpha: 0.30) : StudioColors.border
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3.0,
    );

    // Beat-phase progress arc on rim
    if (playing) {
      canvas.drawArc(
        Rect.fromCircle(center: c, radius: r),
        -math.pi / 2,
        beatPhase.clamp(0.0, 1.0) * math.pi * 2.0,
        false,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3.0
          ..strokeCap = StrokeCap.round,
      );
    }

    // Concentric vinyl grooves
    for (final frac in [0.84, 0.74, 0.64, 0.54]) {
      canvas.drawCircle(
        c,
        r * frac,
        Paint()
          ..color = Colors.white.withValues(alpha: 0.045)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.8,
      );
    }

    // Rotating platter needle marker
    final markerStart = c + Offset(math.cos(angleRad) * (r * 0.46), math.sin(angleRad) * (r * 0.46));
    final markerEnd = c + Offset(math.cos(angleRad) * (r * 0.90), math.sin(angleRad) * (r * 0.90));
    canvas.drawLine(
      markerStart,
      markerEnd,
      Paint()
        ..color = accent
        ..strokeWidth = 2.6
        ..strokeCap = StrokeCap.round,
    );
    canvas.drawCircle(markerEnd, 2.8, Paint()..color = Colors.white);

    // Inner display hub
    canvas.drawCircle(
      c,
      r * 0.44,
      Paint()
        ..color = StudioColors.chassis
        ..style = PaintingStyle.fill,
    );
    canvas.drawCircle(
      c,
      r * 0.44,
      Paint()
        ..color = StudioColors.border
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2,
    );
  }

  @override
  bool shouldRepaint(covariant _JogPainter old) =>
      old.angleRad != angleRad || old.playing != playing || old.beatPhase != beatPhase;
}

/// Horizontal centered beat-phase alignment meter (Rekordbox / Serato style).
class PhaseMeterBar extends StatelessWidget {
  const PhaseMeterBar({
    super.key,
    required this.decks,
    required this.masterDeck,
  });

  final List<DeckSnapshotView> decks;
  final int masterDeck;

  @override
  Widget build(BuildContext context) {
    final activeFollowers = <int>[];
    for (var i = 0; i < decks.length; i++) {
      if (decks[i].loaded && i != masterDeck) activeFollowers.add(i);
    }
    final primaryFollower = activeFollowers.isNotEmpty ? decks[activeFollowers.first] : null;
    final offset = primaryFollower?.phaseOffsetBeats ?? 0.0;
    final locked = primaryFollower != null && primaryFollower.syncEnabled && offset.abs() < 0.035;

    return Container(
      height: 22,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: StudioColors.bg,
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: StudioColors.border),
      ),
      child: Row(
        children: [
          Text(
            masterDeck >= 0 ? 'MASTER D${masterDeck + 1}' : 'FREE CLOCK',
            style: const TextStyle(color: StudioColors.amber, fontSize: 9.5, fontWeight: FontWeight.w800),
          ),
          const SizedBox(width: 10),
          Expanded(
            child: CustomPaint(
              size: const Size(double.infinity, 14),
              painter: _PhasePainter(
                decks: decks,
                masterDeck: masterDeck,
              ),
            ),
          ),
          const SizedBox(width: 10),
          Text(
            locked
                ? 'LOCKED'
                : (primaryFollower == null
                      ? 'PHASE READY'
                      : '${offset >= 0 ? "+" : ""}${offset.toStringAsFixed(2)} b'),
            style: TextStyle(
              color: locked ? StudioColors.emerald : StudioColors.textSecondary,
              fontSize: 9.5,
              fontWeight: FontWeight.w800,
              fontFeatures: const [FontFeature.tabularFigures()],
            ),
          ),
        ],
      ),
    );
  }
}

class _PhasePainter extends CustomPainter {
  const _PhasePainter({required this.decks, required this.masterDeck});
  final List<DeckSnapshotView> decks;
  final int masterDeck;

  @override
  void paint(Canvas canvas, Size size) {
    final midX = size.width * 0.5;
    final midY = size.height * 0.5;

    // Subtle scale ticks
    final tickPaint = Paint()..color = StudioColors.border..strokeWidth = 1.0;
    for (final f in [-0.5, -0.25, 0.25, 0.5]) {
      final x = midX + f * size.width * 0.9;
      canvas.drawLine(Offset(x, 2), Offset(x, size.height - 2), tickPaint);
    }
    canvas.drawLine(
      Offset(midX, 0),
      Offset(midX, size.height),
      Paint()..color = StudioColors.amber..strokeWidth = 2.0,
    );

    for (var i = 0; i < decks.length; i++) {
      final d = decks[i];
      if (!d.loaded || i == masterDeck) continue;
      final x = (midX + d.phaseOffsetBeats.clamp(-0.5, 0.5) * size.width * 0.9).clamp(2.0, size.width - 2.0);
      final col = StudioColors.deckAccents[i];
      canvas.drawRRect(
        RRect.fromRectAndRadius(Rect.fromCenter(center: Offset(x, midY), width: 6, height: size.height - 2), const Radius.circular(2)),
        Paint()..color = col,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _PhasePainter old) => true;
}

/// Scrolling zoomed RGB 3-band parallel waveform with beat ticks, downbeat bars, loops & cues.
class ScrollingParallelWaveformPainter extends CustomPainter {
  const ScrollingParallelWaveformPainter({
    required this.waveform,
    required this.waveformHz,
    required this.playheadSec,
    required this.windowSec,
    required this.bpm,
    required this.firstBeatSec,
    required this.firstDownbeatSec,
    required this.accent,
    required this.hotCues,
    required this.loopEnabled,
    required this.loopStartSec,
    required this.loopEndSec,
  });

  final Uint8List? waveform;
  final double waveformHz;
  final double playheadSec;
  final double windowSec;
  final double bpm;
  final double firstBeatSec;
  final double firstDownbeatSec;
  final Color accent;
  final Map<String, double> hotCues;
  final bool loopEnabled;
  final double loopStartSec;
  final double loopEndSec;

  @override
  void paint(Canvas canvas, Size size) {
    final bg = Rect.fromLTWH(0, 0, size.width, size.height);
    canvas.drawRect(bg, Paint()..color = StudioColors.bg);

    final halfWin = windowSec * 0.5;
    final tStart = playheadSec - halfWin;
    final tEnd = playheadSec + halfWin;
    final midY = size.height * 0.52;
    final maxAmp = size.height * 0.42;

    double secToX(double t) => ((t - tStart) / windowSec) * size.width;

    // Loop shading
    if (loopEnabled && loopEndSec > loopStartSec) {
      final lx0 = secToX(loopStartSec).clamp(0.0, size.width);
      final lx1 = secToX(loopEndSec).clamp(0.0, size.width);
      if (lx1 > lx0) {
        canvas.drawRect(
          Rect.fromLTRB(lx0, 0, lx1, size.height),
          Paint()..color = StudioColors.emerald.withValues(alpha: 0.18),
        );
      }
    }

    // Center axis hairline
    canvas.drawLine(
      Offset(0, midY),
      Offset(size.width, midY),
      Paint()..color = Colors.white.withValues(alpha: 0.08),
    );

    // RGB 3-band scrolling bars
    final wf = waveform;
    if (wf != null && wf.length >= 16) {
      final totalBins = wf.length ~/ 16;
      const pxStep = 2.0;
      for (var x = 0.0; x < size.width; x += pxStep) {
        final t = tStart + (x / size.width) * windowSec;
        if (t < 0) continue;
        final bin = (t * waveformHz).round();
        if (bin < 0 || bin >= totalBins) continue;
        final off = bin * 16;
        final lo = (wf[off] + wf[off + 1] + wf[off + 2] + wf[off + 3]) / (4.0 * 255.0);
        final mid = (wf[off + 4] + wf[off + 5] + wf[off + 6] + wf[off + 7] + wf[off + 8] + wf[off + 9]) / (6.0 * 255.0);
        final hi = (wf[off + 10] + wf[off + 11] + wf[off + 12] + wf[off + 13] + wf[off + 14] + wf[off + 15]) / (6.0 * 255.0);
        // High frequency (crisp blue layer)
        final hh = (hi * maxAmp * 1.15).clamp(0.0, maxAmp);
        if (hh > 1.0) {
          canvas.drawLine(
            Offset(x, midY - hh),
            Offset(x, midY + hh),
            Paint()..color = const Color(0xFF4CA8FF).withValues(alpha: 0.55)..strokeWidth = 1.6,
          );
        }
        // Mid frequency (emerald/cyan)
        final mh = (mid * maxAmp * 1.05).clamp(0.0, maxAmp);
        if (mh > 1.0) {
          canvas.drawLine(
            Offset(x, midY - mh),
            Offset(x, midY + mh),
            Paint()..color = const Color(0xFF2ED6B5).withValues(alpha: 0.72)..strokeWidth = 1.6,
          );
        }
        // Low/Sub frequency (warm crimson/amber punch)
        final lh = (lo * maxAmp).clamp(0.0, maxAmp);
        if (lh > 1.0) {
          canvas.drawLine(
            Offset(x, midY - lh),
            Offset(x, midY + lh),
            Paint()..color = const Color(0xFFFF5C5C).withValues(alpha: 0.90)..strokeWidth = 1.6,
          );
        }
      }
    }

    // Beatgrid & downbeat markers
    if (bpm > 20) {
      final beatSec = 60.0 / bpm;
      final firstBeatIdx = ((tStart - firstBeatSec) / beatSec).floor();
      final lastBeatIdx = ((tEnd - firstBeatSec) / beatSec).ceil();
      final tp = TextPainter(textDirection: TextDirection.ltr);
      for (var b = firstBeatIdx; b <= lastBeatIdx; b++) {
        final t = firstBeatSec + b * beatSec;
        if (t < 0) continue;
        final x = secToX(t);
        if (x < 0 || x > size.width) continue;
        final beatsFromDown = ((t - firstDownbeatSec) / beatSec).round();
        final isDownbeat = beatsFromDown % 4 == 0;
        canvas.drawLine(
          Offset(x, 0),
          Offset(x, size.height),
          Paint()
            ..color = isDownbeat
                ? StudioColors.coral.withValues(alpha: 0.85)
                : Colors.white.withValues(alpha: 0.25)
            ..strokeWidth = isDownbeat ? 1.5 : 0.75,
        );
        if (isDownbeat) {
          final barNum = (beatsFromDown ~/ 4) + 1;
          tp.text = TextSpan(
            text: '$barNum',
            style: const TextStyle(color: StudioColors.coral, fontSize: 8.5, fontWeight: FontWeight.w800),
          );
          tp.layout();
          tp.paint(canvas, Offset(x + 2, 1));
        }
      }
    }

    // Hot cue pins
    hotCues.forEach((slot, tSec) {
      final x = secToX(tSec);
      if (x < -10 || x > size.width + 10) return;
      canvas.drawLine(
        Offset(x, 0),
        Offset(x, size.height),
        Paint()..color = StudioColors.amber.withValues(alpha: 0.8)..strokeWidth = 1.4,
      );
      canvas.drawRect(
        Rect.fromLTWH(x, size.height - 12, 12, 12),
        Paint()..color = StudioColors.amber,
      );
      final tp = TextPainter(
        text: TextSpan(
          text: slot,
          style: const TextStyle(color: Colors.black, fontSize: 8, fontWeight: FontWeight.w900),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(x + 2.5, size.height - 11));
    });

    // Center playhead laser
    final px = size.width * 0.5;
    canvas.drawLine(
      Offset(px, 0),
      Offset(px, size.height),
      Paint()..color = Colors.white..strokeWidth = 2.0,
    );
    canvas.drawPath(
      Path()
        ..moveTo(px - 5, 0)
        ..lineTo(px + 5, 0)
        ..lineTo(px, 6)
        ..close(),
      Paint()..color = accent,
    );
  }

  @override
  bool shouldRepaint(covariant ScrollingParallelWaveformPainter old) =>
      old.playheadSec != playheadSec ||
      old.windowSec != windowSec ||
      old.waveform != waveform ||
      old.loopEnabled != loopEnabled ||
      old.bpm != bpm;
}

/// Full-track overview strip with phrase regions, cue dots, loop box, and playhead needle.
class OverviewStripPainter extends CustomPainter {
  const OverviewStripPainter({
    required this.waveform,
    required this.phrases,
    required this.hotCues,
    required this.durationSec,
    required this.playheadSec,
    required this.accent,
    required this.loopEnabled,
    required this.loopStartSec,
    required this.loopEndSec,
  });

  final Uint8List? waveform;
  final List<PhraseSegment> phrases;
  final Map<String, double> hotCues;
  final double durationSec;
  final double playheadSec;
  final Color accent;
  final bool loopEnabled;
  final double loopStartSec;
  final double loopEndSec;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRRect(
      RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(4)),
      Paint()..color = StudioColors.bg,
    );
    if (durationSec <= 0) return;

    for (final ph in phrases) {
      final x0 = (ph.startSec / durationSec).clamp(0.0, 1.0) * size.width;
      final x1 = (ph.endSec / durationSec).clamp(0.0, 1.0) * size.width;
      canvas.drawRect(
        Rect.fromLTRB(x0, 0, x1, size.height),
        Paint()..color = StudioColors.phraseColor(ph.label),
      );
    }

    final wf = waveform;
    if (wf != null && wf.length >= 16) {
      final bins = wf.length ~/ 16;
      final midY = size.height * 0.5;
      final cols = math.min(size.width.toInt(), bins);
      for (var px = 0; px < cols; px++) {
        final b = (px * bins / cols).floor().clamp(0, bins - 1);
        final off = b * 16;
        final lo = (wf[off] + wf[off + 1] + wf[off + 2] + wf[off + 3]) / (4 * 255.0);
        final hi = (wf[off + 10] + wf[off + 11] + wf[off + 12]) / (3 * 255.0);
        final amp = ((lo * 0.65 + hi * 0.35) * size.height * 0.44).clamp(1.0, size.height * 0.46);
        final x = px * (size.width / cols);
        canvas.drawLine(
          Offset(x, midY - amp),
          Offset(x, midY + amp),
          Paint()
            ..color = lo > hi
                ? const Color(0xFFFF686B).withValues(alpha: 0.78)
                : accent.withValues(alpha: 0.75)
            ..strokeWidth = 1.1,
        );
      }
    }

    if (loopEnabled && loopEndSec > loopStartSec) {
      final lx0 = (loopStartSec / durationSec).clamp(0.0, 1.0) * size.width;
      final lx1 = (loopEndSec / durationSec).clamp(0.0, 1.0) * size.width;
      canvas.drawRect(
        Rect.fromLTRB(lx0, 0, lx1, size.height),
        Paint()..color = StudioColors.emerald.withValues(alpha: 0.28),
      );
    }

    hotCues.forEach((_, sec) {
      final x = (sec / durationSec).clamp(0.0, 1.0) * size.width;
      canvas.drawRect(Rect.fromLTWH(x - 1, 0, 2, 5), Paint()..color = StudioColors.amber);
    });

    final px = (playheadSec / durationSec).clamp(0.0, 1.0) * size.width;
    canvas.drawLine(Offset(px, 0), Offset(px, size.height), Paint()..color = Colors.white..strokeWidth = 1.8);
  }

  @override
  bool shouldRepaint(covariant OverviewStripPainter old) =>
      old.playheadSec != playheadSec || old.waveform != waveform || old.loopEnabled != loopEnabled;
}
