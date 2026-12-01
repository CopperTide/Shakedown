// The small form pieces every editor uses: a labelled text box, a labelled choice (each label above
// its control, an error under it), a list of items with Remove (and Edit, where items can be edited
// in place), and a form section. Explanations are hints on the label.
import { Pencil, Trash2 } from 'lucide-react';
import { type ReactNode, useId } from 'react';
import { Button } from '@/components/ui/button';
import { Section } from '@/components/ui/card';
import { Hint } from '@/components/ui/hint';
import { Input, NativeSelect, Textarea } from '@/components/ui/input';
import { cn } from '@/lib/cn';

/** A field's label, above its control. */
export function FieldLabel({ hint, id, children }: { hint?: ReactNode; id?: string; children: ReactNode }) {
  return <span id={id} className="text-label font-medium text-muted"><Hint hint={hint}>{children}</Hint></span>;
}

/** What is wrong with a field and how to fix it, under the field. */
export function FieldError({ id, children }: { id?: string; children: ReactNode }) {
  return <span id={id} role="alert" className="text-label text-alarm">{children}</span>;
}

export function TextField({ label, hint, value, onChange, placeholder, mono = false, multiline = false, error }: {
  label: string;
  /** What the field is for, on hovering its label. */
  hint?: ReactNode;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  mono?: boolean;
  multiline?: boolean;
  /** What is wrong with the value and how to fix it, under the field. */
  error?: string | null;
}) {
  const errorId = useId();
  const control = { 'aria-label': label, value, placeholder, className: mono ? 'font-mono' : undefined, 'aria-invalid': error ? true : undefined, 'aria-describedby': error ? errorId : undefined };
  return (
    <label className="grid content-start gap-1">
      <FieldLabel hint={hint}>{label}</FieldLabel>
      {multiline
        ? <Textarea {...control} onChange={(e) => onChange(e.target.value)} rows={4} />
        : <Input {...control} onChange={(e) => onChange(e.target.value)} />}
      {error && <FieldError id={errorId}>{error}</FieldError>}
    </label>
  );
}

export function ChoiceField<V extends string>({ label, hint, value, options, onChange }: {
  label: string;
  hint?: ReactNode;
  value: V;
  options: { value: V; label: string }[];
  onChange: (v: V) => void;
}) {
  return (
    <label className="grid content-start gap-1">
      <FieldLabel hint={hint}>{label}</FieldLabel>
      <NativeSelect aria-label={label} value={value} onChange={(e) => onChange(e.target.value as V)}>
        {options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
      </NativeSelect>
    </label>
  );
}

/** Items as rows between dividers, each with Remove (and Edit with `onEdit`; the row `editing` is marked); `empty` (and on hovering it, `emptyHint`) when there are none. */
export function ItemRows<T>({ items, render, onRemove, onEdit, editing, empty, emptyHint }: {
  items: T[];
  render: (item: T) => ReactNode;
  onRemove: (i: number) => void;
  onEdit?: (i: number) => void;
  editing?: number | null;
  empty: string;
  emptyHint?: ReactNode;
}) {
  if (items.length === 0) return <p className="text-sm text-muted"><Hint hint={emptyHint}>{empty}</Hint></p>;
  return (
    <ul className="divide-y divide-line border-y border-line">
      {items.map((item, i) => (
        <li key={i} aria-current={editing === i || undefined} className={cn('flex items-center gap-3 px-2 py-2 text-sm', editing === i && 'bg-hover')}>
          <div className="min-w-0 flex-1">{render(item)}</div>
          {onEdit && <Button variant="ghost" size="sm" aria-label="Edit" onClick={() => onEdit(i)}><Pencil /></Button>}
          <Button variant="ghost" size="sm" aria-label="Remove" onClick={() => onRemove(i)}><Trash2 /></Button>
        </li>
      ))}
    </ul>
  );
}

const COLS = { 1: '', 2: 'md:grid-cols-2', 3: 'md:grid-cols-3' } as const;

/**
 * A part of a long form: a heading (`hint` on hovering it), what is there already (`list`), the
 * fields in `cols` columns, and the actions under them. No border: a section is a heading and its content.
 */
export function FormSection({ title, hint, description, list, cols = 2, actions, children }: {
  title: ReactNode;
  hint?: ReactNode;
  description?: ReactNode;
  list?: ReactNode;
  cols?: keyof typeof COLS;
  actions?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <Section title={title} hint={hint} description={description}>
      {list}
      {children && <div className={cn('grid gap-4', COLS[cols], list != null ? 'mt-4' : 'mt-3')}>{children}</div>}
      {actions && <div className="mt-4 flex flex-wrap items-center gap-2">{actions}</div>}
    </Section>
  );
}

/** An editor section's page: its heading and its parts, spaced apart. */
export function EditorSection({ title, about, actions, children }: { title: string; about?: ReactNode; actions?: ReactNode; children?: ReactNode }) {
  return (
    <div className="grid gap-8">
      <SectionHead title={title} about={about} actions={actions} />
      {children}
    </div>
  );
}

/** A section's heading and its actions; `about`, what the section is for, shows on hovering the heading. */
export function SectionHead({ title, about, actions }: { title: string; about?: ReactNode; actions?: ReactNode }) {
  return (
    <header className="-mb-2 flex flex-wrap items-center justify-between gap-3 border-b border-line pb-3">
      <h2 className="text-lg font-semibold"><Hint hint={about}>{title}</Hint></h2>
      {actions}
    </header>
  );
}
