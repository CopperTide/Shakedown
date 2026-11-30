// One package's conformance check: a failure's steps in full, the passed steps folded behind one line.
import type { ReactNode } from 'react';
import type { RuntimeCheck } from '@/api/runtimes';
import { MarkIcon } from '@/components/ui/mark-icon';

/** The passed and skipped steps behind `summary`; just the summary when there are none. */
function Folded({ summary, check }: { summary: ReactNode; check: RuntimeCheck }) {
  const passed = check.steps.filter((s) => s.ok);
  if (!passed.length && !check.skipped.length) return <p className="text-xs">{summary}</p>;
  return (
    <details className="text-xs">
      <summary className="cursor-pointer">{summary}</summary>
      <ul className="mt-1 grid gap-1 pl-3">
        {passed.map((s) => <li key={s.name}><span className="font-mono">{s.name}</span> <span className="text-muted">{s.detail}</span></li>)}
        {check.skipped.map((s) => <li key={s} className="text-faint">{s}</li>)}
      </ul>
    </details>
  );
}

const steps = (n: number) => `${n} step${n === 1 ? '' : 's'}`;

/** "Check passed" folded, or "Check failed" (with the package, when `named`) and each failing step at body size. */
export default function CheckResult({ check, named = true }: { check: RuntimeCheck; named?: boolean }) {
  const pkg = named ? ` · ${check.package}` : '';
  const failed = check.steps.filter((s) => !s.ok);
  const passed = check.steps.length - failed.length;
  if (check.passed) {
    return <Folded check={check} summary={<><span className="font-medium text-ok">Check passed</span><span className="text-muted">{pkg} · {steps(passed)}</span></>} />;
  }
  return (
    <div className="grid gap-1">
      <p className="flex items-center gap-1 text-sm font-medium text-alarm"><MarkIcon glyph="✕" />Check failed<span className="font-normal text-muted">{pkg}</span></p>
      {failed.length > 0 && (
        <ul className="grid gap-1 text-sm">
          {failed.map((s) => <li key={s.name}><span className="font-mono">{s.name}</span>: {s.detail}</li>)}
        </ul>
      )}
      {(passed > 0 || check.skipped.length > 0) && <Folded check={check} summary={<span className="text-muted">{passed} passed</span>} />}
    </div>
  );
}
