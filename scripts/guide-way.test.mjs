// The way through a zone (src/guide-way.ts, data/guides/act<N>-ways.json): every zone with rows has
// a way or a reason it has none; every depth and every "on the way" is what the game's layout graphs say
// (scripts/zone-layout.mjs, the same code scripts/zone-layout-stats.mjs prints); every place names
// rows of its zone; the rows to do now are amber; the player stands where the game last put them;
// the labels are readable and apart in every zone and state.
import { readFile, readdir } from 'node:fs/promises';
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import ts from 'typescript';
import { ON_THE_WAY, measure, layoutsOf, readWays } from './zone-layout.mjs';

const load = async (path) => {
  const source = await readFile(new URL(path, import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);
};
const { waySvg, wayDrawable, youAt, BOSS_COLOR, NPC_COLOR } = await load('../src/guide-way.ts');
const { files, zones: ways, measure: measured } = readWays();
const css = await readFile(new URL('../src/style.css', import.meta.url), 'utf8');
const routes = {};
for (const name of await readdir(new URL('../data/routes/', import.meta.url))) {
  const route = JSON.parse(await readFile(new URL(`../data/routes/${name}`, import.meta.url), 'utf8'));
  routes[route.zone.id] = route.steps;
}
const graph = async (zone) => JSON.parse(await readFile(new URL(`../data/layouts/ggg/${zone}.json`, import.meta.url), 'utf8'));

test('every zone with rows has a way or a reason it has none, not both, in its act\'s file', () => {
  for (const file of files) {
    const own = new RegExp(`^G${file.act}_(?!town$)`);
    if (!Object.keys(file.measure).length) continue; // an act not mapped yet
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

const state = (zone, { now = [], done = [], seen = null, unseen = false, current, cameFrom } = {}) => {
  const steps = ways[zone].stops.flatMap((stop) => stop.steps);
  const listed = new Set(current ?? steps);
  return {
    current: (id) => listed.has(id), lit: (id) => now.includes(id), done: (id) => done.includes(id),
    style: (id) => (/^kill-/.test(id) ? 'boss' : /^(talk|lever)-/.test(id) ? 'npc' : null), seen, unseen, cameFrom: cameFrom === undefined ? ways[zone].from : cameFrom,
  };
};

test('the rows to do now are amber, with the way to them; later rows grey', () => {
  const svg = waySvg(ways.G1_2, state('G1_2', { now: ['abandoned-stash', 'kill-beira'], current: ['abandoned-stash', 'kill-beira', 'enter-grelwood'] }));
  assert.equal((svg.match(/<circle[^>]*fill="#ffd27a"/g) ?? []).length, 2, 'the campsite and Beira amber');
  assert.match(svg, /stroke="#ffd27a"/, 'the way to them');
  assert.ok(!svg.includes('Mud Burrow'), 'an optional row not on show leaves its place out');
  assert.match(svg, new RegExp(`fill="${BOSS_COLOR}"[^>]*>Beira<`), 'a boss in the rows\' colour');
  assert.match(svg, /<rect[^>]*fill="none" stroke="#a7a1bf"[^>]*\/>/, 'the Grelwood later: a grey square');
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
  // The tracker names the row last seen by time (src-tauri tracker.rs, last_seen): the Crowbell
  // after the ritual stands at the Crowbell, though the ritual comes later in the route.
  assert.equal(youAt(ways.G1_11, state('G1_11', { done: ['small-ritual', 'kill-crowbell'], seen: 'kill-crowbell' })).steps[0], 'kill-crowbell');
  assert.equal(youAt(ways.G1_11, state('G1_11')), 'entrance', 'nothing changed since the entry: at the entrance');
  assert.equal(youAt(ways.G1_11, state('G1_11', { done: ['kill-crowbell'], unseen: true })), null, 'a row changed unseen (a click, a likely kill, a catch-up): not at the entrance any more');
  assert.equal(youAt(ways.G1_7, state('G1_7', { cameFrom: 'G1_8', unseen: true })), null, 'nor at the door');
  assert.equal(youAt(ways.G1_11, state('G1_11', { seen: 'kill-crowbell', unseen: true })), null, 'nor where last seen');
  assert.ok(!/data-you|stroke="#ffd27a"/.test(waySvg(ways.G1_11, state('G1_11', { now: ['small-ritual'], done: ['kill-crowbell'], unseen: true }))), 'unknown: no triangle, no amber way');
  assert.equal(youAt(ways.G1_11, state('G1_11', { seen: 'talk-delwyn' })), null, 'seen at a row without a place: unknown');
  assert.ok(!/data-you/.test(waySvg(ways.G1_11, state('G1_11', { now: ['kill-crowbell'], seen: 'talk-delwyn' }))), 'unknown: no triangle');
  assert.equal(youAt(ways.G1_4, state('G1_4', { cameFrom: 'G1_6' })), null, 'back from an area with a waypoint: unknown');
  assert.equal(youAt(ways.G1_2, state('G1_2')), 'entrance', 'Clearfell, first in from town: at the entrance');
  assert.equal(youAt(ways.G1_2, state('G1_2', { done: ['kill-beira'] })), null, 'back from town with a row done: a portal or waypoint, unknown');
  assert.equal(youAt(ways.G1_11, state('G1_11', { cameFrom: 'G1_town' })), null, 'a waypoint or portal in: unknown');
  assert.ok(!/stroke="#ffd27a"/.test(waySvg(ways.G1_11, state('G1_11', { now: ['enter-ogham-farmlands'], cameFrom: 'G1_town' }))), 'unknown: no way drawn');
});

test('drawn where two places have rows on show, done or not, so it stays the whole stay', () => {
  const steps = ways.G1_4.stops.flatMap((stop) => stop.steps);
  assert.equal(wayDrawable(ways.G1_4, state('G1_4', { done: steps })), true, 'all done: still drawn until you leave');
  assert.equal(wayDrawable(ways.G1_4, state('G1_4', { current: ['grelwood-portal-town'] })), false, 'no place on show');
  assert.equal(wayDrawable(ways.G1_8, state('G1_8', { current: ['kill-draven', 'mausoleum-back'] })), false, 'the Mausoleum without its optional cache: one place');
  assert.equal(wayDrawable(ways.G1_8, state('G1_8')), true);
});

// Every zone in many states: each row now in turn, rows done with the player at each place, back
// through each door, optional rows hidden.
function* states(zone) {
  const way = ways[zone];
  const steps = way.stops.flatMap((stop) => stop.steps);
  const required = new Set(steps.filter((id) => !routes[zone].find((step) => step.id === id)?.optional));
  for (const current of [steps, [...required]]) {
    for (let k = 0; k <= steps.length; k++) {
      const done = steps.slice(0, k);
      const now = steps.slice(k, k + 2);
      yield state(zone, { current, done, now });
      if (k) yield state(zone, { current, done, now, seen: steps[k - 1] });
      for (const stop of way.stops.filter((s) => s.door)) yield state(zone, { current, done, now, cameFrom: stop.door });
    }
  }
}
const EM_PER_CHAR = 0.56;
const fontSize = Number(css.match(/\.guide-way \.g-label \{[^}]*font-size: (\d+(?:\.\d+)?)px/)[1]);
const labels = (svg) => [...svg.matchAll(/<text x="([\d.]+)" y="([\d.]+)" text-anchor="(start|end|middle)"[^>]*class="([^"]*)"[^>]*>([^<]*)<\/text>/g)]
  .map(([, x, y, anchor, cls, text]) => {
    const width = text.replace(/&\w+;/g, '_').length * EM_PER_CHAR * fontSize * (cls.includes('g-now') ? 1.05 : 1);
    const left = anchor === 'start' ? Number(x) : anchor === 'end' ? Number(x) - width : Number(x) - width / 2;
    return { text, left, right: left + width, top: Number(y) - 0.75 * fontSize, bottom: Number(y) + 0.25 * fontSize };
  });

test('labels are at least 11 px on screen, in the panel\'s font, inside the drawing, and no two overlap in any zone and state', () => {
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
      for (const a of boxes) assert.ok(a.left >= 0 && a.right <= 100 && a.top >= 0 && a.bottom <= 49, `${zone}: "${a.text}" outside the drawing`);
      for (let i = 0; i < boxes.length; i++) {
        for (let j = i + 1; j < boxes.length; j++) {
          const [a, b] = [boxes[i], boxes[j]];
          assert.ok(!(a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom), `${zone}: "${a.text}" and "${b.text}" overlap`);
        }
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
