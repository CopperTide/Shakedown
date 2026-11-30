// The parts of a tool server's form that hold secrets, and the newer settings shown after a late
// save. A saved secret or value is never shown or filled in again: it says "saved", and can be kept,
// replaced or removed. What is typed stays in these fields until it is sent.
import { Plus, X } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import { Field, Input } from '@/components/ui/input';
import { Tag } from '@/components/ui/status';
import type { ToolServer } from '@/model/assistant';
import { DEFAULT_HEADER, type EnvEdit, type EnvRow, type SecretEdit, addressOf, splitPair } from './servers';

const secretInput = { type: 'password', autoComplete: 'off', spellCheck: false } as const;

/**
 * A note that stands for a saved secret, with what can be done with it. A group, not a label: a
 * label would give its buttons its own name.
 */
function Saved({ label, hint, children, actions }: { label: string; hint?: string; children: ReactNode; actions: ReactNode }) {
  return (
    <div role="group" aria-label={label} className="flex min-w-0 flex-col gap-1">
      <span className="text-2xs font-medium text-muted"><Hint hint={hint}>{label}</Hint></span>
      <div className="flex flex-wrap items-center gap-2 rounded-md border border-line bg-sunken px-2.5 py-1.5 text-sm">
        <span className="min-w-0 flex-1 break-words">{children}</span>
        <span className="flex flex-wrap gap-1">{actions}</span>
      </div>
    </div>
  );
}

/** An HTTP server's secret: a password field, or "saved" with Replace and Remove. */
export function SecretField({ value, saved, header, onChange }: { value: SecretEdit; saved: boolean; header: string; onChange: (s: SecretEdit) => void }) {
  const goes = `Sent as the header ${header.trim() || DEFAULT_HEADER}, such as “Bearer …”. Only this server gets it.`;
  if (value.mode === 'keep') {
    return (
      <Saved label="Secret" hint={goes} actions={<>
        <Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'set', value: '' })}>Replace</Button>
        <Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'remove' })}>Remove</Button>
      </>}><Tag>saved</Tag> <span className="text-muted">It is never shown again.</span></Saved>
    );
  }
  if (value.mode === 'remove') {
    return (
      <Saved label="Secret" actions={<Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'keep' })}>Keep it</Button>}>
        <span className="text-warn">The saved secret is removed when you save.</span>
      </Saved>
    );
  }
  return (
    <div className="grid gap-1">
      <Field label={saved ? 'New secret' : 'Secret'} hint={goes}>
        <Input {...secretInput} value={value.value} placeholder={saved ? 'Replaces the saved one' : 'Optional'} onChange={(e) => onChange({ mode: 'set', value: e.target.value })} />
      </Field>
      {saved && <Button size="sm" variant="ghost" className="justify-self-start" onClick={() => onChange({ mode: 'keep' })}>Keep the saved secret</Button>}
    </div>
  );
}

let rowKey = 0;
const row = (name = '', value = ''): EnvRow => ({ key: ++rowKey, name, value });

/** One variable: its name and its value apart. `NAME=value` typed or pasted into the name is split. */
function VariableRow({ r, onChange, onRemove }: { r: EnvRow; onChange: (r: EnvRow) => void; onRemove: () => void }) {
  const label = r.name.trim() || 'this variable';
  const setName = (text: string) => {
    const pair = splitPair(text);
    onChange(pair ? { ...r, name: pair.name, value: pair.value || r.value } : { ...r, name: text });
  };
  return (
    <li className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_auto] items-center gap-1.5">
      <Input aria-label="Variable name" autoComplete="off" spellCheck={false} className="font-mono text-xs" value={r.name} placeholder="NAME" onChange={(e) => setName(e.target.value)} />
      <Input {...secretInput} aria-label={`Value of ${label}`} value={r.value} placeholder="value" onChange={(e) => onChange({ ...r, value: e.target.value })} />
      <Button size="icon" variant="ghost" aria-label={`Remove ${label}`} onClick={onRemove}><X aria-hidden="true" /></Button>
    </li>
  );
}

const ENV_HINT = 'The program gets only these, with PATH and HOME: never shaked’s own keys. Their values are kept like a password and never shown again.';

interface EnvProps { value: EnvEdit; saved: string[]; onChange: (e: EnvEdit) => void }

/** The saved variables by name, kept or to be removed. */
function SavedEnv({ value, saved, onChange }: EnvProps) {
  const list = saved.join(', ') || 'the variables';
  if (value.mode === 'keep') {
    return (
      <Saved label="Variables" hint={ENV_HINT} actions={<>
        <Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'set', rows: saved.map((n) => row(n)) })}>Replace</Button>
        <Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'remove' })}>Remove</Button>
      </>}>
        <span className="font-mono text-xs break-all">{list}</span> <Tag>saved</Tag>
      </Saved>
    );
  }
  return (
    <Saved label="Variables" actions={<Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'keep' })}>Keep them</Button>}>
      <span className="text-warn">The saved variables ({list}) are removed when you save.</span>
    </Saved>
  );
}

/** A program's variables: rows of name and value, or the saved names with Replace and Remove. */
export function EnvField({ value, saved, onChange }: EnvProps) {
  if (value.mode !== 'set') return <SavedEnv value={value} saved={saved} onChange={onChange} />;
  const { rows } = value;
  const set = (next: EnvRow[]) => onChange({ mode: 'set', rows: next });
  return (
    <fieldset className="grid min-w-0 gap-1.5">
      <legend className="mb-1 text-2xs font-medium text-muted">Variables</legend>
      <p className="text-2xs text-faint">{saved.length ? 'The values are saved together: type again the value of each one you keep, and remove the others.' : ENV_HINT}</p>
      {rows.length > 0 && (
        <ul className="grid gap-1.5">
          {rows.map((r, i) => <VariableRow key={r.key} r={r} onChange={(n) => set(rows.map((x, j) => (j === i ? n : x)))} onRemove={() => set(rows.filter((x) => x.key !== r.key))} />)}
        </ul>
      )}
      <div className="flex flex-wrap gap-1">
        <Button size="sm" variant="ghost" onClick={() => set([...rows, row()])}><Plus aria-hidden="true" />Add a variable</Button>
        {saved.length > 0 && <Button size="sm" variant="ghost" onClick={() => onChange({ mode: 'keep' })}>Keep the saved ones</Button>}
      </div>
    </fieldset>
  );
}

/** What a server is, for the newer settings beside the person's. */
export function ServerSummary({ s }: { s: ToolServer }) {
  const facts: [string, string][] = [
    ['Name', s.name],
    ['Kind', s.transport === 'http' ? 'URL (HTTP)' : 'Program (stdio)'],
    [s.transport === 'http' ? 'URL' : 'Runs', addressOf(s)],
    ...(s.transport === 'http' ? [['Header', s.header || DEFAULT_HEADER] as [string, string]] : []),
    [s.transport === 'http' ? 'Secret' : 'Variables', s.transport === 'http' ? (s.has_secret ? 'saved' : 'none') : s.env.length ? `${s.env.join(', ')} (saved)` : 'none'],
  ];
  return (
    <dl className="grid gap-1.5 rounded-md border border-line bg-sunken px-3 py-2 text-xs">
      {facts.map(([k, v]) => (
        <div key={k} className="grid gap-0.5">
          <dt className="text-2xs text-faint">{k}</dt>
          <dd className="font-mono break-all whitespace-pre-wrap">{v}</dd>
        </div>
      ))}
    </dl>
  );
}
