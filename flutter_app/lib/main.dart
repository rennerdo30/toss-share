import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'src/app.dart';
import 'src/backend.dart';
import 'src/model.dart';
import 'src/platform.dart';
import 'src/rust/frb_generated.dart';

const _fontLicense = 'assets/fonts/OFL.txt';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  LicenseRegistry.addLicense(() async* {
    final text = await rootBundle.loadString(_fontLicense);
    yield LicenseEntryWithLineBreaks(['Open Sans'], text);
  });
  await RustLib.init();
  const backend = RustBackend();
  _logErrors(backend);
  final model = AppModel(backend);
  runApp(TossApp(model: model, desktop: isDesktop));
  await model.start();
}

/// Only the type of an error is logged, because its message could quote what
/// the user copied.
void _logErrors(Backend backend) {
  void log(Object error, StackTrace? stack) =>
      backend.logError('${error.runtimeType}\n${stack ?? ''}');

  final present = FlutterError.onError;
  FlutterError.onError = (details) {
    present?.call(details);
    log(details.exception, details.stack);
  };
  PlatformDispatcher.instance.onError = (error, stack) {
    log(error, stack);
    // Flutter still prints it.
    return false;
  };
}
