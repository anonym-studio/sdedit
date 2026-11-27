import { useRef, useState } from 'react';
import Markdown from 'react-markdown';
import rehypeSlug from 'rehype-slug';
import remarkGfm from 'remark-gfm';
import { errorMessage, invoke } from '../../services/tauriBridge';

export default function MarkdownPreview({ content }: { content: string }) {
  const [linkError, setLinkError] = useState<string>();
  const previewHost = useRef<HTMLDivElement>(null);
  return (
    <div className="markdown-preview" tabIndex={0} ref={previewHost}>
      {linkError && <p role="alert">{linkError}</p>}
      <Markdown remarkPlugins={[remarkGfm]} rehypePlugins={[[rehypeSlug, { prefix: 'md-' }]]}
        components={{
          img: ({ alt }) => <span>{alt}</span>,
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
  );
}
