import { RefreshCw, ZoomIn, ZoomOut } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { createLatest, fileVersions } from '../../services/fileRefresh';
import { ariaShortcut, getShortcutRevision, shortcutTooltip, subscribeShortcuts } from '../../services/keybindingService';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';

type ImageFile = {
  mime: string;
  dataUrl: string;
  bytes: number;
};

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function ImagePreview({ path, name, root }: { path: string; name: string; root?: string }) {
  const labels = useDisplayLanguage();
  const mac = /Mac/.test(navigator.platform);
  useSyncExternalStore(subscribeShortcuts, getShortcutRevision);
  const [image, setImage] = useState<ImageFile>();
  const [dimensions, setDimensions] = useState<{ width: number; height: number }>();
  const [zoom, setZoom] = useState<'fit' | number>('fit');
  const [error, setError] = useState<string>();
  const [loading, setLoading] = useState(true);
  const [context, setContext] = useState<ContextMenuState>();

  const latestLoad = useRef(createLatest()).current;
  const version = useSyncExternalStore(fileVersions.subscribe, () => fileVersions.version(path));

  const load = useCallback(async () => {
    const isLatest = latestLoad(path);
    setLoading(true);
    try {
      const result = await invoke<ImageFile>('fs_read_image', { path });
      if (!isLatest()) return;
      setImage(result);
      setError(undefined);
    } catch (err) {
      if (isLatest()) setError(errorMessage(err));
    } finally {
      if (isLatest()) setLoading(false);
    }
  }, [path]);

  useEffect(() => {
    setDimensions(undefined);
    setZoom('fit');
  }, [path]);

  // FW4: ファイルが変わった場合は、倍率を保ったまま読み直す
  useEffect(() => { void load(); }, [load, version]);

  const stepZoom = (delta: number) => {
    setZoom(current => {
      const base = current === 'fit' ? 1 : current;
      return Math.min(8, Math.max(0.1, Math.round((base + delta) * 100) / 100));
    });
  };

  return (
    <div className="editor-panel image-preview">
      <div className="editor-toolbar">
        <div className="editor-toolbar-primary">
          <button type="button" onClick={() => void load()} title={shortcutTooltip(labels.reloadFromDisk, 'reload-file', mac)} aria-label={labels.reloadFromDisk} aria-keyshortcuts={ariaShortcut('reload-file', mac)}>
            <RefreshCw aria-hidden="true" />
          </button>
          <button type="button" aria-pressed={zoom === 'fit'} onClick={() => setZoom('fit')}>{labels.zoomFit}</button>
          <button type="button" aria-pressed={zoom === 1} onClick={() => setZoom(1)}>100%</button>
          <button type="button" onClick={() => stepZoom(-0.25)} title={shortcutTooltip(labels['zoom-out'], 'image-zoom-out', mac)} aria-label={labels['zoom-out']} aria-keyshortcuts={ariaShortcut('image-zoom-out', mac)}>
            <ZoomOut aria-hidden="true" />
          </button>
          <button type="button" onClick={() => stepZoom(0.25)} title={shortcutTooltip(labels['zoom-in'], 'image-zoom-in', mac)} aria-label={labels['zoom-in']} aria-keyshortcuts={ariaShortcut('image-zoom-in', mac)}>
            <ZoomIn aria-hidden="true" />
          </button>
        </div>
        <div className="image-meta">
          {dimensions && <span>{dimensions.width} × {dimensions.height}</span>}
          {image && <span>{formatBytes(image.bytes)}</span>}
          {zoom !== 'fit' && <span>{Math.round(zoom * 100)}%</span>}
        </div>
      </div>
      {error && <p className="notice" role="alert">{error}</p>}
      {loading && !image && <p className="notice" role="status">{labels.loading}</p>}
      {image && (
        <div
          className="image-stage"
          onContextMenu={event => {
            const normalizedRoot = root?.replace(/[/\\]+$/, '');
            const relative = normalizedRoot && (path.startsWith(normalizedRoot + '/') || path.startsWith(normalizedRoot + '\\'))
              ? path.slice(normalizedRoot.length + 1)
              : path;
            const revealLabel = mac
              ? labels.revealInFinder
              : /Windows/.test(navigator.userAgent)
                ? labels.revealInExplorer
                : labels.revealInFileManager;
            setContext(menuAt(event, [
              { id: 'copy-absolute-path', label: labels.copyAbsolutePath, run: () => void copyText(path).catch(err => setError(errorMessage(err))) },
              { id: 'copy-relative-path', label: labels.copyRelativePath, run: () => void copyText(relative).catch(err => setError(errorMessage(err))) },
              { id: 'reveal-in-os', label: revealLabel, run: () => void invoke('fs_reveal_in_os', { path }).catch(err => setError(errorMessage(err))) },
            ]));
          }}
        >
          <img
            src={image.dataUrl}
            alt={name}
            style={zoom === 'fit'
              ? { maxWidth: '100%', maxHeight: '100%' }
              : dimensions
                ? { width: `${dimensions.width * zoom}px`, height: `${dimensions.height * zoom}px` }
                : undefined}
            onLoad={event => {
              const target = event.currentTarget;
              setDimensions({ width: target.naturalWidth, height: target.naturalHeight });
            }}
          />
        </div>
      )}
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
    </div>
  );
}
