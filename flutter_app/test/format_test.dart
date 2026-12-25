import 'package:flutter_test/flutter_test.dart';
import 'package:intl/date_symbol_data_local.dart';
import 'package:toss/src/backend.dart';
import 'package:toss/src/format.dart';
import 'package:toss/src/l10n/app_localizations_en.dart';

void main() {
  final l10n = AppLocalizationsEn();
  setUpAll(initializeDateFormatting);

  test('sizes use readable units', () {
    expect(formatSize(l10n, 12), '12 B');
    expect(formatSize(l10n, 2048), '2 KB');
    expect(formatSize(l10n, 1572864), '1.5 MB');
    expect(formatSize(l10n, 26214400), '25 MB');
  });

  test('times are relative for a day', () {
    final now = DateTime(2030, 1, 2, 12);
    String at(Duration age) =>
        formatTime(l10n, now.subtract(age).millisecondsSinceEpoch, now: now);
    expect(at(Duration.zero), 'just now');
    expect(at(const Duration(minutes: 5)), '5 min ago');
    expect(at(const Duration(hours: 3)), '3 h ago');
    expect(at(const Duration(days: 2)), startsWith('Dec 31, 2029'));
  });

  test('every error has a message', () {
    for (final error in ApiError.values) {
      expect(describeError(l10n, error), isNotEmpty);
    }
  });
}
