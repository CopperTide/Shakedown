import { useState } from 'react';
import { fork } from '@/api/branches';
import { ModelHint, ModelInput, ProviderSelect } from '@/components/ProviderFields';
import { Button } from '@/components/ui/button';
import { Field, Input, NativeSelect, Textarea } from '@/components/ui/input';
import { Hint } from '@/components/ui/hint';
import { ErrorState } from '@/components/ui/state';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useAction } from '@/hooks/useAction';
import { useOnScreen, useUnsaved } from '@/hooks/useOnScreen';
import { useProviderList } from '@/hooks/useProviders';
import { MODE_LABEL, modelProblem, providerId, providerOf } from '@/model/providers';
import type { AgentKind, AgentSpec, BranchDetail, Change, ForkResponse, ProviderStatus, RestoreMode, Team } from '@/model/types';
import { ARCHITECTURES, type ForkChoice, architectureOf, singleTeam, swapChanges, teamSwapProblem } from './architecture';
import { capOf, forkCapProblem, inheritedCapText } from './budget';
import { RestoreChoice, blockedReason, useRestorePlan } from './RestoreChoice';
import { changedFields } from './timeline';

const MODES: AgentKind[] = ['claude_code', 'codex', 'open'];

/** The agent the fork would run: `c` applied as shaked's `fork::apply_change` does. */
export function applied(a: AgentSpec, c: Change): AgentSpec {
  const kindChanged = c.kind != null && c.kind !== a.kind;
  const providerChanged = c.provider != null && providerId(c.provider) !== providerOf(a);
  // The old model belongs to the old mode or provider: the new one's default applies.
  let model = kindChanged || providerChanged ? null : a.model;
  if (c.model != null) model = c.model.trim() || null;
  return {
    ...a,
    prompt: c.prompt ?? a.prompt,
    kind: c.kind ?? a.kind,
    provider: c.provider != null ? c.provider : a.provider,
    model,
  };
}

/** Why the fork can't run a changed API-mode agent (the provider is unavailable, or a model is needed). */
export function forkProblem(agents: AgentSpec[], changes: Record<string, Change>, list: ProviderStatus[]): string | null {
  for (const a of agents) {
    const c = changes[a.id];
    if (!c) continue;
    const n = applied(a, c);
    if (n.kind !== 'open') continue;
    const p = modelProblem(providerOf(n), n.model, list);
    if (p) return `${a.name}: ${p}`;
  }
  return null;
}

/** What an empty model box runs, when that is the agent's own model (its mode and provider unchanged): the box's
 * placeholder says so, as `changedFields` sends no change for it. */
function keptModel(a: AgentSpec, kind: AgentKind, provider: string | null): string | undefined {
  const same = kind === a.kind && (kind !== 'open' || provider === providerId(a.provider));
  return same && a.model ? `${a.model} (as before)` : undefined;
}

export function AgentEdit({ agent: a, edit: e, list, onEdit }: {
  agent: AgentSpec;
  edit: Change;
  list: ProviderStatus[];
  onEdit: (patch: Change) => void;
}) {
  const kind = e.kind ?? a.kind;
  const provider = kind === 'open' ? providerId(e.provider ?? a.provider) : null;
  const model = e.model ?? a.model ?? '';
  const placeholder = keptModel(a, kind, provider);
  return (
    <div className="flex flex-col gap-2 border-t border-line px-3 py-3">
      <div className="flex flex-wrap items-end gap-2">
        <strong className="w-full text-sm">{a.name}</strong>
        <Field label="Mode" className="w-36">
          <NativeSelect value={kind} onChange={(ev) => onEdit({ kind: ev.target.value as AgentKind, model: '', provider: undefined })}>
            {(a.kind === 'http' ? [...MODES, a.kind] : MODES).map((m) => <option key={m} value={m}>{MODE_LABEL[m]}</option>)}
          </NativeSelect>
        </Field>
        {provider && (
          <ProviderSelect value={provider} list={list} onChange={(id) => onEdit({ provider: id, model: '' })} />
        )}
        <ModelInput listId={`fork-models-${a.id}`} provider={provider} value={model} list={list} placeholder={placeholder} onChange={(m) => onEdit({ model: m })} />
      </div>
      {provider && <ModelHint provider={provider} model={model} list={list} />}
      <Field label="Prompt">
        <Textarea rows={4} value={e.prompt ?? a.prompt} onChange={(ev) => onEdit({ prompt: ev.target.value })} />
      </Field>
    </div>
  );
}

