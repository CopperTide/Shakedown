// The list's rows: deployments under their file, the newest the headline and the rest folded;
// experiments with no file folded by name, under the file of that name when there is one.
import { describe, expect, it } from 'vitest';
import type { ListedExperiment } from '@/model/experiment';
import type { ItemSummary } from '@/model/project';
import { groupsOf, searched } from './groups';

const file = (id: string, label = id): ItemSummary => ({ kind: 'experiment', id, label, hash: 'h', problems: [], scenario: 'day' });
const dep = (id: string, name: string, at: string, project_experiment: string | null = null) =>
  ({ id, name, created_at: `2026-11-${at}T00:00:00Z`, project_experiment, status: 'finished', setups: [] }) as unknown as ListedExperiment;

describe('experiment groups', () => {
  it('folds_repeats_under_the_newest', () => {
    const g = groupsOf([file('day1', 'Day 1')], [dep('a', 'Day 1', '27', 'day1'), dep('c', 'Day 1', '29', 'day1'), dep('b', 'Day 1', '28', 'day1')]);
    expect(g).toHaveLength(1);
    expect([g[0].latest?.id, g[0].earlier.map((e) => e.id), g[0].href]).toEqual(['c', ['b', 'a'], '/experiments/file/day1']);
  });

  it('legacy_experiments_fold_under_the_file_of_their_name_or_by_name', () => {
    const g = groupsOf([file('day1', 'Day 1')], [dep('a', 'Day 1', '27', 'day1'), dep('old', ' day 1 ', '20'), dep('x', 'Old set', '21'), dep('y', 'Old set', '22')]);
    const day1 = g.find((x) => x.key === 'day1')!;
    expect(day1.earlier.map((e) => e.id)).toEqual(['old']);
    const old = g.find((x) => x.key === 'name:old set')!;
    expect([old.latest?.id, old.earlier.map((e) => e.id), old.href, old.label]).toEqual(['y', ['x'], '/experiments/y', 'Old set']);
  });

  it('newest_first_files_never_run_last', () => {
    const g = groupsOf([file('fresh'), file('day1'), file('day2')], [dep('a', 'day1', '27', 'day1'), dep('b', 'day2', '28', 'day2')]);
    expect(g.map((x) => x.key)).toEqual(['day2', 'day1', 'fresh']);
    expect(searched(g, 'DAY').map((x) => x.key)).toEqual(['day2', 'day1', 'fresh']);
    expect(searched(g, 'fre').map((x) => x.key)).toEqual(['fresh']);
  });
});
