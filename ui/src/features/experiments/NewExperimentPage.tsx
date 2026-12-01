import { Play, Plus } from 'lucide-react';
import { type ReactNode, useEffect, useMemo, useState } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { createExperiment } from '@/api/experiments';
import { Button } from '@/components/ui/button';
import { Section } from '@/components/ui/card';
import { MarkIcon } from '@/components/ui/mark-icon';
import { PageBody } from '@/components/ui/page';
import { Input } from '@/components/ui/input';
import { ErrorState } from '@/components/ui/state';
import { type ConnectFrom, type ConnectReturn, connectedLabel, connectedTeams } from '@/features/connect/connect';
import { setupFor, useCodeTeams } from '@/features/connect/connections';
import { useScenario } from '@/features/scenario/ScenarioBuilder';
import DisruptionPicker from '@/features/start/DisruptionPicker';
import { useWorldPreview } from '@/features/start/useWorldPreview';
import { TaskPicker } from '@/features/start/WorldCard';
import { CurrentWorldPicker } from '@/features/start/WorldPicker';
import ImportDialog from '@/features/team/ImportDialog';
import { useAction } from '@/hooks/useAction';
import { useBenchmark } from '@/hooks/useBenchmark';
import { useHealth } from '@/hooks/useHealth';
import { useUnsaved } from '@/hooks/useOnScreen';
import { useTasks } from '@/hooks/useTasks';
import { useStoredTeam, useSuggestedTeams } from '@/hooks/useTeam';
import type { NewExperiment } from '@/model/experiment';
import { missingFor, runnerProblem, worldName } from '@/model/summary';
import { teamForRun } from '@/model/team';
import type { Health, Team } from '@/model/types';
import { DEFAULT_RUNS, MAX_RUNS, MAX_SETUPS, type SetupDraft, newDraft, runsProblem, settleDrafts, setupTeam, setupsProblem } from './model';
import SetupCard, { type TeamChoices } from './SetupCard';

/** A part of the form: its heading, then its fields one under another. */
function Part({ title, children }: { title: string; children: ReactNode }) {
  return <Section title={title}><div className="flex flex-col gap-3">{children}</div></Section>;
}

/** The page's own state, carried through Connect your agent and back. */
interface Kept { name: string; taskId: string; runs: number; drafts: SetupDraft[] }

/** What Connect gave back when it sent the user here (read once, on arrival). */
function useReturned(): ConnectReturn & { kept: Kept | null } {
  const loc = useLocation();
  const nav = useNavigate();
  const [r] = useState(() => {
    const s = (loc.state ?? {}) as ConnectReturn;
    const kept = s.form && typeof s.form === 'object' && Array.isArray((s.form as Kept).drafts) ? (s.form as Kept) : null;
    return { ...s, kept };
  });
  // A reload starts fresh rather than applying the same return again.
  useEffect(() => { if (loc.state) nav(loc.pathname, { replace: true, state: null }); }, [loc.state, loc.pathname, nav]);
  return r;
}

/** The benchmark's teams, then yours when it isn't one of them, then your connected agents, then the ones imported here. */
function useTeamChoices(returned: Team | undefined) {
  const suggested = useSuggestedTeams();
  const yours = useStoredTeam().team;
  const [imported, setImported] = useState<Team[]>([]);
  // The kept list, plus the agent just connected when this browser couldn't keep it.
  const [connected] = useState(() => { const l = connectedTeams(); return returned && !returned.connection && !l.some((t) => t.id === returned.id) ? [returned, ...l] : l; });
  const code = useCodeTeams(returned?.connection ? returned : undefined);
  const choices: TeamChoices = useMemo(() => [
    ...suggested.map((t) => ({ key: `s:${t.id}`, label: t.name, team: t })),
    ...(yours && !suggested.some((t) => t.id === yours.id) ? [{ key: 'yours', label: `${yours.name} (yours)`, team: yours }] : []),
    ...connected.map((t) => ({ key: `c:${t.id}`, label: connectedLabel(t, connected), team: t })),
    ...code.map((t) => ({ key: `k:${t.connection}`, label: `${t.name} (code)`, team: t })),
    ...imported.map((t, i) => ({ key: `i:${i}`, label: `${t.name} (imported)`, team: t })),
  ], [suggested, yours, connected, code, imported]);
  const add = (t: Team) => { setImported((l) => [...l, t]); return `i:${imported.length}`; };
  return { choices, add };
}

