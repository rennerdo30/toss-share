import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:path_provider/path_provider.dart';

import 'backend.dart';

/// `defaultTargetPlatform` rather than `Platform`, so that tests can choose.
bool get isDesktop => switch (defaultTargetPlatform) {
  TargetPlatform.macOS ||
  TargetPlatform.windows ||
  TargetPlatform.linux => true,
  _ => false,
};

const _masterKeyName = 'master-key-v2';
const _downloadFolder = 'Toss';
const _logFolder = 'logs';

String _defaultDeviceName() {
  if (Platform.isIOS) return 'iPhone';
  if (Platform.isAndroid) return 'Android';
  // "MacBook.local" reads better as "MacBook".
  return Platform.localHostname.split('.').first;
}

Future<Directory> logDirectory() async {
  final support = await getApplicationSupportDirectory();
  return Directory('${support.path}/$_logFolder').create(recursive: true);
}

Future<StartOptions> startOptions() async {
  final support = await getApplicationSupportDirectory();
  final downloads =
      (isDesktop ? await getDownloadsDirectory() : null) ??
      await getApplicationDocumentsDirectory();
  return StartOptions(
    dataDir: support.path,
    downloadDir: '${downloads.path}/$_downloadFolder',
    logDir: (await logDirectory()).path,
    deviceName: _defaultDeviceName(),
    platform: Platform.operatingSystem,
    masterKey: isDesktop ? null : await _mobileMasterKey(),
  );
}

/// The Rust core uses the system key store itself on desktop. On mobile the
/// key is kept in the Android Keystore or the iOS Keychain through a plugin.
Future<Uint8List> _mobileMasterKey() async {
  const storage = FlutterSecureStorage(
    iOptions: IOSOptions(
      accessibility: KeychainAccessibility.first_unlock_this_device,
    ),
  );
  try {
    final saved = await storage.read(key: _masterKeyName);
    if (saved != null) return base64Decode(saved);
    final key = await RustBackend.generateMasterKey();
    await storage.write(key: _masterKeyName, value: base64Encode(key));
    return key;
  } on PlatformException {
    // Never replace a key that merely could not be read.
    throw ApiError.keyStore;
  }
}
