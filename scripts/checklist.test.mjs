import { readFile } from 'node:fs/promises';
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/checklist.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } });
const { panelMode, headerLevel, levelState, xpBand, headingStep, nowSteps, passedSteps, takesClickLocked, logProblem, saveProblem, readerProblem } = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);
const task = (state, optional = false) => ({ kind: 'objective', state, optional });
const view = (steps) => ({ inZone: true, character: 'First', zone: { id: 'G1_1' }, steps });

test('saved zone and completed ticks never display outside live gameplay', () => {
  assert.equal(panelMode({ ...view([task('done')]), inZone: false }, false), 'idle');
});
test('completion requires every selected objective, including later visits', () => {
  assert.equal(panelMode(view([task('done'), task('open')]), false), 'checklist');
  assert.equal(panelMode(view([task('done'), task('done'), { kind: 'note', state: 'note' }]), false), 'completed');
});
test('optional setting determines whether unfinished optional objectives keep the checklist', () => {
  assert.equal(panelMode(view([task('done'), task('open', true)]), false), 'completed');
  assert.equal(panelMode(view([task('done'), task('open', true)]), true), 'checklist');
});
test('unknown character, unknown route and empty lists are not completed quests', () => {
  assert.equal(panelMode({ ...view([task('done')]), character: null }, false), 'choose-character');
  assert.equal(panelMode({ ...view([task('done')]), zone: null }, false), 'unknown-zone');
  assert.equal(panelMode(view([]), false), 'checklist');
});

test('the header shows the zone\'s level, with the state of the character\'s against it and why', () => {
  assert.deepEqual(headerLevel(4, 6, []), { text: 'lvl 4', unknown: false, state: 'good', note: 'Right level for this area' });
  assert.deepEqual(headerLevel(7, 6, [7]), { text: 'lvl 7', unknown: false, state: 'under', note: 'Reach level 7 first' });
  assert.deepEqual(headerLevel(7, null, [7]), { text: 'lvl 7', unknown: true, state: null, note: 'Your level shows after your first level-up' }, 'a known character, level not seen yet: no state');
  assert.deepEqual(headerLevel(7, null, [7], false, false), { text: 'lvl 7', unknown: false, state: null, note: null }, 'no character: no state, nothing to say');
});
test('a zone without a checklist: the log\'s area level counts; an unknown one shows nothing', () => {
  assert.deepEqual(headerLevel(52, 50, []), { text: 'lvl 52', unknown: false, state: 'good', note: 'Right level for this area' });
  assert.deepEqual(headerLevel(52, 44, []), { text: 'lvl 52', unknown: false, state: 'under', note: '8 levels under this area: less XP, harder monsters' });
  assert.deepEqual(headerLevel(null, 50, []), { text: null, unknown: false, state: null, note: null });
});
test('a town shows no level: it has no monsters to be the right level for', () => {
  const none = { text: null, unknown: false, state: null, note: null };
  assert.deepEqual(headerLevel(15, 1, [], true), none, 'the town\'s 15 does not count');
  assert.deepEqual(headerLevel(15, 6, [7], true), none, 'an unmet target is the level line\'s to say');
  assert.deepEqual(headerLevel(15, null, [], true, false), none);
});
test('the level\'s state: each of the four', () => {
  assert.deepEqual(levelState(6, 7, [7]), { state: 'under', note: 'Reach level 7 first' }, 'under by the target on show');
  assert.deepEqual(levelState(8, 7, [9]), { state: 'under', note: 'Reach level 9 first' }, 'the target wins over the area');
  assert.deepEqual(levelState(3, 8, []), { state: 'under', note: '5 levels under this area: less XP, harder monsters' }, 'under by the band');
  assert.deepEqual(levelState(7, 7, []), { state: 'good', note: 'Right level for this area' });
  assert.deepEqual(levelState(14, 9, []), { state: 'over', note: '5 levels over this area: less XP here' });
  assert.deepEqual(levelState(null, 7, [7]), { state: null, note: 'Your level shows after your first level-up' }, 'unknown');
  assert.deepEqual(levelState(10, null, []), { state: null, note: null }, 'no area level, no target');
});
test('a level target reached wins over the band: never under at the level the guide asked for', () => {
  // The Temple of Chaos (area 38): "Level 32 first."; 6 under at 32, the band 5.
  assert.deepEqual(levelState(31, 38, [32]), { state: 'under', note: 'Reach level 32 first' });
  assert.deepEqual(levelState(32, 38, [32]), { state: 'good', note: 'Level target met' }, 'under the band, the target met: the note says so');
  assert.deepEqual(levelState(36, 38, [32]), { state: 'good', note: 'Right level for this area' }, 'inside the band the target is not the reason');
  assert.deepEqual(levelState(32, 38, []), { state: 'under', note: '6 levels under this area: less XP, harder monsters' }, 'without a target: under by the band');
  assert.deepEqual(levelState(45, 38, [32]), { state: 'over', note: '7 levels over this area: less XP here' }, 'a met target does not stop "over"');
  assert.deepEqual(levelState(31, 38, [30, 32]), { state: 'under', note: 'Reach level 32 first' }, 'the highest unmet target');
});
test('the full-XP band is 3 + level/16: its edge at levels 15, 16 and 32', () => {
  assert.deepEqual([15, 16, 31, 32].map(xpBand), [3, 3 + 1, 4, 5]);
  const at = (level, area) => levelState(level, area, []).state;
  assert.equal(at(15, 18), 'good', '15: 3 under is inside');
  assert.equal(at(15, 19), 'under', '15: 4 under is out');
  assert.equal(at(15, 12), 'good');
  assert.equal(at(15, 11), 'over');
  assert.equal(at(16, 20), 'good', '16: the band is 4');
  assert.equal(at(16, 21), 'under');
  assert.equal(at(16, 12), 'good');
  assert.equal(at(16, 11), 'over');
  assert.equal(at(32, 37), 'good', '32: the band is 5');
  assert.equal(at(32, 38), 'under');
  assert.equal(at(32, 27), 'good');
  assert.equal(at(32, 26), 'over');
});

