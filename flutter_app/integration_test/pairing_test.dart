/// Drives the real app, with the real engine, against a second device.
/// `scripts/test-app.sh` starts that device and passes its code.
///
/// Automatic sending and copying are turned off first, so the clipboard of the
/// machine running the test is neither read nor changed.
library;

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:toss/src/app.dart';
import 'package:toss/src/backend.dart';
import 'package:toss/src/model.dart';
import 'package:toss/src/platform.dart';
import 'package:toss/src/rust/frb_generated.dart';

const _code = String.fromEnvironment('PEER_CODE');

Future<void> _waitFor(WidgetTester tester, Finder finder) async {
  final deadline = DateTime.now().add(const Duration(seconds: 25));
  while (finder.evaluate().isEmpty) {
    if (DateTime.now().isAfter(deadline)) fail('timed out: $finder');
    await tester.pump(const Duration(milliseconds: 100));
  }
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('pairs, sends, receives and remembers', (tester) async {
    await RustLib.init();
    const backend = RustBackend();
    final directory = await Directory.systemTemp.createTemp('toss-test');
    // The system key store would ask for permission after every rebuild.
    final key = await RustBackend.generateMasterKey();
    Future<StartOptions> options() async {
      final real = await startOptions();
      return StartOptions(
        dataDir: directory.path,
        downloadDir: directory.path,
        logDir: directory.path,
        deviceName: 'App under test',
        platform: real.platform,
        masterKey: key,
      );
    }

    final model = AppModel(backend, options: options);
    await model.start();
    expect(model.startError, isNull);
    await model.change((s) => s.copyWith(autoSend: false, autoApply: false));
    final id = model.snapshot!.deviceId;

    await tester.pumpWidget(TossApp(model: model, desktop: true));
    await _waitFor(tester, find.text('Add device'));
    await tester.tap(find.text('Add device'));
    await _waitFor(tester, find.text('Enter code'));
    await tester.pump(const Duration(seconds: 1));
    await tester.tap(find.text('Enter code'));
    await tester.pump(const Duration(seconds: 1));
    await tester.enterText(find.byType(TextField), _code);
    await tester.pump();
    await tester.tap(find.text('Pair'));

    // Shown once the pairing page has closed itself.
    await _waitFor(tester, find.text('Paired with Test Peer'));
    await tester.pump(const Duration(seconds: 1));
    await tester.tap(find.text('Devices'));
    await _waitFor(tester, find.text('Test Peer'));
    await _waitFor(tester, find.text('Connected on local network'));

    await backend.sendText('hello from the app');
    await tester.tap(find.text('Clipboard'));
    await _waitFor(tester, find.text('echo: hello from the app'));

    // The database must bring everything back.
    await backend.stop();
    await model.start();
    expect(model.snapshot!.deviceId, id);
    expect(model.peers.single.name, 'Test Peer');
    expect(model.history, hasLength(2));
    await backend.stop();
    await directory.delete(recursive: true);
  });
}
