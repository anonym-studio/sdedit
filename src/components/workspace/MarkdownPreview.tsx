import { useRef, useState } from 'react';
import Markdown from 'react-markdown';
import rehypeSlug from 'rehype-slug';
import remarkGfm from 'remark-gfm';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { ContextMenu, copyText, menuAt, selectElementContents, type ContextMenuState } from './ContextMenu';

export default function MarkdownPreview({ content }: { content: string }) {
  const labels = useDisplayLanguage();
  const [linkError, setLinkError] = useState<string>();
  const [context, setContext] = useState<ContextMenuState>();
  const previewHost = useRef<HTMLDivElement>(null);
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
        <Markdown remarkPlugins={[remarkGfm]} rehypePlugins={[[rehypeSlug, { prefix: 'md-' }]]}
          components={{
            img: ({ alt }) => <span>{alt}</span>,
            table: ({ node: _node, ...props }) => <div className="markdown-table"><table {...props} /></div>,
            a: ({ children, href }) => {
              if (!href || !/^(#|https?:\/\/)/i.test(href)) return <span>{children}</span>;
              return <a href={href} onClick={event => {
                event.preventDefault();
                if (href.startsWith('#')) {
                  try {
                    const id = 'md-' + decodeURIComponent(href.slice(1));
                    previewHost.current?.querySelector(`#${CSS.escape(id)}`)?.scrollIntoView();
                  } catch {
                    // Ignore invalid fragment encoding.
                  }
                } else {
                  setLinkError(undefined);
                  void invoke('open_http_url', { url: href }).catch(error => setLinkError(errorMessage(error)));
                }
              }}>{children}</a>;
            },
          }}>
          {content}
        </Markdown>
      </div>
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
    </div>
  );
}