/** The fork's own spend cap, counted from the fork point; empty keeps the run's, which the empty box shows. */
export function CapField({ text, branch, onText }: { text: string; branch: BranchDetail; onText: (t: string) => void }) {
  const problem = forkCapProblem(text);
  return (
    <Field label="Spend cap (USD)" className="w-56"
      hint="The most this rerun may spend on models, counted from this step. Past it the rerun stops, over budget. Empty keeps this run's cap.">
      <Input inputMode="decimal" value={text} placeholder={inheritedCapText(branch.budget)} aria-invalid={!!problem} onChange={(e) => onText(e.target.value)} />
    </Field>
  );
}

/** The start button; `blocked` disables it and says why. */
export function ForkActions({ blocked, busy, changes: n, onGo }: { blocked: string | null; busy: boolean; changes: number; onGo: () => void }) {
  return (
    <div className="flex flex-col gap-2">
      <Button variant="primary" className="self-start" onClick={onGo} disabled={busy || blocked != null}>
        {busy ? 'Forking…' : `Change and rerun from here${n ? ` (${n} change${n === 1 ? '' : 's'})` : ''}`}
      </Button>
      {blocked && <span className="text-xs text-muted" role="status">{blocked}</span>}
    </div>
  );
}

/** "Swap architecture" or "Edit agents": two views of how the fork changes the team. */
function ChoiceSwitch({ choice, onChoice }: { choice: ForkChoice; onChoice: (c: ForkChoice) => void }) {
  return (
    <Tabs value={choice} onValueChange={(v) => onChoice(v as ForkChoice)} className="px-3">
      <TabsList className="shadow-none"><TabsTrigger value="agents">Edit agents</TabsTrigger><TabsTrigger value="architecture">Swap architecture</TabsTrigger></TabsList>
    </Tabs>
  );
}

/** Where a deployment's rules go: every agent's prompt, or the one agent that replaces the team. */
function rulesHint(team: Team, arch: string): string {
  if (architectureOf(arch).shape === 'team') return `The team (${team.agents.map((a) => a.name).join(', ')}) becomes one agent with this prompt.`;
  return `Added to the prompt of ${team.agents.map((a) => a.name).join(', ')}; earlier deployment rules are replaced.`;
}

/** Pick a deployment; its rules (editable) go to every agent, or to the single agent that replaces the team. */
export function ArchitectureEdit({ team, arch, rules, onArch, onRules }: { team: Team; arch: string; rules: string; onArch: (id: string) => void; onRules: (r: string) => void }) {
  const single = architectureOf(arch).shape === 'team';
  return (
    <div className="flex flex-col gap-2 border-t border-line px-3 py-3">
      <Field label="Architecture">
        <NativeSelect value={arch} onChange={(e) => onArch(e.target.value)}>
          {ARCHITECTURES.map((a) => <option key={a.id} value={a.id}>{a.label}: {a.summary}</option>)}
        </NativeSelect>
      </Field>
      <Field label={single ? 'Prompt' : 'Rules'} hint={rulesHint(team, arch)}>
        <Textarea rows={5} value={rules} onChange={(e) => onRules(e.target.value)} />
      </Field>
    </div>
  );
}

/** The architecture chosen and its rules. */
function useArchitecture() {
  const [arch, setArch] = useState(ARCHITECTURES[0].id);
  const [rules, setRules] = useState(ARCHITECTURES[0].rules);
  const pick = (id: string) => { setArch(id); setRules(ARCHITECTURES.find((a) => a.id === id)?.rules ?? ''); };
  return { arch, rules, pick, setRules };
}