const row = (id, state = 'open', extra = {}) => ({ id, kind: 'objective', state, optional: false, ...extra });
test('the arrow goes to the first open required row the app ticks by itself', () => {
  const grelwood = [
    row('grelwood-talk-una', 'open', { tracked: false }),
    row('grelwood-waypoint', 'manual', { tracked: false }),
    row('kill-areagne', 'open', { tracked: true }),
    row('grelwood-grim-tangle-wp', 'open', { tracked: true }),
  ];
  assert.equal(headingStep(grelwood), 'kill-areagne', 'click-only rows do not hold the arrow');
  assert.equal(headingStep([row('a', 'open', { optional: true }), row('b')]), 'b', 'optional rows are passed over');
  assert.equal(headingStep([{ kind: 'note', id: 'n', state: 'note', optional: false }, row('b')]), 'b', 'notes are not steps');
  assert.equal(headingStep([row('a', 'open', { tracked: undefined })]), 'a', 'a view without "tracked" counts as tracked');
});
test('a "probably done" boss is passed over; the arrow falls back when nothing tracked is open', () => {
  const likely = [row('kill-areagne', 'done', { source: 'likely', tracked: true }), row('enter-red-vale', 'open', { tracked: true })];
  assert.equal(headingStep(likely), 'enter-red-vale');
  assert.equal(headingStep([row('a', 'open', { tracked: false, optional: true }), row('b', 'open', { tracked: false })]), 'b', 'then the first open required row');
  assert.equal(headingStep([row('a', 'done'), row('b', 'open', { optional: true, tracked: false })]), 'b', 'then the first open row');
  assert.equal(headingStep([row('a', 'done')]), null);
  assert.equal(headingStep([]), null);
});
test('the parked compass still wins when it points at an open row', () => {
  const rows = [row('a', 'open', { tracked: true, target: 'A' }), row('b', 'open', { tracked: true, target: 'B' })];
  assert.equal(headingStep(rows, 'B'), 'b');
  assert.equal(headingStep(rows, 'Z'), 'a');
});

test('"now" runs from the first open row not passed through the arrow\'s row', () => {
  const rows = [row('una', 'done', { tracked: false, source: 'manual' }), row('waypoint', 'open', { tracked: false }), row('areagne', 'open', { tracked: true }), row('red-vale', 'open', { tracked: true })];
  assert.deepEqual(nowSteps(rows, 'areagne'), ['waypoint', 'areagne']);
  assert.deepEqual(nowSteps(rows, 'red-vale'), ['waypoint', 'areagne', 'red-vale']);
  assert.deepEqual(nowSteps(rows, null), []);
  assert.deepEqual(nowSteps(rows, 'missing'), []);
  assert.deepEqual(passedSteps(rows), [], 'a click is not the app: nothing passed');
});

