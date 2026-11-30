// Experiment files as rows, sub-experiments under their parent (a scenario's Experiments). Pure.
import type { ItemSummary, Problem } from '@/model/project';

export interface Row {
  id: string;
  label: string;
  scenario: string;
  setups: number;
  problems: Problem[];
  parent?: string;
}

/** A file experiment as the project lists it, as a row. */
export const rowOf = (s: ItemSummary): Row =>
  ({ id: s.id, label: s.label, scenario: s.scenario ?? '', setups: s.setups ?? 0, problems: s.problems, parent: s.parent ?? undefined });

export interface OrderedRow extends Row {
  /** 0 for a top-level experiment, 1 for a sub-experiment, and so on. */
  depth: number;
}

/** Top-level experiments in id order, each followed by its sub-experiments (depth first). */
export function ordered(rows: Row[]): OrderedRow[] {
  const byParent = new Map<string | undefined, Row[]>();
  const ids = new Set(rows.map((r) => r.id));
  for (const r of [...rows].sort((a, b) => a.id.localeCompare(b.id))) {
    const parent = r.parent && ids.has(r.parent) ? r.parent : undefined;
    byParent.set(parent, [...(byParent.get(parent) ?? []), r]);
  }
  const out: OrderedRow[] = [];
  const visit = (parent: string | undefined, depth: number) => {
    for (const r of byParent.get(parent) ?? []) {
      out.push({ ...r, depth });
      visit(r.id, depth + 1);
    }
  };
  visit(undefined, 0);
  return out;
}
