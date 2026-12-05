// Where a zone's places lie on the game's layout graphs (data/layouts/ggg), over every layout the zone
// can have: the one home of this geometry, for scripts/zone-layout-stats.mjs and
// scripts/guide-way.test.mjs (data/guides/act<N>-ways.json, read here: `readWays`).
//
// Distances are straight lines on the map as drawn (the 45° turn, up-down at 0.54), so they come out
// the same however the game turns or mirrors a zone. A place's depth in one layout is its distance
// from the entrance as a share of the farthest node's; its depth is the median over every layout
// (and every candidate node, where a layout has several). It is on the way to the zone's far place
// in a layout when going to it first makes the straight run at most 15% longer.
import { readFileSync, readdirSync } from 'node:fs';

/**
 * The ways of every act (data/guides/act<N>-ways.json), together: `zones`, the drawn zones;
 * `without`, the zones with no drawing and why; `measure`, per zone of an act the area the player
 * comes in from (campaign order; null where the character starts) and the place the way runs to
 * (the far exit, or the boss of a dead end; `farthest`: the zone's farthest point, where the
 * sources put the boss at the far side and the graphs do not tag it; null where no source says
 * what lies at the far end); `files`, each file as it is.
 */
export function readWays() {
  const dir = new URL('../data/guides/', import.meta.url);
  const files = readdirSync(dir).filter((name) => /^act\d+-ways\.json$/.test(name)).sort()
    .map((name) => JSON.parse(readFileSync(new URL(name, dir), 'utf8')));
  const all = (field) => Object.assign({}, ...files.map((file) => file[field]));
  return { files, zones: all('zones'), without: all('without'), measure: all('measure') };
}

const C = Math.SQRT1_2;
const FLAT = 0.54;
const screen = (x, y) => [C * (x - y), -C * (x + y) * FLAT];
/** A place on the way: entrance → place → far place at most this much longer than entrance → far. */
export const DETOUR = 1.15;
/** On the way in at least this share of the layouts: drawn on the line (`way` in the data). */
export const ON_THE_WAY = 0.6;

/** Does a node match a place: `exit:<area>` (the exit to that area) or tags (`a|b`, whole). */
export function matcher(place) {
  if (place.startsWith('exit:')) { const area = place.slice(5); return (node) => node.exit === area; }
  if (place === 'farthest') return (node, layout, i) => layout.depth(i) === 1;
  const tag = new RegExp(`^(${place})$`);
  return (node) => tag.test(node.tag || '');
}

/** Each layout of a zone as seen from the entrance the player comes in by (`from`: the area it
 *  comes from; null: where the character starts): the nodes' distances from it, as shares of the
 *  farthest, and the distance between two nodes on the same scale. */
export function layoutsOf(data, from) {
  const out = [];
  for (const t of data.topologies) {
    const unit = t.format === 'dgr' ? Math.max((t.roomUnitSize ?? 9) - 1, 1) : 1;
    const pts = t.nodes.map((q) => screen(q.x * unit, q.y * unit));
    let entrance = from === null
      ? t.nodes.findIndex((q) => q.start || q.tag === 'entrance' || (q.keys || []).includes('entrance'))
      : t.nodes.findIndex((q) => q.exit === from && (q.keys || []).includes('default'));
    if (entrance < 0 && from !== null) entrance = t.nodes.findIndex((q) => q.exit === from);
    // Ogham Manor's graphs name no exit to the Ramparts: the tagged entrance.
    if (entrance < 0) entrance = t.nodes.findIndex((q) => q.start || q.tag === 'entrance');
    if (entrance < 0) continue;
    const raw = (i, j) => Math.hypot(pts[i][0] - pts[j][0], pts[i][1] - pts[j][1]);
    const span = Math.max(...pts.map((_, i) => raw(entrance, i)));
    out.push({ nodes: t.nodes, entrance, depth: (i) => raw(entrance, i) / span, between: (i, j) => raw(i, j) / span });
  }
  return out;
}

const at = (values, share) => { const s = [...values].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(s.length * share))] : null; };

/**
 * A place over every layout: how many nodes stand for it (`n`), its median depth, the depths of
 * the middle half of them (`middleHalf`), the share beyond 0.6 of the farthest (`farSide`) and, given the zone's far place, the share on the way to it
 * (`onWay`). Null when no layout has the place.
 */
export function measure(data, from, place, far) {
  const isPlace = matcher(place);
  const isFar = far ? matcher(far) : null;
  const depths = [];
  let onWay = 0;
  for (const layout of layoutsOf(data, from)) {
    // A tagged place may be the entrance itself (the Cemetery's arena gate): depth 0.
    const here = layout.nodes.map((_, i) => i).filter((i) => (i !== layout.entrance || !place.startsWith('exit:')) && isPlace(layout.nodes[i], layout, i));
    const ends = isFar ? layout.nodes.map((_, i) => i).filter((i) => i !== layout.entrance && isFar(layout.nodes[i], layout, i)) : [];
    for (const i of here) {
      depths.push(layout.depth(i));
      if (ends.some((j) => layout.depth(i) + layout.between(i, j) <= DETOUR * layout.depth(j))) onWay++;
    }
  }
  if (!depths.length) return null;
  return {
    n: depths.length,
    depth: at(depths, 0.5),
    middleHalf: [at(depths, 0.25), at(depths, 0.75)],
    farSide: depths.filter((d) => d > 0.6).length / depths.length,
    onWay: isFar ? onWay / depths.length : null,
  };
}

/** The octant a place lies in from the entrance on the map as drawn, per node: for the doc's
 *  evidence that compass directions do not hold. */
export function directions(data, from, place) {
  const isPlace = matcher(place);
  const count = {};
  for (const t of data.topologies) {
    const layout = layoutsOf({ topologies: [t] }, from)[0];
    if (!layout) continue;
    const unit = t.format === 'dgr' ? Math.max((t.roomUnitSize ?? 9) - 1, 1) : 1;
    const pts = t.nodes.map((q) => screen(q.x * unit, q.y * unit));
    t.nodes.forEach((q, i) => {
      if (i === layout.entrance || !isPlace(q, layout, i)) return;
      const [dx, dy] = [pts[i][0] - pts[layout.entrance][0], pts[i][1] - pts[layout.entrance][1]];
      const octant = ['E', 'SE', 'S', 'SW', 'W', 'NW', 'N', 'NE'][((Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) % 8) + 8) % 8];
      count[octant] = (count[octant] ?? 0) + 1;
    });
  }
  return Object.entries(count).sort((a, b) => b[1] - a[1]).map(([k, v]) => `${k}${v}`).join(' ');
}
