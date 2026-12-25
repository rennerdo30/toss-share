import 'dart:typed_data';

import 'rust/api.dart' as rust;
import 'rust/api.dart';

export 'rust/api.dart'
    show
        ApiError,
        AppEvent,
        ContentKind,
        EventKind,
        HistoryItem,
        ItemContent,
        ItemFile,
        PairingOffer,
        Peer,
        PeerRoute,
        RelayStatus,
        Settings,
        Snapshot,
        StartOptions;

/// The sync engine as the UI sees it. Tests replace it with a fake.
abstract interface class Backend {
  Future<void> start(StartOptions options);
  Future<void> stop();
  Future<void> reconnect();
  Stream<AppEvent> events();
  Snapshot snapshot();
  Future<List<HistoryItem>> history();
  Future<ItemContent> itemContent(String id);
  Future<void> updateSettings(Settings settings);
  Future<PairingOffer> startPairing();
  Future<void> cancelPairing();
  Future<String> joinPairing(String input);
  Future<void> setPeerSync(String id, {required bool enabled});
  Future<void> removePeer(String id);
  Future<void> sendText(String text);
  Future<void> sendFiles(List<String> paths);
  Future<void> sendClipboard();
  Future<void> copyItem(String id);
  Future<void> removeHistoryItem(String id);
  Future<void> clearHistory();

  /// Writes to the log. Never pass anything the user copied.
  void logError(String message);
}

class RustBackend implements Backend {
  const RustBackend();

  static Future<Uint8List> generateMasterKey() => rust.generateMasterKey();

  @override
  Future<void> start(StartOptions options) => rust.start(options: options);
  @override
  Future<void> stop() => rust.stop();
  @override
  Future<void> reconnect() => rust.reconnect();
  @override
  Stream<AppEvent> events() => rust.events();
  @override
  Snapshot snapshot() => rust.snapshot();
  @override
  Future<List<HistoryItem>> history() => rust.history();
  @override
  Future<ItemContent> itemContent(String id) => rust.itemContent(id: id);
  @override
  Future<void> updateSettings(Settings settings) =>
      rust.updateSettings(settings: settings);
  @override
  Future<PairingOffer> startPairing() => rust.startPairing();
  @override
  Future<void> cancelPairing() => rust.cancelPairing();
  @override
  Future<String> joinPairing(String input) => rust.joinPairing(input: input);
  @override
  Future<void> setPeerSync(String id, {required bool enabled}) =>
      rust.setPeerSync(id: id, enabled: enabled);
  @override
  Future<void> removePeer(String id) => rust.removePeer(id: id);
  @override
  Future<void> sendText(String text) => rust.sendText(text: text);
  @override
  Future<void> sendFiles(List<String> paths) => rust.sendFiles(paths: paths);
  @override
  Future<void> sendClipboard() => rust.sendClipboard();
  @override
  Future<void> copyItem(String id) => rust.copyItem(id: id);
  @override
  Future<void> removeHistoryItem(String id) => rust.removeHistoryItem(id: id);
  @override
  Future<void> clearHistory() => rust.clearHistory();
  @override
  void logError(String message) => rust.logError(message: message);
}
