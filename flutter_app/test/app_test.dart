import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:toss/src/app.dart';
import 'package:toss/src/backend.dart';

import 'fake_backend.dart';

const _desktop = TargetPlatformVariant({TargetPlatform.macOS});
const _mobile = TargetPlatformVariant({TargetPlatform.android});

Future<void> _pump(WidgetTester tester, FakeBackend backend) async {
  final model = await startedModel(backend);
  addTearDown(model.dispose);
  await tester.pumpWidget(TossApp(model: model));
  await tester.pumpAndSettle();
}

/// Lets page transitions finish. The pairing page never settles, because its
/// countdown keeps ticking.
Future<void> _transition(WidgetTester tester) async {
  for (var i = 0; i < 8; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> _openPairing(WidgetTester tester, {required String tab}) async {
  await tester.tap(find.text('Add device'));
  await _transition(tester);
  await tester.tap(find.text(tab));
  await _transition(tester);
}

const _autoStart = MethodChannel('toss.app/auto_start');

/// Stands in for the native side, which answers changes with [reply].
List<MethodCall> _fakeAutoStart(WidgetTester tester, Object? Function() reply) {
  final calls = <MethodCall>[];
  var enabled = false;
  final messenger = tester.binding.defaultBinaryMessenger;
  messenger.setMockMethodCallHandler(_autoStart, (call) async {
    if (call.method == 'isAutoStartEnabled') return enabled;
    calls.add(call);
    final result = reply();
    if (result == true) enabled = call.method == 'enableAutoStart';
    return result;
  });
  addTearDown(() => messenger.setMockMethodCallHandler(_autoStart, null));
  return calls;
}

Finder get _settingsList => find
    .descendant(of: find.byType(ListView), matching: find.byType(Scrollable))
    .first;

Finder get _loginSwitch => find.widgetWithText(SwitchListTile, 'Open at login');

Future<void> _tapLoginSwitch(WidgetTester tester) async {
  await tester.tap(find.text('Settings'));
  await tester.pumpAndSettle();
  await tester.scrollUntilVisible(_loginSwitch, 200, scrollable: _settingsList);
  await tester.tap(_loginSwitch);
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('opening at login is passed on to the system', (tester) async {
    final calls = _fakeAutoStart(tester, () => true);
    await _pump(tester, FakeBackend());
    await _tapLoginSwitch(tester);
    expect(calls.single.method, 'enableAutoStart');
    expect(tester.widget<SwitchListTile>(_loginSwitch).value, isTrue);
  }, variant: _desktop);

  testWidgets('a refused login entry is shown and logged', (tester) async {
    _fakeAutoStart(
      tester,
      () => throw PlatformException(code: 'registry', message: 'error 5'),
    );
    final backend = FakeBackend();
    await _pump(tester, backend);
    await _tapLoginSwitch(tester);
    expect(tester.widget<SwitchListTile>(_loginSwitch).value, isFalse);
    expect(find.textContaining('Something went wrong'), findsOneWidget);
    expect(backend.logged.single, contains('registry: error 5'));
  }, variant: _desktop);

  testWidgets('a new user is led to pairing', (tester) async {
    final backend = FakeBackend();
    await _pump(tester, backend);
    expect(find.text('Copy here, paste there'), findsOneWidget);

    await _openPairing(tester, tab: 'Show code');
    expect(find.text('ABCD-2345'), findsOneWidget);
    expect(find.textContaining('Expires in '), findsOneWidget);

    backend.emit(EventKind.paired, device: 'Studio');
    await _transition(tester);
    expect(find.text('ABCD-2345'), findsNothing);
    expect(find.text('Paired with Studio'), findsOneWidget);
    expect(backend.calls, contains('cancelPairing'));
  }, variant: _desktop);

  testWidgets('blocked and expired codes can be renewed', (tester) async {
    final backend = FakeBackend();
    await _pump(tester, backend);
    await _openPairing(tester, tab: 'Show code');
    backend.emit(EventKind.pairingBlocked);
    await _transition(tester);
    expect(find.textContaining('Too many wrong attempts'), findsOneWidget);
    await tester.tap(find.text('New code'));
    await tester.pump();
    await tester.pump();
    expect(find.text('ABCD-2345'), findsOneWidget);
  }, variant: _desktop);

  testWidgets('a typed code is formatted and errors are explained', (
    tester,
  ) async {
    final backend = FakeBackend()..failure = ApiError.wrongCode;
    await _pump(tester, backend);
    await _openPairing(tester, tab: 'Enter code');
    await tester.enterText(find.byType(TextField), 'abcd 2345xyz');
    await tester.pump();
    expect(find.text('ABCD-2345'), findsOneWidget);
    await tester.tap(find.text('Pair'));
    await tester.pump();
    expect(find.textContaining('The code does not match'), findsOneWidget);

    backend.failure = null;
    await tester.tap(find.text('Pair'));
    await _transition(tester);
    expect(backend.calls.last, isNot('settings'));
    expect(backend.calls, contains('join ABCD-2345'));
    expect(find.text('Paired with Studio'), findsOneWidget);
  }, variant: _desktop);

  testWidgets('history can be searched, copied and deleted', (tester) async {
    final backend = FakeBackend(
      peers: [peer('Studio', route: PeerRoute.lan)],
      history: [
        for (final name in ['apple', 'banana', 'cherry', 'date', 'elder'])
          item(name, source: 'Studio'),
      ],
    );
    await _pump(tester, backend);
    await tester.enterText(find.byType(TextField), 'BAN');
    await tester.pump();
    expect(find.text('banana'), findsOneWidget);
    expect(find.text('apple'), findsNothing);

    await tester.tap(find.byTooltip('Copy'));
    await tester.pumpAndSettle();
    expect(backend.calls, contains('copy banana'));
    expect(find.text('Copied'), findsOneWidget);
    await tester.tap(find.byTooltip('Delete'));
    expect(backend.calls, contains('delete banana'));
  }, variant: _desktop);

  testWidgets('devices show their route and need confirmation to remove', (
    tester,
  ) async {
    final backend = FakeBackend(
      peers: [
        peer('Studio', route: PeerRoute.lan),
        peer('Work PC', route: PeerRoute.relay, platform: 'windows'),
        peer('Old phone', platform: 'android'),
      ],
    );
    await _pump(tester, backend);
    expect(find.text('2 devices online'), findsOneWidget);
    await tester.tap(find.text('Devices'));
    await tester.pumpAndSettle();
    expect(find.text('Connected on local network'), findsOneWidget);
    expect(find.text('Connected through relay'), findsOneWidget);
    expect(find.text('Offline'), findsOneWidget);

    await tester.tap(find.byTooltip('Remove device').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(backend.calls, isNot(contains('remove Studio')));
    await tester.tap(find.byTooltip('Remove device').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove'));
    await tester.pumpAndSettle();
    expect(backend.calls, contains('remove Studio'));
  }, variant: _desktop);

  testWidgets('sending can be paused', (tester) async {
    final backend = FakeBackend(peers: [peer('Studio', route: PeerRoute.lan)]);
    await _pump(tester, backend);
    await tester.tap(find.byTooltip('Pause sending'));
    await tester.pumpAndSettle();
    expect(backend.settings.autoSend, isFalse);
    expect(find.text('Sending paused'), findsOneWidget);
  }, variant: _desktop);

  testWidgets('settings are saved and invalid ones explained', (tester) async {
    final backend = FakeBackend(peers: [peer('Studio')]);
    await _pump(tester, backend);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.enterText(find.widgetWithText(TextField, 'Test Mac'), 'Desk');
    await tester.pump();
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(backend.settings.deviceName, 'Desk');
    expect(find.text('Save'), findsNothing);

    backend.failure = ApiError.invalidRelay;
    final relay = find.widgetWithText(TextField, 'Relay address');
    await tester.scrollUntilVisible(relay, 200, scrollable: _settingsList);
    await tester.enterText(relay, 'ws://example.com');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(find.textContaining('starts with wss://'), findsOneWidget);
  }, variant: _desktop);

  testWidgets('a failed start is explained and can be retried', (tester) async {
    final backend = FakeBackend()..startError = ApiError.keyStore;
    await _pump(tester, backend);
    expect(find.text('Toss could not start'), findsOneWidget);
    backend.startError = null;
    await tester.tap(find.text('Try again'));
    await tester.pumpAndSettle();
    expect(find.text('Copy here, paste there'), findsOneWidget);
  }, variant: _desktop);

  testWidgets('phones send and apply text through the app', (tester) async {
    String? clipboard = 'from phone';
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'Clipboard.getData') return {'text': clipboard};
        if (call.method == 'Clipboard.setData') {
          clipboard = (call.arguments as Map)['text'] as String;
        }
        return null;
      },
    );
    final backend = FakeBackend(peers: [peer('Studio', route: PeerRoute.lan)]);
    await _pump(tester, backend);
    await tester.tap(find.text('Send clipboard'));
    await tester.pumpAndSettle();
    expect(backend.calls, contains('text from phone'));

    backend.emit(EventKind.itemReceived, device: 'Studio', itemId: 'from mac');
    await tester.pumpAndSettle();
    expect(clipboard, 'from mac');
    expect(find.text('Received from Studio'), findsOneWidget);

    clipboard = '';
    await tester.tap(find.text('Send clipboard'));
    await tester.pumpAndSettle();
    expect(find.text('The clipboard has no text to send.'), findsOneWidget);
  }, variant: _mobile);

  testWidgets('phones reconnect when the app comes back', (tester) async {
    final backend = FakeBackend(peers: [peer('Studio')]);
    await _pump(tester, backend);
    for (final state in const [
      AppLifecycleState.inactive,
      AppLifecycleState.hidden,
      AppLifecycleState.paused,
      AppLifecycleState.hidden,
      AppLifecycleState.inactive,
      AppLifecycleState.resumed,
    ]) {
      tester.binding.handleAppLifecycleStateChanged(state);
    }
    await tester.pumpAndSettle();
    expect(backend.calls, ['reconnect']);
  }, variant: _mobile);

  for (final size in const [Size(320, 568), Size(380, 520), Size(1400, 900)]) {
    testWidgets('no overflow at $size with large text', (tester) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      tester.platformDispatcher.textScaleFactorTestValue = 1.5;
      addTearDown(tester.view.reset);
      addTearDown(tester.platformDispatcher.clearAllTestValues);
      final backend = FakeBackend(
        peers: [
          peer('A very long device name that cannot fit', lastSeenMs: 1),
          peer('Studio', route: PeerRoute.relay),
        ],
        history: [
          item('word ' * 200, source: 'A very long device name'),
          item('big.zip', kind: ContentKind.files, hasContent: false),
        ],
      );
      await _pump(tester, backend);
      for (final icon in [Icons.devices_outlined, Icons.settings_outlined]) {
        await tester.tap(find.byIcon(icon).first);
        await tester.pumpAndSettle();
      }
      expect(tester.takeException(), isNull);
    }, variant: _desktop);
  }
}
