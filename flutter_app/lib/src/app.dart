import 'dart:async';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:material_ui/material_ui.dart';

import 'backend.dart';
import 'desktop.dart';
import 'format.dart';
import 'l10n/app_localizations.dart';
import 'model.dart';
import 'platform.dart';
import 'theme.dart';
import 'ui/clipboard_page.dart';
import 'ui/devices_page.dart';
import 'ui/settings_page.dart';
import 'ui/widgets.dart';

/// Narrower windows use the phone layout.
const double _wideLayout = 680;
const double _sidebarWidth = 216;

class TossApp extends StatelessWidget {
  const TossApp({required this.model, this.desktop = false, super.key});

  final AppModel model;

  /// Manage the window and show a tray icon.
  final bool desktop;

  @override
  Widget build(BuildContext context) => ModelScope(
    model: model,
    child: MaterialApp(
      onGenerateTitle: (context) => context.l10n.appName,
      debugShowCheckedModeBanner: false,
      theme: buildTheme(Brightness.light),
      darkTheme: buildTheme(Brightness.dark),
      localizationsDelegates: const [
        AppLocalizations.delegate,
        ...GlobalMaterialLocalizations.delegates,
      ],
      supportedLocales: AppLocalizations.supportedLocales,
      home: _Home(desktop: desktop),
    ),
  );
}

class _Home extends StatefulWidget {
  const _Home({required this.desktop});

  final bool desktop;

  @override
  State<_Home> createState() => _HomeState();
}

class _HomeState extends State<_Home> {
  int _page = 0;
  bool _dropping = false;
  DesktopShell? _shell;
  StreamSubscription<AppEvent>? _notices;
  AppLifecycleListener? _lifecycle;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final model = ModelScope.read(context);
    _notices ??= model.notices.listen(_notify);
    // Phones cut the connections of apps in the background.
    if (!isDesktop) {
      _lifecycle ??= AppLifecycleListener(
        onRestart: () {
          if (model.snapshot != null) unawaited(model.backend.reconnect());
        },
      );
    }
    if (widget.desktop && _shell == null) {
      final shell = _shell = DesktopShell(model, context.l10n);
      // Resizing the native window reports new metrics right away, which is
      // not allowed while widgets are being built.
      Timer.run(() {
        if (mounted) shell.start();
      });
    }
  }

  @override
  void dispose() {
    unawaited(_notices?.cancel());
    _lifecycle?.dispose();
    _shell?.dispose();
    super.dispose();
  }

  void _notify(AppEvent event) {
    final text = describeEvent(context.l10n, event);
    if (text != null) showNotice(context, text);
  }

  @override
  Widget build(BuildContext context) {
    final model = ModelScope.of(context);
    if (model.startError case final error?) {
      return _StartFailed(error: error, onRetry: model.start);
    }
    if (model.snapshot == null) {
      return const Scaffold(body: Center(child: CircularProgressIndicator()));
    }

    final l10n = context.l10n;
    final destinations = [
      (Icons.content_paste_outlined, Icons.content_paste, l10n.navClipboard),
      (Icons.devices_outlined, Icons.devices, l10n.navDevices),
      (Icons.settings_outlined, Icons.settings, l10n.navSettings),
    ];
    final body = IndexedStack(
      index: _page,
      children: const [ClipboardPage(), DevicesPage(), SettingsPage()],
    );
    void select(int page) => setState(() => _page = page);

    final layout = LayoutBuilder(
      builder: (context, constraints) {
        if (constraints.maxWidth < _wideLayout) {
          return Scaffold(
            body: SafeArea(child: body),
            bottomNavigationBar: NavigationBar(
              selectedIndex: _page,
              onDestinationSelected: select,
              destinations: [
                for (final (icon, selected, label) in destinations)
                  NavigationDestination(
                    icon: Icon(icon),
                    selectedIcon: Icon(selected),
                    label: label,
                  ),
              ],
            ),
          );
        }
        return Scaffold(
          body: Row(
            children: [
              _Sidebar(
                destinations: destinations,
                selected: _page,
                onSelect: select,
              ),
              const VerticalDivider(),
              Expanded(child: body),
            ],
          ),
        );
      },
    );
    if (!isDesktop) return layout;
    return DropTarget(
      onDragEntered: (_) => setState(() => _dropping = true),
      onDragExited: (_) => setState(() => _dropping = false),
      onDragDone: (details) {
        setState(() => _dropping = false);
        final paths = [for (final file in details.files) file.path];
        if (paths.isEmpty) return;
        unawaited(
          attempt(
            context,
            () => model.backend.sendFiles(paths),
            success: l10n.noticeSent,
          ),
        );
      },
      child: Stack(children: [layout, if (_dropping) const _DropOverlay()]),
    );
  }
}

class _Sidebar extends StatelessWidget {
  const _Sidebar({
    required this.destinations,
    required this.selected,
    required this.onSelect,
  });

  final List<(IconData, IconData, String)> destinations;
  final int selected;
  final ValueChanged<int> onSelect;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    return SizedBox(
      width: _sidebarWidth,
      child: Padding(
        padding: const EdgeInsets.all(Gap.m),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(Gap.s, Gap.s, 0, Gap.l),
              child: Row(
                children: [
                  const Logo(size: 30),
                  const SizedBox(width: Gap.s),
                  Text(
                    context.l10n.appName,
                    style: theme.textTheme.headlineSmall,
                  ),
                ],
              ),
            ),
            for (final (index, (icon, active, label)) in destinations.indexed)
              Padding(
                padding: const EdgeInsets.only(bottom: Gap.xs),
                child: Material(
                  color: index == selected
                      ? scheme.primaryContainer
                      : Colors.transparent,
                  borderRadius: BorderRadius.circular(controlRadius),
                  child: ListTile(
                    dense: true,
                    selected: index == selected,
                    selectedColor: scheme.onPrimaryContainer,
                    horizontalTitleGap: Gap.s,
                    contentPadding: const EdgeInsets.symmetric(
                      horizontal: Gap.s,
                    ),
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(controlRadius),
                    ),
                    leading: Icon(index == selected ? active : icon, size: 20),
                    title: Text(label, style: theme.textTheme.titleSmall),
                    onTap: () => onSelect(index),
                  ),
                ),
              ),
            const Spacer(),
            const SyncStatus(),
          ],
        ),
      ),
    );
  }
}

class _DropOverlay extends StatelessWidget {
  const _DropOverlay();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Positioned.fill(
      child: IgnorePointer(
        child: Container(
          margin: const EdgeInsets.all(Gap.m),
          decoration: BoxDecoration(
            color: scheme.primaryContainer.withValues(alpha: 0.95),
            borderRadius: BorderRadius.circular(cardRadius),
            border: Border.all(color: scheme.primary, width: 2),
          ),
          child: Material(
            type: MaterialType.transparency,
            child: Message(
              icon: Icons.file_upload_outlined,
              title: context.l10n.dropFiles,
            ),
          ),
        ),
      ),
    );
  }
}

class _StartFailed extends StatelessWidget {
  const _StartFailed({required this.error, required this.onRetry});

  final ApiError error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      child: Message(
        icon: Icons.error_outline,
        title: context.l10n.startFailed,
        body: describeError(context.l10n, error),
        action: FilledButton(
          onPressed: onRetry,
          child: Text(context.l10n.retry),
        ),
      ),
    ),
  );
}
