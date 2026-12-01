// A map panel's layers as marks to draw: points, arcs and moving docs, read by column name.
import { toMs } from './format';
import { type LonLat, alongPath, cumulative, fraction, placeMoving, route } from './geo';
import { cols } from './rows';
import { type MapData, type MapDef, type MapLayerDef, type Rows, type Tone, asTone } from './types';

/** A point; `label` is empty when the layer names no label (its `key` still shows on hover). */
export interface PointMark { key: string; label: string; at: LonLat; tone: Tone; chip: string }
/** A path from `o` to `d`; with `path` (the way taken, a road route) it follows that, `cum` its distances. */
export interface PathMark {
  key: string; label: string; o: LonLat; d: LonLat; depart: number | null; arrive: number | null; tone: Tone; chip: string;
  path?: LonLat[]; cum?: number[];
}

export type Layer =
  | { id: string; kind: 'points'; marks: PointMark[] }
  | { id: string; kind: 'arcs' | 'moving'; marks: PathMark[] };

const finite = (...xs: (number | null)[]) => xs.every((x) => x != null && Number.isFinite(x));

function points(r: Rows): PointMark[] {
  const c = cols(r.columns);
  const out: PointMark[] = [];
  for (const row of r.rows) {
    const lat = c.num(row, 'lat'), lon = c.num(row, 'lon');
    if (!finite(lat, lon)) continue;
    out.push({ key: c.str(row, 'key'), label: c.str(row, 'label'), at: [lon!, lat!], tone: asTone(c.get(row, 'tone')), chip: c.str(row, 'chip') });
  }
  return out;
}

/** Core's `[lat, lon]` list as map points, or undefined unless at least two are readable. */
function lonLats(v: unknown): LonLat[] | undefined {
  if (!Array.isArray(v)) return undefined;
  const pts = v.filter((p): p is [number, number] => Array.isArray(p) && Number.isFinite(p[0]) && Number.isFinite(p[1]))
    .map(([lat, lon]) => [lon, lat] as LonLat);
  return pts.length >= 2 ? pts : undefined;
}

function paths(r: Rows): PathMark[] {
  const c = cols(r.columns);
  const out: PathMark[] = [];
  for (const row of r.rows) {
    const olat = c.num(row, 'olat'), olon = c.num(row, 'olon'), dlat = c.num(row, 'dlat'), dlon = c.num(row, 'dlon');
    if (!finite(olat, olon, dlat, dlon)) continue;
    out.push({
      key: c.str(row, 'key'), label: c.str(row, 'label'), o: [olon!, olat!], d: [dlon!, dlat!],
      depart: toMs(c.get(row, 'depart')), arrive: toMs(c.get(row, 'arrive')), tone: asTone(c.get(row, 'tone')), chip: c.str(row, 'chip'),
    });
    const path = lonLats(c.get(row, 'path'));
    if (path) Object.assign(out[out.length - 1], { path, cum: cumulative(path) });
  }
  return out;
}

/** The kind of a layer core sent: the def's, else what its columns look like. */
function kindOf(def: MapLayerDef | undefined, r: Rows): Layer['kind'] {
  if (def) return def.kind;
  if (r.columns.includes('lat')) return 'points';
  return r.columns.includes('depart') ? 'moving' : 'arcs';
}

/** The layers in the def's order (then any the def doesn't name), drawn bottom to top: arcs under points under moving docs. */
export function mapLayers(def: MapDef, data: MapData): Layer[] {
  const got = data.layers ?? {};
  const ids = [...(def.layers ?? []).map((l) => l.id), ...Object.keys(got).filter((k) => !(def.layers ?? []).some((l) => l.id === k))];
  const out: Layer[] = [];
  for (const id of ids) {
    const r = got[id];
    if (!r) continue;
    const kind = kindOf(def.layers?.find((l) => l.id === id), r);
    out.push(kind === 'points' ? { id, kind, marks: points(r) } : { id, kind, marks: paths(r) });
  }
  const rank = { arcs: 0, points: 1, moving: 2 } as const;
  return out.sort((a, b) => rank[a.kind] - rank[b.kind]);
}

/** Whether any layer has docs that move with the clock. */
export const hasMoving = (layers: Layer[]) => layers.some((l) => l.kind === 'moving' && l.marks.length > 0);

const routes = new Map<string, LonLat[]>();

/** An arc's great circle (cached by its ends). */
export function arcRoute(m: PathMark): LonLat[] {
  const k = `${m.o[0]},${m.o[1]},${m.d[0]},${m.d[1]}`;
  let r = routes.get(k);
  if (!r) {
    if (routes.size > 5000) routes.clear();
    r = route(m.o, m.d, 24);
    routes.set(k, r);
  }
  return r;
}

/** A moving doc's place and heading at world time `now`: along its road path when it has one, else its great circle. */
export const movingAt = (m: PathMark, now: number) =>
  (m.path ? alongPath(m.path, fraction(now, m.depart, m.arrive), m.cum) : placeMoving(m.o, m.d, m.depart, m.arrive, now));

/** What the map's colours mean: each tone a layer drew with a style label, the most urgent first. */
export function legendOf(layers: Layer[]): { tone: Tone; label: string }[] {
  const seen = new Map<string, { tone: Tone; label: string }>();
  for (const l of layers) for (const m of l.marks) {
    if (!m.chip || m.tone === 'neutral') continue;
    const k = `${m.tone}|${m.chip}`;
    if (!seen.has(k)) seen.set(k, { tone: m.tone, label: m.chip });
  }
  return [...seen.values()].sort((a, b) => URGENCY[a.tone] - URGENCY[b.tone]);
}

/** Tones by how much they ask for attention, most first (label placement and the legend use it). */
export const URGENCY: Record<Tone, number> = { critical: 0, warn: 1, accent: 2, active: 3, done: 4, neutral: 5 };

/** "14 p1 · 20 m1": how many marks each layer has, by layer id. */
export const layerSummary = (layers: Layer[]) => layers.map((l) => `${l.marks.length.toLocaleString('en-US')} ${l.id}`).join(' · ');

/** What a hovered mark says: its name (else its key) and its style's label. */
export interface Hovered { x: number; y: number; name: string; chip: string; tone: Tone }

/** The mark nearest screen point (x, y) within `radius` px, moving docs placed at world time `now`; null when none is. */
export function nearestMark(layers: Layer[], project: (ll: LonLat) => [number, number], now: number, x: number, y: number, radius = 10): Hovered | null {
  let best: Hovered | null = null, bestD = radius * radius;
  const consider = (at: LonLat, key: string, label: string, chip: string, tone: Tone) => {
    const [px, py] = project(at);
    const d = (px - x) ** 2 + (py - y) ** 2;
    if (d <= bestD) { bestD = d; best = { x: px, y: py, name: label || key, chip, tone }; }
  };
  for (const l of layers) {
    if (l.kind === 'points') for (const m of l.marks) consider(m.at, m.key, m.label, m.chip, m.tone);
    else if (l.kind === 'moving') for (const m of l.marks) consider(movingAt(m, now).at, m.key, m.label, m.chip, m.tone);
  }
  return best;
}
