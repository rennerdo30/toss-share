import 'package:material_ui/material_ui.dart';

/// Distances used throughout the UI.
abstract final class Gap {
  static const double xs = 4;
  static const double s = 8;
  static const double m = 16;
  static const double l = 24;
  static const double xl = 40;
}

const double cardRadius = 12;
const double controlRadius = 8;

/// Content stays readable on wide windows.
const double maxContentWidth = 720;

const _seed = Color(0xFF4F46E5);

/// Colors with a meaning that Material's scheme does not cover.
@immutable
class StatusColors extends ThemeExtension<StatusColors> {
  const StatusColors({required this.online, required this.waiting});

  final Color online;
  final Color waiting;

  static StatusColors of(BuildContext context) =>
      Theme.of(context).extension<StatusColors>()!;

  @override
  StatusColors copyWith({Color? online, Color? waiting}) => StatusColors(
    online: online ?? this.online,
    waiting: waiting ?? this.waiting,
  );

  @override
  StatusColors lerp(StatusColors? other, double t) => StatusColors(
    online: Color.lerp(online, other?.online, t)!,
    waiting: Color.lerp(waiting, other?.waiting, t)!,
  );
}

ThemeData buildTheme(Brightness brightness) {
  final light = brightness == Brightness.light;
  final scheme =
      ColorScheme.fromSeed(
        seedColor: _seed,
        brightness: brightness,
        dynamicSchemeVariant: DynamicSchemeVariant.neutral,
      ).copyWith(
        primary: light ? _seed : const Color(0xFFA5A8FF),
        onPrimary: light ? Colors.white : const Color(0xFF17153B),
        primaryContainer: light
            ? const Color(0xFFE8E9FD)
            : const Color(0xFF2E2D5A),
        onPrimaryContainer: light
            ? const Color(0xFF2B2791)
            : const Color(0xFFDADBFF),
        surface: light ? const Color(0xFFF7F7F9) : const Color(0xFF141417),
        surfaceContainerLow: light ? Colors.white : const Color(0xFF1D1D21),
        outlineVariant: light
            ? const Color(0xFFE3E3E8)
            : const Color(0xFF313137),
      );
  final shape = RoundedRectangleBorder(
    borderRadius: BorderRadius.circular(controlRadius),
  );
  final base = ThemeData(
    colorScheme: scheme,
    fontFamily: 'Open Sans',
    visualDensity: VisualDensity.standard,
  );
  return base.copyWith(
    scaffoldBackgroundColor: scheme.surface,
    textTheme: base.textTheme.copyWith(
      headlineSmall: base.textTheme.headlineSmall?.copyWith(
        fontSize: 22,
        fontWeight: FontWeight.w700,
      ),
      titleMedium: base.textTheme.titleMedium?.copyWith(
        fontWeight: FontWeight.w600,
      ),
      titleSmall: base.textTheme.titleSmall?.copyWith(
        fontWeight: FontWeight.w600,
      ),
    ),
    cardTheme: CardThemeData(
      color: scheme.surfaceContainerLow,
      elevation: 0,
      margin: EdgeInsets.zero,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(cardRadius),
        side: BorderSide(color: scheme.outlineVariant),
      ),
    ),
    dividerTheme: DividerThemeData(
      color: scheme.outlineVariant,
      space: 1,
      thickness: 1,
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        shape: shape,
        minimumSize: const Size(64, 44),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        shape: shape,
        minimumSize: const Size(64, 44),
        side: BorderSide(color: scheme.outlineVariant),
      ),
    ),
    inputDecorationTheme: InputDecorationThemeData(
      filled: true,
      fillColor: scheme.surfaceContainerLow,
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(controlRadius),
        borderSide: BorderSide(color: scheme.outlineVariant),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(controlRadius),
        borderSide: BorderSide(color: scheme.outlineVariant),
      ),
    ),
    appBarTheme: AppBarThemeData(
      backgroundColor: scheme.surface,
      titleTextStyle: base.textTheme.titleLarge?.copyWith(
        fontWeight: FontWeight.w600,
        color: scheme.onSurface,
      ),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: scheme.surfaceContainerLow,
      indicatorColor: scheme.primaryContainer,
    ),
    snackBarTheme: const SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      width: 420,
    ),
    extensions: [
      StatusColors(
        online: light ? const Color(0xFF15803D) : const Color(0xFF4ADE80),
        waiting: light ? const Color(0xFFB45309) : const Color(0xFFFBBF24),
      ),
    ],
  );
}
