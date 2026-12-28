import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../domain/models/track_models.dart';
import '../theme/studio_theme.dart';

/// Custom-painted 16-band colored waveform with 9-class phrase blocks, beatgrid ticks,
/// 16 hot-cue markers (A-P), and interactive scrub playhead.
class WaveformPainter extends CustomPainter {
  const WaveformPainter({
    required this.waveform,
    required this.phrases,
    required this.hotCues,
    required this.durationSec,
    required this.playheadSec,
    required this.bpm,
    required this.accent,
  });

  final Uint8List? waveform;
  final List<PhraseSegment> phrases;
  final Map<String, double> hotCues;
  final double durationSec;
  final double playheadSec;
  final double bpm;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final midY = h * 0.52;
    final dur = durationSec > 0 ? durationSec : 1.0;

    // 1. Background
    canvas.drawRRect(
      RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(6)),
      Paint()..color = const Color(0xFF0A0D13),
    );

    // 2. 9-class phrase overlay blocks
    for (final p in phrases) {
      final x0 = (p.startSec / dur).clamp(0.0, 1.0) * w;
      final x1 = (p.endSec / dur).clamp(0.0, 1.0) * w;
      if (x1 <= x0) continue;
      canvas.drawRect(
        Rect.fromLTRB(x0, 0, x1, h),
        Paint()..color = StudioColors.phraseColor(p.label),
      );
      if (x1 - x0 > 34) {
        final tp = TextPainter(
          text: TextSpan(
            text: p.label.toUpperCase(),
            style: const TextStyle(
              color: Color(0x99ECF1FA),
              fontSize: 8,
              fontWeight: FontWeight.w700,
              letterSpacing: 0.4,
            ),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        tp.paint(canvas, Offset(x0 + 3, 2));
      }
    }

    // 3. Beatgrid bar ticks
    if (bpm >= 40 && durationSec > 0) {
      final barSec = 240.0 / bpm;
      final gridPaint = Paint()
        ..color = Colors.white.withValues(alpha: 0.08)
        ..strokeWidth = 1;
      for (var t = 0.0; t < durationSec; t += barSec) {
        final x = (t / dur) * w;
        canvas.drawLine(Offset(x, 0), Offset(x, h), gridPaint);
      }
    }

    // 4. 16-band spectral waveform bars (low=coral, mid=amber, high=cyan)
    if (waveform != null && waveform!.length >= 16) {
      final nBins = waveform!.length ~/ 16;
      final pxCols = w.clamp(1, 900).toInt();
      final colW = w / pxCols;
      for (var col = 0; col < pxCols; col++) {
        final binIdx = ((col * nBins) ~/ pxCols).clamp(0, nBins - 1);
        final off = binIdx * 16;
        var lo = 0;
        var mid = 0;
        var hi = 0;
        for (var b = 0; b < 4; b++) {
          lo += waveform![off + b];
        }
        for (var b = 4; b < 10; b++) {
          mid += waveform![off + b];
        }
        for (var b = 10; b < 16; b++) {
          hi += waveform![off + b];
        }
        final loN = lo / (4.0 * 255.0);
        final midN = mid / (6.0 * 255.0);
        final hiN = hi / (6.0 * 255.0);
        final total = (loN * 0.50 + midN * 0.35 + hiN * 0.15).clamp(0.04, 1.0);
        final amp = total * (h * 0.42);
        final r = ((loN * 255 * 1.15) + (midN * 255 * 0.4)).clamp(40, 255).toInt();
        final g = ((midN * 210) + (hiN * 215)).clamp(70, 240).toInt();
        final b = ((hiN * 255 * 1.2) + (loN * 90)).clamp(90, 255).toInt();
        final x = col * colW;
        final color = Color.fromARGB(230, r, g, b);
        canvas.drawLine(
          Offset(x, midY - amp),
          Offset(x, midY + amp),
          Paint()
            ..color = color
            ..strokeWidth = (colW * 0.92).clamp(1.0, 2.5),
        );
      }
    } else {
      // Subtle idle baseline when deck is empty or awaiting scan
      canvas.drawLine(
        Offset(0, midY),
        Offset(w, midY),
        Paint()
          ..color = accent.withValues(alpha: 0.25)
          ..strokeWidth = 1,
      );
    }

    // 5. Hot cue markers (A-P)
    final cuePaint = Paint()
      ..color = StudioColors.amber.withValues(alpha: 0.85)
      ..strokeWidth = 1;
    hotCues.forEach((slot, sec) {
      final x = (sec / dur).clamp(0.0, 1.0) * w;
      canvas.drawLine(Offset(x, h - 14), Offset(x, h), cuePaint);
      final tp = TextPainter(
        text: TextSpan(
          text: slot,
          style: const TextStyle(
            color: StudioColors.amber,
            fontSize: 8,
            fontWeight: FontWeight.w800,
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset((x + 1).clamp(0, w - 8), h - 12));
    });

    // 6. Playhead cursor
    final px = (playheadSec / dur).clamp(0.0, 1.0) * w;
    canvas.drawLine(
      Offset(px, 0),
      Offset(px, h),
      Paint()
        ..color = Colors.white
        ..strokeWidth = 2,
    );
  }

  @override
  bool shouldRepaint(covariant WaveformPainter old) =>
      old.playheadSec != playheadSec ||
      old.waveform != waveform ||
      old.durationSec != durationSec ||
      old.phrases.length != phrases.length;
}

class LedMeter extends StatelessWidget {
  const LedMeter({super.key, required this.peakL, required this.peakR, this.height = 54});
  final double peakL;
  final double peakR;
  final double height;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: 14,
      height: height,
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [_bar(peakL), _bar(peakR)],
      ),
    );
  }

  Widget _bar(double level) {
    final norm = level.clamp(0.0, 1.0);
    final color = norm > 0.88
        ? StudioColors.coral
        : (norm > 0.65 ? StudioColors.amber : StudioColors.emerald);
    return Container(
      width: 5,
      height: height,
      decoration: BoxDecoration(
        color: const Color(0xFF0A0D13),
        borderRadius: BorderRadius.circular(2),
      ),
      alignment: Alignment.bottomCenter,
      child: FractionallySizedBox(
        heightFactor: norm,
        child: Container(
          decoration: BoxDecoration(
            color: color,
            borderRadius: BorderRadius.circular(2),
          ),
        ),
      ),
    );
  }
}