/** Edits to the team, the restore and the start button, kept for one step. */
function useFork(branch: BranchDetail, seq: number, onForked: (r: ForkResponse) => void, initial: ForkChoice) {
  const [choice, setChoice] = useState<ForkChoice>(initial);
  const architecture = useArchitecture();
  const [edits, setEdits] = useState<Record<string, Change>>({});
  const [restore, setRestore] = useState<RestoreMode>('exact');
  const [cap, setCap] = useState('');
  const ask = () => ({ at_seq: seq, changes, restore, team, max_cost_usd: capOf(cap) });
  const forking = useAction(async () => onForked(await fork(branch.id, ask())), { stayBusy: true });
  const plan = useRestorePlan(branch.id, seq, restore);
  const { list } = useProviderList();
  const set = (id: string, patch: Change) => setEdits((e) => ({ ...e, [id]: { ...e[id], ...patch } }));
  const swap = choice === 'architecture' ? architectureOf(architecture.arch) : null;
  const team = swap?.shape === 'team' ? singleTeam(branch.team, architecture.rules) : undefined;
  const changes = team ? {} : swap ? swapChanges(branch.team, architecture.rules) : changedFields(branch.team.agents, edits);
  const go = async () => { await forking.run(); };
  const teamProblem = team ? teamSwapProblem(branch.events) : null;
  const blocked = blockedReason(plan, branch.status === 'running') ?? teamProblem ?? forkCapProblem(cap) ?? forkProblem(branch.team.agents, changes, list);
  return { choice, setChoice, architecture, edits, set, restore, setRestore, cap, setCap, plan, list, changes, team, go, busy: forking.busy, err: forking.error, blocked };
}

export default function ForkPanel({ branch, seq, onForked, onClose, choice = 'agents' }: {
  branch: BranchDetail;
  seq: number;
  onForked: (r: ForkResponse) => void;
  onClose?: () => void;
  /** Which change the panel opens with (from the world view: "Swap architecture"). */
  choice?: ForkChoice;
}) {
  const f = useFork(branch, seq, onForked, choice);
  const a = f.architecture;
  useOnScreen('Fork panel', `open, rerun from step ${seq}`);
  const [first] = ARCHITECTURES;
  useUnsaved(Object.keys(f.edits).length > 0 || a.arch !== first.id || a.rules !== first.rules || f.restore !== 'exact');
  return (
    <div className="flex flex-col">
      <div className="flex items-start gap-2 px-3 py-2">
        <div className="min-w-0 flex-1">
          <h3 className="text-label font-semibold"><Hint hint="Only what you change is changed. Everything before this step is reused.">Change and rerun from step {seq}</Hint></h3>
        </div>
        {onClose && <Button size="sm" variant="ghost" onClick={onClose}>Close</Button>}
      </div>
      <ChoiceSwitch choice={f.choice} onChoice={f.setChoice} />
      {f.choice === 'architecture'
        ? <ArchitectureEdit team={branch.team} arch={a.arch} rules={a.rules} onArch={a.pick} onRules={a.setRules} />
        : branch.team.agents.map((ag) => <AgentEdit key={ag.id} agent={ag} edit={f.edits[ag.id] ?? {}} list={f.list} onEdit={(p) => f.set(ag.id, p)} />)}
      <div className="flex flex-col gap-3 border-t border-line px-3 py-3">
        <RestoreChoice mode={f.restore} onMode={f.setRestore} plan={f.plan} />
        <CapField text={f.cap} branch={branch} onText={f.setCap} />
        {f.err && <ErrorState error={f.err} hint="Nothing was started. Fix the cause and try again." />}
        <ForkActions blocked={f.blocked} busy={f.busy} changes={f.team ? 1 : Object.keys(f.changes).length} onGo={f.go} />
      </div>
    </div>
  );
}
