import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../backend.dart';
import '../desktop.dart';
import '../format.dart';
import '../model.dart';
import '../platform.dart';
import '../theme.dart';
import 'widgets.dart';

const _itemSizes = [5, 10, 25, 50, 100];
const _historyLengths = [25, 50, 100, 250, 1000];
const int _bytesPerMegabyte = 1024 * 1024;

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key});

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final model = ModelScope.of(context);
    final settings = model.settings;
    void change(Settings Function(Settings) update) =>
        unawaited(attempt(context, () => model.change(update)));

    return PageFrame(
      title: l10n.navSettings,
      child: ListView(
        padding: const EdgeInsets.fromLTRB(Gap.l, 0, Gap.l, Gap.l),
        children: [
          _Section(
            title: l10n.settingsDevice,
            children: [
              _EditableText(
                label: l10n.deviceName,
                value: settings.deviceName,
                onSave: (name) =>
                    model.change((s) => s.copyWith(deviceName: name)),
              ),
            ],
          ),
          _Section(
            title: l10n.settingsSync,
            children: [
              if (isDesktop)
                _Toggle(
                  title: l10n.autoSend,
                  body: l10n.autoSendBody,
                  value: settings.autoSend,
                  onChanged: (v) => change((s) => s.copyWith(autoSend: v)),
                )
              else
                ListTile(
                  title: Text(l10n.autoSend),
                  subtitle: Text(l10n.autoSendBodyMobile),
                ),
              _Toggle(
                title: l10n.autoApply,
                body: l10n.autoApplyBody,
                value: settings.autoApply,
                onChanged: (v) => change((s) => s.copyWith(autoApply: v)),
              ),
              _Toggle(
                title: l10n.syncText,
                value: settings.syncText,
                onChanged: (v) => change((s) => s.copyWith(syncText: v)),
              ),
              _Toggle(
                title: l10n.syncImages,
                value: settings.syncImages,
                onChanged: (v) => change((s) => s.copyWith(syncImages: v)),
              ),
              _Toggle(
                title: l10n.syncFiles,
                value: settings.syncFiles,
                onChanged: (v) => change((s) => s.copyWith(syncFiles: v)),
              ),
              _Choice(
                title: l10n.maxItemSize,
                value: settings.maxItemMb,
                options: _itemSizes,
                label: (mb) => formatSize(l10n, mb * _bytesPerMegabyte),
                onChanged: (v) => change((s) => s.copyWith(maxItemMb: v)),
              ),
            ],
          ),
          _Section(
            title: l10n.settingsHistory,
            children: [
              _Toggle(
                title: l10n.keepHistory,
                body: l10n.keepHistoryBody,
                value: settings.historyEnabled,
                onChanged: (v) => change((s) => s.copyWith(historyEnabled: v)),
              ),
              _Choice(
                title: l10n.historyLength,
                value: settings.historyItems,
                options: _historyLengths,
                label: (count) => '$count',
                onChanged: (v) => change((s) => s.copyWith(historyItems: v)),
              ),
              ListTile(
                title: Text(l10n.clearHistory),
                enabled: model.history.isNotEmpty,
                trailing: const Icon(Icons.delete_outline, size: 20),
                onTap: () => unawaited(_clearHistory(context)),
              ),
            ],
          ),
          _Section(
            title: l10n.settingsRelay,
            children: [
              ListTile(
                title: _RelayState(status: model.snapshot!.relay),
                subtitle: Padding(
                  padding: const EdgeInsets.only(top: Gap.xs),
                  child: Text(l10n.relayBody),
                ),
              ),
              _EditableText(
                label: l10n.relayAddress,
                hint: l10n.relayAddressHint,
                value: settings.relayUrl ?? '',
                onSave: (url) =>
                    model.change((s) => s.copyWith(relayUrl: () => url)),
              ),
            ],
          ),
          _Section(
            title: l10n.settingsApp,
            children: [
              if (isDesktop) ...[
                const _LaunchAtLoginTile(),
                ListTile(
                  title: Text(l10n.openLogs),
                  trailing: const Icon(Icons.open_in_new, size: 20),
                  onTap: () async =>
                      launchUrl((await logDirectory()).absolute.uri),
                ),
              ],
              ListTile(
                title: Text(l10n.licenses),
                trailing: const Icon(Icons.chevron_right, size: 20),
                onTap: () => showLicensePage(
                  context: context,
                  applicationName: l10n.appName,
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Future<void> _clearHistory(BuildContext context) async {
    final l10n = context.l10n;
    final confirmed = await confirm(
      context,
      title: l10n.clearHistoryTitle,
      body: l10n.clearHistoryBody,
      action: l10n.clear,
    );
    if (!confirmed || !context.mounted) return;
    await attempt(context, ModelScope.read(context).backend.clearHistory);
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.children});

  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: Gap.l),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: Gap.xs, bottom: Gap.s),
            child: Text(
              title,
              style: theme.textTheme.titleSmall?.copyWith(
                color: theme.colorScheme.onSurfaceVariant,
              ),
            ),
          ),
          Card(
            child: Column(
              children: [
                for (final (index, child) in children.indexed) ...[
                  if (index > 0) const Divider(),
                  child,
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _Toggle extends StatelessWidget {
  const _Toggle({
    required this.title,
    required this.value,
    required this.onChanged,
    this.body,
  });

  final String title;
  final String? body;
  final bool value;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) => SwitchListTile(
    title: Text(title),
    subtitle: body == null ? null : Text(body!),
    value: value,
    onChanged: onChanged,
  );
}

class _Choice extends StatelessWidget {
  const _Choice({
    required this.title,
    required this.value,
    required this.options,
    required this.label,
    required this.onChanged,
  });

  final String title;
  final int value;
  final List<int> options;
  final String Function(int) label;
  final ValueChanged<int> onChanged;

  @override
  Widget build(BuildContext context) => ListTile(
    title: Text(title),
    trailing: DropdownButton<int>(
      value: value,
      underline: const SizedBox.shrink(),
      items: [
        for (final option in {...options, value}.toList()..sort())
          DropdownMenuItem(value: option, child: Text(label(option))),
      ],
      onChanged: (value) {
        if (value != null) onChanged(value);
      },
    ),
  );
}

/// A text field with a save button that shows up once something changed.
class _EditableText extends StatefulWidget {
  const _EditableText({
    required this.label,
    required this.value,
    required this.onSave,
    this.hint,
  });

  final String label;
  final String? hint;
  final String value;
  final Future<void> Function(String) onSave;

  @override
  State<_EditableText> createState() => _EditableTextState();
}

class _EditableTextState extends State<_EditableText> {
  late final _controller = TextEditingController(text: widget.value);
  ApiError? _error;

  @override
  void didUpdateWidget(_EditableText old) {
    super.didUpdateWidget(old);
    // Pairing can set the relay, and saving normalizes what was typed.
    if (old.value != widget.value) _controller.text = widget.value;
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    ApiError? problem;
    try {
      await widget.onSave(_controller.text);
    } on ApiError catch (error) {
      problem = error;
    }
    if (!mounted) return;
    setState(() {
      _error = problem;
      if (problem == null) _controller.text = widget.value;
    });
  }

  @override
  Widget build(BuildContext context) {
    final error = _error;
    final changed = _controller.text != widget.value;
    return Padding(
      padding: const EdgeInsets.all(Gap.m),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: TextField(
              controller: _controller,
              autocorrect: false,
              onChanged: (_) => setState(() => _error = null),
              onSubmitted: (_) => _save(),
              decoration: InputDecoration(
                labelText: widget.label,
                hintText: widget.hint,
                isDense: true,
                errorText: error == null
                    ? null
                    : describeError(context.l10n, error),
              ),
            ),
          ),
          if (changed) ...[
            const SizedBox(width: Gap.s),
            FilledButton(onPressed: _save, child: Text(context.l10n.save)),
          ],
        ],
      ),
    );
  }
}

class _RelayState extends StatelessWidget {
  const _RelayState({required this.status});

  final RelayStatus status;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final colors = StatusColors.of(context);
    final (color, text) = switch (status) {
      RelayStatus.disabled => (
        Theme.of(context).colorScheme.outline,
        l10n.relayDisabled,
      ),
      RelayStatus.connecting => (colors.waiting, l10n.relayConnecting),
      RelayStatus.connected => (colors.online, l10n.relayConnected),
    };
    return Row(
      children: [
        StatusDot(color: color),
        const SizedBox(width: Gap.s),
        Text(text),
      ],
    );
  }
}

class _LaunchAtLoginTile extends StatefulWidget {
  const _LaunchAtLoginTile();

  @override
  State<_LaunchAtLoginTile> createState() => _LaunchAtLoginTileState();
}

class _LaunchAtLoginTileState extends State<_LaunchAtLoginTile> {
  bool _enabled = false;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    final enabled = await LaunchAtLogin.isEnabled();
    if (mounted) setState(() => _enabled = enabled);
  }

  @override
  Widget build(BuildContext context) => _Toggle(
    title: context.l10n.launchAtLogin,
    value: _enabled,
    onChanged: (enabled) async {
      final backend = ModelScope.read(context).backend;
      await attempt(
        context,
        () => LaunchAtLogin.set(backend, enabled: enabled),
      );
      // Show what the system accepted, not what was asked for.
      await _load();
    },
  );
}