class EnergyWavePainter extends CustomPainter {
  const EnergyWavePainter({required this.steps});
  final List<SetStepView> steps;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    canvas.drawRRect(
      RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(8)),
      Paint()..color = const Color(0xFF0A0D13),
    );
    if (steps.isEmpty) return;

    // Reference grid lines
    final grid = Paint()..color = StudioColors.border;
    for (final frac in [0.25, 0.5, 0.75]) {
      final y = h * frac;
      canvas.drawLine(Offset(0, y), Offset(w, y), grid);
    }

    final targetPath = Path();
    final actualPath = Path();
    for (var i = 0; i < steps.length; i++) {
      final x = steps.length == 1 ? w * 0.5 : (i / (steps.length - 1)) * (w - 24) + 12;
      final ty = h - 14 - steps[i].targetEnergy.clamp(0.0, 1.0) * (h - 28);
      final ay = h - 14 - steps[i].energyScore.clamp(0.0, 1.0) * (h - 28);
      if (i == 0) {
        targetPath.moveTo(x, ty);
        actualPath.moveTo(x, ay);
      } else {
        targetPath.lineTo(x, ty);
        actualPath.lineTo(x, ay);
      }
      canvas.drawCircle(Offset(x, ay), 3.5, Paint()..color = StudioColors.cyan);
    }
    canvas.drawPath(
      targetPath,
      Paint()
        ..color = StudioColors.amber.withValues(alpha: 0.75)
        ..strokeWidth = 2
        ..style = PaintingStyle.stroke,
    );
    canvas.drawPath(
      actualPath,
      Paint()
        ..color = StudioColors.cyan
        ..strokeWidth = 2.5
        ..style = PaintingStyle.stroke,
    );
  }

  @override
  bool shouldRepaint(covariant EnergyWavePainter old) => old.steps != steps;
}
