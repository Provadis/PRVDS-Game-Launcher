// Lining up the fields of a board: guides while one is moved, and buttons that
// align several at once. All values are in px.

export type Rect = { l: number; t: number; r: number; b: number };
export type Line = { l: number; t: number; w: number; h: number };

/** A field along one axis; `from` and `to` are its extent across it. */
type Span = { lo: number; hi: number; from: number; to: number };

const alongX = (r: Rect): Span => ({ lo: r.l, hi: r.r, from: r.t, to: r.b });
const alongY = (r: Rect): Span => ({ lo: r.t, hi: r.b, from: r.l, to: r.r });
const mid = (s: Span) => (s.lo + s.hi) / 2;

/** How much closer (px) a grid position has to be to win over a guide. */
const PULL = 6;

/** The fields next to `s` in its row, on both sides, nearest first. */
function neighbours(s: Span, others: Span[]) {
  const row = others.filter((o) => o.from < s.to && s.from < o.to);
  return {
    before: row.filter((o) => mid(o) < mid(s)).sort((a, b) => b.hi - a.hi),
    after: row.filter((o) => mid(o) >= mid(s)).sort((a, b) => a.lo - b.lo),
  };
}

/** Where `s` starts so that the gaps beside it are equal. */
function evenSpots(s: Span, others: Span[], minGap: number) {
  const { before, after } = neighbours(s, others);
  const [a, a2] = before;
  const [b, b2] = after;
  const size = s.hi - s.lo;
  const spots: number[] = [];
  if (a && b && b.lo - a.hi - size >= 2 * minGap) spots.push((a.hi + b.lo - size) / 2);
  if (a && a2 && a.lo - a2.hi >= minGap) spots.push(a.hi + a.lo - a2.hi);
  if (b && b2 && b2.lo - b.hi >= minGap) spots.push(b.lo - (b2.lo - b.hi) - size);
  return spots;
}

function snapSpan(s: Span, others: Span[], grid: number): number {
  const size = s.hi - s.lo;
  const spots = [
    ...[...others.flatMap((o) => [o.lo, o.hi - size]), ...evenSpots(s, others, grid)].map((at) => ({ at, pull: PULL })),
    ...others.map((o) => ({ at: mid(o) - size / 2, pull: 0 })),
    { at: Math.round(s.lo / grid) * grid, pull: 0 },
  ]
    .map((x) => ({ ...x, at: Math.round(x.at) }))
    .filter((x) => x.at >= 0);
  const off = (x: { at: number; pull: number }) => Math.abs(x.at - s.lo) - x.pull;
  return spots.length ? spots.reduce((a, b) => (off(b) < off(a) ? b : a)).at : 0;
}

/** The place for a moved field: level or centred with others, with equal gaps
 * to its neighbours, or else on the grid. */
export function snapMove(r: Rect, others: Rect[], grid: number): { l: number; t: number } {
  const l = snapSpan(alongX(r), others.map(alongX), grid);
  const t = snapSpan(alongY({ ...r, l, r: l + r.r - r.l }), others.map(alongY), grid);
  return { l, t };
}

const same = (a: number, b: number) => Math.abs(a - b) <= 1;

function guidesAlong(s: Span, others: Span[]): Span[] {
  const out: Span[] = [];
  for (const at of [(o: Span) => o.lo, (o: Span) => o.hi, mid]) {
    // Fields of the same size are centred as well: their edges say enough.
    const level = others.filter((o) => same(at(o), at(s)) && (at !== mid || !same(o.lo, s.lo)));
    if (!level.length) continue;
    const all = [s, ...level];
    out.push({ lo: at(s), hi: at(s), from: Math.min(...all.map((o) => o.from)), to: Math.max(...all.map((o) => o.to)) });
  }
  const { before, after } = neighbours(s, others);
  const [a, a2] = before;
  const [b, b2] = after;
  const gaps: [Span, Span][][] = [];
  if (a && b) gaps.push([[a, s], [s, b]]);
  if (a && a2) gaps.push([[a2, a], [a, s]]);
  if (b && b2) gaps.push([[s, b], [b, b2]]);
  for (const pair of gaps) {
    const [x, y] = pair.map(([p, q]) => q.lo - p.hi);
    if (x <= 0 || !same(x, y)) continue;
    const across = (s.from + s.to) / 2;
    for (const [p, q] of pair) out.push({ lo: p.hi, hi: q.lo, from: across, to: across });
  }
  return out;
}

/** What a field is level with, as lines to draw. */
export function guides(r: Rect, others: Rect[]): Line[] {
  return [
    ...guidesAlong(alongX(r), others.map(alongX)).map((s) => ({ l: s.lo, t: s.from, w: s.hi - s.lo, h: s.to - s.from })),
    ...guidesAlong(alongY(r), others.map(alongY)).map((s) => ({ l: s.from, t: s.lo, w: s.to - s.from, h: s.hi - s.lo })),
  ];
}

export type Arrange = "left" | "center" | "right" | "top" | "middle" | "bottom" | "spreadX" | "spreadY";

export const ARRANGE: { id: Arrange; label: string; icon: string }[] = [
  { id: "left", label: "Links ausrichten", icon: "alignLeft" },
  { id: "center", label: "Waagerecht zentrieren", icon: "alignCenter" },
  { id: "right", label: "Rechts ausrichten", icon: "alignRight" },
  { id: "top", label: "Oben ausrichten", icon: "alignTop" },
  { id: "middle", label: "Senkrecht zentrieren", icon: "alignMiddle" },
  { id: "bottom", label: "Unten ausrichten", icon: "alignBottom" },
  { id: "spreadX", label: "Gleiche Abstände nebeneinander", icon: "spreadX" },
  { id: "spreadY", label: "Gleiche Abstände untereinander", icon: "spreadY" },
];

/** The new places of several fields, in the same order. */
export function arrange(rects: Rect[], how: Arrange): { l: number; t: number }[] {
  const across = ["left", "center", "right", "spreadX"].includes(how);
  const spans = rects.map(across ? alongX : alongY);
  const lo = Math.min(...spans.map((s) => s.lo));
  const hi = Math.max(...spans.map((s) => s.hi));
  let starts: number[];
  if (how === "spreadX" || how === "spreadY") {
    // The outer ones stay, the others share the room between them.
    const order = spans.map((_, i) => i).sort((a, b) => mid(spans[a]) - mid(spans[b]));
    const gap = (hi - lo - spans.reduce((n, s) => n + s.hi - s.lo, 0)) / (spans.length - 1);
    starts = [];
    let at = lo;
    for (const i of order) {
      starts[i] = at;
      at += spans[i].hi - spans[i].lo + gap;
    }
  } else {
    const part = how === "left" || how === "top" ? 0 : how === "center" || how === "middle" ? 0.5 : 1;
    starts = spans.map((s) => lo + (hi - lo - (s.hi - s.lo)) * part);
  }
  return rects.map((r, i) => (across ? { l: Math.round(starts[i]), t: r.t } : { l: r.l, t: Math.round(starts[i]) }));
}
