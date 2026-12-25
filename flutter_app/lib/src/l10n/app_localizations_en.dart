// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get appName => 'Toss';

  @override
  String get navClipboard => 'Clipboard';

  @override
  String get navDevices => 'Devices';

  @override
  String get navSettings => 'Settings';

  @override
  String statusSyncing(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count devices online',
      one: '1 device online',
    );
    return '$_temp0';
  }

  @override
  String get statusNoneOnline => 'No devices online';

  @override
  String get statusNoDevices => 'No devices paired';

  @override
  String get statusPaused => 'Sending paused';

  @override
  String get pauseSending => 'Pause sending';

  @override
  String get resumeSending => 'Resume sending';

  @override
  String get searchHint => 'Search clipboard history';

  @override
  String get sendClipboard => 'Send clipboard';

  @override
  String get sendFiles => 'Send files';

  @override
  String get dropFiles => 'Drop files to send them to your devices';

  @override
  String get historyEmptyTitle => 'Nothing here yet';

  @override
  String get historyEmptyBody =>
      'Copy something and it appears here and on your connected devices.';

  @override
  String get historyEmptyBodyMobile =>
      'Items from your other devices appear here. Use the button below to send your clipboard.';

  @override
  String get historyOff => 'Clipboard history is turned off.';

  @override
  String get noMatches => 'No matching items';

  @override
  String get welcomeTitle => 'Copy here, paste there';

  @override
  String get welcomeBody =>
      'Pair another device to share your clipboard. Everything is encrypted on your device, and only your own devices can read it.';

  @override
  String get thisDevice => 'This device';

  @override
  String get copy => 'Copy';

  @override
  String get share => 'Share';

  @override
  String get delete => 'Delete';

  @override
  String get more => 'More';

  @override
  String get copied => 'Copied';

  @override
  String get contentNotKept => 'Too large to keep in history';

  @override
  String get imageItem => 'Image';

  @override
  String filesCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count files',
      one: '1 file',
    );
    return '$_temp0';
  }

  @override
  String itemDetails(String source, String time, String size) {
    return '$source · $time · $size';
  }

  @override
  String textDetails(String source, String time) {
    return '$source · $time';
  }

  @override
  String get justNow => 'just now';

  @override
  String minutesAgo(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count min ago',
    );
    return '$_temp0';
  }

  @override
  String hoursAgo(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count h ago',
    );
    return '$_temp0';
  }

  @override
  String sizeBytes(String value) {
    return '$value B';
  }

  @override
  String sizeKilobytes(String value) {
    return '$value KB';
  }

  @override
  String sizeMegabytes(String value) {
    return '$value MB';
  }

  @override
  String get addDevice => 'Add device';

  @override
  String get devicesEmptyTitle => 'No paired devices';

  @override
  String get devicesEmptyBody =>
      'Install Toss on another device, then pair the two.';

  @override
  String get routeLan => 'Connected on local network';

  @override
  String get routeRelay => 'Connected through relay';

  @override
  String get offline => 'Offline';

  @override
  String lastSeen(String time) {
    return 'Offline · last seen $time';
  }

  @override
  String get syncWithDevice => 'Sync with this device';

  @override
  String get removeDevice => 'Remove device';

  @override
  String removeDeviceTitle(String name) {
    return 'Remove $name?';
  }

  @override
  String get removeDeviceBody =>
      'The two devices stop sharing their clipboards. You can pair them again later.';

  @override
  String get cancel => 'Cancel';

  @override
  String get remove => 'Remove';

  @override
  String get pairTitle => 'Add device';

  @override
  String get pairShowCode => 'Show code';

  @override
  String get pairEnterCode => 'Enter code';

  @override
  String get pairShowBody =>
      'On your other device, open Toss, choose Add device, then scan or enter this code.';

  @override
  String pairExpires(String time) {
    return 'Expires in $time';
  }

  @override
  String get pairExpired => 'This code has expired.';

  @override
  String get pairBlocked =>
      'Too many wrong attempts. This code no longer works.';

  @override
  String get pairNewCode => 'New code';

  @override
  String get pairCodeLabel => 'Code from your other device';

  @override
  String get pairCodeHint => 'ABCD-EFGH';

  @override
  String get pairButton => 'Pair';

  @override
  String get pairSearching => 'Looking for the device…';

  @override
  String get pairScan => 'Scan QR code';

  @override
  String get pairScanHint =>
      'Point the camera at the QR code on your other device';

  @override
  String get pairNoRelayHint =>
      'Both devices need to be on the same network. To pair across networks, set up a relay in Settings.';

  @override
  String pairedWith(String name) {
    return 'Paired with $name';
  }

  @override
  String get qrLabel => 'QR code for pairing';

  @override
  String get settingsDevice => 'This device';

  @override
  String get deviceName => 'Device name';

  @override
  String get settingsSync => 'Sync';

  @override
  String get autoSend => 'Send automatically';

  @override
  String get autoSendBody => 'Send everything you copy to your devices';

  @override
  String get autoSendBodyMobile =>
      'Phones only allow sending while Toss is open';

  @override
  String get autoApply => 'Copy received items';

  @override
  String get autoApplyBody => 'Put items from your devices on this clipboard';

  @override
  String get syncText => 'Text and links';

  @override
  String get syncImages => 'Images';

  @override
  String get syncFiles => 'Files';

  @override
  String get maxItemSize => 'Largest item';

  @override
  String get settingsHistory => 'History';

  @override
  String get keepHistory => 'Keep clipboard history';

  @override
  String get keepHistoryBody => 'Stored encrypted on this device only';

  @override
  String get historyLength => 'Items to keep';

  @override
  String get clearHistory => 'Clear history';

  @override
  String get clearHistoryTitle => 'Clear history?';

  @override
  String get clearHistoryBody =>
      'This deletes all items stored on this device.';

  @override
  String get clear => 'Clear';

  @override
  String get settingsRelay => 'Relay';

  @override
  String get relayBody =>
      'Connects your devices when they are on different networks. The relay cannot read what you share.';

  @override
  String get relayAddress => 'Relay address';

  @override
  String get relayAddressHint => 'wss://relay.example.com';

  @override
  String get relayDisabled => 'Not set up';

  @override
  String get relayConnecting => 'Connecting…';

  @override
  String get relayConnected => 'Connected';

  @override
  String get settingsApp => 'App';

  @override
  String get launchAtLogin => 'Open at login';

  @override
  String get openLogs => 'Open log folder';

  @override
  String get licenses => 'Open source licenses';

  @override
  String get save => 'Save';

  @override
  String get trayOpen => 'Open Toss';

  @override
  String get trayQuit => 'Quit Toss';

  @override
  String noticeReceived(String name) {
    return 'Received from $name';
  }

  @override
  String get noticeSent => 'Sent';

  @override
  String get noticeTooLarge =>
      'The item is larger than your size limit and was not shared.';

  @override
  String get noticeConfidential =>
      'Not shared, because it was marked confidential.';

  @override
  String get noticeClipboardFailed =>
      'The received item could not be copied to the clipboard.';

  @override
  String get noticeClipboardEmpty => 'The clipboard has no text to send.';

  @override
  String get retry => 'Try again';

  @override
  String get startFailed => 'Toss could not start';

  @override
  String get errorKeyStore =>
      'The system password store is not available. Unlock it, then try again.';

  @override
  String get errorDataUnreadable =>
      'The saved data does not match the key in your system password store. Restore that key to keep your paired devices.';

  @override
  String get errorInvalidCode =>
      'That is not a valid code. Codes have 8 letters and digits.';

  @override
  String get errorWrongCode =>
      'The code does not match. Check it and try again.';

  @override
  String get errorDeviceNotFound =>
      'No device found for this code. Make sure it is still shown on your other device.';

  @override
  String get errorTooManyAttempts =>
      'Too many attempts. Wait a minute, then try again.';

  @override
  String get errorSameDevice => 'This code belongs to this device.';

  @override
  String get errorInvalidRelay =>
      'Enter a relay address that starts with wss://.';

  @override
  String get errorTooLarge => 'That is larger than your size limit.';

  @override
  String get errorNotFound => 'This item is no longer available.';

  @override
  String get errorUnsupportedFile =>
      'Only regular files can be sent, not folders.';

  @override
  String get errorClipboard => 'The clipboard is not available.';

  @override
  String get errorInternal => 'Something went wrong. The log has details.';
}
