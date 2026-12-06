// A zone's way as SVG markup (data/guides/act1-ways.json): how far in each place of the checklist
// lies from where you come in, and whether it is on the way to the far side or off it, over every
// layout of the zone. The game turns and mirrors zones, so the drawing has no left or right: where
// you come in at the bottom, farther in higher up, the zone's farthest place at the top; the places
// on the way on the line, the others at the end of a short branch. The rows to do now are amber
// and filled, optional or not (the list's tag says which), with the way to them from where you
// are; later rows a grey ring; done rows a dot. Pure: the panel inserts the markup, scripts/guide-way.test.mjs
// checks it.

export interface Stop {
  /** The checklist rows the place stands for (step ids of its zone). */
  steps: string[];
  /** Its name, or one per row where one place serves several (the Cemetery's gate). */
  label: string | Record<string, string>;
  /** An exit (a square) or a place (round); one per row where the place serves several: the mark
   *  is the row's its label names (the Miller round, his exit to town a square). */
  kind?: Kind | Record<string, Kind>;
  /** 0 where you come in, 1 the zone's farthest point: the median over its layouts. */
  depth: number;
  /** On the way to the far side in most layouts; otherwise off it (a branch). */
  way?: boolean;
  /** The area it leads to: back from there, you stand here. */
  door?: string;
  /** Off the way on the other side from the other branches (the sources' "opposite wall"). */
  side?: 'other';
  /** The node of the game's layout graphs it stands for (`scripts/zone-layout.mjs`). */
  node?: string;
}
type Kind = 'exit' | 'place';
/** `diamond`: the `node`s of the two places at the side corners of a diamond, where a zone's
 *  places lie round its middle like a diamond's corners in most layouts (the Grelwood: the Tree of
 *  Souls nearest the entrance, Gerung across from it, Areagne's hut and the Grim Tangle at the
 *  sides). Its bottom and top corners are the places on the way just below and above them. */
export interface Way { from: string | null; entrance: string; stops: Stop[]; diamond?: [string, string] }
/** The rows on show (`current`: listed in this visit), to do now, done, the style of the
 *  name a row names (a boss, a character); the row the player was last seen at in this stay
 *  (`TrackerView.lastSeen`) and whether that was a tick by hand, not the game
 *  (`TrackerView.lastSeenByHand`); whether a row of the zone changed since unseen
 *  (`TrackerView.changedUnseen`); the area the player came from. */
export interface WayState {
  current: (step: string) => boolean; lit: (step: string) => boolean; done: (step: string) => boolean;
  style: (step: string) => 'boss' | 'npc' | null;
  seen?: string | null; byHand?: boolean; unseen?: boolean; cameFrom?: string | null;
}

/** The names' colours of the rows (style.css `.boss`, `.npc`). */
export const BOSS_COLOR = '#f2777e';
export const NPC_COLOR = '#c9a7ff';
const NOW = '#ffd27a';
const TEXT = '#efebff';
const LATER = '#a7a1bf';
const W = 100;
const H = 49;
const SPINE = 42;
const RIGHT = 55;
const LEFT = 29;
const ORIGIN = 43;
/** How high a depth is drawn in a zone: where you come in at 39, its farthest place at 6 (a zone
 *  whose places end halfway into the map would leave the upper half of the drawing empty). The
 *  same for every state of the zone, so no place moves during a stay. */
const heights = (way: Way) => {
  const far = Math.max(0, ...way.stops.map((stop) => stop.depth));
  return (depth: number) => 39 - (far > 0 ? depth / far : depth) * 33;
};
/** Two names on one side at least a line apart: 1.25 em, the pitch of the panel's 12 px lines
 *  (15 px), so a stack of names reads as lines, not as one block. */
const GAP = 4.8;
/** Two marks on the line no closer than this, so neither covers the other. */
const MARKS = 3.6;

type Status = 'now' | 'later' | 'done';
type Side = 'way' | 'right' | 'left';
interface Placed { stop: Stop; status: Status; step: string; label: string; kind: Kind; side: Side; y: number; dotY: number }
type Unplaced = Omit<Placed, 'y' | 'dotY'>;

const esc = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** A stop as drawn now: its rows on show, its status and the row its label names; null when none
 *  of its rows is on show. */
