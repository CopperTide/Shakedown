// Settings › Assistant › Skills (and subagents, once the app shows them): what the assistant can
// use, read only, each with where it is, and the files that were left out with their problem.
import type { ReactNode } from 'react';
import { Card } from '@/components/ui/card';
import { Tag } from '@/components/ui/status';
import { ErrorState, LoadingState } from '@/components/ui/state';
import { SUBAGENTS, kitFile, readKit } from '@/features/assistant/kit';
import { useQuery } from '@/hooks/useQuery';
import { errorMessage } from '@/lib/errors';
import type { Kit, KitAgent, KitProblem, KitSkill } from '@/model/assistant';

const WHAT = SUBAGENTS ? 'skills and subagents' : 'skills';
const HINT = 'Skills say how to do one kind of work; start a question with /name to use one. '
  + (SUBAGENTS ? 'Subagents look into one thing and report back. ' : '')
  + 'Ask the assistant to write one, or add files under assistant/ in the project. '
  + `A project’s ${WHAT} are guidance from its files: they can never approve anything for you.`;

function Section({ title, empty, children }: { title: string; empty: string; children: ReactNode[] }) {
  return (
    <section className="grid gap-1.5">
      <h4 className="px-[18px] text-2xs font-medium text-faint">{title}</h4>
      {children.length ? <ul className="divide-y divide-line border-y border-line">{children}</ul> : <p className="px-[18px] text-sm text-muted">{empty}</p>}
    </section>
  );
}

/** One skill or subagent: its name, where it is, and when it is used. */
function Entry({ kind, item, extra }: { kind: 'skill' | 'agent'; item: KitSkill; extra?: string }) {
  const file = kitFile(kind, item);
  return (
    <li className="grid min-w-0 gap-0.5 px-[18px] py-2.5">
      <span className="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-1">
        <span className="font-mono text-sm font-medium break-all">{kind === 'skill' ? `/${item.name}` : item.name}</span>
        <Tag>{item.from || 'unknown'}</Tag>
      </span>
      {item.description && <span className="text-sm text-muted">{item.description}</span>}
      <span className="text-2xs break-all text-faint">{[file ?? 'Ships with Shakedown', extra].filter(Boolean).join(' · ')}</span>
    </li>
  );
}

const agentExtra = (a: KitAgent) => [a.tier && `${a.tier} tier`, a.tools.length ? `tools: ${a.tools.join(', ')}` : 'no tools'].filter(Boolean).join(' · ');

function Problem({ p }: { p: KitProblem }) {
  return (
    <li className="grid min-w-0 gap-0.5 px-[18px] py-2.5">
      <span className="font-mono text-xs break-all">{p.path}</span>
      <span className="text-sm text-warn">{p.problem}</span>
    </li>
  );
}

export function KitView({ kit }: { kit: Kit }) {
  return (
    <div className="grid gap-5 py-4">
      <Section title="Skills" empty="No skills.">{kit.skills.map((s) => <Entry key={s.name} kind="skill" item={s} />)}</Section>
      {SUBAGENTS && (
        <Section title="Subagents" empty="No subagents yet.">{kit.agents.map((a) => <Entry key={a.name} kind="agent" item={a} extra={agentExtra(a)} />)}</Section>
      )}
      {kit.problems.length > 0 && (
        <Section title="Left out" empty="">{kit.problems.map((p, i) => <Problem key={i} p={p} />)}</Section>
      )}
    </div>
  );
}

export default function KitList() {
  const kit = useQuery('assistant-kit', readKit);
  const folder = kit.data?.folder;
  const where = kit.data && (folder ? `Project files in ${folder.replace(/\/+$/, '')}/assistant` : 'Built in only: no project folder is open');
  return (
    <Card title={SUBAGENTS ? 'Skills and subagents' : 'Skills'} hint={HINT} description={where || undefined}>
      {kit.error && !kit.data ? <ErrorState error={errorMessage(kit.error)} onRetry={kit.retry} className="m-4" />
        : !kit.data ? <LoadingState label={`Loading ${WHAT}…`} className="px-[18px] py-4" />
        : <KitView kit={kit.data} />}
    </Card>
  );
}
