// Great-circle geometry for map layers: points along a route, a moving doc's place and heading at a time.
export type LonLat = [number, number];
const RAD = Math.PI / 180;

function vec([lon, lat]: LonLat): [number, number, number] {
  return [Math.cos(lat * RAD) * Math.cos(lon * RAD), Math.cos(lat * RAD) * Math.sin(lon * RAD), Math.sin(lat * RAD)];
}

/** The point a fraction `t` of the way along the great circle from `a` to `b`. */
export function along(a: LonLat, b: LonLat, t: number): LonLat {
  const p = vec(a), q = vec(b);
  const dot = Math.min(1, Math.max(-1, p[0] * q[0] + p[1] * q[1] + p[2] * q[2]));
  const w = Math.acos(dot);
  if (w < 1e-9) return a;
  const s = Math.sin(w), k1 = Math.sin((1 - t) * w) / s, k2 = Math.sin(t * w) / s;
  const x = k1 * p[0] + k2 * q[0], y = k1 * p[1] + k2 * q[1], z = k1 * p[2] + k2 * q[2];
  return [Math.atan2(y, x) / RAD, Math.atan2(z, Math.hypot(x, y)) / RAD];
}

/** `n` + 1 points of the great circle from `a` to `b`, longitudes unwrapped so a route over the antimeridian stays one line. */
export function route(a: LonLat, b: LonLat, n = 32): LonLat[] {
  const pts = Array.from({ length: n + 1 }, (_, i) => along(a, b, i / n));
  for (let i = 1; i < pts.length; i++) {
    let lon = pts[i][0];
    while (lon - pts[i - 1][0] > 180) lon -= 360;
    while (lon - pts[i - 1][0] < -180) lon += 360;
    pts[i] = [lon, pts[i][1]];
  }
  return pts;
}

/** The initial bearing from `a` to `b`, in degrees clockwise from north (0–360). */
export function bearing(a: LonLat, b: LonLat): number {
  const [l1, f1] = [a[0] * RAD, a[1] * RAD], [l2, f2] = [b[0] * RAD, b[1] * RAD];
  const y = Math.sin(l2 - l1) * Math.cos(f2);
  const x = Math.cos(f1) * Math.sin(f2) - Math.sin(f1) * Math.cos(f2) * Math.cos(l2 - l1);
  return ((Math.atan2(y, x) / RAD) + 360) % 360;
}

/** How far between `depart` and `arrive` time `now` is, clamped to 0–1; 0 when the times don't make an interval. */
export function fraction(now: number, depart: number | null, arrive: number | null): number {
  if (depart == null || arrive == null || !(arrive > depart)) return 0;
  return Math.min(1, Math.max(0, (now - depart) / (arrive - depart)));
}

export interface Placed {
  at: LonLat;
  /** Degrees clockwise from north. */
  heading: number;
  t: number;
}

/** Where a moving doc is at `now` on its great circle, and which way it heads. */
export function placeMoving(o: LonLat, d: LonLat, depart: number | null, arrive: number | null, now: number): Placed {
  const t = fraction(now, depart, arrive);
  const at = along(o, d, t);
  const ahead = t < 0.999 ? along(o, d, Math.min(1, t + 0.002)) : d;
  const heading = t < 0.999 ? bearing(at, ahead) : bearing(along(o, d, 0.998), d);
  return { at, heading, t };
}

/** The world time to draw at: the payload's `world_ms`, run on at `speed` world ms per real ms since it was fetched. */
export function worldNow(worldMs: number | null, speed: number, fetchedAt: number, nowPerf: number): number | null {
  if (worldMs == null) return null;
  if (!(speed > 0)) return worldMs;
  return worldMs + speed * Math.max(0, nowPerf - fetchedAt);
}

/** Metres between two points (haversine). */
export function meters(a: LonLat, b: LonLat): number {
  const dLat = (b[1] - a[1]) * RAD, dLon = (b[0] - a[0]) * RAD;
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(a[1] * RAD) * Math.cos(b[1] * RAD) * Math.sin(dLon / 2) ** 2;
  return 2 * 6_371_000 * Math.asin(Math.min(1, Math.sqrt(h)));
}

/** The distance from a path's start to each of its points (metres): `cum[i]` at `path[i]`. */
export function cumulative(path: LonLat[]): number[] {
  const out = [0];
  for (let i = 1; i < path.length; i++) out.push(out[i - 1] + meters(path[i - 1], path[i]));
  return out;
}

/** Where a doc is a fraction `t` of the way along `path` by distance (a road route), and which way it heads. */
export function alongPath(path: LonLat[], t: number, cum: number[] = cumulative(path)): Placed {
  const total = cum[cum.length - 1] ?? 0;
  if (path.length < 2 || !(total > 0)) return { at: path[0], heading: 0, t };
  const want = Math.min(1, Math.max(0, t)) * total;
  let lo = 0, hi = cum.length - 1;
  while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (cum[mid] <= want) lo = mid; else hi = mid; }
  // A zero-length segment has no direction: head along the next one that has.
  let to = hi;
  while (to < path.length - 1 && cum[to] === cum[lo]) to++;
  const seg = cum[to] - cum[lo];
  const k = seg > 0 ? (want - cum[lo]) / seg : 0;
  const a = path[lo], b = path[to];
  const at: LonLat = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
  return { at, heading: seg > 0 ? bearing(a, b) : 0, t };
}

/** The part of `path` still ahead of a doc a fraction `t` along it: from where it is to the end. */
export function pathAhead(path: LonLat[], t: number, cum: number[] = cumulative(path)): LonLat[] {
  const placed = alongPath(path, t, cum);
  const want = Math.min(1, Math.max(0, t)) * (cum[cum.length - 1] ?? 0);
  return [placed.at, ...path.filter((_, i) => cum[i] > want)];
}
