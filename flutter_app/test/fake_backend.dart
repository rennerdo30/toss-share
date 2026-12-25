import 'dart:async';

import 'package:toss/src/backend.dart';
import 'package:toss/src/model.dart';

const fakeOptions = StartOptions(
  dataDir: '',
  downloadDir: '',
  logDir: '',
  deviceName: 'Test Mac',
  platform: 'test',
);

const defaultSettings = Settings(
  deviceName: 'Test Mac',
  autoSend: true,
  autoApply: true,
  syncText: true,
  syncImages: true,
  syncFiles: true,
  maxItemMb: 25,
  historyEnabled: true,
  historyItems: 100,
);

Peer peer(
  String name, {
  PeerRoute? route,
  String platform = 'macos',
  bool syncEnabled = true,
  int? lastSeenMs,
}) => Peer(
  id: name,
  name: name,
  platform: platform,
  route: route,
  syncEnabled: syncEnabled,
  lastSeenMs: lastSeenMs,
);

HistoryItem item(
  String preview, {
  ContentKind kind = ContentKind.text,
  String? source,
  Duration age = Duration.zero,
  int? size,
  bool hasContent = true,
}) => HistoryItem(
  id: preview,
  kind: kind,
  preview: preview,
  size: BigInt.from(size ?? preview.length),
  createdMs: DateTime.now().subtract(age).millisecondsSinceEpoch,
  source: source,
  hasContent: hasContent,
);

/// Engine stand-in that records calls and lets tests raise events.
class FakeBackend implements Backend {
  FakeBackend({
    List<Peer>? peers,
    List<HistoryItem>? history,
    this.relay = RelayStatus.disabled,
  }) : peers = peers ?? [],
       items = history ?? [];

  List<Peer> peers;
  List<HistoryItem> items;
  RelayStatus relay;
  Settings settings = defaultSettings;
  ApiError? startError;
  ApiError? failure;
  final calls = <String>[];
  final _events = StreamController<AppEvent>.broadcast(sync: true);

  void emit(EventKind kind, {String? device, String? itemId}) =>
      _events.add(AppEvent(kind: kind, device: device, itemId: itemId));

  final logged = <String>[];

  @override
  void logError(String message) => logged.add(message);

  void _call(String name) {
    calls.add(name);
    if (failure case final error?) throw error;
  }

  @override
  Future<void> start(StartOptions options) async {
    if (startError case final error?) throw error;
  }

  @override
  Future<void> stop() async => _call('stop');

  @override
  Future<void> reconnect() async => _call('reconnect');

  @override
  Stream<AppEvent> events() => _events.stream;

  @override
  Snapshot snapshot() =>
      Snapshot(deviceId: 'id', settings: settings, relay: relay, peers: peers);

  @override
  Future<List<HistoryItem>> history() async => items;

  @override
  Future<ItemContent> itemContent(String id) async {
    _call('content $id');
    return ItemContent(
      kind: ContentKind.text,
      text: id,
      files: const <ItemFile>[],
    );
  }

  @override
  Future<void> updateSettings(Settings value) async {
    _call('settings');
    settings = value;
    emit(EventKind.stateChanged);
  }

  @override
  Future<PairingOffer> startPairing() async {
    _call('startPairing');
    return PairingOffer(
      code: 'ABCD-2345',
      uri: 'toss://pair?code=ABCD2345&addr=192.168.1.20%3A50123',
      expiresMs: DateTime.now()
          .add(const Duration(minutes: 5))
          .millisecondsSinceEpoch,
    );
  }

  @override
  Future<void> cancelPairing() async => calls.add('cancelPairing');

  @override
  Future<String> joinPairing(String input) async {
    _call('join $input');
    emit(EventKind.paired, device: 'Studio');
    return 'Studio';
  }

  @override
  Future<void> setPeerSync(String id, {required bool enabled}) async =>
      _call('sync $id $enabled');

  @override
  Future<void> removePeer(String id) async => _call('remove $id');

  @override
  Future<void> sendText(String text) async => _call('text $text');

  @override
  Future<void> sendFiles(List<String> paths) async => _call('files $paths');

  @override
  Future<void> sendClipboard() async => _call('sendClipboard');

  @override
  Future<void> copyItem(String id) async => _call('copy $id');

  @override
  Future<void> removeHistoryItem(String id) async => _call('delete $id');

  @override
  Future<void> clearHistory() async => _call('clear');
}

Future<AppModel> startedModel(FakeBackend backend) async {
  final model = AppModel(backend, options: () async => fakeOptions);
  await model.start();
  return model;
}