function placeOf(stop: Stop, state: WayState): Unplaced | null {
  const listed = stop.steps.filter((step) => state.current(step));
  if (!listed.length) return null;
  const open = listed.filter((step) => !state.done(step));
  const lit = open.filter((step) => state.lit(step));
  const status: Status = !open.length ? 'done' : lit.length ? 'now' : 'later';
  const step = lit[0] ?? open[0] ?? listed[listed.length - 1];
  const label = typeof stop.label === 'string' ? stop.label : stop.label[step] ?? '';
  const kind: Kind = typeof stop.kind === 'object' ? stop.kind[step] ?? 'place' : stop.kind ?? 'place';
  const side: Side = stop.way ? 'way' : stop.side === 'other' ? 'left' : 'right';
  return { stop, status, step, label, kind, side };
}

/** Lines on one side at least `gap` apart, top to bottom, the lowest no lower than `bottom`: each
 *  one's y, in the order given. */
function spread(ys: number[], bottom: number, gap = GAP): number[] {
  const order = ys.map((y, i) => ({ y, i })).sort((a, b) => a.y - b.y);
  for (let k = 1; k < order.length; k++) order[k].y = Math.max(order[k].y, order[k - 1].y + gap);
  const over = order.length ? order[order.length - 1].y - bottom : 0;
  if (over > 0) for (const item of order) item.y -= over;
  const out = [...ys];
  for (const item of order) out[item.i] = item.y;
  return out;
}

/** Where the player stands: the place of the row they were last seen at in this stay (a log
 *  line, a watched change on the quest tracker or a tick by hand, by time; the tracker's
 *  `lastSeen`), else the door they came back through, else the entrance when they came in by it.
 *  Null when unknown: a row of the zone changed since unseen (an untick, a "likely" kill, a map
 *  tick, a catch-up reading), a waypoint or portal in (also back from town into a zone entered
 *  from town, once a row of it is done), or last seen at a row without a place. */
export function youAt(way: Way, state: WayState): Stop | 'entrance' | null {
  if (state.unseen) return null;
  const seen = state.seen ?? null;
  if (seen !== null) return way.stops.find((stop) => stop.steps.includes(seen)) ?? null;
  const came = state.cameFrom ?? null;
  if (came !== null) {
    const door = way.stops.find((stop) => stop.door === came && came !== way.from);
    if (door) return door;
  }
  if (came !== way.from) return null;
  // Back in a zone entered from town with a row already done: by a portal or a waypoint, which
  // do not land at the entrance.
  const back = came !== null && /_town$/.test(came) && way.stops.some((stop) => stop.steps.some((step) => state.done(step)));
  return back ? null : 'entrance';
}

/** Drawn where at least two places have rows on show in this visit, done or not (so it stays for
 *  the whole stay): one place on a line would only say "at the far end", which the lines say. */
export function wayDrawable(way: Way, state: WayState): boolean {
  return way.stops.filter((stop) => placeOf(stop, state) !== null).length >= 2;
}

/** A zone's diamond (`Way.diamond`): its side corners' places, and its bottom and top corners,
 *  the places on the way just below and above them, on show or not (the shape stays the whole
 *  stay). */
function diamond(way: Way): { sides: Stop[]; bottom: Stop; top: Stop } | null {
  if (!way.diamond) return null;
  const sides = way.diamond.map((node) => way.stops.find((stop) => stop.node === node)).filter((stop): stop is Stop => Boolean(stop));
  if (sides.length !== 2) return null;
  const [low, high] = [Math.min(...sides.map((s) => s.depth)), Math.max(...sides.map((s) => s.depth))];
  const line = way.stops.filter((stop) => stop.way && !sides.includes(stop));
  const below = line.filter((stop) => stop.depth < low).sort((a, b) => b.depth - a.depth)[0];
  const above = line.filter((stop) => stop.depth > high).sort((a, b) => a.depth - b.depth)[0];
  return below && above ? { sides, bottom: below, top: above } : null;
}

