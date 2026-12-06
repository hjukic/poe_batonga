// Where a zone's places lie on the game's layout graphs (data/layouts/ggg), over every layout the zone
// can have: the one home of this geometry, for the direction lines of the guides
// (scripts/directions.test.mjs) and scripts/zone-layout-stats.mjs. The places are in
// data/guides/act<N>-places.json (`readPlaces`).
//
// Positions are taken on the map as drawn (the 45° turn, up-down at 0.54). A place's depth in one
// layout is its distance from the entrance as a share of the farthest node's; its depth is the
// median over every layout (and every candidate node, where a layout has several).
import { readFileSync, readdirSync } from 'node:fs';

/** The places of every act (data/guides/act<N>-places.json), together: `zones`, per zone with
 *  rows the area the player comes in from and its rows' places; `files`, each file as it is. */
export function readPlaces() {
  const dir = new URL('../data/guides/', import.meta.url);
  const files = readdirSync(dir).filter((name) => /^act\d+-places\.json$/.test(name)).sort()
    .map((name) => JSON.parse(readFileSync(new URL(name, dir), 'utf8')));
  return { files, zones: Object.assign({}, ...files.map((file) => file.zones)) };
}

const C = Math.SQRT1_2;
const FLAT = 0.54;
const screen = (x, y) => [C * (x - y), -C * (x + y) * FLAT];

/** Does a node match a place: `exit:<area>` (the exit to that area), `farthest` or tags (`a|b`, whole). */
export function matcher(place) {
  if (place.startsWith('exit:')) { const area = place.slice(5); return (node) => node.exit === area; }
  if (place === 'farthest') return (node, layout, i) => layout.depth(i) === 1;
  const tag = new RegExp(`^(${place})$`);
  return (node) => tag.test(node.tag || '');
}

/** Each layout of a zone as seen from the entrance the player comes in by (`from`: the area it
 *  comes from; null: where the character starts): its nodes' places on the map as drawn
 *  (`points`), their distances from the entrance as shares of the farthest, and the distance
 *  between two nodes on the same scale. */
export function layoutsOf(data, from) {
  const out = [];
  for (const t of data.topologies) {
    const unit = t.format === 'dgr' ? Math.max((t.roomUnitSize ?? 9) - 1, 1) : 1;
    const points = t.nodes.map((q) => screen(q.x * unit, q.y * unit));
    let entrance = from === null
      ? t.nodes.findIndex((q) => q.start || q.tag === 'entrance' || (q.keys || []).includes('entrance'))
      : t.nodes.findIndex((q) => q.exit === from && (q.keys || []).includes('default'));
    if (entrance < 0 && from !== null) entrance = t.nodes.findIndex((q) => q.exit === from);
    // Ogham Manor's graphs name no exit to the Ramparts: the tagged entrance.
    if (entrance < 0) entrance = t.nodes.findIndex((q) => q.start || q.tag === 'entrance');
    if (entrance < 0) continue;
    const raw = (i, j) => Math.hypot(points[i][0] - points[j][0], points[i][1] - points[j][1]);
    const span = Math.max(...points.map((_, i) => raw(entrance, i)));
    out.push({ nodes: t.nodes, points, entrance, depth: (i) => raw(entrance, i) / span, between: (i, j) => raw(i, j) / span });
  }
  return out;
}

/** The nodes of a layout that stand for a place (a tagged place may be the entrance itself, the
 *  Cemetery's arena gate; an exit never is). */
const nodesOf = (layout, place) => {
  const isPlace = matcher(place);
  return layout.nodes.map((_, i) => i)
    .filter((i) => (i !== layout.entrance || !place.startsWith('exit:')) && isPlace(layout.nodes[i], layout, i));
};

const at = (values, share) => { const s = [...values].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(s.length * share))] : null; };

/**
 * A place over every layout: how many nodes stand for it (`n`), its median depth, the depths of
 * the middle half of them (`middleHalf`) and the share beyond 0.6 of the farthest (`farSide`).
 * Null when no layout has the place.
 */
export function measure(data, from, place) {
  const depths = layoutsOf(data, from).flatMap((layout) => nodesOf(layout, place).map((i) => layout.depth(i)));
  if (!depths.length) return null;
  return {
    n: depths.length,
    depth: at(depths, 0.5),
    middleHalf: [at(depths, 0.25), at(depths, 0.75)],
    farSide: depths.filter((d) => d > 0.6).length / depths.length,
  };
}

/** The eight words of a heading on the map as drawn, clockwise from the right (screen y is down). */
export const HEADINGS = ['right', 'down-right', 'down', 'down-left', 'left', 'up-left', 'up', 'up-right'];
const turn = (a, b) => Math.abs(((a - b) + 3 * Math.PI) % (2 * Math.PI) - Math.PI);
const Q = Math.PI / 4;

/** The directions from the entrance to every node that stands for a place, over every layout,
 *  and how many layouts have it. */
function anglesOf(data, from, place) {
  const angles = [];
  let layouts = 0;
  for (const layout of layoutsOf(data, from)) {
    const here = nodesOf(layout, place).filter((i) => i !== layout.entrance);
    if (here.length) layouts++;
    const [ex, ey] = layout.points[layout.entrance];
    for (const i of here) angles.push(Math.atan2(layout.points[i][1] - ey, layout.points[i][0] - ex));
  }
  return { angles, layouts };
}

/** The sector a line's words name: one heading, 45° either side of it; two neighbouring headings
 *  ("up-left or up"), from 45° before the first to 45° past the second. Null for other words. */
