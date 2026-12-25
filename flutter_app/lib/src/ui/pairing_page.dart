import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../backend.dart';
import '../format.dart';
import '../model.dart';
import '../platform.dart';
import '../theme.dart';
import 'widgets.dart';

const double _qrSize = 200;
const double _formWidth = 360;
const int _codeLength = 8;
const int _codeGroup = 4;

void openPairing(BuildContext context) => unawaited(
  Navigator.of(context)
      .push(MaterialPageRoute<void>(builder: (_) => const PairingPage())),
);

class PairingPage extends StatelessWidget {
  const PairingPage({super.key});

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return DefaultTabController(
      length: 2,
      // A phone usually scans the code a computer shows.
      initialIndex: isDesktop ? 0 : 1,
      child: Scaffold(
        appBar: AppBar(
          title: Text(l10n.pairTitle),
          bottom: TabBar(
            tabs: [
              Tab(text: l10n.pairShowCode),
              Tab(text: l10n.pairEnterCode),
            ],
          ),
        ),
        body: const SafeArea(
          child: TabBarView(children: [_ShowCode(), _EnterCode()]),
        ),
      ),
    );
  }
}

class _Centered extends StatelessWidget {
  const _Centered({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(Gap.l),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: _formWidth),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: children,
        ),
      ),
    ),
  );
}

class _ShowCode extends StatefulWidget {
  const _ShowCode();

  @override
  State<_ShowCode> createState() => _ShowCodeState();
}

class _ShowCodeState extends State<_ShowCode> {
  late final AppModel _model;
  late final StreamSubscription<AppEvent> _notices;
  late final Timer _clock;
  PairingOffer? _offer;
  ApiError? _error;
  bool _expired = false;
  bool _blocked = false;

  @override
  void initState() {
    super.initState();
    _model = ModelScope.read(context);
    _notices = _model.notices.listen(_onEvent);
    _clock = Timer.periodic(const Duration(seconds: 1), (_) {
      if (_offer != null) setState(() {});
    });
    unawaited(_start());
  }

  @override
  void dispose() {
    _clock.cancel();
    unawaited(_notices.cancel());
    unawaited(_model.backend.cancelPairing());
    super.dispose();
  }

  Future<void> _start() async {
    setState(() {
      _offer = null;
      _error = null;
      _expired = false;
      _blocked = false;
    });
    try {
      final offer = await _model.backend.startPairing();
      if (mounted) setState(() => _offer = offer);
    } on ApiError catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  void _onEvent(AppEvent event) {
    switch (event.kind) {
      case EventKind.paired:
        Navigator.of(context).popUntil((route) => route.isFirst);
      case EventKind.pairingExpired:
        setState(() => _expired = true);
      case EventKind.pairingBlocked:
        setState(() => _blocked = true);
      default:
    }
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final theme = Theme.of(context);
    final problem = switch ((_error, _expired, _blocked)) {
      (final error?, _, _) => describeError(l10n, error),
      (_, true, _) => l10n.pairExpired,
      (_, _, true) => l10n.pairBlocked,
      _ => null,
    };
    if (problem != null) {
      return Message(
        icon: Icons.timer_off_outlined,
        title: problem,
        action: FilledButton(onPressed: _start, child: Text(l10n.pairNewCode)),
      );
    }
    final offer = _offer;
    if (offer == null) return const Center(child: CircularProgressIndicator());

    final remaining = DateTime.fromMillisecondsSinceEpoch(offer.expiresMs)
        .difference(DateTime.now());
    final seconds = remaining.isNegative ? 0 : remaining.inSeconds;
    final clock =
        '${seconds ~/ 60}:${(seconds % 60).toString().padLeft(2, '0')}';
    return _Centered(
      children: [
        Text(l10n.pairShowBody, textAlign: TextAlign.center),
        const SizedBox(height: Gap.l),
        Center(
          child: Container(
            // QR codes need a light background, also in the dark theme.
            decoration: BoxDecoration(
              color: Colors.white,
              borderRadius: BorderRadius.circular(cardRadius),
            ),
            padding: const EdgeInsets.all(Gap.m),
            child: QrImageView(
              data: offer.uri,
              size: _qrSize,
              padding: EdgeInsets.zero,
              semanticsLabel: l10n.qrLabel,
            ),
          ),
        ),
        const SizedBox(height: Gap.l),
        SelectableText(
          offer.code,
          textAlign: TextAlign.center,
          style: theme.textTheme.headlineMedium?.copyWith(
            fontWeight: FontWeight.w700,
            letterSpacing: 3,
          ),
        ),
        const SizedBox(height: Gap.xs),
        Text(
          l10n.pairExpires(clock),
          textAlign: TextAlign.center,
          style: theme.textTheme.bodySmall?.copyWith(
            color: theme.colorScheme.onSurfaceVariant,
          ),
        ),
        const _RelayHint(),
      ],
    );
  }
}

class _RelayHint extends StatelessWidget {
  const _RelayHint();

