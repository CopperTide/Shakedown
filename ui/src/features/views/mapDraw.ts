// Drawing a map panel's marks on a canvas over the map, given how to project a point to the screen.
import { type LonLat, pathAhead, fraction } from './geo';
import { type Layer, type PathMark, type PointMark, URGENCY, arcRoute, movingAt } from './mapLayers';
import { toneVar } from './tones';
import { TONES, type Tone } from './types';

export type Project = (ll: LonLat) => [number, number];

export interface Palette {
  tone: Record<Tone, string>;
  fg: string;
  muted: string;
  halo: string;
}

/** The palette from the page's CSS variables (so the theme applies). */
export function readPalette(el: Element): Palette {
  const css = getComputedStyle(el);
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const tone = Object.fromEntries(TONES.map((t) => [t, v(toneVar(t), '#8c8479')])) as Record<Tone, string>;
  return { tone, fg: v('--fg', '#1b1815'), muted: v('--muted', '#514a42'), halo: v('--map-land', '#eeeae3') };
}

const MONO = "'IBM Plex Mono', ui-monospace, monospace";

const FONT = `500 10.5px ${MONO}`;
const FONT_BOLD = `600 10.5px ${MONO}`;

function label(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, color: string, halo: string, weight = 500) {
  ctx.font = weight >= 600 ? FONT_BOLD : FONT;
  ctx.lineWidth = 3;
  ctx.strokeStyle = halo;
  ctx.lineJoin = 'round';
  ctx.strokeText(text, x, y);
  ctx.fillStyle = color;
  ctx.fillText(text, x, y);
}

interface Box { x0: number; y0: number; x1: number; y1: number }
const overlaps = (a: Box, b: Box) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;

const widths = new Map<string, number>();
/** A label's width at the map's label font (measured once per text). */
function widthOf(ctx: CanvasRenderingContext2D, text: string): number {
  let w = widths.get(text);
  if (w == null) {
    if (widths.size > 4000) widths.clear();
    ctx.font = FONT_BOLD;
    w = ctx.measureText(text).width;
    widths.set(text, w);
  }
  return w;
}

/** A label to place: its text beside a mark at (x, y), `gap` px from it, and how urgent it is (lower first). */
export interface LabelWish { text: string; x: number; y: number; gap: number; color: string; rank: number }

/**
 * Where the labels go: the most urgent first, each at the first of right, left, above or below its mark that overlaps
 * no label already placed and no reserved mark; a label that fits nowhere is left out (its mark still shows on hover).
 */
export function placeLabels(wishes: LabelWish[], width: (t: string) => number, reserved: Box[] = []): { wish: LabelWish; x: number; y: number }[] {
  const taken: Box[] = [...reserved];
  const out: { wish: LabelWish; x: number; y: number }[] = [];
  for (const w of [...wishes].sort((a, b) => a.rank - b.rank)) {
    const tw = width(w.text), h = 12;
    const spots: [number, number][] = [[w.x + w.gap, w.y + 3.5], [w.x - w.gap - tw, w.y + 3.5], [w.x - tw / 2, w.y - w.gap - 2], [w.x - tw / 2, w.y + w.gap + 10]];
    for (const [x, y] of spots) {
      const box = { x0: x - 2, y0: y - h + 2, x1: x + tw + 2, y1: y + 3 };
      if (taken.some((t) => overlaps(t, box))) continue;
      taken.push(box);
      out.push({ wish: w, x, y });
      break;
    }
  }
  return out;
}

function drawArcs(ctx: CanvasRenderingContext2D, marks: PathMark[], p: Project, pal: Palette) {
  ctx.lineWidth = 1;
  for (const m of marks) {
    const pts = (m.path ?? arcRoute(m)).map(p);
    ctx.beginPath();
    pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    ctx.globalAlpha = m.tone === 'neutral' ? 0.28 : 0.75;
    ctx.strokeStyle = pal.tone[m.tone];
    ctx.lineWidth = m.tone === 'neutral' ? 0.8 : 1.4;
    ctx.stroke();
  }
  ctx.globalAlpha = 1;
}

/** Neutral points are named only when this few are on screen (zoom in on a dense layer to see their names). */
const NAME_NEUTRAL_UP_TO = 40;

function onScreen(ctx: CanvasRenderingContext2D, x: number, y: number): boolean {
  const dpr = window.devicePixelRatio || 1;
  return x >= 0 && y >= 0 && x <= ctx.canvas.width / dpr && y <= ctx.canvas.height / dpr;
}

