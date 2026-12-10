import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import Markdown, { type Components } from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { getDisplayLanguage, useDisplayLanguage } from '../../services/displayLanguage';
import { fileVersions } from '../../services/fileRefresh';
import { headingIdPrefix, markdownRehypePlugins } from '../../services/markdownHtml';
import { resolveMarkdownTarget, type MarkdownTarget } from '../../services/markdownLinks';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { ContextMenu, copyText, menuAt, selectElementContents, type ContextMenuState } from './ContextMenu';

// 表示できる画像（SVG は対象外）。大きさと場所は Rust 側で検証する
const imagePattern = /\.(png|jpe?g|gif|webp|bmp|ico|avif)$/i;

type ImageCache = Map<string, Promise<string>>;

/** 読み込めない画像は代替テキストを表示する */
function LocalImage({ path, alt, width, height, cache }: { path: string; alt?: string; width?: string | number; height?: string | number; cache: ImageCache }) {
  const [loaded, setLoaded] = useState<{ path: string; url: string }>();
  // FW4: 画像が変わった場合は読み直す。読み込むまでは前の画像を表示する
  const version = useSyncExternalStore(fileVersions.subscribe, () => fileVersions.version(path));
  useEffect(() => {
    let disposed = false;
    const key = `${version}:${path}`;
    let request = cache.get(key);
    if (!request) {
      request = invoke<{ dataUrl: string }>('fs_read_image', { path }).then(image => image.dataUrl);
      cache.set(key, request);
    }
    void request.then(
      url => { if (!disposed) setLoaded({ path, url }); },
      () => { if (!disposed) setLoaded(undefined); },
    );
    return () => { disposed = true; };
  }, [path, cache, version]);
  const source = loaded?.path === path ? loaded.url : undefined;
  return source ? <img src={source} alt={alt ?? ''} width={width} height={height} /> : <span>{alt}</span>;
}

export default function MarkdownPreview({ content, path, root, anchor, openPath }: {
  content: string;
  path: string;
  root?: string;
  /** ほかの Markdown のリンクから開いた場合の移動先 */
  anchor?: { id: string; seq: number };
  /** ワークスペース内のファイルかフォルダーを開く。存在しない場合は false */
  openPath?: (target: MarkdownTarget) => Promise<boolean>;
}) {
  const labels = useDisplayLanguage();
  const [linkError, setLinkError] = useState<string>();
  const [context, setContext] = useState<ContextMenuState>();
  const previewHost = useRef<HTMLDivElement>(null);
  const images = useRef<ImageCache>(new Map());
  const openPathRef = useRef(openPath);
  openPathRef.current = openPath;

  function scrollToId(id: string) {
    previewHost.current?.querySelector(`#${CSS.escape(headingIdPrefix + id)}`)?.scrollIntoView();
  }

  useEffect(() => {
    if (!anchor) return;
    const frame = requestAnimationFrame(() => scrollToId(anchor.id));
    return () => cancelAnimationFrame(frame);
  }, [anchor?.seq]);

  // 描画のたびに要素の種類が変わると画像が作り直されるため、対象のファイルが変わるまで保つ
  const components = useMemo<Components>(() => ({
    img: ({ src, alt, width, height }) => {
      const target = typeof src === 'string' ? resolveMarkdownTarget(src, path, root) : undefined;
      // Web の画像は読み込まない
      return typeof target === 'object' && imagePattern.test(target.path)
        ? <LocalImage path={target.path} alt={alt} width={width} height={height} cache={images.current} />
        : <span>{alt}</span>;
    },
    table: ({ node: _node, ...props }) => <div className="markdown-table"><table {...props} /></div>,
    a: ({ node: _node, children, href, ...props }) => {
      const target = href ? resolveMarkdownTarget(href, path, root) : undefined;
      if (!href || (!target && !/^(#|https?:\/\/)/i.test(href))) return <span {...props}>{children}</span>;
      return <a {...props} href={href} onClick={event => {
        event.preventDefault();
        setLinkError(undefined);
        const fail = (error: unknown) => setLinkError(errorMessage(error));
        if (href.startsWith('#')) {
          try {
            scrollToId(decodeURIComponent(href.slice(1)));
          } catch {
            // Ignore invalid fragment encoding.
          }
        } else if (!target) {
          void invoke('open_http_url', { url: href }).catch(fail);
        } else if (target === 'outside') {
          setLinkError(getDisplayLanguage().linkOutsideWorkspace.replace('{path}', () => href));
        } else {
          void openPathRef.current?.(target).then(found => {
            if (!found) setLinkError(getDisplayLanguage().openPathNotFound.replace('{paths}', () => target.path));
          }, fail);
        }
      }}>{children}</a>;
    },
  }), [path, root]);

  return (
    <div
      className="markdown-preview"
      tabIndex={0}
      ref={previewHost}
      onContextMenu={event => {
        const selectedText = window.getSelection()?.toString() ?? '';
        setContext(menuAt(event, [
          { id: 'copy', label: labels.copy, disabled: !selectedText, run: () => void copyText(selectedText).catch(error => setLinkError(errorMessage(error))) },
          { id: 'select-all', label: labels.selectAll, run: () => selectElementContents(previewHost.current) },
        ]));
      }}
    >
      <div className="markdown-body">
        {linkError && <p role="alert">{linkError}</p>}
        <Markdown remarkPlugins={[remarkGfm]} rehypePlugins={markdownRehypePlugins} components={components}>
          {content}
        </Markdown>
      </div>
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
    </div>
  );
}
