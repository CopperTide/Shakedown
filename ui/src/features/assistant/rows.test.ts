import { describe, expect, it } from 'vitest';
import type { Item } from '@/model/assistant';
import { rowsOf, sameRow } from './rows';
import { text, tool, user } from './testing';

const thinking = (id: number): Item => ({ id, kind: 'thinking', text: 'Hm.' });
const shape = (items: Item[]) => rowsOf(items).map((r) => ('item' in r ? r.item.id : r.group.map((i) => i.id)));

describe('rows', () => {
  it('folds two or more finished reads, with the thinking between them', () => {
    expect(shape([user(1), tool(2, 'runs_overview'), thinking(3), tool(4, 'docs_search'), thinking(5), text(6)])).toEqual([1, [2, 3, 4], 5, 6]);
  });
  it('leaves alone a single read, one that still runs, and anything that acts', () => {
    expect(shape([tool(1, 'runs_overview'), text(2), tool(3, 'runs_list')])).toEqual([1, 2, 3]);
    expect(shape([tool(1, 'runs_list'), tool(2, 'runs_list', {}, { state: 'running' })])).toEqual([1, 2]);
    expect(shape([tool(1, 'runs_fork'), tool(2, 'report_diagnosis'), tool(3, 'wait_for_runs')])).toEqual([1, 2, 3]);
  });
  it('never folds subagents, so one that failed stays in view', () => {
    expect(shape([tool(1, 'runs_list'), tool(2, 'delegate', {}, { state: 'failed' }), tool(3, 'runs_list'), tool(4, 'delegate')])).toEqual([1, 2, 3, 4]);
  });
  it('folds operations that read, never one that may change something', () => {
    const op = (id: number, name: string) => tool(id, 'use_operation', { name, arguments: {} });
    expect(shape([op(1, 'setups_get'), op(2, 'setups.list'), op(3, 'setups_put')])).toEqual([[1, 2], 3]);
  });
  it('a row is the same while its items are', () => {
    const items = [tool(1, 'runs_list'), tool(2, 'runs_list'), text(3)];
    const [a, b] = [rowsOf(items), rowsOf([...items.slice(0, 2), text(3, 'new')])];
    expect(sameRow(a[0], b[0])).toBe(true);
    expect(sameRow(a[1], b[1])).toBe(false);
    expect(sameRow(a[0], a[1])).toBe(false);
  });
  it('a long conversation is one pass', () => {
    const items = Array.from({ length: 5000 }, (_, i) => (i % 50 ? tool(i, 'runs_steps') : user(i)));
    expect(rowsOf(items)).toHaveLength(200);
  });
});
