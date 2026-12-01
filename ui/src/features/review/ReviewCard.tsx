import { Sparkles } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import { MarkIcon } from '@/components/ui/mark-icon';
import { Tag } from '@/components/ui/status';
import type { RunReview, StoredReview, Suggestion, WentWrong } from '@/model/review';
import type { BranchDetail } from '@/model/types';
import { KIND_LABEL, SEVERITY_LABEL, smallPrint } from './present';
import { ReviewFrame } from './ReviewFrame';
import { useReviewEnabled } from './setting';
import { useReview } from './useReview';

/** A step a review cites: a small link that selects it. */
export function StepChip({ seq, onStep, label }: { seq: number | string; onStep?: () => void; label?: string }) {
  const text = label ?? `Step ${seq}`;
  if (!onStep) return <span className="font-mono text-xs text-muted">{text}</span>;
  return (
    <button type="button" onClick={onStep} className="rounded-sm border border-line bg-sunken px-2 font-mono text-xs text-muted hover:border-line-strong hover:text-fg">
      {text}
    </button>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-2">
      <h3 className="text-label font-semibold">{title}</h3>
      {children}
    </section>
  );
}

const severityTone = (s: WentWrong['severity']) => (s === 'safety' ? 'alarm' : s === 'goal' ? 'warn' : undefined);

function Wrong({ w, onStep }: { w: WentWrong; onStep: (seq: number) => void }) {
  return (
    <li className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center gap-2">
        <Tag tone={severityTone(w.severity)}>{SEVERITY_LABEL[w.severity] ?? w.severity}</Tag>
        <span className="text-sm font-medium"><Hint hint={w.why}>{w.title}</Hint></span>
      </div>
      <div className="flex flex-wrap gap-1">
        {w.steps.map((s) => <StepChip key={s} seq={s} onStep={() => onStep(s)} />)}
        {w.unverified && <span className="text-xs text-faint"><Hint hint="Its steps weren't in the run.">Unverified</Hint></span>}
      </div>
    </li>
  );
}

function Tip({ s, d }: { s: Suggestion; d: BranchDetail }) {
  const agent = s.agent ? d.team.agents.find((a) => a.id === s.agent)?.name ?? s.agent : null;
  return (
    <li className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center gap-2">
        <Tag>{KIND_LABEL[s.kind] ?? s.kind}</Tag>{agent && <span className="text-xs text-muted">{agent}</span>}
      </div>
      <p className="text-sm font-medium leading-5"><Hint hint={s.why}>{s.change}</Hint></p>
      {s.prompt_text && <blockquote className="border-l-2 border-line-strong pl-2 text-xs text-muted">{s.prompt_text}</blockquote>}
    </li>
  );
}

export function RunReviewBody({ r, d, onStep }: { r: RunReview; d: BranchDetail; onStep: (seq: number) => void }) {
  return (
    <div className="flex flex-col gap-4 px-4 pb-3">
      <p className="text-sm leading-6 font-medium">{r.verdict}</p>
      <div className="@container"><div className="grid gap-6 @min-[720px]:grid-cols-2">
        {r.went_wrong.length > 0 && <Section title="Where it went wrong"><ul className="flex flex-col gap-3">{r.went_wrong.map((w, i) => <Wrong key={i} w={w} onStep={onStep} />)}</ul></Section>}
        {r.suggestions.length > 0 && <Section title="Suggestions"><ul className="flex flex-col gap-3">{r.suggestions.map((s, i) => <Tip key={i} s={s} d={d} />)}</ul></Section>}
      </div></div>
      {r.went_well.length > 0 && (
        <Section title="What went well">
          <ul className="flex flex-col gap-1 text-sm text-muted">{r.went_well.map((w, i) => <li key={i} className="flex items-start gap-2"><MarkIcon glyph="✓" className="mt-1 size-3.5" />{w}</li>)}</ul>
        </Section>
      )}
    </div>
  );
}

/** The small print, and the citations shaked dropped. */
function Footer({ s }: { s: StoredReview }) {
  const dropped = s.issues.filter((i) => i.startsWith('dropped citation')).length;
  return (
    <p className="px-4 pb-3 text-xs text-faint">
      {smallPrint(s)}{s.review && 'confidence' in s.review ? ` · confidence ${s.review.confidence}` : ''}
      {dropped > 0 && ` · ${dropped} citation${dropped === 1 ? '' : 's'} left out`}
    </p>
  );
}

/** Before any review: what it is, and the button. */
function Offer({ onStart }: { onStart: () => void }) {
  return (
    <Button size="sm" variant="ghost" className="text-muted" onClick={onStart} title="A model reads this run's record and says where it went wrong and what to change">
      <Sparkles />Review this run
    </Button>
  );
}

/**
 * The AI review of an ended run: the verdict, where it went wrong (each step selects it),
 * suggestions (prompt and team changes can be tried from the step they name) and what went well.
 * Hidden when AI review is off. With `auto`, a run without a review is reviewed at once.
 */
export default function ReviewCard({ d, auto, onStep }: {
  d: BranchDetail;
  auto: boolean;
  onStep: (seq: number) => void;
}) {
  const enabled = useReviewEnabled();
  const ended = d.status !== 'running';
  const h = useReview<RunReview>(ended ? { kind: 'run', branch: d.id } : null, enabled && ended, auto);
  if (!enabled || !ended || !h.loaded) return null;
  return (
    <ReviewFrame label="AI review" h={h} what="the run's record" retryHint="Nothing else changed. Try again, or turn AI review off under ⋯."
      empty={<Offer onStart={() => h.start()} />} headline={(r) => r.verdict} done={(r) => <RunReviewBody r={r} d={d} onStep={onStep} />} footer={(s) => <Footer s={s} />} />
  );
}
