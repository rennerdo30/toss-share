import 'dart:async';
import 'dart:typed_data';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../backend.dart';
import '../format.dart';
import '../model.dart';
import '../platform.dart';
import '../theme.dart';
import 'pairing_page.dart';
import 'widgets.dart';

const double _thumbnailSize = 40;
const int _searchThreshold = 5;
const _pngType = 'image/png';

class ClipboardPage extends StatefulWidget {
  const ClipboardPage({super.key});

  @override
  State<ClipboardPage> createState() => _ClipboardPageState();
}

class _ClipboardPageState extends State<ClipboardPage> {
  final _search = TextEditingController();

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  Future<void> _sendClipboard() async {
    final l10n = context.l10n;
    final model = ModelScope.read(context);
    var found = true;
    final sent = await attempt(
      context,
      () async => found = await model.sendClipboard(),
    );
    if (!sent || !mounted) return;
    showNotice(context, found ? l10n.noticeSent : l10n.noticeClipboardEmpty);
  }

  Future<void> _sendFiles() async {
    final files = await openFiles();
    if (files.isEmpty || !mounted) return;
    final backend = ModelScope.read(context).backend;
    await attempt(
      context,
      () => backend.sendFiles([for (final file in files) file.path]),
      success: context.l10n.noticeSent,
    );
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final model = ModelScope.of(context);
    if (model.peers.isEmpty && model.history.isEmpty) {
      return Message(
        icon: Icons.sync_alt,
        title: l10n.welcomeTitle,
        body: l10n.welcomeBody,
        action: FilledButton.icon(
          onPressed: () => openPairing(context),
          icon: const Icon(Icons.add),
          label: Text(l10n.addDevice),
        ),
      );
    }

    final query = _search.text.trim().toLowerCase();
    final items = [
      for (final item in model.history)
        if (query.isEmpty || item.preview.toLowerCase().contains(query)) item,
    ];
    return PageFrame(
      title: l10n.navClipboard,
      actions: [
        IconButton(
          tooltip: l10n.sendFiles,
          onPressed: _sendFiles,
          icon: const Icon(Icons.attach_file),
        ),
        FilledButton.icon(
          onPressed: _sendClipboard,
          icon: const Icon(Icons.send, size: 18),
          label: Text(l10n.sendClipboard),
        ),
      ],
      child: Column(
        children: [
          if (model.history.length >= _searchThreshold)
            Padding(
              padding: const EdgeInsets.fromLTRB(Gap.l, 0, Gap.l, Gap.m),
              child: TextField(
                controller: _search,
                onChanged: (_) => setState(() {}),
                decoration: InputDecoration(
                  hintText: l10n.searchHint,
                  prefixIcon: const Icon(Icons.search, size: 20),
                  isDense: true,
                ),
              ),
            ),
          Expanded(child: _list(model, items, searching: query.isNotEmpty)),
        ],
      ),
    );
  }

  Widget _list(
    AppModel model,
    List<HistoryItem> items, {
    required bool searching,
  }) {
    final l10n = context.l10n;
    if (items.isEmpty) {
      if (searching) {
        return Message(icon: Icons.search_off, title: l10n.noMatches);
      }
      return Message(
        icon: Icons.content_paste,
        title: model.settings.historyEnabled
            ? l10n.historyEmptyTitle
            : l10n.historyOff,
        body: isDesktop ? l10n.historyEmptyBody : l10n.historyEmptyBodyMobile,
      );
    }
    return ListView.separated(
      padding: const EdgeInsets.fromLTRB(Gap.l, 0, Gap.l, Gap.l),
      itemCount: items.length,
      separatorBuilder: (_, _) => const SizedBox(height: Gap.s),
      itemBuilder: (_, index) =>
          _HistoryTile(item: items[index], key: ValueKey(items[index].id)),
    );
  }
}

class _HistoryTile extends StatelessWidget {
  const _HistoryTile({required this.item, super.key});

  final HistoryItem item;

  bool get _isText =>
      item.kind == ContentKind.text || item.kind == ContentKind.html;

  /// Phones can only copy text, everything else goes to the share sheet.
  bool get _canCopy => isDesktop || _isText;

  Future<void> _copy(BuildContext context) => attempt(
    context,
    () => ModelScope.read(context).copy(item),
    success: context.l10n.copied,
  );

