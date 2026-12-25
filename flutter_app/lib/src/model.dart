import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'backend.dart';
import 'platform.dart' as platform;

/// Everything the UI shows, kept in step with the engine.
class AppModel extends ChangeNotifier {
  AppModel(this.backend, {this.options = platform.startOptions});

  final Backend backend;
  final Future<StartOptions> Function() options;

  Snapshot? _snapshot;
  List<HistoryItem> _history = const [];
  ApiError? _startError;
  StreamSubscription<AppEvent>? _subscription;
  final _notices = StreamController<AppEvent>.broadcast();

  /// Null until the engine has started.
  Snapshot? get snapshot => _snapshot;
  Settings get settings => _snapshot!.settings;
  List<Peer> get peers => _snapshot?.peers ?? const [];
  List<HistoryItem> get history => _history;
  ApiError? get startError => _startError;

  /// Events worth telling the user about.
  Stream<AppEvent> get notices => _notices.stream;

  int get onlineCount => peers.where((peer) => peer.route != null).length;

  Future<void> start() async {
    _startError = null;
    notifyListeners();
    try {
      await backend.start(await options());
      await _subscription?.cancel();
      _subscription = backend.events().listen(_onEvent);
      _snapshot = backend.snapshot();
      _history = await backend.history();
    } on ApiError catch (error) {
      _startError = error;
    }
    notifyListeners();
  }

  Future<void> _onEvent(AppEvent event) async {
    switch (event.kind) {
      case EventKind.stateChanged:
        _snapshot = backend.snapshot();
        notifyListeners();
      case EventKind.historyChanged:
        _history = await backend.history();
        notifyListeners();
      case EventKind.itemReceived:
        if (!platform.isDesktop) await _applyOnMobile(event);
        _notices.add(event);
      default:
        _notices.add(event);
    }
  }

  /// On mobile systems the clipboard belongs to the foreground app, so the
  /// engine leaves it to the UI. Only text is possible without more plugins.
  Future<void> _applyOnMobile(AppEvent event) async {
    final id = event.itemId;
    if (id == null || !settings.autoApply) return;
    try {
      final text = (await backend.itemContent(id)).text;
      if (text != null) await Clipboard.setData(ClipboardData(text: text));
    } on ApiError {
      _notices.add(const AppEvent(kind: EventKind.clipboardFailed));
    }
  }

  Future<void> copy(HistoryItem item) async {
    if (platform.isDesktop) return backend.copyItem(item.id);
    final text = (await backend.itemContent(item.id)).text;
    if (text != null) await Clipboard.setData(ClipboardData(text: text));
  }

  /// Returns false if there was nothing to send.
  Future<bool> sendClipboard() async {
    if (platform.isDesktop) {
      await backend.sendClipboard();
      return true;
    }
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    if (text == null || text.isEmpty) return false;
    await backend.sendText(text);
    return true;
  }

  Future<void> change(Settings Function(Settings) update) =>
      backend.updateSettings(update(settings));

  @override
  void dispose() {
    unawaited(_subscription?.cancel());
    unawaited(_notices.close());
    super.dispose();
  }
}

extension SettingsCopy on Settings {
  Settings copyWith({
    String? deviceName,
    String? Function()? relayUrl,
    bool? autoSend,
    bool? autoApply,
    bool? syncText,
    bool? syncImages,
    bool? syncFiles,
    int? maxItemMb,
    bool? historyEnabled,
    int? historyItems,
  }) => Settings(
    deviceName: deviceName ?? this.deviceName,
    relayUrl: relayUrl == null ? this.relayUrl : relayUrl(),
    autoSend: autoSend ?? this.autoSend,
    autoApply: autoApply ?? this.autoApply,
    syncText: syncText ?? this.syncText,
    syncImages: syncImages ?? this.syncImages,
    syncFiles: syncFiles ?? this.syncFiles,
    maxItemMb: maxItemMb ?? this.maxItemMb,
    historyEnabled: historyEnabled ?? this.historyEnabled,
    historyItems: historyItems ?? this.historyItems,
  );
}

/// Gives widgets the model and rebuilds them when it changes.
class ModelScope extends InheritedNotifier<AppModel> {
  const ModelScope({required AppModel model, required super.child, super.key})
    : super(notifier: model);

  static AppModel of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<ModelScope>()!.notifier!;

  /// Without rebuilding, for callbacks.
  static AppModel read(BuildContext context) =>
      context.getInheritedWidgetOfExactType<ModelScope>()!.notifier!;
}
