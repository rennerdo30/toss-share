import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../backend.dart';
import '../desktop.dart';
import '../format.dart';
import '../model.dart';
import '../theme.dart';

void showNotice(BuildContext context, String text) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));
}

/// Runs an engine call and tells the user how it went. Returns whether it
/// succeeded.
Future<bool> attempt(
  BuildContext context,
  Future<void> Function() action, {
  String? success,
}) async {
  String? text = success;
  var succeeded = true;
  final l10n = context.l10n;
  try {
    await action();
  } on ApiError catch (error) {
    text = describeError(l10n, error);
    succeeded = false;
  }
  if (text != null && context.mounted) showNotice(context, text);
  return succeeded;
}

Future<bool> confirm(
  BuildContext context, {
  required String title,
  required String body,
  required String action,
}) async {
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) {
      final scheme = Theme.of(context).colorScheme;
      return AlertDialog(
        title: Text(title),
        content: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 380),
          child: Text(body),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(context.l10n.cancel),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: scheme.error,
              foregroundColor: scheme.onError,
            ),
            onPressed: () => Navigator.pop(context, true),
            child: Text(action),
          ),
        ],
      );
    },
  );
  return confirmed ?? false;
}

/// A page with a title, optional actions and centered content.
class PageFrame extends StatelessWidget {
  const PageFrame({
    required this.title,
    required this.child,
    this.actions = const [],
    super.key,
  });

  final String title;
  final List<Widget> actions;
  final Widget child;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topCenter,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: maxContentWidth),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(Gap.l, Gap.l, Gap.l, Gap.m),
            // Actions move below the title when there is no room beside it.
            child: Wrap(
              alignment: WrapAlignment.spaceBetween,
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: Gap.m,
              runSpacing: Gap.s,
              children: [
                SizedBox(
                  height: MediaQuery.textScalerOf(context).scale(44),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    widthFactor: 1,
                    child: Text(
                      title,
                      style: Theme.of(context).textTheme.headlineSmall,
                    ),
                  ),
                ),
                Wrap(
                  crossAxisAlignment: WrapCrossAlignment.center,
                  spacing: Gap.s,
                  children: actions,
                ),
              ],
            ),
          ),
          Expanded(child: child),
        ],
      ),
    ),
  );
}

/// The app icon. Decorative, because the name is always next to it.
class Logo extends StatelessWidget {
  const Logo({required this.size, super.key});

  final double size;

  @override
  Widget build(BuildContext context) => Image.asset(
    'assets/logo.png',
    width: size,
    height: size,
    filterQuality: FilterQuality.medium,
    excludeFromSemantics: true,
  );
}

/// Centered icon, text and an optional button, for empty and error states.
class Message extends StatelessWidget {
  const Message({
    required this.title,
    this.icon,
    this.body,
    this.action,
    super.key,
  });

  /// The logo is shown without one.
  final IconData? icon;
  final String title;
  final String? body;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(Gap.l),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 380),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (icon case final icon?)
                CircleAvatar(
                  radius: 32,
                  backgroundColor: theme.colorScheme.primaryContainer,
                  foregroundColor: theme.colorScheme.onPrimaryContainer,
                  child: Icon(icon, size: 30),
                )
              else
                const Logo(size: 88),
              const SizedBox(height: Gap.m),
              Text(
                title,
                textAlign: TextAlign.center,
                style: theme.textTheme.titleMedium,
              ),
              if (body case final body?) ...[
                const SizedBox(height: Gap.s),
                Text(
                  body,
                  textAlign: TextAlign.center,
                  style: theme.textTheme.bodyMedium?.copyWith(
                    color: theme.colorScheme.onSurfaceVariant,
                  ),
                ),
              ],
              if (action case final action?) ...[
                const SizedBox(height: Gap.l),
                action,
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class StatusDot extends StatelessWidget {
  const StatusDot({required this.color, super.key});

  final Color color;

  @override
  Widget build(BuildContext context) => Container(
    width: 8,
    height: 8,
    decoration: BoxDecoration(color: color, shape: BoxShape.circle),
  );
}

/// One line about the connection, with a button to pause sending.
class SyncStatus extends StatelessWidget {
  const SyncStatus({super.key});

  @override
  Widget build(BuildContext context) {
    final model = ModelScope.of(context);
    final theme = Theme.of(context);
    final colors = StatusColors.of(context);
    final sending = model.settings.autoSend;
    final color = switch ((model.onlineCount > 0, sending)) {
      (true, true) => colors.online,
      (_, false) => colors.waiting,
      _ => theme.colorScheme.outline,
    };
    return Row(
      children: [
        const SizedBox(width: Gap.s),
        StatusDot(color: color),
        const SizedBox(width: Gap.s),
        Expanded(
          child: Text(
            statusText(context.l10n, model),
            style: theme.textTheme.bodySmall,
          ),
        ),
        if (model.peers.isNotEmpty)
          IconButton(
            iconSize: 20,
            tooltip: sending
                ? context.l10n.pauseSending
                : context.l10n.resumeSending,
            icon: Icon(sending ? Icons.pause : Icons.play_arrow),
            onPressed: () => unawaited(
              attempt(
                context,
                () => model.change((s) => s.copyWith(autoSend: !sending)),
              ),
            ),
          ),
      ],
    );
  }
}
