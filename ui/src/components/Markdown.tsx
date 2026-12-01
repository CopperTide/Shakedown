import { memo } from 'react';
import type { Components } from 'react-markdown';
import ReactMarkdown from 'react-markdown';
import { Link } from 'react-router-dom';
import remarkGfm from 'remark-gfm';
import { cn } from '@/lib/cn';
import { inApp } from '@/lib/url';

const LINK = 'text-fg underline decoration-line-strong underline-offset-2 hover:decoration-fg';

/**
 * An agent's or a model's text as Markdown (GitHub-flavoured: lists, tables, code, bold).
 * Raw HTML in the text is never rendered (react-markdown's default), so model output can't
 * put markup or scripts on the page. Images are named, not loaded: text from a run could put private
 * data in an image's address, and no one would have to click. Links open in a new tab without a referrer.
 */
const parts: Components = {
  p: ({ children }) => <p className="my-2 first:mt-0 last:mb-0">{children}</p>,
  ul: ({ children }) => <ul className="my-2 list-disc pl-6">{children}</ul>,
  ol: ({ children }) => <ol className="my-2 list-decimal pl-6">{children}</ol>,
  li: ({ children }) => <li className="my-1">{children}</li>,
  h1: ({ children }) => <p className="mt-3 mb-1 font-semibold">{children}</p>,
  h2: ({ children }) => <p className="mt-3 mb-1 font-semibold">{children}</p>,
  h3: ({ children }) => <p className="mt-2 mb-1 font-semibold">{children}</p>,
  h4: ({ children }) => <p className="mt-2 mb-1 font-semibold">{children}</p>,
  strong: ({ children }) => <strong className="font-semibold">{children}</strong>,
  a: ({ href, children }) => <a href={href} target="_blank" rel="noreferrer noopener" className={LINK}>{children}</a>,
  blockquote: ({ children }) => <blockquote className="my-2 border-l-2 border-line pl-3 text-muted">{children}</blockquote>,
  code: ({ className, children }) => <code className={cn('rounded bg-sunken px-1 font-mono text-xs', className)}>{children}</code>,
  pre: ({ children }) => <pre className="my-2 overflow-x-auto rounded bg-sunken p-2 font-mono text-xs [&_code]:bg-transparent [&_code]:p-0">{children}</pre>,
  table: ({ children }) => <div className="my-2 overflow-x-auto"><table className="text-xs [&_td]:border [&_td]:border-line [&_td]:px-2 [&_th]:border [&_th]:border-line [&_th]:px-2 [&_th]:text-left">{children}</table></div>,
  // An image would be fetched as soon as it is drawn, from an address the text chose.
  img: ({ alt, src }) => <span className="text-muted">[image: {alt || String(src ?? '')}]</span>,
  hr: () => <hr className="my-2 border-line" />,
};

/** Links into the app go through the router, so the page doesn't reload; needs a router around it. */
const partsInApp: Components = {
  ...parts,
  a: ({ href, children }) => {
    const to = inApp(href);
    return to ? <Link to={to} className={LINK}>{children}</Link> : <a href={href} target="_blank" rel="noreferrer noopener" className={LINK}>{children}</a>;
  },
};

export default memo(function Markdown({ text, className, appLinks = false }: { text: string; className?: string; appLinks?: boolean }) {
  return (
    <div className={cn('break-words text-sm leading-relaxed', className)}>
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={appLinks ? partsInApp : parts}>{text}</ReactMarkdown>
    </div>
  );
});