function drawPoints(ctx: CanvasRenderingContext2D, marks: PointMark[], p: Project, pal: Palette, wishes: LabelWish[]) {
  // Neutral marks first, so a toned one is never hidden under them.
  const sorted = [...marks].sort((a, b) => Number(a.tone !== 'neutral') - Number(b.tone !== 'neutral'));
  const placed = sorted.map((m) => ({ m, xy: p(m.at) }));
  const neutralShown = placed.filter(({ m, xy }) => m.tone === 'neutral' && m.label && onScreen(ctx, xy[0], xy[1])).length;
  const nameNeutral = neutralShown <= NAME_NEUTRAL_UP_TO;
  for (const { m, xy: [x, y] } of placed) {
    const toned = m.tone !== 'neutral';
    ctx.beginPath();
    ctx.arc(x, y, toned ? 3.2 : 2.2, 0, Math.PI * 2);
    ctx.fillStyle = toned ? pal.tone[m.tone] : pal.muted;
    ctx.fill();
    if (toned) {
      ctx.beginPath();
      ctx.arc(x, y, 7, 0, Math.PI * 2);
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = pal.tone[m.tone];
      ctx.stroke();
    }
    if (m.label && (toned || nameNeutral)) {
      wishes.push({ text: m.label, x, y, gap: toned ? 10 : 5, color: toned ? pal.tone[m.tone] : pal.muted, rank: 10 + URGENCY[m.tone] });
    }
  }
}

/** A chevron pointing along `heading` (degrees from north). */
function chevron(ctx: CanvasRenderingContext2D, x: number, y: number, heading: number, size: number, color: string, halo: string) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate((heading * Math.PI) / 180);
  ctx.beginPath();
  ctx.moveTo(0, -size);
  ctx.lineTo(size * 0.72, size * 0.8);
  ctx.lineTo(0, size * 0.36);
  ctx.lineTo(-size * 0.72, size * 0.8);
  ctx.closePath();
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = halo;
  ctx.stroke();
  ctx.fillStyle = color;
  ctx.fill();
  ctx.restore();
}

/** The way still ahead of a doc on a road path: a thin line from where it is to where it is going. */
function drawAhead(ctx: CanvasRenderingContext2D, m: PathMark, p: Project, color: string, now: number) {
  if (!m.path) return;
  const pts = pathAhead(m.path, fraction(now, m.depart, m.arrive), m.cum).map(p);
  if (pts.length < 2) return;
  ctx.beginPath();
  pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  ctx.globalAlpha = 0.55;
  ctx.lineWidth = 2;
  ctx.strokeStyle = color;
  ctx.stroke();
  ctx.globalAlpha = 1;
}

function drawMoving(ctx: CanvasRenderingContext2D, marks: PathMark[], p: Project, pal: Palette, now: number, wishes: LabelWish[], reserved: Box[]) {
  const sorted = [...marks].sort((a, b) => Number(a.tone !== 'neutral') - Number(b.tone !== 'neutral'));
  for (const m of sorted) {
    const toned = m.tone !== 'neutral';
    const color = toned ? pal.tone[m.tone] : pal.muted;
    drawAhead(ctx, m, p, color, now);
    const placed = movingAt(m, now);
    const [x, y] = p(placed.at);
    // The screen heading: the projected direction a little way ahead (Mercator bends bearings).
    const h = (placed.heading * Math.PI) / 180, k = Math.max(0.05, Math.cos((placed.at[1] * Math.PI) / 180));
    const [ax, ay] = p([placed.at[0] + (Math.sin(h) * 0.2) / k, placed.at[1] + Math.cos(h) * 0.2]);
    const heading = (Math.atan2(ax - x, -(ay - y)) * 180) / Math.PI;
    const size = toned ? 6 : 4.6;
    chevron(ctx, x, y, heading, size, color, pal.halo);
    reserved.push({ x0: x - size, y0: y - size, x1: x + size, y1: y + size });
    if (m.label) wishes.push({ text: m.label, x, y, gap: 9, color, rank: URGENCY[m.tone] });
  }
}

/** One frame of the overlay at world time `now`: the marks, then the labels that fit (moving docs' first, then by urgency). */
export function drawLayers(ctx: CanvasRenderingContext2D, layers: Layer[], p: Project, pal: Palette, now: number) {
  const wishes: LabelWish[] = [], reserved: Box[] = [];
  for (const l of layers) {
    if (l.kind === 'arcs') drawArcs(ctx, l.marks, p, pal);
    else if (l.kind === 'points') drawPoints(ctx, l.marks, p, pal, wishes);
    else drawMoving(ctx, l.marks, p, pal, now, wishes, reserved);
  }
  for (const { wish, x, y } of placeLabels(wishes, (t) => widthOf(ctx, t), reserved)) label(ctx, wish.text, x, y, wish.color, pal.halo, 600);
}