// The rows of a route file's visit as the tracker lists them, every row open.
const routeRows = async (file, visit = 0) => {
  const route = JSON.parse(await readFile(new URL(`../data/routes/${file}.json`, import.meta.url), 'utf8'));
  let v = 0;
  const leaves = (s) => s.trigger?.type === 'zoneEntered' && s.trigger.area !== route.zone.id && !s.optional && !s.returns;
  return route.steps.map((s) => { const own = v; if (leaves(s)) v += 1; return { s, own }; })
    .filter(({ own }) => own === visit)
    .map(({ s }) => ({
      id: s.id, kind: s.kind, optional: !!s.optional, state: s.kind === 'objective' ? 'open' : 'note', source: null,
      tracked: s.kind === 'objective' && (!!s.trigger || (s.parts.some((p) => p.style === 'boss') && !s.silent)),
    }));
};
const tick = (rows, id, source) => rows.map((r) => (r.id === id ? { ...r, state: 'done', source } : r));
const listed = (rows, optional = false) => rows.filter((r) => optional || !r.optional);

test('the Grelwood at entry: the first now row is row 1, the arrow on the Grim Tangle WP', async () => {
  const rows = listed(await routeRows('grelwood'));
  const heading = headingStep(rows);
  assert.equal(heading, 'grelwood-grim-tangle-wp');
  const now = nowSteps(rows, heading);
  assert.equal(now[0], rows.find((r) => r.kind === 'objective').id, 'row 1 is now');
  assert.deepEqual(now, ['grelwood-talk-una', 'grelwood-waypoint', 'kill-areagne', 'grelwood-grim-tangle-wp']);
  assert.deepEqual(passedSteps(rows), []);
});
test('the Grelwood back from the Grim Tangle: its tick was made there, nothing is passed', async () => {
  // Entering G1_6 ticked the waypoint row and implied Una; back in the Grelwood that tick is not tickedHere.
  const rows = tick(tick(listed(await routeRows('grelwood')), 'grelwood-grim-tangle-wp', 'log'), 'grelwood-talk-una', 'implied');
  assert.deepEqual(passedSteps(rows), []);
  const heading = headingStep(rows);
  assert.equal(heading, 'enter-red-vale');
  assert.deepEqual(nowSteps(rows, heading), ['grelwood-waypoint', 'kill-areagne', 'enter-red-vale'], 'the waypoint and Areagne stay to do now');
});
test('a tick made here passes the click-only rows before it, whatever ticked it', async () => {
  const rows = listed(await routeRows('grelwood'));
  for (const source of ['log', 'screen', 'implied', 'likely', 'map']) {
    const here = tick(rows, 'grelwood-grim-tangle-wp', source).map((r) => (r.id === 'grelwood-grim-tangle-wp' ? { ...r, tickedHere: true } : r));
    assert.deepEqual(passedSteps(here), ['grelwood-talk-una', 'grelwood-waypoint', 'kill-areagne'], source);
  }
  const unticked = rows.map((r) => (r.id === 'grelwood-grim-tangle-wp' ? { ...r, tickedHere: true } : r));
  assert.deepEqual(passedSteps(unticked), [], 'an open row is no proof, whatever its flag');
});
test('the Cemetery back from the Mausoleum: the ring is not passed and is now', async () => {
  const rows = tick(tick(listed(await routeRows('cemetery')), 'talk-lachlann', 'implied'), 'enter-mausoleum', 'log');
  assert.deepEqual(passedSteps(rows), []);
  const heading = headingStep(rows);
  assert.equal(heading, 'enter-tomb');
  assert.deepEqual(nowSteps(rows, heading), ['ancient-ruins', 'enter-tomb']);
});
test('the Cemetery with the Tomb logged before the Mausoleum: the Mausoleum keeps the arrow, not passed', async () => {
  let rows = listed(await routeRows('cemetery'));
  rows = tick(tick(rows, 'talk-lachlann', 'implied'), 'enter-tomb', 'log');
  const heading = headingStep(rows);
  assert.equal(heading, 'enter-mausoleum');
  assert.deepEqual(passedSteps(rows), [], 'the Tomb\'s tick was made in the Tomb');
  assert.deepEqual(nowSteps(rows, heading), ['ancient-ruins', 'enter-mausoleum']);
});
test('the Cemetery with the Memorial Gate ticked here: the ring is passed, not now', async () => {
  let rows = listed(await routeRows('cemetery'));
  rows = tick(tick(tick(tick(rows, 'talk-lachlann', 'implied'), 'enter-mausoleum', 'log'), 'enter-tomb', 'log'), 'memorial-gate', 'log');
  rows = rows.map((r) => (r.id === 'memorial-gate' ? { ...r, tickedHere: true } : r));
  assert.deepEqual(passedSteps(rows), ['ancient-ruins']);
  const heading = headingStep(rows);
  assert.equal(heading, 'kill-lachlann');
  assert.deepEqual(nowSteps(rows, heading), ['kill-lachlann']);
});
test('a carried row is never passed: a later tick proves nothing about where it lies', () => {
  // Back in the Grelwood for the seals: Areagne (only a click ticks her) carried from the first visit.
  const rows = [
    row('kill-areagne', 'open', { tracked: false, carried: true }),
    row('runic-seals', 'open', { tracked: false }),
    row('seal-logged', 'done', { tracked: true, source: 'log', tickedHere: true }),
    row('grelwood-portal-town', 'open', { tracked: true }),
  ];
  assert.deepEqual(passedSteps(rows), ['runic-seals'], 'the visit\'s own click-only row is passed, the carried one not');
  const heading = headingStep(rows);
  assert.equal(heading, 'grelwood-portal-town');
  assert.deepEqual(nowSteps(rows, heading), ['kill-areagne', 'grelwood-portal-town'], 'the carried row stays in the now block');
  assert.deepEqual(passedSteps(rows.map((r) => ({ ...r, carried: undefined }))), ['kill-areagne', 'runic-seals'], 'missing "carried": as before');
});
test('with Optional content on, optional rows count for the arrow (Traitor\'s Passage: Balbala)', async () => {
  const all = await routeRows('traitors-passage');
  assert.equal(headingStep(listed(all, true), null, true), 'kill-balbala');
  assert.equal(headingStep(listed(all, false), null, false), 'enter-halani-gates', 'off: not listed, not led to');
  assert.equal(headingStep([row('a', 'open', { optional: true }), row('b')], null, true), 'a');
});

