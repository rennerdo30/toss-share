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
  final model = AppModel(const RustBackend());
  runApp(TossApp(model: model, desktop: isDesktop));
  await model.start();
}