/** The setups being written, starting with one on the first team offered; each new one copies the last. */
function useDrafts(firstTeam: string | undefined, initial: SetupDraft[], keys: string[]) {
  const [drafts, setDrafts] = useState<SetupDraft[]>(initial);
  useEffect(() => { if (firstTeam && !drafts.length) setDrafts([newDraft(0, firstTeam)]); }, [firstTeam, drafts.length]);
  // The offered teams change while loading; a setup left on a vanished one would say "Loading the team…" forever.
  const offered = keys.join('|');
  useEffect(() => { setDrafts((l) => settleDrafts(l, offered ? offered.split('|') : [], firstTeam)); }, [offered, firstTeam]);
  return {
    drafts,
    set: (i: number, d: SetupDraft) => setDrafts((l) => l.map((x, j) => (j === i ? d : x))),
    add: () => setDrafts((l) => [...l, newDraft(l.length, l[l.length - 1].teamId, l[l.length - 1])]),
    remove: (i: number) => setDrafts((l) => l.filter((_, j) => j !== i)),
  };
}

/** The first reason the experiment can't start, or null. */
const firstProblem = (why: (string | null | undefined)[]): string | null => why.find((w) => !!w) ?? null;

/**
 * Whether the form holds work the person would lose by leaving. Fields typed in count by themselves
 * (the assistant watches them); these change in other ways too.
 */
const isEdited = (k: Kept) => k.name.trim() !== '' || k.taskId !== '' || k.runs !== DEFAULT_RUNS || k.drafts.length > 1;

/** Everything the page holds, what it comes to, and why it can't start yet. */
function useNewExperiment(health: Health | null) {
  const { tasks, error: tasksError } = useTasks();
  const back = useReturned();
  const teams = useTeamChoices(back.connected);
  // A new setup starts on the benchmark's team (or yours), not on an agent connected earlier.
  const drafts = useDrafts(teams.choices.find((c) => !/^[cik]:/.test(c.key))?.key, initialDrafts(back), teams.choices.map((c) => c.key));
  const kept = back.kept ?? { name: '', taskId: '', runs: DEFAULT_RUNS };
  const [taskId, setTaskId] = useState(kept.taskId);
  const [name, setName] = useState(kept.name);
  const [runs, setRuns] = useState<number>(kept.runs);
  const task = tasks?.find((t) => t.id === taskId) ?? tasks?.[0] ?? null;
  const scenario = useScenario(task ? [task.id] : []);
  const built = drafts.drafts.map((x) => { const base = teams.choices.find((c) => c.key === x.teamId)?.team; return base ? setupTeam(base, x) : null; });
  const missing = built.flatMap((t) => (t ? setupMissing(t, health) : []));
  const problem = firstProblem([setupsProblem(drafts.drafts), runsProblem(runs), scenario.problem, missing[0]]);
  // The world this page shows: the experiment is made on it, even if another is chosen elsewhere meanwhile.
  const benchmark = useBenchmark().data?.name;
  const body = (): NewExperiment | null => (task && built.every(Boolean) ? {
    name: name.trim() || undefined, benchmark, task: task.id, scenario: scenario.scenario, runs,
    setups: drafts.drafts.map((x, i) => setupFor(x.name.trim(), built[i]!, teamForRun)),
  } : null);
  const keep = (): Kept => ({ name, taskId, runs, drafts: drafts.drafts });
  const edited = back.kept !== null || isEdited(keep());
  return { tasks, tasksError, teams, drafts, task, setTaskId, name, setName, runs, setRuns, scenario, built, problem, body, keep, edited };
}

/** What keeps a setup's team from running: a CLI or provider missing, or a Codex agent under a dispatching lead. */
function setupMissing(t: Team, health: Health | null): string[] {
  if (t.connection) return [];
  const runner = runnerProblem(t, t.runner ?? 'chain');
  return runner ? [...missingFor(t, health), runner] : missingFor(t, health);
}

/** The setups on arrival: as they were before Connect, the connected agent's team in the setup that asked for it. */
function initialDrafts(back: ReturnType<typeof useReturned>): SetupDraft[] {
  const kept = back.kept?.drafts ?? [];
  const team = back.connected;
  if (!team) return kept;
  const key = team.connection ? `k:${team.connection}` : `c:${team.id}`;
  if (!kept.length) return [{ ...newDraft(0, key), name: team.name }];
  return kept.map((d, i) => (i === (back.setup ?? 0) ? { ...d, teamId: key } : d));
}

type Form = ReturnType<typeof useNewExperiment>;

function useStart() {
  const nav = useNavigate();
  const create = useAction(async (body: NewExperiment) => nav(`/experiments/${(await createExperiment(body)).id}`), { stayBusy: true });
  const start = async (body: NewExperiment | null) => { if (body) await create.run(body); };
  return { busy: create.busy, error: create.error, start };
}