test('locked, a row takes a click only where a click may change it', () => {
  assert.equal(takesClickLocked({ state: 'open', source: null }), true);
  assert.equal(takesClickLocked({ state: 'manual', source: null }), true, 'open, only a click ticks it');
  assert.equal(takesClickLocked({ state: 'done', source: 'likely' }), true, '"probably done": a click confirms');
  assert.equal(takesClickLocked({ state: 'done', source: 'manual' }), true, 'ticked by hand: a click unticks');
  for (const source of ['log', 'screen', 'implied', 'map']) {
    assert.equal(takesClickLocked({ state: 'done', source }), false, `ticked by the app (${source}): clicks go to the game`);
  }
});

test('the log not connected is one short line: not found, or unreadable', () => {
  assert.equal(logProblem({ connected: true, path: '/x/Client.txt', message: '' }), null);
  assert.equal(logProblem({ connected: false, path: null, message: 'Client.txt not found. Set POE2_CLIENT_LOG to its path.' }), 'Game log not found');
  assert.equal(logProblem({ connected: false, path: '/x/Client.txt', message: 'Log read error: denied' }), 'Game log unreadable');
  assert.equal(logProblem({ connected: false, path: null, message: 'Looking for Client.txt' }), null, 'the app still starting: no problem yet');
});

test('the rows walked past are the core\'s: both give the answers of passed-cases.json', async () => {
  // `tracker::passed` decides where a tick by hand counts as where the player stands; its test
  // (`the_rows_walked_past_are_the_pages`) reads the same file.
  const cases = JSON.parse(await readFile(new URL('../src-tauri/src/passed-cases.json', import.meta.url), 'utf8'));
  assert.ok(cases.length >= 8);
  for (const { name, rows, passed } of cases) assert.deepEqual(passedSteps(rows), passed, name);
});

test('a failed save is one short line, only while it lasts', () => {
  assert.equal(saveProblem({ notSaved: true }), 'Progress not saved');
  assert.equal(saveProblem({ notSaved: false }), null);
  assert.equal(saveProblem({}), null, 'an older app sends no state: no line');
});

test('the quest reader failing is one short line, with the reason where it names the fix', () => {
  assert.equal(readerProblem({ questNotRead: '' }), 'Quest tracker not read');
  assert.equal(readerProblem({ questNotRead: 'English OCR not installed' }), 'Quest tracker not read: English OCR not installed');
  assert.equal(readerProblem({ questNotRead: null }), null, 'the reader is fine');
  assert.equal(readerProblem({}), null, 'an older app sends no state: no line');
});

test('the browser preview shows a real tracker view: the Grelwood\'s rows as the route has them, with level and tracked', async () => {
  const main = await readFile(new URL('../src/main.ts', import.meta.url), 'utf8');
  const preview = main.slice(main.indexOf('const browserPreview: TrackerView = {'));
  const steps = [...preview.slice(0, preview.indexOf('\n};')).matchAll(/^ {4}(\{"id".*\}),$/gm)].map((m) => JSON.parse(m[1]));
  const route = JSON.parse(await readFile(new URL('../data/routes/grelwood.json', import.meta.url), 'utf8'));
  assert.deepEqual(steps.map((step) => step.id), route.steps.map((step) => step.id));
  assert.ok(steps.every((step) => typeof step.tracked === 'boolean'));
  assert.match(preview, /^ {2}level: \d+,$/m);
});
