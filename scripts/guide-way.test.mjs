// The way through a zone (src/guide-way.ts, data/guides/act<N>-ways.json): every zone with rows has
// a way or a reason it has none; every depth and every "on the way" is what the game's layout graphs say
// (scripts/zone-layout.mjs, the same code scripts/zone-layout-stats.mjs prints); every place names
// rows of its zone; the rows to do now are amber; the player stands where they were last seen;
// the labels are readable and apart, and no mark is covered, in every zone and state.
import { readFile, readdir } from 'node:fs/promises';
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import ts from 'typescript';
import { ON_THE_WAY, matcher, measure, layoutsOf, readWays } from './zone-layout.mjs';
import { sheetViews } from './way-sheet.mjs';

const load = async (path) => {
  const source = await readFile(new URL(path, import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);
};
const { waySvg, wayDrawable, youAt, BOSS_COLOR, NPC_COLOR } = await load('../src/guide-way.ts');
const { files, zones: ways, measure: measured } = readWays();
const css = await readFile(new URL('../src/style.css', import.meta.url), 'utf8');
const routes = {};
const routeFiles = {};
for (const name of await readdir(new URL('../data/routes/', import.meta.url))) {
  const route = JSON.parse(await readFile(new URL(`../data/routes/${name}`, import.meta.url), 'utf8'));
  routes[route.zone.id] = route.steps;
  routeFiles[route.zone.id] = route;
}
const graph = async (zone) => JSON.parse(await readFile(new URL(`../data/layouts/ggg/${zone}.json`, import.meta.url), 'utf8'));

test('every zone with rows has a way or a reason it has none, not both, in its act\'s file', () => {
  for (const file of files) {
    const own = new RegExp(`^G${file.act}_(?!town$)`);
    for (const zone of Object.keys(routes).filter((id) => own.test(id))) assert.ok(file.measure[zone], `${zone}: has rows, not in act ${file.act}'s measure`);
    for (const zone of Object.keys(file.measure)) {
      assert.match(zone, own, `${zone}: not an Act ${file.act} zone`);
      assert.ok(Boolean(file.zones[zone]) !== Boolean(file.without[zone]), `${zone}: a way or a reason, not both`);
      if (file.without[zone]) assert.ok(file.without[zone].length > 20, `${zone}: the reason`);
    }
    for (const zone of [...Object.keys(file.zones), ...Object.keys(file.without)]) assert.ok(file.measure[zone], `${zone}: not in act ${file.act}'s measure`);
  }
});

test('every depth and every "on the way" is what the layout graphs say; by hand only with a source', async () => {
  for (const [zone, way] of Object.entries(ways)) {
    const { from, far } = measured[zone];
    assert.equal(way.from, from, `${zone}: comes in from the area the measurement does`);
    const data = await graph(zone);
    for (const stop of way.stops) {
      const name = `${zone} ${stop.steps[0]}`;
      assert.ok(stop.depth >= 0 && stop.depth <= 1, `${name}: depth ${stop.depth}`);
      if (!stop.node) {
        assert.ok(stop.src?.length, `${name}: a place by hand names its source`);
        assert.ok([0, 0.9].includes(stop.depth), `${name}: a depth by hand is a rough position, 0 (the entrance) or 0.9 (the far side), not ${stop.depth}`);
        continue;
      }
      const m = measure(data, from, stop.node, far);
      assert.ok(m, `${name}: no node of the graphs is "${stop.node}"`);
      assert.ok(Math.abs(m.depth - stop.depth) < 0.005, `${name}: depth ${stop.depth}, the graphs say ${m.depth.toFixed(2)}`);
      // On the way: in at least 60% of the nodes. With no far place named, only the entrance's own place.
      const onWay = far ? m.onWay >= ON_THE_WAY : m.depth === 0;
      assert.equal(Boolean(stop.way), onWay, `${name}: way ${Boolean(stop.way)}, the graphs say ${far ? `${Math.round(100 * m.onWay)}% on the way to ${far}` : 'no far place'}`);
    }
  }
});

test('the Cemetery: the player comes in at the arena gate, and the arena lies straight behind it, outward, at the edge', async () => {
  const data = await graph('G1_7');
  const layouts = layoutsOf(data, measured.G1_7.from);
  assert.equal(layouts.length, data.topologies.length, 'every layout has the entrance');
  for (const [k, { nodes, entrance }] of layouts.entries()) {
    const gate = nodes[entrance];
    assert.equal(gate.tag, 'arena_gate', `layout ${k}: comes in at the gate`);
    const arenas = nodes.filter((node) => node.tag === 'arena');
    assert.equal(arenas.length, 1, `layout ${k}: one arena`);
    const [arena] = arenas;
    assert.ok(arena.x === gate.x || arena.y === gate.y, `layout ${k}: the arena on the gate's row or column`);
    const cx = nodes.reduce((sum, node) => sum + node.x, 0) / nodes.length;
    const cy = nodes.reduce((sum, node) => sum + node.y, 0) / nodes.length;
    assert.ok(Math.hypot(arena.x - cx, arena.y - cy) > Math.hypot(gate.x - cx, gate.y - cy), `layout ${k}: the arena on the outward side`);
    const xs = nodes.map((node) => node.x), ys = nodes.map((node) => node.y);
    assert.ok([Math.min(...xs), Math.max(...xs)].includes(arena.x) || [Math.min(...ys), Math.max(...ys)].includes(arena.y), `layout ${k}: the arena at the map's edge`);
  }
  assert.equal(ways.G1_7.stops.find((stop) => stop.steps.includes('kill-lachlann')).depth, 0, 'drawn at the gate');
});

/** A way's diamond as the drawing finds it (src/guide-way.ts `diamond`): its side places, and its
 *  bottom and top corners, the places on the way just below and above them. */
const diamondOf = (way) => {
  const sides = way.diamond.map((node) => way.stops.find((stop) => stop.node === node));
  const line = way.stops.filter((stop) => stop.way && !sides.includes(stop));
  const low = Math.min(...sides.map((stop) => stop.depth)), high = Math.max(...sides.map((stop) => stop.depth));
  const bottom = line.filter((stop) => stop.depth < low).sort((a, b) => b.depth - a.depth)[0];
  const top = line.filter((stop) => stop.depth > high).sort((a, b) => a.depth - b.depth)[0];
  return { sides, bottom, top };
};

test('a diamond\'s places lie round the zone\'s middle like its corners in most layouts: the bottom nearest the entrance, the top across from it', async () => {
  const drawn = Object.entries(ways).filter(([, way]) => way.diamond);
  assert.deepEqual(drawn.map(([zone]) => zone), ['G1_4'], 'the Grelwood (owner, 2026-12-06: "arent the points of interest in kind of diamond layout?")');
  for (const [zone, way] of drawn) {
    const { sides, bottom, top } = diamondOf(way);
    assert.ok(sides.every(Boolean) && bottom && top, `${zone}: four corners`);
    const data = await graph(zone);
    const layouts = layoutsOf(data, way.from);
    let nearest = 0, across = 0;
    for (const [k, layout] of layouts.entries()) {
      const at = (stop) => layout.nodes.findIndex((node, i) => matcher(stop.node)(node, layout, i));
      const [b, t, s1, s2] = [bottom, top, ...sides].map(at);
      assert.ok([b, t, s1, s2].every((i) => i >= 0), `${zone} layout ${k}: every corner's place`);
      const four = [b, t, s1, s2];
      const cx = four.reduce((sum, i) => sum + layout.nodes[i].x, 0) / 4, cy = four.reduce((sum, i) => sum + layout.nodes[i].y, 0) / 4;
      const ring = [...four].sort((i, j) => Math.atan2(layout.nodes[i].y - cy, layout.nodes[i].x - cx) - Math.atan2(layout.nodes[j].y - cy, layout.nodes[j].x - cx));
      if (Math.abs(ring.indexOf(b) - ring.indexOf(t)) === 2) across++;
      if (four.every((i) => layout.depth(b) <= layout.depth(i))) nearest++;
    }
    assert.ok(nearest / layouts.length >= ON_THE_WAY, `${zone}: the bottom corner nearest the entrance in ${nearest} of ${layouts.length} layouts`);
    assert.ok(across / layouts.length >= ON_THE_WAY, `${zone}: the top corner across from it in ${across} of ${layouts.length} layouts`);
  }
});

test('the Grelwood: Una at the diamond\'s bottom, Gerung at its top, Areagne and the Grim Tangle at its sides, with the way round it', () => {
  const paths = (svg) => [...svg.matchAll(/<path d="([^"]*)"/g)].map(([, d]) => d);
  const entered = waySvg(ways.G1_4, state('G1_4', { now: ['grelwood-talk-una'] }));
  const edges = paths(entered)[0].match(/M42 ([\d.]+) L29 ([\d.]+) L42 ([\d.]+) L55 ([\d.]+) Z/);
  assert.ok(edges, 'the diamond\'s four edges');
  const [bottom, left, top, right] = edges.slice(1).map(Number);
  const mark = (svg, x) => [...svg.matchAll(new RegExp(`<(?:circle cx="${x}" cy="([\\d.]+)"|rect x="${x - 1.4}" y="([\\d.]+)")`, 'g'))].map(([, cy, y]) => (cy ? Number(cy) : Number(y) + 1.4));
  assert.ok(mark(entered, 42).some((y) => Math.abs(y - bottom) < 0.01), 'Una\'s mark at the bottom corner');
  assert.ok(mark(entered, 42).some((y) => Math.abs(y - top) < 0.01), 'Gerung\'s mark at the top corner');
  assert.ok(Math.abs(left - (bottom + top) / 2) < 0.01 && mark(entered, 29).includes(left), 'Areagne at the left corner, halfway');
  assert.ok(Math.abs(right - (bottom + top) / 2) < 1.5 && mark(entered, 55).includes(right), 'the Grim Tangle at the right corner, beside the seals');
  assert.match(entered, /<text x="26" y="[\d.]+" text-anchor="end"[^>]*>Areagne</, 'Areagne named beside her corner');
  // The way: from the waypoint up the lower edge to Areagne; from her across to the Grim Tangle;
  // from Gerung down the upper edge to it.
  const areagne = paths(waySvg(ways.G1_4, state('G1_4', { now: ['kill-areagne'], done: ['grelwood-talk-una', 'grelwood-waypoint'], seen: 'grelwood-waypoint' })))[1];
  assert.equal(areagne, `M42 ${bottom} V${bottom} L29 ${left}`);
  const across = paths(waySvg(ways.G1_4, state('G1_4', { now: ['grelwood-grim-tangle-wp'], done: ['grelwood-talk-una', 'grelwood-waypoint', 'kill-areagne'], seen: 'kill-areagne' })))[1];
  assert.match(across, new RegExp(`^M29 ${left} L55 [\\d.]+$`));
  const down = paths(waySvg(ways.G1_4, state('G1_4', { now: ['grelwood-grim-tangle-wp'], done: ['grelwood-talk-una', 'grelwood-waypoint', 'kill-areagne', 'kill-gerung'], seen: 'kill-gerung' })))[1];
  assert.match(down, new RegExp(`^M42 ${top} V${top} L55 [\\d.]+$`));
  // The same diamond with the optional rows hidden: its corners stay where Una and Gerung are.
  const required = ways.G1_4.stops.flatMap((stop) => stop.steps).filter((id) => !routes.G1_4.find((step) => step.id === id)?.optional);
  const plain = paths(waySvg(ways.G1_4, state('G1_4', { current: required, now: ['grelwood-talk-una'] })))[0].match(/M42 ([\d.]+) L29 [\d.]+ L42 ([\d.]+) L55/);
  assert.deepEqual(plain.slice(1).map(Number), [bottom, top]);
  for (const zone of Object.keys(ways).filter((id) => !ways[id].diamond)) {
    assert.ok(!/ Z"/.test(paths(waySvg(ways[zone], state(zone)))[0] + '"'), `${zone}: no diamond`);
  }
});

test('every place names rows of its zone, each row at most one place; every row the route sends to a tag or exit has its place', () => {
  for (const [zone, way] of Object.entries(ways)) {
    const ids = new Set(routes[zone].map((step) => step.id));
    const placed = way.stops.flatMap((stop) => stop.steps);
    for (const step of placed) assert.ok(ids.has(step), `${zone}: "${step}" is not in its route file`);
    assert.equal(new Set(placed).size, placed.length, `${zone}: a row on two places`);
    for (const stop of way.stops) {
      for (const field of ['label', 'kind']) {
        if (typeof stop[field] === 'object') for (const step of Object.keys(stop[field])) assert.ok(stop.steps.includes(step), `${zone}: ${field} for "${step}", not a row of its place`);
      }
      if (typeof stop.label === 'object') for (const step of stop.steps) assert.ok(stop.label[step], `${zone}: "${step}" has no label`);
    }
    for (const step of routes[zone]) {
      const target = step.navigationTarget;
      if (target?.tag || (target?.exit && target.exit !== way.from)) assert.ok(placed.includes(step.id), `${zone}: "${step.id}" goes to ${target.tag ?? target.exit}, not drawn`);
    }
  }
});

const state = (zone, { now = [], done = [], seen = null, byHand = false, unseen = false, current, cameFrom } = {}) => {
  const steps = ways[zone].stops.flatMap((stop) => stop.steps);
  const listed = new Set(current ?? steps);
  return {
    current: (id) => listed.has(id), lit: (id) => now.includes(id), done: (id) => done.includes(id),
    style: (id) => (/^kill-/.test(id) ? 'boss' : /^(talk|lever)-/.test(id) ? 'npc' : null), seen, byHand, unseen, cameFrom: cameFrom === undefined ? ways[zone].from : cameFrom,
  };
};

test('the rows to do now are amber and filled, optional or not, with the way to them; later rows grey', () => {
  const svg = waySvg(ways.G1_2, state('G1_2', { now: ['abandoned-stash', 'kill-beira'], current: ['abandoned-stash', 'kill-beira', 'enter-grelwood'] }));
  assert.equal((svg.match(/<circle[^>]*r="1.45" fill="#ffd27a"/g) ?? []).length, 2, 'the campsite and Beira amber');
  const burrow = waySvg(ways.G1_2, state('G1_2', { now: ['kill-beira', 'enter-mud-burrow'], done: ['abandoned-stash'] }));
  assert.match(burrow, /<rect[^>]*fill="#ffd27a"/, 'an optional row to do now (the Mud Burrow, a square): filled like any other');
  assert.ok(!/fill="none" stroke="#ffd27a"/.test(burrow), 'no amber ring: a ring is the list\'s mark for a row only a click ticks');
  // The Excavation's arena: Benedictus (required) and the Hooded One (optional) at one place.
  const arena = (now) => waySvg(ways.G4_10, state('G4_10', { now }));
  assert.match(arena(['kill-benedictus', 'excavation-hooded-one']), /<circle cx="42"[^>]*fill="#ffd27a"/, 'a required row to do there: filled');
  assert.match(arena(['excavation-hooded-one']), /<circle cx="42"[^>]*fill="#ffd27a"/, 'only the optional one left: still filled');
  assert.match(svg, /<path[^>]*stroke="#ffd27a"/, 'the way to them');
  assert.ok(!svg.includes('Mud Burrow'), 'an optional row not on show leaves its place out');
  assert.match(svg, new RegExp(`fill="${BOSS_COLOR}"[^>]*>Beira<`), 'a boss in the rows\' colour');
  assert.match(svg, /<rect[^>]*fill="none" stroke="#a7a1bf"[^>]*\/>/, 'the Grelwood later: a grey square');
});

test('Una stands at the Tree of Souls: just in the Grelwood, her place is amber and named', () => {
  const svg = waySvg(ways.G1_4, state('G1_4', { now: ['grelwood-talk-una'] }));
  assert.match(svg, new RegExp(`<circle cx="42" cy="[\\d.]+" r="1.45" fill="#ffd27a"/>`), 'an amber place on the way');
  assert.match(svg, /class="g-label g-now">Una</, 'named Una');
  assert.match(svg, /<path[^>]*stroke="#ffd27a"/, 'the way to her from the entrance');
  const after = waySvg(ways.G1_4, state('G1_4', { now: ['grelwood-waypoint'], done: ['grelwood-talk-una'], seen: 'grelwood-talk-una' }));
  assert.match(after, />Waypoint</, 'talked to: the same place is the waypoint');
});

test('the mark follows its row: the Miller round and red while his row is open, the exit to town a square after', () => {
  const miller = waySvg(ways.G1_1, state('G1_1', { now: ['kill-bloated-miller'], done: ['talk-wounded-man'], seen: 'talk-wounded-man' }));
  assert.match(miller, new RegExp(`fill="${BOSS_COLOR}"[^>]*>Bloated Miller<`));
  assert.equal((miller.match(/<circle[^>]*fill="#ffd27a"/g) ?? []).length, 1, 'the Miller round and amber');
  assert.ok(!/<rect[^>]*fill="#ffd27a"/.test(miller), 'no square while his row is open');
  const town = waySvg(ways.G1_1, state('G1_1', { now: ['enter-clearfell-encampment'], done: ['talk-wounded-man', 'kill-bloated-miller'], seen: 'kill-bloated-miller' }));
  assert.match(town, />Encampment</);
  assert.match(town, /<rect[^>]*fill="#ffd27a"/, 'the exit to town a square');
  assert.ok(!town.includes('Bloated Miller'));
  const draven = waySvg(ways.G1_8, state('G1_8', { now: ['mausoleum-back'], done: ['kill-draven', 'forgotten-riches'], seen: 'kill-draven' }));
  assert.match(draven, />Cemetery</, 'the Mausoleum: Draven\'s room has the way back');
});

test('the player stands at the entrance, at the door they came back through, or where the game last saw them', () => {
  assert.equal(youAt(ways.G1_7, state('G1_7')), 'entrance');
  assert.equal(youAt(ways.G1_7, state('G1_7', { cameFrom: 'G1_8' })).door, 'G1_8', 'back from the Mausoleum');
  assert.equal(youAt(ways.G1_7, state('G1_7', { cameFrom: 'G1_9', seen: 'kill-lachlann' })).steps[0], 'talk-lachlann', 'Lachlann killed: at his gate, not the Tomb\'s door');
  // The tracker names the row last seen by time (src-tauri tracker.rs, last_seen): the ritual
  // after the Crowbell stands at the ritual, though the Crowbell comes later in the route.
  assert.equal(youAt(ways.G1_11, state('G1_11', { done: ['small-ritual', 'kill-crowbell'], seen: 'small-ritual' })).steps[0], 'small-ritual');
  assert.equal(youAt(ways.G1_11, state('G1_11')), 'entrance', 'nothing changed since the entry: at the entrance');
  assert.equal(youAt(ways.G1_11, state('G1_11', { done: ['kill-crowbell'], unseen: true })), null, 'a row changed unseen (an untick, a likely kill, a catch-up): not at the entrance any more');
  assert.equal(youAt(ways.G1_7, state('G1_7', { cameFrom: 'G1_8', unseen: true })), null, 'nor at the door');
  assert.equal(youAt(ways.G1_11, state('G1_11', { seen: 'kill-crowbell', unseen: true })), null, 'nor where last seen');
  assert.ok(!/data-you|<path[^>]*stroke="#ffd27a"/.test(waySvg(ways.G1_11, state('G1_11', { now: ['small-ritual'], done: ['kill-crowbell'], unseen: true }))), 'unknown: no triangle, no amber way');
  assert.equal(youAt(ways.G1_11, state('G1_11', { seen: 'talk-delwyn' })), null, 'seen at a row without a place: unknown');
  assert.ok(!/data-you/.test(waySvg(ways.G1_11, state('G1_11', { now: ['kill-crowbell'], seen: 'talk-delwyn' }))), 'unknown: no triangle');
  assert.equal(youAt(ways.G1_4, state('G1_4', { cameFrom: 'G1_6' })), null, 'back from an area with a waypoint: unknown');
  assert.equal(youAt(ways.G1_2, state('G1_2')), 'entrance', 'Clearfell, first in from town: at the entrance');
  assert.equal(youAt(ways.G1_2, state('G1_2', { done: ['kill-beira'] })), null, 'back from town with a row done: a portal or waypoint, unknown');
  assert.equal(youAt(ways.G1_11, state('G1_11', { cameFrom: 'G1_town' })), null, 'a waypoint or portal in: unknown');
  assert.ok(!/<path[^>]*stroke="#ffd27a"/.test(waySvg(ways.G1_11, state('G1_11', { now: ['enter-ogham-farmlands'], cameFrom: 'G1_town' }))), 'unknown: no way drawn');
});

// The triangle: `M x y-2.2 L x-1.9 y+1.3 L x+1.9 y+1.3 Z`; its box.
const triangle = (svg) => {
  const found = svg.match(/<path d="M([\d.]+) ([\d.]+) L[\d.]+ ([\d.]+) L[\d.]+ [\d.]+ Z" (fill="[^"]*") stroke="([^"]*)"/);
  return found && { x: Number(found[1]), top: Number(found[2]), bottom: Number(found[3]), fill: found[4], stroke: found[5] };
};

test('a row ticked by hand is where the player stands, the triangle hollow; seen by the game, white', () => {
  // Clearfell: no row of its way is seen by the game; the campsite's stash ticked by hand.
  const ticked = { now: ['kill-beira'], done: ['abandoned-stash'], seen: 'abandoned-stash' };
  const byHand = waySvg(ways.G1_2, state('G1_2', { ...ticked, byHand: true }));
  assert.equal(youAt(ways.G1_2, state('G1_2', { ...ticked, byHand: true })).steps[0], 'abandoned-stash');
  assert.deepEqual([triangle(byHand).fill, triangle(byHand).stroke], ['fill="#14121c"', '#efebff'], 'hollow: the ground\'s colour, a white outline');
  assert.match(byHand, /<path[^>]*stroke="#ffd27a"/, 'the way from there to Beira');
  const byGame = waySvg(ways.G1_2, state('G1_2', ticked));
  assert.deepEqual([triangle(byGame).fill, triangle(byGame).stroke], ['fill="#efebff"', '#14121c']);
  assert.equal(triangle(byGame).top, triangle(byHand).top, 'at the same place');
});

test('the triangle stands just short of the place; on it where another place\'s mark lies there', () => {
  // Kedge Bay: the Abandoned Ship and Tombgrowl at almost one depth, the marks 3.6 apart.
  const ship = waySvg(ways.G4_2_1, state('G4_2_1', { now: ['kill-tombgrowl'], done: ['dead-mans-chest', 'abandoned-ship'], seen: 'abandoned-ship' }));
  const dot = Number(ship.match(/<circle cx="42" cy="([\d.]+)" r="0.7"/)[1]);
  assert.ok(Math.abs((triangle(ship).top + triangle(ship).bottom) / 2 - dot) < 0.01, 'on the ship\'s place (its dot under it)');
  // The Riverbank: nothing near the Wounded Man: just short of him.
  const man = waySvg(ways.G1_1, state('G1_1', { now: ['kill-bloated-miller'], done: ['talk-wounded-man'], seen: 'talk-wounded-man' }));
  const at = Number(man.match(/<circle cx="42" cy="([\d.]+)" r="0.7"/)[1]);
  assert.ok(triangle(man).top > at + 1.5, 'below his dot');
});

test('a zone\'s farthest place is at the top of its drawing, where you come in at the bottom', () => {
  for (const [zone, way] of Object.entries(ways)) {
    const far = way.stops.reduce((a, b) => (b.depth > a.depth ? b : a));
    const svg = waySvg(way, state(zone, { now: far.steps.slice(0, 1) }));
    const ys = [...svg.matchAll(/<(?:circle cx="[\d.]+" cy="([\d.]+)" r="1.45"|rect x="[\d.]+" y="([\d.]+)" width="2.8")/g)].map(([, cy, y]) => (cy ? Number(cy) : Number(y) + 1.4));
    assert.ok(Math.min(...ys) < 6.01 && Math.min(...ys) > 3.5, `${zone}: the highest mark at ${Math.min(...ys).toFixed(1)}`);
  }
});

test('a row that leaves the zone on foot is a square, any other round', () => {
  for (const [zone, way] of Object.entries(ways)) {
    for (const stop of way.stops) {
      for (const id of stop.steps) {
        const row = routes[zone].find((step) => step.id === id);
        const kind = typeof stop.kind === 'object' ? stop.kind[id] ?? 'place' : stop.kind ?? 'place';
        const text = row.parts.map((part) => part.text).join('');
        const leaves = row.trigger?.type === 'zoneEntered' && row.trigger.area !== zone && !/^(Waypoint|Portal)\b/.test(text);
        assert.equal(kind, leaves ? 'exit' : 'place', `${zone}: "${text}"`);
      }
    }
  }
});

test('drawn where two places have rows on show, done or not, so it stays the whole stay', () => {
  const steps = ways.G1_4.stops.flatMap((stop) => stop.steps);
  assert.equal(wayDrawable(ways.G1_4, state('G1_4', { done: steps })), true, 'all done: still drawn until you leave');
  assert.equal(wayDrawable(ways.G1_4, state('G1_4', { current: ['grelwood-portal-town'] })), false, 'no place on show');
  assert.equal(wayDrawable(ways.G1_8, state('G1_8', { current: ['kill-draven', 'mausoleum-back'] })), false, 'the Mausoleum without its optional cache: one place');
  assert.equal(wayDrawable(ways.G1_8, state('G1_8')), true);
});

// Every zone in many states: each row now in turn, rows done with the player at each place
// (seen by the game and ticked by hand), back through each door, optional rows hidden; each row
// ticked by hand alone, out of order, with the next rows now; and every view the way sheets draw
// (scripts/way-sheet.mjs).
function* states(zone) {
  const way = ways[zone];
  const steps = way.stops.flatMap((stop) => stop.steps);
  const required = new Set(steps.filter((id) => !routes[zone].find((step) => step.id === id)?.optional));
  for (const current of [steps, [...required]]) {
    for (let k = 0; k <= steps.length; k++) {
      const done = steps.slice(0, k);
      for (const now of [steps.slice(k, k + 1), steps.slice(k, k + 2)]) {
        yield state(zone, { current, done, now });
        if (k) yield state(zone, { current, done, now, seen: steps[k - 1] });
        if (k) yield state(zone, { current, done, now, seen: steps[k - 1], byHand: true });
        for (const stop of way.stops.filter((s) => s.door)) yield state(zone, { current, done, now, cameFrom: stop.door });
      }
    }
    for (const ticked of current) yield state(zone, { current, done: [ticked], now: current.filter((id) => id !== ticked).slice(0, 2), seen: ticked, byHand: true });
  }
  for (const [, view] of sheetViews(way, routeFiles[zone])) yield view;
}
const EM_PER_CHAR = 0.56;
const fontSize = Number(css.match(/\.guide-way \.g-label \{[^}]*font-size: (\d+(?:\.\d+)?)px/)[1]);
// A label's ink: caps and ascenders 0.75 em over the baseline, descenders 0.25 under. Its line:
// 1.25 em, the pitch of the panel's 12 px lines (15 px); two names closer than that read as one
// block (Rootdredge over Hanging Tree, the council's review of 2026-12-05).
const labels = (svg) => [...svg.matchAll(/<text x="([\d.]+)" y="([\d.]+)" text-anchor="(start|end|middle)"[^>]*class="([^"]*)"[^>]*>([^<]*)<\/text>/g)]
  .map(([, x, y, anchor, cls, text]) => {
    const width = text.replace(/&\w+;/g, '_').length * EM_PER_CHAR * fontSize * (cls.includes('g-now') ? 1.05 : 1);
    const left = anchor === 'start' ? Number(x) : anchor === 'end' ? Number(x) - width : Number(x) - width / 2;
    return {
      text, left, right: left + width, top: Number(y) - 0.75 * fontSize, bottom: Number(y) + 0.25 * fontSize,
      lineTop: Number(y) - 0.95 * fontSize, lineBottom: Number(y) + 0.3 * fontSize,
    };
  });
/** Every mark's box: places (a ring or a disc, a square), done dots and the triangle. */
const markBoxes = (svg) => {
  const body = svg.replace(/<defs>.*<\/defs>/, '');
  const boxes = [
    ...[...body.matchAll(/<circle cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"/g)].map(([, x, y, r]) => ({ x: Number(x), y: Number(y), r: Number(r) })),
    ...[...body.matchAll(/<rect x="([\d.]+)" y="([\d.]+)" width="2.8"/g)].map(([, x, y]) => ({ x: Number(x) + 1.4, y: Number(y) + 1.4, r: 1.4 })),
  ].map(({ x, y, r }) => ({ left: x - r, right: x + r, top: y - r, bottom: y + r, what: `the mark at ${x} ${y}` }));
  const you = triangle(svg);
  if (you) boxes.push({ left: you.x - 1.9, right: you.x + 1.9, top: you.top, bottom: you.bottom, what: 'the triangle' });
  return boxes;
};
const meets = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;

test('labels are at least 11 px on screen, in the panel\'s font, inside the drawing, a line apart and off every mark, in any zone and state the panel and the sheets draw', () => {
  const width = Number(css.match(/\.guide-drawing svg \{[^}]*width: (\d+(?:\.\d+)?)px/)[1]);
  assert.ok((fontSize * width) / 100 >= 11, `${((fontSize * width) / 100).toFixed(1)} px`);
  const rule = css.match(/\.guide-way \.g-label \{[^}]*\}/)[0];
  assert.match(rule, /font-family: inherit/);
  assert.doesNotMatch(rule, /system-ui/, 'not system-ui (another, wider font in the app\'s webview on Linux)');
  let drawn = 0;
  for (const zone of Object.keys(ways)) {
    for (const s of states(zone)) {
      if (!wayDrawable(ways[zone], s)) continue;
      drawn++;
      const svg = waySvg(ways[zone], s);
      const boxes = labels(svg);
      // No mark on the line covers another (a done place is a dot, which covers nothing).
      const marks = [...svg.matchAll(/<(?:circle cx="42" cy="([\d.]+)" r="1.45"|rect x="40.6" y="([\d.]+)" width="2.8")/g)].map(([, cy, y]) => (cy ? Number(cy) : Number(y) + 1.4)).sort((a, b) => a - b);
      for (let i = 1; i < marks.length; i++) assert.ok(marks[i] - marks[i - 1] >= 3.5, `${zone}: two marks on the line ${(marks[i] - marks[i - 1]).toFixed(1)} apart`);
      // Nor does the triangle: it touches no open place's mark on the line.
      const you = triangle(svg);
      if (you && you.x === 42) for (const y of marks) assert.ok(y + 1.45 <= you.top || y - 1.45 >= you.bottom, `${zone}: the triangle (${you.top} to ${you.bottom}) over the mark at ${y}`);
      for (const a of boxes) assert.ok(a.left >= 0 && a.right <= 100 && a.top >= 0 && a.bottom <= 49, `${zone}: "${a.text}" outside the drawing`);
      for (let i = 0; i < boxes.length; i++) {
        for (let j = i + 1; j < boxes.length; j++) {
          const [a, b] = [boxes[i], boxes[j]];
          const lines = { left: a.left, right: a.right, top: a.lineTop, bottom: a.lineBottom };
          assert.ok(!meets(lines, { left: b.left, right: b.right, top: b.lineTop, bottom: b.lineBottom }), `${zone}: "${a.text}" and "${b.text}" less than a line apart`);
        }
        for (const m of markBoxes(svg)) assert.ok(!meets(boxes[i], m), `${zone}: "${boxes[i].text}" over ${m.what}`);
      }
    }
  }
  assert.ok(drawn > 100, `${drawn} drawings checked`);
});

test('text holds over bright ground: a dark outline on every label, the panel\'s halo, no faint label', () => {
  const rule = css.match(/\.guide-way \.g-label \{[^}]*\}/)[0];
  assert.match(rule, /paint-order: stroke; stroke: rgb\(13 12 18 \/ \.9\); stroke-width: 1\.1px/);
  assert.match(css, /--halo: 0 0 1px #000, 0 0 2px #000d,/);
  assert.match(css, /\.panel \{[^}]*background: rgb\(13 12 18 \/ var\(--panel-opacity\)\)/, 'the panel stays translucent');
  for (const zone of Object.keys(ways)) {
    for (const s of states(zone)) {
      const svg = waySvg(ways[zone], s);
      for (const [, opacity] of svg.matchAll(/<text[^>]*fill-opacity="([\d.]+)"/g)) assert.ok(Number(opacity) >= 0.75, `${zone}: a label at ${opacity}`);
      assert.doesNotMatch(svg, /<g opacity|filter=|Gradient/, `${zone}: no dimmed groups, glow or sheen`);
    }
  }
});

test('the names\' colours are the rows\' (style.css .boss, .npc)', () => {
  assert.equal(css.match(/\n\.boss \{ color: (#[0-9a-f]{6}); \}/)[1], BOSS_COLOR);
  assert.equal(css.match(/\n\.npc \{ color: (#[0-9a-f]{6}); \}/)[1], NPC_COLOR);
});