export function waySvg(way: Way, state: WayState): string {
  const shown = way.stops.map((stop) => placeOf(stop, state)).filter((p): p is Unplaced => p !== null);
  // A diamond's side corners are off the line, the first left, the second right.
  const corners = diamond(way);
  const placed = shown.map((p): Unplaced => {
    const k = corners ? corners.sides.indexOf(p.stop) : -1;
    return k < 0 ? p : { ...p, side: k === 0 ? 'left' : 'right' };
  });
  const yOf = heights(way);
  const at = youAt(way, state);
  // A done place keeps its name only where you stand.
  const named = (p: Unplaced) => p.status !== 'done' || p.stop === at;
  // Left of the line: the names of the places on the way and the branches to the other side;
  // right: the branches. A branch's end moves with its name; a place on the line stays.
  const leftSide = placed.filter((p) => (p.side === 'way' && named(p)) || p.side === 'left');
  const rightSide = placed.filter((p) => p.side === 'right');
  const all: Placed[] = [];
  // The places on the line, done or not (so none moves when another is done): where two lie at
  // almost one depth, the nearer one's mark moves towards the entrance.
  const onLine = placed.filter((p) => p.side === 'way');
  const lineYs = spread(onLine.map((p) => yOf(p.stop.depth)), yOf(0), MARKS);
  const markY = (p: Unplaced) => lineYs[onLine.indexOf(p)];
  // A diamond's side corners halfway between its bottom and top corners on the line.
  // A corner whose place is on show is where its mark is; one not on show where its depth is.
  const lineY = (stop: Stop) => { const p = onLine.find((q) => q.stop === stop); return p ? markY(p) : yOf(stop.depth); };
  const bottomY = corners ? lineY(corners.bottom) : 0;
  const topY = corners ? lineY(corners.top) : 0;
  const mid = (bottomY + topY) / 2;
  const atSide = (p: Unplaced) => corners !== null && corners.sides.includes(p.stop);
  const want = (p: Unplaced) => (atSide(p) ? mid : yOf(p.stop.depth));
  const leftYs = spread(leftSide.map((p) => (p.side === 'way' ? markY(p) + 1.3 : want(p))), 41.5);
  leftSide.forEach((p, i) => all.push(p.side === 'way' ? { ...p, y: leftYs[i], dotY: markY(p) } : { ...p, y: leftYs[i] + 1.3, dotY: leftYs[i] }));
  const rightYs = spread(rightSide.map(want), 40);
  rightSide.forEach((p, i) => all.push({ ...p, y: rightYs[i] + 1.3, dotY: rightYs[i] }));
  for (const p of placed) if (p.side === 'way' && !named(p)) all.push({ ...p, y: 0, dotY: markY(p) });
  const end = (p: Placed) => (p.side === 'way' ? SPINE : p.side === 'left' ? LEFT : RIGHT);
  const knee = (p: Placed) => (p.side === 'left' ? LEFT + 4 : RIGHT - 4);
  const attach = (p: Placed) => (p.side === 'way' ? p.dotY : atSide(p) ? mid : yOf(p.stop.depth));
  const branch = (p: Placed) => `M${SPINE} ${attach(p)} L${knee(p)} ${p.dotY} H${end(p)}`;
  // A side corner is reached from the line by the nearer of the diamond's corners on it.
  const cornerFor = (y: number) => (y < mid ? topY : bottomY);
  const top = Math.min(ORIGIN, ...all.map(attach));
  const youStop = at && at !== 'entrance' ? all.find((p) => p.stop === at) ?? null : null;
  const you = at === 'entrance' ? 'entrance' : youStop;

  const parts: string[] = [];
  parts.push(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" class="guide-way"${you ? ` data-you="${you === 'entrance' ? 'entrance' : esc(you.stop.door ?? you.stop.steps[0])}"` : ''}>`);
  // The line from where you come in to the farthest place, and the branches off it.
  // The lines stop short of the places (a mask), so a hollow mark stays hollow over any ground.
  const holes = all.map((p) => `<circle cx="${end(p)}" cy="${p.dotY}" r="${p.status === 'done' ? 0 : 1.9}" fill="#000"/>`).join('');
  parts.push(`<defs><mask id="g-way-holes" maskUnits="userSpaceOnUse" x="0" y="0" width="${W}" height="${H}"><rect width="${W}" height="${H}" fill="#fff"/>${holes}</mask></defs>`);
  // A diamond's four edges, also round a side corner whose place is not on show (so the
  // shape stays the whole stay); its side corners where their places' marks are.
  const sideY = (side: 'left' | 'right') => all.find((p) => atSide(p) && p.side === side)?.dotY ?? mid;
  const edges = corners ? [`M${SPINE} ${bottomY} L${LEFT} ${sideY('left')} L${SPINE} ${topY} L${RIGHT} ${sideY('right')} Z`] : [];
  const base = [`M${SPINE} ${ORIGIN} V${top}`, ...edges, ...all.filter((p) => p.side !== 'way' && !atSide(p)).map(branch)];
  parts.push(`<path d="${base.join(' ')}" stroke="${TEXT}" stroke-opacity="0.3" stroke-width="0.5" stroke-linejoin="round" stroke-linecap="round" fill="none" mask="url(#g-way-holes)"/>`);
  // The way to the rows to do now, from where you are (unknown: none).
  if (you) {
    const legs: string[] = [];
    for (const p of all.filter((q) => q.status === 'now' && q !== you)) {
      // From one side corner to the other: across the middle.
      if (you !== 'entrance' && atSide(you) && atSide(p)) { legs.push(`M${end(you)} ${you.dotY} L${end(p)} ${p.dotY}`); continue; }
      // Onto the line: from the entrance, a place on it, the end of a branch, or a side corner
      // by the diamond's corner nearer the place to go.
      const toY = attach(p);
      const fromY = you === 'entrance' ? ORIGIN : atSide(you) ? cornerFor(toY) : attach(you);
      const start = you === 'entrance' || you.side === 'way' ? `M${SPINE} ${fromY}`
        : atSide(you) ? `M${end(you)} ${you.dotY} L${SPINE} ${fromY}`
          : `M${end(you)} ${you.dotY} H${knee(you)} L${SPINE} ${fromY}`;
      const tail = p.side === 'way' ? `V${toY}` : atSide(p) ? `V${cornerFor(fromY)} L${end(p)} ${p.dotY}` : `V${toY} L${knee(p)} ${p.dotY} H${end(p)}`;
      legs.push(`${start} ${tail}`);
    }
    if (legs.length) parts.push(`<path d="${legs.join(' ')}" stroke="${NOW}" stroke-width="0.75" stroke-linejoin="round" stroke-linecap="round" fill="none" mask="url(#g-way-holes)"/>`);
  }
  // The places: an exit square, others round; amber and filled to do now, a grey ring later, a
  // dot done. A ring never means "optional": in the list it is a row only a click ticks.
  for (const p of all) {
    const x = end(p);
    const y = p.dotY;
    if (p.status === 'done') { parts.push(`<circle cx="${x}" cy="${y}" r="0.7" fill="${LATER}" fill-opacity="0.7"/>`); continue; }
    const paint = p.status === 'later' ? `fill="none" stroke="${LATER}" stroke-width="0.5"` : `fill="${NOW}"`;
    parts.push(p.kind === 'exit'
      ? `<rect x="${x - 1.4}" y="${y - 1.4}" width="2.8" height="2.8" rx="0.5" ${paint}/>`
      : `<circle cx="${x}" cy="${y}" r="1.45" ${paint}/>`);
  }
  // Where you are: a white triangle at the entrance or just short of the place; on the place
  // itself where another place's mark lies just short of it (it would cover that mark). Hollow
  // where the place is known by a tick by hand, not seen by the game.
  if (you) {
    const short = you === 'entrance' || you.side !== 'way' ? 0 : you.dotY + 4.2;
    // The triangle reaches 2.2 up and 1.3 down from its y; a mark 1.45 around its own (a dot 0.7).
    const covers = (p: Placed) => p !== you && p.side === 'way'
      && Math.abs(p.dotY - (short - 0.45)) < 1.75 + (p.status === 'done' ? 0.7 : 1.45) + 0.3;
    const [x, y] = you === 'entrance' ? [SPINE, ORIGIN + 0.4]
      : you.side !== 'way' ? [you.side === 'left' ? LEFT + 3.6 : RIGHT - 3.6, you.dotY]
        : [SPINE, all.some(covers) ? you.dotY + 0.45 : short];
    const paint = state.byHand ? `fill="#14121c" stroke="${TEXT}" stroke-width="0.55"` : `fill="${TEXT}" stroke="#14121c" stroke-width="0.35"`;
    parts.push(`<path d="M${x} ${y - 2.2} L${x - 1.9} ${y + 1.3} L${x + 1.9} ${y + 1.3} Z" ${paint} stroke-linejoin="round"/>`);
  }
  // Names: in the rows' colour for a boss or a character; later rows and where you stand quieter.
  for (const p of all) {
    if (!named(p) || !p.label) continue;
    const style = p.status === 'done' ? null : state.style(p.step);
    const colour = style === 'boss' ? BOSS_COLOR : style === 'npc' ? NPC_COLOR : p.status === 'now' ? TEXT : LATER;
    const right = p.side === 'right';
    const x = right ? RIGHT + 2.6 : end(p) - 3;
    const quiet = p.status === 'later' && style ? ' fill-opacity="0.75"' : '';
    parts.push(`<text x="${x}" y="${p.y}" text-anchor="${right ? 'start' : 'end'}" fill="${colour}"${quiet} class="g-label${p.status === 'now' ? ' g-now' : ''}">${esc(p.label)}</text>`);
  }
  parts.push(`<text x="${SPINE}" y="${H - 1}" text-anchor="middle" fill="${LATER}" class="g-label">${esc(way.entrance)}</text>`);
  parts.push('</svg>');
  return parts.join('');
}
