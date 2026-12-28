import 'package:flutter/material.dart';

class StudioColors {
  static const Color bg = Color(0xFF0B0E14);
  static const Color chassis = Color(0xFF131822);
  static const Color card = Color(0xFF1C2333);
  static const Color cardHover = Color(0xFF232C40);
  static const Color border = Color(0xFF283247);
  static const Color textPrimary = Color(0xFFECF1FA);
  static const Color textSecondary = Color(0xFF96A3BA);
  static const Color textMuted = Color(0xFF62708A);

  static const Color cyan = Color(0xFF3CC8F5);
  static const Color amber = Color(0xFFFFD166);
  static const Color coral = Color(0xFFFF5C77);
  static const Color emerald = Color(0xFF38D996);
  static const Color violet = Color(0xFF9B72FF);

  static const List<Color> deckAccents = [cyan, amber, emerald, coral];

  static Color phraseColor(String label) {
    return switch (label) {
      'drop' => coral.withValues(alpha: 0.24),
      'buildup' => amber.withValues(alpha: 0.22),
      'pre_drop' => const Color(0xFFFF9248).withValues(alpha: 0.22),
      'breakdown' => violet.withValues(alpha: 0.20),
      'intro' => cyan.withValues(alpha: 0.16),
      'outro' => emerald.withValues(alpha: 0.16),
      'ambient' => const Color(0xFF4A6FA5).withValues(alpha: 0.16),
      _ => Colors.white.withValues(alpha: 0.06),
    };
  }
}

ThemeData buildStudioTheme() {
  final base = ThemeData.dark(useMaterial3: true);
  return base.copyWith(
    scaffoldBackgroundColor: StudioColors.bg,
    colorScheme: const ColorScheme.dark(
      surface: StudioColors.chassis,
      primary: StudioColors.cyan,
      secondary: StudioColors.amber,
      error: StudioColors.coral,
      onSurface: StudioColors.textPrimary,
      onPrimary: Color(0xFF061018),
    ),
    dividerColor: StudioColors.border,
    cardTheme: CardThemeData(
      color: StudioColors.card,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(10),
        side: const BorderSide(color: StudioColors.border),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: StudioColors.bg,
      isDense: true,
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(8),
        borderSide: const BorderSide(color: StudioColors.border),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(8),
        borderSide: const BorderSide(color: StudioColors.border),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(8),
        borderSide: const BorderSide(color: StudioColors.cyan),
      ),
      hintStyle: const TextStyle(color: StudioColors.textMuted, fontSize: 12),
    ),
  );
}

const TextStyle kMonoStat = TextStyle(
  fontFeatures: [FontFeature.tabularFigures()],
  color: StudioColors.textPrimary,
  fontSize: 12,
  fontWeight: FontWeight.w600,
);
