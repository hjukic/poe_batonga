// The way through a zone (src/guide-way.ts, data/guides/act1-ways.json): every place names rows of
// its zone, every depth measured on the game's layout graphs is their median, the rows to do now
// are amber, and the player stands where the game last put them.
import { readFile } from 'node:fs/promises';
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import ts from 'typescript';

const load = async (path) => {
  const source = await readFile(new URL(path, import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);
};
const { waySvg, wayDrawable, youAt } = await load('../src/guide-way.ts');
const ways = JSON.parse(await readFile(new URL('../data/guides/act1-ways.json', import.meta.url), 'utf8')).zones;
const routes = {};

const C = Math.SQRT1_2, FLAT = 0.54;
const screen = (x, y) => [C * (x - y), -C * (x + y) * FLAT];
/** The median distance from the entrance to the tagged nodes, as a share of the farthest node's
 *  (scripts/zone-layout-stats.mjs, docs/act1-zone-tips.md "How the data was counted"). */
async function depthOnGraphs(zone, from, node) {
  const data = JSON.parse(await readFile(new URL(`../data/layouts/ggg/${zone}.json`, import.meta.url), 'utf8'));
  const tag = new RegExp(`^(${node.startsWith('exit:') ? '' : node})$`);
  const exit = node.startsWith('exit:') ? node.slice(5) : null;
  const out = [];
  for (const t of data.topologies) {
    const unit = t.format === 'dgr' ? Math.max((t.roomUnitSize ?? 9) - 1, 1) : 1;
    const pts = t.nodes.map((q) => screen(q.x * unit, q.y * unit));
    let ei = from === null ? t.nodes.findIndex((q) => q.start) : t.nodes.findIndex((q) => q.exit === from && (q.keys || []).includes('default'));
    if (ei < 0 && from !== null) ei = t.nodes.findIndex((q) => q.exit === from);
    if (ei < 0) continue;
    const d = pts.map((p) => Math.hypot(p[0] - pts[ei][0], p[1] - pts[ei][1]));
    const span = Math.max(...d);
    t.nodes.forEach((q, i) => { if (i !== ei && (exit ? q.exit === exit : tag.test(q.tag || ''))) out.push(d[i] / span); });
  }
  out.sort((a, b) => a - b);
  return out.length ? out[out.length >> 1] : null;
}

test('every depth measured on the layout graphs is their median; every other depth names its source', async () => {
  for (const [zone, way] of Object.entries(ways)) {
    for (const stop of way.stops) {
      assert.ok(stop.depth >= 0 && stop.depth <= 1, `${zone} ${stop.steps[0]}: depth ${stop.depth}`);
      if (!stop.node) { assert.ok(stop.src?.length, `${zone} ${stop.steps[0]}: a depth by hand names its source`); continue; }
      const median = await depthOnGraphs(zone, way.from, stop.node);
      if (median === null) continue; // the node is the entrance itself (the Cemetery's gate)
      assert.ok(Math.abs(median - stop.depth) <= 0.02, `${zone} ${stop.steps[0]}: ${stop.depth}, the graphs say ${median.toFixed(2)}`);
    }
  }
});

test('every row a place stands for is a row of its zone\'s route file', async () => {
  const { readdir } = await import('node:fs/promises');
  for (const file of await readdir(new URL('../data/routes/', import.meta.url))) {
    const route = JSON.parse(await readFile(new URL(`../data/routes/${file}`, import.meta.url), 'utf8'));
    routes[route.zone.id] = new Set(route.steps.map((step) => step.id));
  }
  for (const [zone, way] of Object.entries(ways)) {
    for (const step of way.stops.flatMap((stop) => stop.steps)) assert.ok(routes[zone]?.has(step), `${zone}: "${step}" is not in its route file`);
  }
});

const state = (zone, { now = [], done = [], here = [], current, cameFrom } = {}) => {
  const steps = ways[zone].stops.flatMap((stop) => stop.steps);
  const listed = new Set(current ?? steps);
  return {
    current: (id) => listed.has(id), lit: (id) => now.includes(id), done: (id) => done.includes(id), here: (id) => here.includes(id),
    style: (id) => (/^kill-/.test(id) ? 'boss' : null), order: steps, cameFrom: cameFrom === undefined ? ways[zone].from : cameFrom,
  };
};

test('the rows to do now are amber, with the way to them; later rows grey', () => {
  const svg = waySvg(ways.G1_2, state('G1_2', { now: ['abandoned-stash', 'kill-beira'], current: ['abandoned-stash', 'kill-beira', 'enter-grelwood'] }));
  assert.match(svg, /fill="#ffd27a"[^>]*\/>/);
  assert.equal((svg.match(/<circle[^>]*fill="#ffd27a"/g) ?? []).length, 2, 'the campsite and Beira amber');
  assert.match(svg, /stroke="#ffd27a"/, 'the way to them');
  assert.ok(!svg.includes('Mud Burrow'), 'an optional row not on show leaves its place out');
  assert.match(svg, /fill="#f2777e"[^>]*>Beira</, 'a boss in the rows\' colour');
});

test('the player stands at the entrance, at the door they came back through, or where the game last ticked', () => {
  assert.equal(youAt(ways.G1_7, state('G1_7')), 'entrance');
  assert.equal(youAt(ways.G1_7, state('G1_7', { cameFrom: 'G1_8' })).door, 'G1_8', 'back from the Mausoleum');
  assert.equal(youAt(ways.G1_7, state('G1_7', { cameFrom: 'G1_9', here: ['kill-lachlann'] })).steps[0], 'talk-lachlann', 'Lachlann killed: at his gate');
  assert.equal(youAt(ways.G1_4, state('G1_4', { cameFrom: 'G1_6' })), null, 'back from an area with a waypoint: unknown');
  assert.equal(youAt(ways.G1_11, state('G1_11', { cameFrom: 'G1_town' })), null, 'a waypoint or portal in: unknown');
  assert.ok(!/stroke="#ffd27a"/.test(waySvg(ways.G1_11, state('G1_11', { now: ['enter-ogham-farmlands'], cameFrom: 'G1_town' }))), 'unknown: no way drawn');
});

test('nothing to find: no drawing', () => {
  const steps = ways.G1_4.stops.flatMap((stop) => stop.steps);
  assert.equal(wayDrawable(ways.G1_4, state('G1_4', { done: steps })), false);
  assert.equal(wayDrawable(ways.G1_4, state('G1_4', { current: ['grelwood-portal-town'] })), false);
});