  @override
  Widget build(BuildContext context) {
    if (ModelScope.of(context).settings.relayUrl != null) {
      return const SizedBox.shrink();
    }
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: Gap.l),
      child: Text(
        context.l10n.pairNoRelayHint,
        textAlign: TextAlign.center,
        style: theme.textTheme.bodySmall?.copyWith(
          color: theme.colorScheme.onSurfaceVariant,
        ),
      ),
    );
  }
}

class _EnterCode extends StatefulWidget {
  const _EnterCode();

  @override
  State<_EnterCode> createState() => _EnterCodeState();
}

class _EnterCodeState extends State<_EnterCode> {
  final _code = TextEditingController();
  bool _busy = false;
  ApiError? _error;

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  Future<void> _join(String input) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final navigator = Navigator.of(context);
    try {
      // The shell announces the success.
      await ModelScope.read(context).backend.joinPairing(input);
      if (mounted) navigator.popUntil((route) => route.isFirst);
    } on ApiError catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _scan() async {
    final result = await Navigator.of(context)
        .push(MaterialPageRoute<String>(builder: (_) => const _Scanner()));
    if (result != null && mounted) await _join(result);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final error = _error;
    return _Centered(
      children: [
        if (!isDesktop) ...[
          FilledButton.icon(
            onPressed: _busy ? null : _scan,
            icon: const Icon(Icons.qr_code_scanner),
            label: Text(l10n.pairScan),
          ),
          const SizedBox(height: Gap.l),
        ],
        TextField(
          controller: _code,
          enabled: !_busy,
          autofocus: isDesktop,
          textAlign: TextAlign.center,
          autocorrect: false,
          enableSuggestions: false,
          textCapitalization: TextCapitalization.characters,
          inputFormatters: [CodeFormatter()],
          style: const TextStyle(fontSize: 20, letterSpacing: 3),
          decoration: InputDecoration(
            labelText: l10n.pairCodeLabel,
            hintText: l10n.pairCodeHint,
            errorText: error == null ? null : describeError(l10n, error),
            errorMaxLines: 3,
          ),
          onSubmitted: _join,
        ),
        const SizedBox(height: Gap.m),
        FilledButton(
          onPressed: _busy ? null : () => _join(_code.text),
          child: Text(l10n.pairButton),
        ),
        if (_busy) ...[
          const SizedBox(height: Gap.l),
          const LinearProgressIndicator(),
          const SizedBox(height: Gap.s),
          Text(l10n.pairSearching, textAlign: TextAlign.center),
        ],
        const _RelayHint(),
      ],
    );
  }
}

/// Formats input as `ABCD-EFGH` while typing.
class CodeFormatter extends TextInputFormatter {
  static final _ignored = RegExp('[^A-Z0-9]');

  @override
  TextEditingValue formatEditUpdate(
    TextEditingValue oldValue,
    TextEditingValue newValue,
  ) {
    var code = newValue.text.toUpperCase().replaceAll(_ignored, '');
    if (code.length > _codeLength) code = code.substring(0, _codeLength);
    if (code.length > _codeGroup) {
      code = '${code.substring(0, _codeGroup)}-${code.substring(_codeGroup)}';
    }
    return TextEditingValue(
      text: code,
      selection: TextSelection.collapsed(offset: code.length),
    );
  }
}

class _Scanner extends StatefulWidget {
  const _Scanner();

  @override
  State<_Scanner> createState() => _ScannerState();
}

class _ScannerState extends State<_Scanner> {
  static const _prefix = 'toss://';
  bool _done = false;

  void _onDetect(BarcodeCapture capture) {
    for (final barcode in capture.barcodes) {
      final value = barcode.rawValue;
      if (_done || value == null || !value.startsWith(_prefix)) continue;
      _done = true;
      Navigator.of(context).pop(value);
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: Text(context.l10n.pairScan)),
    body: Column(
      children: [
        Expanded(child: MobileScanner(onDetect: _onDetect)),
        SafeArea(
          child: Padding(
            padding: const EdgeInsets.all(Gap.l),
            child: Text(context.l10n.pairScanHint, textAlign: TextAlign.center),
          ),
        ),
      ],
    ),
  );
}
