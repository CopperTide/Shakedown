import { describe, expect, it } from 'vitest';
import { placeLabels } from './mapDraw';
import { type Layer, legendOf, mapLayers, movingAt, nearestMark } from './mapLayers';
import type { MapData, MapDef } from './types';

const width = (t: string) => t.length * 6;
const wish = (text: string, x: number, y: number, rank: number) => ({ text, x, y, gap: 8, color: '#000', rank });

describe('map labels', () => {
  it('the_most_urgent_label_is_placed_first_and_one_that_fits_nowhere_is_left_out', () => {
    // Four labels on one spot: each takes one of the four sides, the fifth has none left.
    const wishes = ['e', 'd', 'c', 'b', 'a'].map((t, i) => wish(`label ${t}`, 100, 100, 5 - i));
    const placed = placeLabels(wishes, width);
    expect(placed.map((p) => p.wish.text)).toEqual(['label a', 'label b', 'label c', 'label d']);
    expect(placed[0].x).toBe(108);
  });

  it('a_label_never_covers_a_reserved_mark', () => {
    const placed = placeLabels([wish('van', 100, 100, 0)], width, [{ x0: 105, y0: 90, x1: 140, y1: 110 }]);
    expect(placed[0].x).toBeLessThan(100);
  });
});

const def: MapDef = { kind: 'map', layers: [{ id: 'stations', kind: 'points' }, { id: 'vans', kind: 'moving' }] };
const data: MapData = {
  kind: 'map',
  layers: {
    stations: { columns: ['key', 'label', 'lat', 'lon', 'tone', 'chip'], rows: [
      ['s1', null, 0, 0, 'critical', 'empty'], ['s2', null, 0, 0.001, 'warn', 'broken bikes'], ['s3', null, 0, 0.002, 'neutral', 'ok'],
      ['s4', null, 0, 0.003, 'critical', 'empty'],
    ] },
    vans: { columns: ['key', 'label', 'olat', 'olon', 'dlat', 'dlon', 'depart', 'arrive', 'tone', 'chip', 'path'], rows: [
      ['van/1', 'Ana · driving', 0, 0, 0.01, 0, 0, 1000, 'active', 'driving', [[0, 0], [0.01, 0]]],
    ] },
  },
};

describe('map layers', () => {
  const layers: Layer[] = mapLayers(def, data);

  it('a_point_without_a_label_has_no_name_but_keeps_its_key', () => {
    const s1 = layers.find((l) => l.id === 'stations')!.marks[0];
    expect([s1.key, s1.label]).toEqual(['s1', '']);
  });

  it('the_legend_lists_each_toned_style_label_once_most_urgent_first', () => {
    expect(legendOf(layers)).toEqual([
      { tone: 'critical', label: 'empty' }, { tone: 'warn', label: 'broken bikes' }, { tone: 'active', label: 'driving' },
    ]);
  });

  it('a_van_moves_along_its_road_path_and_hovering_it_names_it', () => {
    const van = layers.find((l) => l.kind === 'moving')!.marks[0] as Parameters<typeof movingAt>[0];
    expect(movingAt(van, 500).at[1]).toBeCloseTo(0.005, 5);
    const project = ([lon, lat]: [number, number]): [number, number] => [lon * 10_000, -lat * 10_000];
    expect(nearestMark(layers, project, 500, 1, -50)?.name).toBe('Ana · driving');
    expect(nearestMark(layers, project, 500, 10, 0)?.name).toBe('s2');
    expect(nearestMark(layers, project, 500, 500, 500)).toBeNull();
  });
});