function Scenario({ f, world, busy }: { f: Form; world: string; busy: boolean }) {
  return (
    <Part title={`Scenario · ${world}`}>
      <CurrentWorldPicker busy={busy} />
      <TaskPicker tasks={f.tasks} task={f.task} onTask={f.setTaskId} busy={busy} />
      <DisruptionPicker s={f.scenario} busy={busy} />
    </Part>
  );
}

function Setups({ f, busy, onImport, onConnect }: { f: Form; busy: boolean; onImport: (i: number) => void; onConnect: (i: number) => void }) {
  const { drafts } = f.drafts;
  return (
    <Part title="Agent setups">
      <div className="grid gap-4 sm:grid-cols-2">
        {drafts.map((x, i) => (
          <SetupCard key={x.key} d={x} teams={f.teams.choices} team={f.built[i]} busy={busy} onChange={(n) => f.drafts.set(i, n)}
            onRemove={drafts.length > 1 ? () => f.drafts.remove(i) : undefined} onImport={() => onImport(i)} onConnect={() => onConnect(i)} />
        ))}
        {drafts.length > 0 && drafts.length < MAX_SETUPS && (
          <button type="button" onClick={f.drafts.add} disabled={busy}
            className="flex min-h-40 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-line-strong text-sm text-muted transition-colors hover:bg-hover hover:text-fg">
            <Plus className="size-4" />Add setup
          </button>
        )}
      </div>
    </Part>
  );
}

/** "2 setups × 5 runs = 10 runs", what blocks starting, and the one primary button. */
function RunBar({ f, s }: { f: Form; s: ReturnType<typeof useStart> }) {
  const n = f.drafts.drafts.length;
  const why = s.error ?? f.problem;
  return (
    <div className="sticky bottom-0 -mx-4 flex flex-wrap items-center gap-3 border-t border-line bg-bg px-4 py-3 sm:-mx-8 sm:px-8">
      <span className="text-sm text-muted">{n} setup{n === 1 ? '' : 's'} × {Number.isNaN(f.runs) ? '–' : f.runs} run{f.runs === 1 ? '' : 's'} = <span className="font-medium text-fg">{Number.isNaN(f.runs) ? '–' : n * f.runs} runs</span></span>
      {why && <span role="status" className="flex min-w-0 items-center gap-2 text-sm font-medium text-alarm"><MarkIcon glyph="⚠" />{why}</span>}
      <Button variant="primary" className="ml-auto h-9 px-6 text-sm" onClick={() => s.start(f.body())} disabled={!f.body() || !!f.problem || s.busy}>
        <Play />{s.busy ? 'Starting…' : 'Run experiment'}
      </Button>
    </div>
  );
}

/** Pick the scenario, write one or more agent setups, choose how many runs each, and run them all. */
export default function NewExperimentPage() {
  const health = useHealth();
  const preview = useWorldPreview();
  const f = useNewExperiment(health);
  useUnsaved(f.edited);
  const s = useStart();
  const [importFor, setImportFor] = useState<number | null>(null);
  const nav = useNavigate();
  const connect = (i: number) => { const from: ConnectFrom = { from: '/experiments/new', setup: i, form: f.keep() }; nav('/connect', { state: from }); };
  const world = worldName(preview.bench?.name ?? health?.benchmark?.name ?? '', preview.twin?.title);
  return (
    <PageBody width="default" className="gap-8 pt-8 pb-0">
      <input value={f.name} onChange={(e) => f.setName(e.target.value)} placeholder="New experiment" aria-label="Experiment name"
        className="w-full rounded-sm bg-transparent text-lg font-semibold tracking-tight outline-none placeholder:text-fg focus:placeholder:text-faint focus-visible:ring-2 focus-visible:ring-accent" />
      {f.tasksError && <ErrorState error={f.tasksError} />}
      <Scenario f={f} world={world} busy={s.busy} />
      <Setups f={f} busy={s.busy} onImport={setImportFor} onConnect={connect} />
      <Part title="Runs per setup">
        <Input type="number" className="w-28 tabular-nums" min={1} max={MAX_RUNS} step={1} aria-label="Runs per setup" title={`From 1 to ${MAX_RUNS}`}
          value={Number.isNaN(f.runs) ? '' : f.runs} disabled={s.busy} onChange={(e) => f.setRuns(e.target.value === '' ? NaN : Number(e.target.value))} />
      </Part>
      <RunBar f={f} s={s} />
      <ImportDialog open={importFor != null} onOpenChange={(o) => { if (!o) setImportFor(null); }}
        onImported={(t) => { if (importFor != null) f.drafts.set(importFor, { ...f.drafts.drafts[importFor], teamId: f.teams.add(t) }); setImportFor(null); }} />
    </PageBody>
  );
}