  Future<void> _share(BuildContext context) => attempt(context, () async {
    final l10n = context.l10n;
    final content = await ModelScope.read(context).backend.itemContent(item.id);
    final files = [
      if (content.png case final png?)
        XFile.fromData(png, mimeType: _pngType, name: '${l10n.imageItem}.png'),
      for (final file in content.files)
        XFile.fromData(file.data, name: file.name),
    ];
    await SharePlus.instance.share(
      files.isEmpty
          ? ShareParams(text: content.text)
          : ShareParams(
              files: files,
              fileNameOverrides: [for (final file in files) file.name],
            ),
    );
  });

  Future<void> _delete(BuildContext context) => attempt(
    context,
    () => ModelScope.read(context).backend.removeHistoryItem(item.id),
  );

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final theme = Theme.of(context);
    final title = switch (item.kind) {
      ContentKind.text || ContentKind.html => item.preview.trim(),
      ContentKind.image => l10n.imageItem,
      ContentKind.files => item.preview.replaceAll('\n', ', '),
    };
    final source = item.source ?? l10n.thisDevice;
    final time = formatTime(l10n, item.createdMs);
    // The size of a text is of no interest.
    final details = _isText
        ? l10n.textDetails(source, time)
        : l10n.itemDetails(source, time, formatSize(l10n, item.size.toInt()));
    final action = _canCopy ? _copy : _share;
    return Card(
      child: InkWell(
        onTap: item.hasContent ? () => unawaited(action(context)) : null,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(Gap.m, 12, Gap.s, 12),
          child: Row(
            children: [
              _Leading(item: item),
              const SizedBox(width: Gap.m),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: theme.textTheme.bodyMedium,
                    ),
                    const SizedBox(height: Gap.xs),
                    Text(
                      item.hasContent
                          ? details
                          : '$details\n${l10n.contentNotKept}',
                      maxLines: item.hasContent ? 1 : 2,
                      overflow: TextOverflow.ellipsis,
                      style: theme.textTheme.bodySmall?.copyWith(
                        color: theme.colorScheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
              if (item.hasContent)
                IconButton(
                  tooltip: _canCopy ? l10n.copy : l10n.share,
                  icon: Icon(_canCopy ? Icons.copy : Icons.ios_share, size: 18),
                  onPressed: () => unawaited(action(context)),
                ),
              IconButton(
                tooltip: l10n.delete,
                icon: const Icon(Icons.close, size: 18),
                onPressed: () => unawaited(_delete(context)),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _Leading extends StatelessWidget {
  const _Leading({required this.item});

  final HistoryItem item;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final icon = Icon(
      switch (item.kind) {
        ContentKind.text || ContentKind.html => Icons.notes,
        ContentKind.image => Icons.image_outlined,
        ContentKind.files => Icons.insert_drive_file_outlined,
      },
      size: 20,
      color: scheme.onPrimaryContainer,
    );
    return ClipRRect(
      borderRadius: BorderRadius.circular(controlRadius),
      child: Container(
        width: _thumbnailSize,
        height: _thumbnailSize,
        color: scheme.primaryContainer,
        alignment: Alignment.center,
        child: item.kind == ContentKind.image && item.hasContent
            ? _Thumbnail(id: item.id, fallback: icon)
            : icon,
      ),
    );
  }
}

class _Thumbnail extends StatefulWidget {
  const _Thumbnail({required this.id, required this.fallback});

  final String id;
  final Widget fallback;

  @override
  State<_Thumbnail> createState() => _ThumbnailState();
}

class _ThumbnailState extends State<_Thumbnail> {
  /// Kept only while the tile is on screen, because images can be large.
  Uint8List? _png;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final backend = ModelScope.read(context).backend;
      final png = (await backend.itemContent(widget.id)).png;
      if (mounted) setState(() => _png = png);
    } on ApiError {
      // The icon stays.
    }
  }

  @override
  Widget build(BuildContext context) {
    final png = _png;
    if (png == null) return widget.fallback;
    final pixels = _thumbnailSize * MediaQuery.devicePixelRatioOf(context);
    return Image.memory(
      png,
      width: _thumbnailSize,
      height: _thumbnailSize,
      cacheWidth: pixels.round(),
      fit: BoxFit.cover,
      gaplessPlayback: true,
      errorBuilder: (_, _, _) => widget.fallback,
    );
  }
}
