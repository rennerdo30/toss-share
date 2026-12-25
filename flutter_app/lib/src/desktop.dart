import 'dart:async';
import 'dart:io';
import 'dart:ui' show AppExitType;

import 'package:flutter/services.dart';
import 'package:tray_manager/tray_manager.dart';
import 'package:window_manager/window_manager.dart';

import 'backend.dart';
import 'l10n/app_localizations.dart';
import 'model.dart';

const _trayIcon = 'assets/tray_icon.png';
const _windowsTrayIcon = 'assets/tray_icon.ico';
const _linuxTrayIcon = 'assets/tray_icon_color.png';
const _windowSize = Size(900, 640);
const _minimumWindowSize = Size(380, 520);

/// Opening the app at login, implemented natively per platform.
abstract final class LaunchAtLogin {
  static const _channel = MethodChannel('toss.app/auto_start');

  static Future<bool> isEnabled() async {
    try {
      return await _channel.invokeMethod<bool>('isAutoStartEnabled') ?? false;
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }

  static Future<void> set(Backend backend, {required bool enabled}) async {
    final method = enabled ? 'enableAutoStart' : 'disableAutoStart';
    String reason;
    try {
      if (await _channel.invokeMethod<bool>(method) ?? false) return;
      reason = 'refused by the system';
    } on PlatformException catch (error) {
      reason = '${error.code}: ${error.message}';
    } on MissingPluginException {
      reason = 'not supported';
    }
    backend.logError('$method failed: $reason');
    throw ApiError.internal;
  }
}

/// The window and the tray icon with its menu. Closing the window only hides
/// it, and syncing continues from the tray.
class DesktopShell {
  DesktopShell(this._model, this._l10n);

  final AppModel _model;
  final AppLocalizations _l10n;

  // The icon disappears when these are garbage collected.
  final _icon = TrayIcon.create();
  final _menu = Menu.create();
  final _window = WindowManager.instance.getCurrent();
  MenuItem? _status;
  MenuItem? _send;
  MenuItem? _pause;

  void start() {
    _window
      ?..title = _l10n.appName
      ..setSize(_windowSize.toNative(), false)
      ..minimumSize = _minimumWindowSize.toNative()
      ..center()
      ..addListener(_onWindowEvent);

    final icon = _icon;
    final menu = _menu;
    if (icon == null || menu == null) return;
    _status = _addItem(menu, '', null)?..isEnabled = false;
    menu.addSeparator();
    _addItem(menu, _l10n.trayOpen, _open);
    _send = _addItem(
      menu,
      _l10n.sendClipboard,
      () => unawaited(_model.sendClipboard()),
    );
    _pause = _addItem(menu, _l10n.pauseSending, _togglePause);
    menu.addSeparator();
    _addItem(menu, _l10n.trayQuit, () => unawaited(_quit()));

    icon
      ..icon = ImageAsset.fromAsset(
        Platform.isWindows
            ? _windowsTrayIcon
            : Platform.isLinux
            ? _linuxTrayIcon
            : _trayIcon,
      )
      ..isIconTemplate = Platform.isMacOS
      ..setTooltip(_l10n.appName)
      ..setContextMenu(menu)
      // The menu is the convention on macOS and the only option on Linux. On
      // Windows a click opens the window.
      ..setContextMenuTrigger(
        Platform.isWindows
            ? ContextMenuTrigger.rightClicked
            : ContextMenuTrigger.clicked,
      )
      ..addListener((event) {
        if (Platform.isWindows && event is TrayIconClickedEvent) _open();
      })
      ..setVisible(true);
    _model.addListener(_update);
    _update();
  }

  void dispose() {
    _model.removeListener(_update);
    _icon?.dispose();
  }

  MenuItem? _addItem(Menu menu, String label, void Function()? onClick) {
    final item = MenuItem.createWithLabelAndType(label, MenuItemType.normal);
    if (onClick != null) {
      item?.addListener((event) {
        if (event is MenuItemClickedEvent) onClick();
      });
    }
    menu.addItem(item);
    return item;
  }

  void _update() {
    final started = _model.snapshot != null;
    final sending = started && _model.settings.autoSend;
    _status?.label = started ? statusText(_l10n, _model) : _l10n.appName;
    _send?.isEnabled = started;
    _pause
      ?..isEnabled = started
      ..label = sending ? _l10n.pauseSending : _l10n.resumeSending;
  }

  void _togglePause() =>
      unawaited(_model.change((s) => s.copyWith(autoSend: !s.autoSend)));

  void _open() => _window
    ?..show()
    ..focus();

  void _onWindowEvent(WindowEvent event) {
    if (event is WindowCloseRequestedEvent) {
      event.request.cancel();
      _window?.hide();
    }
  }

  Future<void> _quit() async {
    await _model.backend.stop();
    dispose();
    await ServicesBinding.instance.exitApplication(AppExitType.required);
  }
}

String statusText(AppLocalizations l10n, AppModel model) {
  if (model.peers.isEmpty) return l10n.statusNoDevices;
  if (!model.settings.autoSend) return l10n.statusPaused;
  final online = model.onlineCount;
  return online == 0 ? l10n.statusNoneOnline : l10n.statusSyncing(online);
}
