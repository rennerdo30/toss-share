/// Renders the main screens to PNG files for design review:
///
/// `flutter test test/screenshots_test.dart --dart-define=SCREENSHOTS=/some/dir`
library;

import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:toss/src/app.dart';
import 'package:toss/src/backend.dart';

import 'fake_backend.dart';

const _directory = String.fromEnvironment('SCREENSHOTS');
const _wide = Size(900, 640);
const _phone = Size(390, 780);

/// Tests use a placeholder font unless the real ones are loaded.
Future<void> _loadFonts() async {
  final manifest = await rootBundle.loadString('FontManifest.json');
  for (final font in jsonDecode(manifest) as List) {
    final loader = FontLoader(font['family'] as String);
    for (final asset in font['fonts'] as List) {
      loader.addFont(rootBundle.load(asset['asset'] as String));
    }
    await loader.load();
  }
}

FakeBackend _filled() => FakeBackend(
  relay: RelayStatus.connected,
  peers: [
    peer('MacBook Pro', route: PeerRoute.lan),
    peer('Office PC', route: PeerRoute.relay, platform: 'windows'),
    peer(
      'Pixel 11',
      platform: 'android',
      syncEnabled: false,
      lastSeenMs: DateTime.now()
          .subtract(const Duration(hours: 3))
          .millisecondsSinceEpoch,
    ),
  ],
  history: [
    item('https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html'),
    item(
      'Meeting moved to 14:30, room 4.12. Bring the quarterly numbers and the '
      'draft of the new contract so we can go through both.',
      source: 'Office PC',
      age: const Duration(minutes: 4),
    ),
    item(
      '',
      kind: ContentKind.image,
      source: 'MacBook Pro',
      age: const Duration(minutes: 26),
      size: 1843200,
    ),
    item(
      'invoice-2030-001.pdf\ninvoice-2030-002.pdf',
      kind: ContentKind.files,
      source: 'MacBook Pro',
      age: const Duration(hours: 2),
      size: 482133,
    ),
    item(
      'cargo test --workspace',
      source: 'MacBook Pro',
      age: const Duration(hours: 5),
    ),
  ],
);

void main() {
  Future<void> shoot(
    WidgetTester tester,
    String name,
    FakeBackend backend, {
    Size size = _wide,
    Brightness brightness = Brightness.light,
    Future<void> Function()? navigate,
  }) async {
    await tester.runAsync(_loadFonts);
    tester.view.physicalSize = size * 2;
    tester.view.devicePixelRatio = 2;
    tester.platformDispatcher.platformBrightnessTestValue = brightness;
    addTearDown(tester.view.reset);
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    debugDisableShadows = false;
    final model = await startedModel(backend);
    addTearDown(model.dispose);
    final key = GlobalKey();
    await tester.pumpWidget(
      RepaintBoundary(
        key: key,
        child: TossApp(model: model),
      ),
    );
    await tester.runAsync(
      () => precacheImage(
        const AssetImage('assets/logo.png'),
        tester.element(find.byType(TossApp)),
      ),
    );
    await tester.pumpAndSettle();
    await navigate?.call();
    await tester.pump(const Duration(seconds: 1));
    await tester.runAsync(() async {
      final boundary =
          key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      final image = await boundary.toImage(pixelRatio: 2);
      final data = await image.toByteData(format: ui.ImageByteFormat.png);
      await File('$_directory/$name.png')
          .writeAsBytes(data!.buffer.asUint8List());
    });
    debugDisableShadows = true;
  }

  const desktop = TargetPlatformVariant({TargetPlatform.macOS});
  const mobile = TargetPlatformVariant({TargetPlatform.android});

  group('screenshots', skip: _directory.isEmpty, () {
    for (final brightness in Brightness.values) {
      final mode = brightness.name;
      testWidgets('clipboard $mode', (tester) async {
        await shoot(
          tester,
          'clipboard-$mode',
          _filled(),
          brightness: brightness,
        );
      }, variant: desktop);
      testWidgets('devices $mode', (tester) async {
        await shoot(
          tester,
          'devices-$mode',
          _filled(),
          brightness: brightness,
          navigate: () => tester.tap(find.text('Devices')),
        );
      }, variant: desktop);
    }
    testWidgets('settings', (tester) async {
      await shoot(
        tester,
        'settings',
        _filled(),
        size: const Size(900, 1320),
        navigate: () => tester.tap(find.text('Settings')),
      );
    }, variant: desktop);
    testWidgets('welcome', (tester) async {
      await shoot(tester, 'welcome', FakeBackend());
    }, variant: desktop);
    testWidgets('pairing', (tester) async {
      await shoot(
        tester,
        'pairing',
        FakeBackend(),
        navigate: () async {
          await tester.tap(find.text('Add device'));
          await tester.pump();
          await tester.pump(const Duration(seconds: 1));
        },
      );
    }, variant: desktop);
    testWidgets('phone', (tester) async {
      await shoot(tester, 'phone-clipboard', _filled(), size: _phone);
    }, variant: mobile);
    testWidgets('phone pairing', (tester) async {
      await shoot(
        tester,
        'phone-pairing',
        FakeBackend(),
        size: _phone,
        navigate: () async {
          await tester.tap(find.text('Add device'));
          await tester.pump();
          await tester.pump(const Duration(seconds: 1));
        },
      );
    }, variant: mobile);
  });
}
