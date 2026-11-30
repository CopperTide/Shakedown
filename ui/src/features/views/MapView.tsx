// The map itself (loaded on demand: MapLibre stays out of the main bundle). MapLibre draws the base map;
// a canvas over it draws the view's marks, every frame while the world clock runs.
import maplibregl from 'maplibre-gl';
import 'maplibre-gl/dist/maplibre-gl.css';
import { useEffect, useMemo, useRef, useState } from 'react';
import { cn } from '@/lib/cn';
import { worldNow } from './geo';
import { drawLayers, readPalette } from './mapDraw';
import { type Hovered, type Layer, hasMoving, legendOf, nearestMark } from './mapLayers';
import { TONE_BG, TONE_TEXT } from './tones';
import { MAP_STYLE, inkMap, readInk } from './mapStyle';
import type { At, MapDef } from './types';

export interface MapViewProps {
  def: MapDef;
  layers: Layer[];
  at: At | null;
  fetchedAt: number;
}

function fitCanvas(c: HTMLCanvasElement): CanvasRenderingContext2D | null {
  const r = c.getBoundingClientRect(), dpr = window.devicePixelRatio || 1;
  const w = Math.round(r.width * dpr), h = Math.round(r.height * dpr);
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  const ctx = c.getContext('2d');
  ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx?.clearRect(0, 0, r.width, r.height);
  return ctx;
}

/** The map, toned to the theme (again when the theme changes); `onPointer` hears the pointer's place on it (null: gone). */
function useMap(box: React.RefObject<HTMLDivElement | null>, def: MapDef, onFrame: () => void, onPointer: (xy: [number, number] | null) => void) {
  const map = useRef<maplibregl.Map | null>(null);
  const frame = useRef(onFrame);
  frame.current = onFrame;
  const pointer = useRef(onPointer);
  pointer.current = onPointer;
  const center = def.center, zoom = def.zoom;
  useEffect(() => {
    if (!box.current) return;
    const m = new maplibregl.Map({ container: box.current, style: MAP_STYLE, center: center ?? [0, 20], zoom: zoom ?? 2,
      attributionControl: { compact: true }, fadeDuration: 0, dragRotate: false, pitchWithRotate: false });
    m.touchZoomRotate.disableRotation();
    const ink = () => inkMap(m, readInk(document.documentElement));
    m.on('style.load', ink);
    m.on('render', () => frame.current());
    m.on('mousemove', (e) => pointer.current([e.point.x, e.point.y]));
    m.on('mouseout', () => pointer.current(null));
    m.on('movestart', () => pointer.current(null));
    const theme = new MutationObserver(() => { if (m.isStyleLoaded()) ink(); frame.current(); });
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    map.current = m;
    return () => { theme.disconnect(); m.remove(); map.current = null; };
  }, [box, center, zoom]);
  return map;
}

/** What the colours mean, from the styles the layers drew with: a dot and a word each. */
function Legend({ layers }: { layers: Layer[] }) {
  const items = useMemo(() => legendOf(layers), [layers]);
  if (!items.length) return null;
  return (
    <ul className="pointer-events-none absolute bottom-2 left-2 flex max-w-[calc(100%-8rem)] flex-wrap gap-x-3 gap-y-1 rounded-sm bg-[var(--map-land)]/85 px-2 py-1 text-xs">
      {items.map((i) => (
        <li key={`${i.tone}|${i.label}`} className="flex items-center gap-2">
          <span className={cn('size-2 rounded-full', TONE_BG[i.tone])} />
          <span className="text-muted">{i.label}</span>
        </li>
      ))}
    </ul>
  );
}

/** The hovered mark's name and its style's label, beside it. */
function Tip({ h }: { h: Hovered | null }) {
  if (!h) return null;
  return (
    <div className="pointer-events-none absolute z-10 max-w-64 -translate-y-full rounded-sm border border-line bg-raised px-2 py-1 text-xs shadow-sm"
      style={{ left: h.x + 10, top: h.y - 6 }}>
      <div className="truncate text-fg">{h.name}</div>
      {h.chip && <div className={cn('truncate', TONE_TEXT[h.tone])}>{h.chip}</div>}
    </div>
  );
}

export default function MapView({ def, layers, at, fetchedAt }: MapViewProps) {
  const box = useRef<HTMLDivElement>(null), canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef({ layers, at, fetchedAt });
  latest.current = { layers, at, fetchedAt };
  const [hovered, setHovered] = useState<Hovered | null>(null);
  const nowOf = () => {
    const { at: a, fetchedAt: f } = latest.current;
    return worldNow(a?.world_ms ?? null, a?.speed ?? 0, f, performance.now()) ?? Date.now();
  };
  const project = (ll: [number, number]): [number, number] => { const p = map.current!.project(ll); return [p.x, p.y]; };
  const draw = () => {
    const m = map.current, c = canvas.current;
    if (!m || !c) return;
    const ctx = fitCanvas(c);
    if (!ctx) return;
    drawLayers(ctx, latest.current.layers, project, readPalette(c), nowOf());
  };
  const point = (xy: [number, number] | null) => setHovered(xy && map.current ? nearestMark(latest.current.layers, project, nowOf(), xy[0], xy[1]) : null);
  const map = useMap(box, def, draw, point);
  const moving = hasMoving(layers) && (at?.speed ?? 0) > 0;
  const drawRef = useRef(draw);
  drawRef.current = draw;
  useEffect(() => {
    drawRef.current();
    if (!moving) return;
    let raf = 0;
    const tick = () => { drawRef.current(); raf = requestAnimationFrame(tick); };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [map, moving, layers, at, fetchedAt]);
  return (
    <div className="views-map absolute inset-0">
      {/* Inline: maplibre's own (unlayered) CSS makes its container `position: relative`. */}
      <div ref={box} style={{ position: 'absolute', inset: 0 }} className={cn(hovered && '[&_canvas]:cursor-pointer')} />
      <canvas ref={canvas} className="pointer-events-none absolute inset-0 size-full" />
      <Legend layers={layers} />
      <Tip h={hovered} />
    </div>
  );
}
