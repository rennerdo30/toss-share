import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[Locale('en')];

  /// No description provided for @appName.
  ///
  /// In en, this message translates to:
  /// **'Toss'**
  String get appName;

  /// No description provided for @navClipboard.
  ///
  /// In en, this message translates to:
  /// **'Clipboard'**
  String get navClipboard;

  /// No description provided for @navDevices.
  ///
  /// In en, this message translates to:
  /// **'Devices'**
  String get navDevices;

  /// No description provided for @navSettings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get navSettings;

  /// No description provided for @statusSyncing.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 device online} other{{count} devices online}}'**
  String statusSyncing(int count);

  /// No description provided for @statusNoneOnline.
  ///
  /// In en, this message translates to:
  /// **'No devices online'**
  String get statusNoneOnline;

  /// No description provided for @statusNoDevices.
  ///
  /// In en, this message translates to:
  /// **'No devices paired'**
  String get statusNoDevices;

  /// No description provided for @statusPaused.
  ///
  /// In en, this message translates to:
  /// **'Sending paused'**
  String get statusPaused;

  /// No description provided for @pauseSending.
  ///
  /// In en, this message translates to:
  /// **'Pause sending'**
  String get pauseSending;

  /// No description provided for @resumeSending.
  ///
  /// In en, this message translates to:
  /// **'Resume sending'**
  String get resumeSending;

  /// No description provided for @searchHint.
  ///
  /// In en, this message translates to:
  /// **'Search clipboard history'**
  String get searchHint;

  /// No description provided for @sendClipboard.
  ///
  /// In en, this message translates to:
  /// **'Send clipboard'**
  String get sendClipboard;

  /// No description provided for @sendFiles.
  ///
  /// In en, this message translates to:
  /// **'Send files'**
  String get sendFiles;

  /// No description provided for @dropFiles.
  ///
  /// In en, this message translates to:
  /// **'Drop files to send them to your devices'**
  String get dropFiles;

  /// No description provided for @historyEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'Nothing here yet'**
  String get historyEmptyTitle;

  /// No description provided for @historyEmptyBody.
  ///
  /// In en, this message translates to:
  /// **'Copy something and it appears here and on your connected devices.'**
  String get historyEmptyBody;

  /// No description provided for @historyEmptyBodyMobile.
  ///
  /// In en, this message translates to:
  /// **'Items from your other devices appear here. Use the button below to send your clipboard.'**
  String get historyEmptyBodyMobile;

  /// No description provided for @historyOff.
  ///
  /// In en, this message translates to:
  /// **'Clipboard history is turned off.'**
  String get historyOff;

  /// No description provided for @noMatches.
  ///
  /// In en, this message translates to:
  /// **'No matching items'**
  String get noMatches;

  /// No description provided for @welcomeTitle.
  ///
  /// In en, this message translates to:
  /// **'Copy here, paste there'**
  String get welcomeTitle;

  /// No description provided for @welcomeBody.
  ///
  /// In en, this message translates to:
  /// **'Pair another device to share your clipboard. Everything is encrypted on your device, and only your own devices can read it.'**
  String get welcomeBody;

  /// No description provided for @thisDevice.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get thisDevice;

  /// No description provided for @copy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get copy;

  /// No description provided for @share.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get share;

  /// No description provided for @delete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get delete;

  /// No description provided for @more.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get more;

  /// No description provided for @copied.
  ///
  /// In en, this message translates to:
  /// **'Copied'**
  String get copied;

  /// No description provided for @contentNotKept.
  ///
  /// In en, this message translates to:
  /// **'Too large to keep in history'**
  String get contentNotKept;

  /// No description provided for @imageItem.
  ///
  /// In en, this message translates to:
  /// **'Image'**
  String get imageItem;

  /// No description provided for @filesCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file} other{{count} files}}'**
  String filesCount(int count);

  /// No description provided for @itemDetails.
  ///
  /// In en, this message translates to:
  /// **'{source} · {time} · {size}'**
  String itemDetails(String source, String time, String size);

  /// No description provided for @textDetails.
  ///
  /// In en, this message translates to:
  /// **'{source} · {time}'**
  String textDetails(String source, String time);

  /// No description provided for @justNow.
  ///
  /// In en, this message translates to:
  /// **'just now'**
  String get justNow;

  /// No description provided for @minutesAgo.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, other{{count} min ago}}'**
  String minutesAgo(int count);

  /// No description provided for @hoursAgo.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, other{{count} h ago}}'**
  String hoursAgo(int count);

  /// No description provided for @sizeBytes.
  ///
  /// In en, this message translates to:
  /// **'{value} B'**
  String sizeBytes(String value);

  /// No description provided for @sizeKilobytes.
  ///
  /// In en, this message translates to:
  /// **'{value} KB'**
  String sizeKilobytes(String value);

  /// No description provided for @sizeMegabytes.
  ///
  /// In en, this message translates to:
  /// **'{value} MB'**
  String sizeMegabytes(String value);

  /// No description provided for @addDevice.
  ///
  /// In en, this message translates to:
  /// **'Add device'**
  String get addDevice;

  /// No description provided for @devicesEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'No paired devices'**
  String get devicesEmptyTitle;

  /// No description provided for @devicesEmptyBody.
  ///
  /// In en, this message translates to:
  /// **'Install Toss on another device, then pair the two.'**
  String get devicesEmptyBody;

  /// No description provided for @routeLan.
  ///
  /// In en, this message translates to:
  /// **'Connected on local network'**
  String get routeLan;

  /// No description provided for @routeRelay.
  ///
  /// In en, this message translates to:
  /// **'Connected through relay'**
  String get routeRelay;

  /// No description provided for @offline.
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get offline;

  /// No description provided for @lastSeen.
  ///
  /// In en, this message translates to:
  /// **'Offline · last seen {time}'**
  String lastSeen(String time);

  /// No description provided for @syncWithDevice.
  ///
  /// In en, this message translates to:
  /// **'Sync with this device'**
  String get syncWithDevice;

  /// No description provided for @removeDevice.
  ///
  /// In en, this message translates to:
  /// **'Remove device'**
  String get removeDevice;

  /// No description provided for @removeDeviceTitle.
  ///
  /// In en, this message translates to:
  /// **'Remove {name}?'**
  String removeDeviceTitle(String name);

  /// No description provided for @removeDeviceBody.
  ///
  /// In en, this message translates to:
  /// **'The two devices stop sharing their clipboards. You can pair them again later.'**
  String get removeDeviceBody;

  /// No description provided for @cancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// No description provided for @remove.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get remove;

  /// No description provided for @pairTitle.
  ///
  /// In en, this message translates to:
  /// **'Add device'**
  String get pairTitle;

  /// No description provided for @pairShowCode.
  ///
  /// In en, this message translates to:
  /// **'Show code'**
  String get pairShowCode;

  /// No description provided for @pairEnterCode.
  ///
  /// In en, this message translates to:
  /// **'Enter code'**
  String get pairEnterCode;

  /// No description provided for @pairShowBody.
  ///
  /// In en, this message translates to:
  /// **'On your other device, open Toss, choose Add device, then scan or enter this code.'**
  String get pairShowBody;

  /// No description provided for @pairExpires.
  ///
  /// In en, this message translates to:
  /// **'Expires in {time}'**
  String pairExpires(String time);

  /// No description provided for @pairExpired.
  ///
  /// In en, this message translates to:
  /// **'This code has expired.'**
  String get pairExpired;

  /// No description provided for @pairBlocked.
  ///
  /// In en, this message translates to:
  /// **'Too many wrong attempts. This code no longer works.'**
  String get pairBlocked;

  /// No description provided for @pairNewCode.
  ///
  /// In en, this message translates to:
  /// **'New code'**
  String get pairNewCode;

  /// No description provided for @pairCodeLabel.
  ///
  /// In en, this message translates to:
  /// **'Code from your other device'**
  String get pairCodeLabel;

  /// No description provided for @pairCodeHint.
  ///
  /// In en, this message translates to:
  /// **'ABCD-EFGH'**
  String get pairCodeHint;

  /// No description provided for @pairButton.
  ///
  /// In en, this message translates to:
  /// **'Pair'**
  String get pairButton;

  /// No description provided for @pairSearching.
  ///
  /// In en, this message translates to:
  /// **'Looking for the device…'**
  String get pairSearching;

  /// No description provided for @pairScan.
  ///
  /// In en, this message translates to:
  /// **'Scan QR code'**
  String get pairScan;

  /// No description provided for @pairScanHint.
  ///
  /// In en, this message translates to:
  /// **'Point the camera at the QR code on your other device'**
  String get pairScanHint;

  /// No description provided for @pairNoRelayHint.
  ///
  /// In en, this message translates to:
  /// **'Both devices need to be on the same network. To pair across networks, set up a relay in Settings.'**
  String get pairNoRelayHint;

  /// No description provided for @pairedWith.
  ///
  /// In en, this message translates to:
  /// **'Paired with {name}'**
  String pairedWith(String name);

  /// No description provided for @qrLabel.
  ///
  /// In en, this message translates to:
  /// **'QR code for pairing'**
  String get qrLabel;

  /// No description provided for @settingsDevice.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get settingsDevice;

  /// No description provided for @deviceName.
  ///
  /// In en, this message translates to:
  /// **'Device name'**
  String get deviceName;

  /// No description provided for @settingsSync.
  ///
  /// In en, this message translates to:
  /// **'Sync'**
  String get settingsSync;

  /// No description provided for @autoSend.
  ///
  /// In en, this message translates to:
  /// **'Send automatically'**
  String get autoSend;

  /// No description provided for @autoSendBody.
  ///
  /// In en, this message translates to:
  /// **'Send everything you copy to your devices'**
  String get autoSendBody;

  /// No description provided for @autoSendBodyMobile.
  ///
  /// In en, this message translates to:
  /// **'Phones only allow sending while Toss is open'**
  String get autoSendBodyMobile;

  /// No description provided for @autoApply.
  ///
  /// In en, this message translates to:
  /// **'Copy received items'**
  String get autoApply;

  /// No description provided for @autoApplyBody.
  ///
  /// In en, this message translates to:
  /// **'Put items from your devices on this clipboard'**
  String get autoApplyBody;

  /// No description provided for @syncText.
  ///
  /// In en, this message translates to:
  /// **'Text and links'**
  String get syncText;

  /// No description provided for @syncImages.
  ///
  /// In en, this message translates to:
  /// **'Images'**
  String get syncImages;

  /// No description provided for @syncFiles.
  ///
  /// In en, this message translates to:
  /// **'Files'**
  String get syncFiles;

  /// No description provided for @maxItemSize.
  ///
  /// In en, this message translates to:
  /// **'Largest item'**
  String get maxItemSize;

  /// No description provided for @settingsHistory.
  ///
  /// In en, this message translates to:
  /// **'History'**
  String get settingsHistory;

  /// No description provided for @keepHistory.
  ///
  /// In en, this message translates to:
  /// **'Keep clipboard history'**
  String get keepHistory;

  /// No description provided for @keepHistoryBody.
  ///
  /// In en, this message translates to:
  /// **'Stored encrypted on this device only'**
  String get keepHistoryBody;

  /// No description provided for @historyLength.
  ///
  /// In en, this message translates to:
  /// **'Items to keep'**
  String get historyLength;

  /// No description provided for @clearHistory.
  ///
  /// In en, this message translates to:
  /// **'Clear history'**
  String get clearHistory;

  /// No description provided for @clearHistoryTitle.
  ///
  /// In en, this message translates to:
  /// **'Clear history?'**
  String get clearHistoryTitle;

  /// No description provided for @clearHistoryBody.
  ///
  /// In en, this message translates to:
  /// **'This deletes all items stored on this device.'**
  String get clearHistoryBody;

  /// No description provided for @clear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get clear;

  /// No description provided for @settingsRelay.
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get settingsRelay;

  /// No description provided for @relayBody.
  ///
  /// In en, this message translates to:
  /// **'Connects your devices when they are on different networks. The relay cannot read what you share.'**
  String get relayBody;

  /// No description provided for @relayAddress.
  ///
  /// In en, this message translates to:
  /// **'Relay address'**
  String get relayAddress;

  /// No description provided for @relayAddressHint.
  ///
  /// In en, this message translates to:
  /// **'wss://relay.example.com'**
  String get relayAddressHint;

  /// No description provided for @relayDisabled.
  ///
  /// In en, this message translates to:
  /// **'Not set up'**
  String get relayDisabled;

  /// No description provided for @relayConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting…'**
  String get relayConnecting;

  /// No description provided for @relayConnected.
  ///
  /// In en, this message translates to:
  /// **'Connected'**
  String get relayConnected;

  /// No description provided for @settingsApp.
  ///
  /// In en, this message translates to:
  /// **'App'**
  String get settingsApp;

  /// No description provided for @launchAtLogin.
  ///
  /// In en, this message translates to:
  /// **'Open at login'**
  String get launchAtLogin;

  /// No description provided for @openLogs.
  ///
  /// In en, this message translates to:
  /// **'Open log folder'**
  String get openLogs;

  /// No description provided for @licenses.
  ///
  /// In en, this message translates to:
  /// **'Open source licenses'**
  String get licenses;

  /// No description provided for @save.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get save;

  /// No description provided for @trayOpen.
  ///
  /// In en, this message translates to:
  /// **'Open Toss'**
  String get trayOpen;

  /// No description provided for @trayQuit.
  ///
  /// In en, this message translates to:
  /// **'Quit Toss'**
  String get trayQuit;

  /// No description provided for @noticeReceived.
  ///
  /// In en, this message translates to:
  /// **'Received from {name}'**
  String noticeReceived(String name);

  /// No description provided for @noticeSent.
  ///
  /// In en, this message translates to:
  /// **'Sent'**
  String get noticeSent;

  /// No description provided for @noticeTooLarge.
  ///
  /// In en, this message translates to:
  /// **'The item is larger than your size limit and was not shared.'**
  String get noticeTooLarge;

  /// No description provided for @noticeConfidential.
  ///
  /// In en, this message translates to:
  /// **'Not shared, because it was marked confidential.'**
  String get noticeConfidential;

  /// No description provided for @noticeClipboardFailed.
  ///
  /// In en, this message translates to:
  /// **'The received item could not be copied to the clipboard.'**
  String get noticeClipboardFailed;

  /// No description provided for @noticeClipboardEmpty.
  ///
  /// In en, this message translates to:
  /// **'The clipboard has no text to send.'**
  String get noticeClipboardEmpty;

  /// No description provided for @retry.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get retry;

  /// No description provided for @startFailed.
  ///
  /// In en, this message translates to:
  /// **'Toss could not start'**
  String get startFailed;

  /// No description provided for @errorKeyStore.
  ///
  /// In en, this message translates to:
  /// **'The system password store is not available. Unlock it, then try again.'**
  String get errorKeyStore;

  /// No description provided for @errorDataUnreadable.
  ///
  /// In en, this message translates to:
  /// **'The saved data does not match the key in your system password store. Restore that key to keep your paired devices.'**
  String get errorDataUnreadable;

  /// No description provided for @errorInvalidCode.
  ///
  /// In en, this message translates to:
  /// **'That is not a valid code. Codes have 8 letters and digits.'**
  String get errorInvalidCode;

  /// No description provided for @errorWrongCode.
  ///
  /// In en, this message translates to:
  /// **'The code does not match. Check it and try again.'**
  String get errorWrongCode;

  /// No description provided for @errorDeviceNotFound.
  ///
  /// In en, this message translates to:
  /// **'No device found for this code. Make sure it is still shown on your other device.'**
  String get errorDeviceNotFound;

  /// No description provided for @errorTooManyAttempts.
  ///
  /// In en, this message translates to:
  /// **'Too many attempts. Wait a minute, then try again.'**
  String get errorTooManyAttempts;

  /// No description provided for @errorSameDevice.
  ///
  /// In en, this message translates to:
  /// **'This code belongs to this device.'**
  String get errorSameDevice;

  /// No description provided for @errorInvalidRelay.
  ///
  /// In en, this message translates to:
  /// **'Enter a relay address that starts with wss://.'**
  String get errorInvalidRelay;

  /// No description provided for @errorTooLarge.
  ///
  /// In en, this message translates to:
  /// **'That is larger than your size limit.'**
  String get errorTooLarge;

  /// No description provided for @errorNotFound.
  ///
  /// In en, this message translates to:
  /// **'This item is no longer available.'**
  String get errorNotFound;

  /// No description provided for @errorUnsupportedFile.
  ///
  /// In en, this message translates to:
  /// **'Only regular files can be sent, not folders.'**
  String get errorUnsupportedFile;

  /// No description provided for @errorClipboard.
  ///
  /// In en, this message translates to:
  /// **'The clipboard is not available.'**
  String get errorClipboard;

  /// No description provided for @errorInternal.
  ///
  /// In en, this message translates to:
  /// **'Something went wrong. The log has details.'**
  String get errorInternal;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
