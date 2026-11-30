// Any input or result, as text a person can read: a label and a value a line, long text in a box
// of its own, pages as links, and anything nested as JSON.
import { CodeBlock } from '@/components/ui/code-block';
import { cn } from '@/lib/cn';
import { pretty } from '@/lib/format';
import { asRecord } from '@/lib/record';
import { inApp } from '@/lib/url';
import { humanized } from './operations';
import { PageLink } from './PageLink';

const LONG = 80;

/**
 * Scrolls in its own box, also by keyboard. `ltr`: left to right and isolated, for text that may
 * hold right-to-left letters: they reorder only inside the box, never the words around it.
 */
export function TextBox({ text, label, ltr = false }: { text: string; label: string; ltr?: boolean }) {
  return (
    <CodeBlock tabIndex={0} aria-label={label} dir={ltr ? 'ltr' : undefined}
      className={cn('max-h-64 text-left break-words whitespace-pre-wrap', ltr && '[unicode-bidi:isolate]')}>{text}</CodeBlock>
  );
}

function Value({ name, value }: { name: string; value: unknown }) {
  const page = name === 'page' ? inApp(value) : null;
  if (page) return <PageLink to={page}>Open</PageLink>;
  const text = pretty(value);
  if ((value && typeof value === 'object') || text.length > LONG || text.includes('\n')) return <TextBox text={text} label={humanized(name)} />;
  return <span className="break-words">{text}</span>;
}

export default function Readable({ value, label }: { value: unknown; label: string }) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return <TextBox text={pretty(value)} label={label} />;
  const fields = Object.entries(asRecord(value)).filter(([, v]) => v != null);
  if (!fields.length) return <p className="text-xs text-faint">Nothing</p>;
  return (
    <dl className="grid gap-1.5 text-xs">
      {fields.map(([name, v]) => (
        <div key={name} className="grid gap-0.5">
          <dt className="text-2xs text-faint">{humanized(name)}</dt>
          <dd className="min-w-0"><Value name={name} value={v} /></dd>
        </div>
      ))}
    </dl>
  );
}
