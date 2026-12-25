import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'backend.dart';
import 'l10n/app_localizations.dart';

extension Localized on BuildContext {
  AppLocalizations get l10n => AppLocalizations.of(this);
}

String formatTime(AppLocalizations l10n, int milliseconds, {DateTime? now}) {
  final time = DateTime.fromMillisecondsSinceEpoch(milliseconds);
  final age = (now ?? DateTime.now()).difference(time);
  if (age.inMinutes < 1) return l10n.justNow;
  if (age.inHours < 1) return l10n.minutesAgo(age.inMinutes);
  if (age.inDays < 1) return l10n.hoursAgo(age.inHours);
  return DateFormat.yMMMd(l10n.localeName).add_jm().format(time);
}

String formatSize(AppLocalizations l10n, int bytes) {
  const kilo = 1024;
  const mega = kilo * kilo;
  final format = NumberFormat(
    bytes >= mega ? '#,##0.#' : '#,##0',
    l10n.localeName,
  );
  if (bytes < kilo) return l10n.sizeBytes(format.format(bytes));
  if (bytes < mega) return l10n.sizeKilobytes(format.format(bytes / kilo));
  return l10n.sizeMegabytes(format.format(bytes / mega));
}

String describeError(AppLocalizations l10n, ApiError error) => switch (error) {
  ApiError.keyStore => l10n.errorKeyStore,
  ApiError.dataUnreadable => l10n.errorDataUnreadable,
  ApiError.invalidCode => l10n.errorInvalidCode,
  ApiError.wrongCode => l10n.errorWrongCode,
  ApiError.deviceNotFound => l10n.errorDeviceNotFound,
  ApiError.tooManyAttempts => l10n.errorTooManyAttempts,
  ApiError.sameDevice => l10n.errorSameDevice,
  ApiError.invalidRelay => l10n.errorInvalidRelay,
  ApiError.tooLarge => l10n.errorTooLarge,
  ApiError.notFound => l10n.errorNotFound,
  ApiError.unsupportedFile => l10n.errorUnsupportedFile,
  ApiError.clipboard => l10n.errorClipboard,
  ApiError.notStarted || ApiError.internal => l10n.errorInternal,
};

/// Text for an event, or null if the UI already shows what happened.
String? describeEvent(AppLocalizations l10n, AppEvent event) {
  final device = event.device ?? '';
  return switch (event.kind) {
    EventKind.itemReceived => l10n.noticeReceived(device),
    EventKind.itemTooLarge => l10n.noticeTooLarge,
    EventKind.itemConfidential => l10n.noticeConfidential,
    EventKind.clipboardFailed => l10n.noticeClipboardFailed,
    EventKind.paired => l10n.pairedWith(device),
    _ => null,
  };
}
