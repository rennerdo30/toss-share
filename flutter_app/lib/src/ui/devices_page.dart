import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../backend.dart';
import '../format.dart';
import '../model.dart';
import '../platform.dart';
import '../theme.dart';
import 'pairing_page.dart';
import 'widgets.dart';

class DevicesPage extends StatelessWidget {
  const DevicesPage({super.key});

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final peers = ModelScope.of(context).peers;
    final add = FilledButton.icon(
      onPressed: () => openPairing(context),
      icon: const Icon(Icons.add, size: 20),
      label: Text(l10n.addDevice),
    );
    if (peers.isEmpty) {
      return Message(
        icon: Icons.devices,
        title: l10n.devicesEmptyTitle,
        body: l10n.devicesEmptyBody,
        action: add,
      );
    }
    return PageFrame(
      title: l10n.navDevices,
      actions: [add],
      child: ListView.separated(
        padding: const EdgeInsets.fromLTRB(Gap.l, 0, Gap.l, Gap.l),
        itemCount: peers.length,
        separatorBuilder: (_, _) => const SizedBox(height: Gap.s),
        itemBuilder: (_, index) => _PeerTile(peer: peers[index]),
      ),
    );
  }
}

class _PeerTile extends StatelessWidget {
  const _PeerTile({required this.peer});

  final Peer peer;

  Future<void> _remove(BuildContext context) async {
    final l10n = context.l10n;
    final confirmed = await confirm(
      context,
      title: l10n.removeDeviceTitle(peer.name),
      body: l10n.removeDeviceBody,
      action: l10n.remove,
    );
    if (!confirmed || !context.mounted) return;
    final backend = ModelScope.read(context).backend;
    await attempt(context, () => backend.removePeer(peer.id));
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final theme = Theme.of(context);
    final backend = ModelScope.read(context).backend;
    final status = switch ((peer.route, peer.lastSeenMs)) {
      (PeerRoute.lan, _) => l10n.routeLan,
      (PeerRoute.relay, _) => l10n.routeRelay,
      (null, final seen?) => l10n.lastSeen(formatTime(l10n, seen.toInt())),
      (null, null) => l10n.offline,
    };
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(Gap.m, Gap.m, Gap.s, Gap.m),
        child: Row(
          children: [
            Icon(platformIcon(peer.platform), size: 28),
            const SizedBox(width: Gap.m),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    peer.name,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.titleMedium,
                  ),
                  const SizedBox(height: Gap.xs),
                  Row(
                    children: [
                      StatusDot(
                        color: peer.route == null
                            ? theme.colorScheme.outline
                            : StatusColors.of(context).online,
                      ),
                      const SizedBox(width: Gap.s),
                      Expanded(
                        child: Text(
                          status,
                          style: theme.textTheme.bodySmall?.copyWith(
                            color: theme.colorScheme.onSurfaceVariant,
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
            Tooltip(
              message: l10n.syncWithDevice,
              child: Semantics(
                label: l10n.syncWithDevice,
                child: Switch(
                  value: peer.syncEnabled,
                  onChanged: (enabled) => unawaited(
                    attempt(
                      context,
                      () => backend.setPeerSync(peer.id, enabled: enabled),
                    ),
                  ),
                ),
              ),
            ),
            IconButton(
              tooltip: l10n.removeDevice,
              icon: const Icon(Icons.delete_outline, size: 20),
              onPressed: () => unawaited(_remove(context)),
            ),
          ],
        ),
      ),
    );
  }
}

IconData platformIcon(String platform) => switch (platform) {
  'macos' => Icons.laptop_mac,
  'windows' => Icons.laptop_windows,
  'linux' => Icons.computer,
  'ios' => Icons.phone_iphone,
  'android' => Icons.phone_android,
  _ => isDesktop ? Icons.computer : Icons.devices_other,
};