function sector(words) {
  const ks = words.map((word) => HEADINGS.indexOf(word));
  if (ks.includes(-1)) return null;
  if (ks.length === 1) return { centre: ks[0] * Q, half: Q };
  if (ks.length === 2 && (ks[1] - ks[0] + 8) % 8 === 1) return { centre: ks[0] * Q + Q / 2, half: 1.5 * Q };
  return null;
}

/** In how many layouts of the zone the place is somewhere other than the entrance. */
export const layoutsWith = (data, from, place) => anglesOf(data, from, place).layouts;

/** Does every node that stands for the place, in every layout (at least two), lie in the sector
 *  the words name? The check of a direction line against the graphs. */
export function fits(data, from, place, words) {
  const s = sector(words);
  const { angles, layouts } = anglesOf(data, from, place);
  return Boolean(s) && layouts >= 2 && angles.every((a) => turn(a, s.centre) <= s.half + 1e-9);
}

/**
 * The way to a place from the entrance in words that hold in every layout of the zone: one of
 * `HEADINGS` when every node that stands for the place, in at least two layouts, lies within 45°
 * of it (the closest such word to their mean direction); otherwise two neighbouring headings
 * ("up-left or up", v0.1.155) when they all lie from 45° before the first to 45° past the second;
 * `words` the one or two, `word` them as a line says them; `spread`, the widest of them from
 * their mean, in degrees. Null when neither holds, or fewer than two layouts have the place.
 */
export function heading(data, from, place) {
  const { angles, layouts } = anglesOf(data, from, place);
  if (layouts < 2) return null;
  const mean = Math.atan2(angles.reduce((s, a) => s + Math.sin(a), 0), angles.reduce((s, a) => s + Math.cos(a), 0));
  const spread = Math.round(Math.max(...angles.map((a) => turn(a, mean))) * 180 / Math.PI);
  const candidates = [
    ...HEADINGS.map((word) => [word]),
    ...HEADINGS.map((word, k) => [word, HEADINGS[(k + 1) % 8]]),
  ].map((words) => ({ words, s: sector(words) }))
    .filter(({ s }) => angles.every((a) => turn(a, s.centre) <= s.half + 1e-9));
  if (!candidates.length) return null;
  const narrowest = Math.min(...candidates.map(({ words }) => words.length));
  const { words } = candidates.filter((c) => c.words.length === narrowest)
    .sort((x, y) => turn(mean, x.s.centre) - turn(mean, y.s.centre))[0];
  return { word: words.join(' or '), words, spread, layouts };
}

/**
 * Straight across the zone from the entrance (v0.1.156): in every layout (at least two), every
 * node that stands for the place lies within 25° of the line from the entrance through the
 * zone's middle (the mean of its nodes) and at least 0.45 of the way to the farthest node. It
 * holds however the zone is turned or mirrored: Mobalytics' "opposite the entrance".
 */
export function across(data, from, place) {
  let layouts = 0;
  for (const layout of layoutsOf(data, from)) {
    const here = nodesOf(layout, place).filter((i) => i !== layout.entrance);
    if (!here.length) continue;
    layouts++;
    const n = layout.points.length;
    const cx = layout.points.reduce((s, p) => s + p[0], 0) / n, cy = layout.points.reduce((s, p) => s + p[1], 0) / n;
    const [ex, ey] = layout.points[layout.entrance];
    const line = Math.atan2(cy - ey, cx - ex);
    for (const i of here) {
      const a = Math.atan2(layout.points[i][1] - ey, layout.points[i][0] - ex);
      if (turn(a, line) > 25 * Math.PI / 180 + 1e-9 || layout.depth(i) < 0.45) return false;
    }
  }
  return layouts >= 2;
}

/** The thirds of the whole map ("top", "bottom", "left", "right") a place lies in, in every
 *  layout (at least two), on the map as drawn: where it is whichever way the player came in. */
export function mapThirds(data, from, place) {
  const keep = new Set(['top', 'bottom', 'left', 'right']);
  let layouts = 0;
  for (const layout of layoutsOf(data, from)) {
    const here = nodesOf(layout, place).filter((i) => i !== layout.entrance);
    if (!here.length) continue;
    layouts++;
    const xs = layout.points.map((p) => p[0]), ys = layout.points.map((p) => p[1]);
    const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    for (const i of here) {
      const u = (layout.points[i][0] - x0) / (x1 - x0), v = (layout.points[i][1] - y0) / (y1 - y0);
      if (v > 1 / 3) keep.delete('top');
      if (v < 2 / 3) keep.delete('bottom');
      if (u > 1 / 3) keep.delete('left');
      if (u < 2 / 3) keep.delete('right');
    }
  }
  return layouts >= 2 ? [...keep] : [];
}

/** The heading's octant counts for a place, per node: `right3 up-right1`, for the doc's tables. */
export function directions(data, from, place) {
  const count = {};
  for (const layout of layoutsOf(data, from)) {
    const [ex, ey] = layout.points[layout.entrance];
    for (const i of nodesOf(layout, place).filter((j) => j !== layout.entrance)) {
      const a = Math.atan2(layout.points[i][1] - ey, layout.points[i][0] - ex);
      const word = HEADINGS[((Math.round(a / (Math.PI / 4)) % 8) + 8) % 8];
      count[word] = (count[word] ?? 0) + 1;
    }
  }
  return Object.entries(count).sort((a, b) => b[1] - a[1]).map(([k, v]) => `${k}${v}`).join(' ');
}
