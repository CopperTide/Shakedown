// Why a run failed, as the assistant found it: what went wrong and where, the words in the record
// that show it, and the fixes to test.
import { FlaskConical, Quote, SearchCheck } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Tag } from '@/components/ui/status';
import { askHere } from './askHere';
import EvidenceMark from './EvidenceMark';
import { humanized } from './operations';
import { PageLink } from './PageLink';
import { type Diagnosis, type Evidence, type Fix, testQuestion } from './results';
import { useBusy } from './useAssistant';

const SOURCES: Record<string, string> = { agent: 'An agent’s mistake', world: 'A wrong answer from a system' };

function Quotes({ evidence }: { evidence: Evidence[] }) {
  return (
    <section className="grid gap-2.5 border-t border-line px-4 py-3">
      <h4 className="text-xs font-semibold">Evidence</h4>
      <ul className="grid gap-3">
        {evidence.map((e, i) => (
          <li key={i} className="grid min-w-0 gap-1 border-l-2 border-line-strong pl-3">
            {/* Isolated: right-to-left letters in a quote can't move the words around it. */}
            <blockquote className="max-h-40 overflow-auto font-mono text-2xs break-words whitespace-pre-wrap" tabIndex={0}>“<bdi>{e.quote}</bdi>”</blockquote>
            <p className="text-xs text-muted">
              {e.step !== null && <PageLink to={e.page} className="font-medium">Step {e.step}</PageLink>}{e.step !== null && e.shows && ': '}{e.shows}
              {e.common && <EvidenceMark kind="common" className="ml-1.5 align-[1px]" />}
              {e.shortened && <EvidenceMark kind="shortened" className="ml-1.5 align-[1px]" />}
            </p>
          </li>
        ))}
      </ul>
      <p className="flex items-center gap-1.5 text-2xs text-faint"><Quote aria-hidden="true" className="size-3" />Quotes checked against the record</p>
    </section>
  );
}

/** The world isn't the person's to change, so a fix to it has no test. */
const canTest = (f: Fix) => f.kind !== 'world';

function Fixes({ fixes }: { fixes: Fix[] }) {
  const busy = useBusy();
  return (
    <section className="grid gap-2 border-t border-line px-4 py-3">
      <h4 className="text-xs font-semibold">{fixes.length === 1 ? 'A possible fix' : 'Possible fixes'}</h4>
      <ul className="grid gap-3">
        {fixes.map((f, i) => (
          <li key={i} className="grid min-w-0 justify-items-start gap-1">
            <p className="text-xs font-medium break-words">{f.title} {f.kind && <Tag>{humanized(f.kind)}</Tag>}</p>
            <p className="text-xs break-words text-muted">{f.detail}</p>
            {canTest(f) && (
              <Button size="sm" className="mt-1" disabled={busy} aria-label={`Test this fix: ${f.title}`}
                onClick={() => { void askHere(testQuestion(f)); }}><FlaskConical />Test this fix</Button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

export default function DiagnosisCard({ d }: { d: Diagnosis }) {
  const where = d.step !== null && `First went wrong at step ${d.step}${d.agent && ` · ${d.agent}`}`;
  return (
    <article aria-label="Diagnosis" className="min-w-0 overflow-hidden rounded-lg border border-line-strong bg-surface shadow-panel">
      <header className="grid gap-2 px-4 pt-3 pb-3.5">
        <div className="flex flex-wrap items-center gap-2 text-2xs text-faint">
          <SearchCheck aria-hidden="true" className="size-3.5 text-copper" /><span className="font-medium">Diagnosis</span>
          {SOURCES[d.source] && <Tag>{SOURCES[d.source]}</Tag>}
          {d.confidence && <Tag>{humanized(d.confidence)} confidence</Tag>}
        </div>
        <h3 className="text-lg leading-snug font-semibold text-balance break-words">{d.headline}</h3>
        <p className="text-sm break-words text-muted">{d.cause}</p>
        {where && <PageLink to={d.page} className="text-sm font-medium">{where}</PageLink>}
      </header>
      {d.evidence.length > 0 && <Quotes evidence={d.evidence} />}
      {d.fixes.length > 0 && <Fixes fixes={d.fixes} />}
    </article>
  );
}
