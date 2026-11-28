import { RefreshCw, ZoomIn, ZoomOut } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke } from '../../services/tauriBridge';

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

export function ImagePreview({ path, name }: { path: string; name: string }) {
  const labels = useDisplayLanguage();
  const [image, setImage] = useState<ImageFile>();
  const [dimensions, setDimensions] = useState<{ width: number; height: number }>();
  const [zoom, setZoom] = useState<'fit' | number>('fit');
  const [error, setError] = useState<string>();
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    setError(undefined);
    try {
      const result = await invoke<ImageFile>('fs_read_image', { path });
      setImage(result);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [path]);

  useEffect(() => {
    setDimensions(undefined);
    setZoom('fit');
    void load();
  }, [load]);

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
          <button type="button" onClick={() => void load()} title={labels.reloadFromDisk} aria-label={labels.reloadFromDisk}>
            <RefreshCw aria-hidden="true" />
          </button>
          <button type="button" aria-pressed={zoom === 'fit'} onClick={() => setZoom('fit')}>{labels.zoomFit}</button>
          <button type="button" aria-pressed={zoom === 1} onClick={() => setZoom(1)}>100%</button>
          <button type="button" onClick={() => stepZoom(-0.25)} title={labels['zoom-out']} aria-label={labels['zoom-out']}>
            <ZoomOut aria-hidden="true" />
          </button>
          <button type="button" onClick={() => stepZoom(0.25)} title={labels['zoom-in']} aria-label={labels['zoom-in']}>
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
        <div className="image-stage">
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
    </div>
  );
}
