// The panel's named states, for scripts/render-views.mjs: what the player sees in each, and the
// page checks that pin how the panel behaves there. Built from the tracker's own views of a
// replayed Act 1 run (the views file), changed by hand where `note` says so, and from the route
// files for Acts 2-4.
//
// A state: { name, note, view, status: 'locked' | 'unlocked', settings (localStorage), backdrop:
// 'dark' | 'bright', after, check }. `after` is page code run before the screenshot (it sets the
// state up), `check` page code run after it; both may return a promise, and a throw fails the run.
import { readFileSync, readdirSync } from 'node:fs';
import { readWays } from './zone-layout.mjs';

const routesDir = new URL('../data/routes/', import.meta.url);
const routeFiles = readdirSync(routesDir).filter((file) => file.endsWith('.json'));
const route = (file) => JSON.parse(readFileSync(new URL(file, routesDir), 'utf8'));
/** Every zone of data/routes, once. */
const zoneNames = [...new Map(routeFiles.map((file) => route(file).zone).map((zone) => [zone.name, zone.id])).entries()]
  .map(([name, id]) => ({ id, name }));

const defaults = { 'zone-guide': true, 'layout-guide': true, 'optional-content': false, 'panel-opacity': 25 };
const status = (interactive, extra = {}) => ({
  visible: true, interactive, toggleShortcut: 'Ctrl+Space', shortcutError: null, lastError: null, layerShell: false, ...extra,
});
const idle = {
  zone: null, level: null, currentArea: null, inZone: false, character: null, recognizedCharacter: null,
  characters: ['Hero'], legacyAvailable: false, visit: 0, steps: [],
  identityNote: 'Your character is read from the game log: it is known from your first level-up or death after you log in',
  log: { connected: true, path: null, message: '' },
};
/** A view built from a route file (Acts 2-4 are not in the replay): every row open. */
const fromRoute = (file, level) => {
  const { zone, steps } = route(`${file}.json`);
  return {
    zone, level, currentArea: zone.id, inZone: true, character: 'Hero', recognizedCharacter: null,
    characters: ['Hero'], legacyAvailable: false, identityNote: 'Tracking: Hero', visit: 0,
    log: { connected: true, path: null, message: '' },
    steps: steps.map((s) => ({
      id: s.id, kind: s.kind, parts: s.parts, optional: !!s.optional, target: s.navigationTarget?.label ?? null,
      state: s.kind !== 'objective' ? 'note' : s.trigger ? 'open' : 'manual', source: null, tracked: !!s.trigger, visit: s.visit ?? 0,
    })),
  };
};
const js = (value) => JSON.stringify(value);

// Page code shared by the checks.
/** Opens Settings, noting where the panel's rows were before. */
const openMenu = `window.rowsTop = document.querySelector('#route').getBoundingClientRect().top; document.querySelector('#settings-toggle').click()`;
/** The open menu: opaque, below every problem line shown (or the header), and nothing else moved. */
const menuChecks = `const menu = document.querySelector('#settings');
        if (!/^rgb\\(/.test(getComputedStyle(menu).backgroundColor)) fail('the menu not opaque: ' + getComputedStyle(menu).backgroundColor);
        const above = [...document.querySelectorAll('.problems > *, #drag')].filter((e) => !e.hidden);
        for (const line of above) if (line.getBoundingClientRect().bottom > menu.getBoundingClientRect().top) fail('the menu covers "' + line.textContent.slice(0, 40) + '"');
        if (document.querySelector('#route').getBoundingClientRect().top !== window.rowsTop) fail('opening the menu moved the rows');`;
const fail = `const fail = (message) => { throw new Error('page check: ' + message); };
  const shown = (selector) => { const e = document.querySelector(selector); return !!e && !e.hidden && getComputedStyle(e).display !== 'none'; };
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const hits = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  const areas = () => [...document.querySelectorAll('#input-areas > div')].map((d) => d.getBoundingClientRect());
  /** Fails unless the zone's level shows this state and its note matches. */
  const levelIs = (state, note) => {
    const chip = document.querySelector('#zone-level');
    if (chip.dataset.state !== state) fail('the level is ' + chip.dataset.state + ', not ' + state);
    const text = document.querySelector('#level-note').textContent;
    if (note === null ? text !== '' : !note.test(text)) fail('the note says "' + text + '"');
  };
  /** Locked, the level takes the mouse (an input area covers it). */
  const levelTakesMouse = () => { previewInputAreas(true); const box = document.querySelector('#zone-level').getBoundingClientRect(); return areas().some((a) => hits(a, box)); };
  /** A shield (a clicked line held as an input area) covers the box. */
  const shielded = (box) => [...document.querySelectorAll('#input-areas [data-shield]')].some((d) => {
    const r = d.getBoundingClientRect();
    return Math.abs(r.left - box.left) < 1 && Math.abs(r.top - box.top) < 1 && Math.abs(r.width - box.width) < 1 && Math.abs(r.height - box.height) < 1;
  });
  const rowOf = (id) => document.querySelector('#route .step[data-id="' + id + '"]');
  const lines = (id) => rowOf(id).querySelectorAll('.hint').length;
  /** The rows' guide line counts in another view (the page shows it). */
  const linesIn = (view, ids) => { previewTracker(view); return Object.fromEntries(ids.map((id) => [id, lines(id)])); };
  /** Fails unless each row is to do now (amber), not passed, with the guide lines it has in expected. */
  const nowWithLines = (ids, expected) => { for (const id of ids) {
    const row = rowOf(id);
    if (row.classList.contains('passed') || !row.classList.contains('now')) fail(id + ' is not in the now block');
    if (lines(id) !== expected[id]) fail(id + ': ' + lines(id) + ' guide lines, ' + expected[id] + ' when open at entry');
  } };`;

/** The states: the council's 18 (round 1) and the ones added with its findings. */
export function panelStates(views) {
  const view = (name, change = (v) => v) => {
    if (!views[name]) throw new Error(`the views file has no view "${name}" (dump_act_one_views)`);
    return change(structuredClone(views[name]));
  };
  const step = (v, id) => v.steps.find((s) => s.id === id);
  const likely = (v, id) => { Object.assign(step(v, id), { state: 'done', source: 'likely' }); return v; };
  /** What a "probably done" row says, from its parts: the boss's name, "done?", and the action
   *  after the kill (the clause after ", ", capitalised) when there is one. */
  const likelyText = (row) => {
    const last = row.parts.findLastIndex((p) => p.style === 'boss');
    const rest = row.parts.slice(last + 1).filter((p) => p.style !== 'reward');
    const boss = row.parts.filter((p) => p.style === 'boss').map((p) => p.text).join('');
    if (!rest[0]?.text.startsWith(', ')) return boss + ' done?';
    const action = [rest[0].text.slice(2), ...rest.slice(1).map((p) => p.text)].join('');
    return boss + ' done? ' + action.charAt(0).toUpperCase() + action.slice(1);
  };
  /** A row's reward, as the route words it. */
  const rewardOf = (v, id) => step(v, id)?.parts.find((p) => p.style === 'reward')?.text ?? null;
  const allDone = (v) => { v.steps.forEach((s) => Object.assign(s, { state: 'done', source: s.source ?? 'log' })); return v; };
  const open = (v, id) => { Object.assign(step(v, id), { state: step(v, id).tracked === false ? 'manual' : 'open', source: null }); return v; };
  const here = (v, id) => { step(v, id).tickedHere = true; return v; };
  /** The view as before any tick made in this stay (a replay's view may carry `tickedHere`,
   *  `lastSeen`, `lastSeenByHand` and `changedUnseen`). */
  const notHere = (v) => { for (const row of v.steps) row.tickedHere = false; v.lastSeen = null; v.lastSeenByHand = false; v.changedUnseen = false; return v; };
  /** The rows' guide line counts in a view, read on the page before the state's own view is shown again. */
  const linesAt = (name, ids, change) => `linesIn(${js(view(name, change))}, ${js(ids)})`;

  return [
    { name: '01-zone', note: 'The Grelwood, first visit; locked; the settings as a new install has them. Check: locked the header is the name, the levels and the lock; no zone name of data/routes wraps with two-digit levels; unlocked the lock stays where it was',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const buttons = [...document.querySelectorAll('#drag button')].filter((b) => getComputedStyle(b).display !== 'none');
        if (buttons.length !== 1 || buttons[0].id !== 'lock') fail('locked, the header has buttons other than the lock: ' + buttons.map((b) => b.id));
        const lock = document.querySelector('#lock').getBoundingClientRect();
        const wrapped = [];
        for (const zone of ${js(zoneNames)}) {
          previewTracker({ zone: { ...zone, level: 52 }, areaLevel: 52, level: 50, currentArea: zone.id, inZone: true, character: 'Hero',
            recognizedCharacter: null, characters: ['Hero'], legacyAvailable: false, identityNote: '', visit: 0, log: { connected: true, path: null, message: '' }, steps: [] });
          if (document.querySelector('.zone').classList.contains('wrap')) wrapped.push(zone.name);
        }
        if (wrapped.length) fail('locked, these names wrap with "lvl 52": ' + wrapped.join(', '));
        previewStatus(${js(status(true))});
        if (!shown('#settings-toggle')) fail('unlocked, no gear');
        const after = document.querySelector('#lock').getBoundingClientRect();
        if (after.left !== lock.left || after.top !== lock.top) fail('the lock moved when unlocked');` },
    { name: '02-zone-bright', note: 'The same over bright ground (sand)',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'bright' },
    { name: '03-zone-optional', note: 'The same with "Optional content" on',
      view: view('04-G1_4'), status: 'locked', settings: { ...defaults, 'optional-content': true }, backdrop: 'dark' },
    { name: '04-boss-probably-done', note: 'Areagne quiet for 30 s (by hand: source "likely"). Check: "<boss> done?" and the action after the kill when the row has one, the reward\'s name kept, one line high (Areagne; Lachlann, Ignagduk, Blackjaw and Tavakai with an action)',
      view: view('04-G1_4', (v) => likely(v, 'kill-areagne')), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const look = (v, id) => {
          previewTracker(v);
          const line = rowOf(id).querySelector('.line');
          const text = line.querySelector('.text');
          return { text: text.textContent, side: line.querySelector('.side')?.textContent ?? '', height: line.getBoundingClientRect().height,
            lineHeight: parseFloat(getComputedStyle(text).lineHeight) };
        };
        for (const [open, quiet, id, reward, expected] of ${js([
          ['04-G1_4', 'kill-areagne'], ['16-G1_7-said1', 'kill-lachlann'], [fromRoute('azak-bog', 36), 'kill-ignagduk'],
          [fromRoute('machinarium', 36), 'kill-blackjaw'], [fromRoute('heart-of-the-tribe', 52), 'kill-tavakai'],
        ].map(([from, id]) => {
          const base = typeof from === 'string' ? view(from) : structuredClone(from);
          return [base, likely(structuredClone(base), id), id, rewardOf(base, id), likelyText(step(base, id))];
        }))}) {
          const [a, b] = [look(open, id), look(quiet, id)];
          if (b.text !== expected) fail(id + ': the row says "' + b.text + '", not "' + expected + '"');
          if ((reward !== null && !b.side.includes(reward)) || b.side !== a.side) fail(id + ': the reward reads "' + b.side + '" probably done, "' + a.side + '" open');
          if (b.height > b.lineHeight + 0.5) fail(id + ': ' + b.height + ' px high, one line is ' + b.lineHeight);
        }` },
    { name: 'n19-talk-probably-done', note: 'The Encampment, Renly\'s quest gone from the game\'s quest tracker (by hand: source "likely"): absence is no proof, so the talk is "probably done". Check: "Talk to Renly done?", his name in its colour, the reward kept, one line high; locked, the row takes the click that confirms it',
      view: view('02-G1_town', (v) => likely(v, 'talk-renly')), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const look = () => { const line = rowOf('talk-renly').querySelector('.line'); const text = line.querySelector('.text');
          return { text: text.textContent, side: line.querySelector('.side')?.textContent ?? '', npc: getComputedStyle(text.querySelector('.npc')).color,
            height: line.getBoundingClientRect().height, lineHeight: parseFloat(getComputedStyle(text).lineHeight), locked: line.dataset.lockedClick }; };
        previewTracker(${js(view('02-G1_town'))});
        const open = look();
        previewTracker(${js(view('02-G1_town', (v) => likely(v, 'talk-renly')))});
        const quiet = look();
        if (quiet.text !== 'Talk to Renly done?') fail('the row says "' + quiet.text + '"');
        if (!rowOf('talk-renly').classList.contains('likely')) fail('not shown as probably done');
        if (quiet.side !== open.side || !quiet.side.includes(${js(rewardOf(view('02-G1_town'), 'talk-renly'))})) fail('the reward reads "' + quiet.side + '", open "' + open.side + '"');
        if (quiet.npc !== open.npc) fail('the name is ' + quiet.npc + ', open ' + open.npc);
        if (quiet.height > quiet.lineHeight + 0.5) fail(quiet.height + ' px high, one line is ' + quiet.lineHeight);
        if (quiet.locked !== 'true') fail('locked, the row takes no click: it cannot be confirmed');` },
    { name: '05-long-name', note: 'Cemetery of the Eternals: a long zone name, seven rows',
      view: view('12-G1_7'), status: 'locked', settings: defaults, backdrop: 'dark' },
    { name: '06-town', note: 'Clearfell Encampment, fourth visit (after Freythorn). Check: a town shows no level',
      view: view('19-G1_town'), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        levelIs('none', null);
        if (shown('#zone-level')) fail('a level in a town');` },
    { name: '07-level-target', note: 'Ogham Manor at level 12 (by hand: the level; the replay has 14), under the level target of its level line. Check: the level under by the target, the same with "Zone guide" off',
      view: view('26-G1_15', (v) => { v.level = 12; return v; }), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        levelIs('under', /^Reach level \\d+ first$/);
        const note = document.querySelector('#level-note').textContent;
        const toggle = document.querySelector('#zone-guide-enabled');
        toggle.click();
        if (toggle.checked || document.querySelector('#route .hint')) fail('"Zone guide" did not go off');
        levelIs('under', new RegExp('^' + note + '$'));
        toggle.click();` },
    { name: '08-zone-done', note: 'The Red Vale with every row done (by hand)',
      view: view('07-G1_5', allDone), status: 'locked', settings: defaults, backdrop: 'dark' },
    { name: '09-zone-done-unfolded', note: 'The same after a click on "quests completed"',
      view: view('07-G1_5', allDone), status: 'locked', settings: defaults, backdrop: 'dark',
      after: `document.querySelector('#route .summary .line').click()` },
    { name: '10-menus', note: 'Outside a zone (the menus, a loading screen); no character yet. Check: the app name and nothing else',
      view: idle, status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (document.querySelector('.zone').textContent !== 'Leveling batonge') fail('not the app name');
        for (const s of ['#character-display', '#route', '#zone-guide', '#log-problem', '#save-problem', '#reader-problem', '#action-error']) if (shown(s) && document.querySelector(s).textContent.trim()) fail(s + ' shows');` },
    { name: '11-no-checklist', note: 'A zone without a checklist (by hand: no zone; areaLevel 52 from the log, level 50). Check: its line and both levels',
      view: { ...idle, inZone: true, character: 'Hero', currentArea: 'G5_1', areaLevel: 52, level: 50, identityNote: 'Tracking: Hero' },
      status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (document.querySelector('#route .route-status')?.textContent !== 'No checklist for this zone yet.') fail('no "No checklist for this zone yet."');
        if (document.querySelector('#zone-level').textContent !== 'lvl 52' || !shown('#zone-level')) fail('level: ' + document.querySelector('#zone-level').textContent);
        levelIs('good', /^Right level for this area$/);` },
    { name: '12-no-character', note: 'In a zone before the character is known (the replay\'s view with no character). Check: one line, no rows',
      view: view('04-G1_4', (v) => { v.character = null; v.level = null; v.identityNote = idle.identityNote; return v; }),
      status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (document.querySelector('#character-display').textContent !== 'Character not known yet') fail('no "Character not known yet"');
        if (document.querySelectorAll('#route .step').length || shown('#zone-guide')) fail('rows or zone lines without a character');` },
    { name: '13-unlocked', note: 'Unlocked: the top bar takes the mouse',
      view: view('04-G1_4'), status: 'unlocked', settings: defaults, backdrop: 'dark' },
    { name: '14-settings', note: 'Unlocked, Settings open (on Linux: the app watches the game). Check: "Hide when game is off screen" only with watchesGame; the menu opaque, under the header, nothing else moved',
      view: view('04-G1_4', (v) => { v.identityNote = 'Tracking: Hero'; return v; }), status: 'unlocked', settings: defaults, backdrop: 'dark',
      after: `previewStatus(${js(status(true, { layerShell: true, watchesGame: true }))}); ${openMenu}`,
      check: `${fail}
        ${menuChecks}
        if (!shown('#auto-hide-row')) fail('watchesGame: no "Hide when game is off screen"');
        if (shown('#character-hint')) fail('"Tracking: Hero" repeats the field');
        previewStatus(${js(status(true))});
        if (shown('#auto-hide-row')) fail('without watchesGame: "Hide when game is off screen" shows');
        const late = document.querySelector('#reader-problem'); late.textContent = 'Quest tracker not read'; late.hidden = false;
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        if (late.getBoundingClientRect().bottom > menu.getBoundingClientRect().top) fail('a problem shown while the menu is open is covered');` },
    { name: '15-problems', note: 'The log not found, a failed restart and a start error at once (by hand; not a state the app reaches: the tracker leaves the zone without the log)',
      view: view('04-G1_4', (v) => { v.log = { connected: false, path: null, message: 'Client.txt not found. Set POE2_CLIENT_LOG to its path.' }; return v; }),
      status: 'unlocked', settings: defaults, backdrop: 'dark',
      after: `previewRestart('', 'git pull: could not resolve host github.com');
        const start = document.querySelector('#start-error'); start.textContent = 'Start: tracker_state: the tracker is not running'; start.hidden = false;
        ${openMenu}`,
      check: `${fail}
        ${menuChecks}
        document.querySelector('#restart').click();
        if (shown('#settings')) fail('"Update and restart" leaves the menu open over its progress line');` },
    { name: '16-guides-off', note: '"Zone guide" and "Layout guide" off: the rows alone',
      view: view('04-G1_4'), status: 'locked', settings: { ...defaults, 'zone-guide': false, 'layout-guide': false }, backdrop: 'dark' },
    { name: '17-act2', note: 'Act 2, Halani Gates (from its route file): guide lines, no way drawn (Act 1 only)',
      view: fromRoute('halani-gates', 19), status: 'locked', settings: defaults, backdrop: 'bright' },
    { name: '18-act2-optional', note: 'Act 2, Traitor\'s Passage with "Optional content" on (from its route file). Check: the arrow on Balbala',
      view: fromRoute('traitors-passage', 18), status: 'locked', settings: { ...defaults, 'optional-content': true }, backdrop: 'bright',
      check: `${fail}
        if (document.querySelector('#route .step.heading')?.dataset.id !== 'kill-balbala') fail('the arrow is not on Kill Balbala');` },

    { name: 'n01-input-areas-cemetery', note: 'The Cemetery back from the Mausoleum and the Tomb (both ticked there, nothing ticked here), locked: the input areas outlined. Check: no guide line and no row the app ticked inside one; the ring is not passed, amber, with the lines it has at entry',
      view: view('16-G1_7'), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const expected = ${linesAt('12-G1_7', ['ancient-ruins'])};
        previewTracker(${js(view('16-G1_7'))});
        nowWithLines(['ancient-ruins'], expected);`,
      after: `${fail}
        previewInputAreas(true);
        const boxes = areas();
        const hints = [...document.querySelectorAll('#route .hint')];
        if (!hints.length) fail('no guide lines to check');
        for (const hint of hints) if (boxes.some((a) => hits(a, hint.getBoundingClientRect()))) fail('a guide line takes clicks: ' + hint.textContent);
        const ticked = [...document.querySelectorAll('#route .line[data-locked-click="false"]')];
        if (!ticked.length) fail('no row the app ticked');
        for (const line of ticked) if (boxes.some((a) => hits(a, line.getBoundingClientRect()))) fail('a row the app ticked takes clicks: ' + line.textContent);
        if (boxes.length < 2) fail('no row takes clicks')` },
    { name: 'n02-double-click', note: 'The Grelwood, locked: a double click on "Take the waypoint" (a click-only row). Check: that row only is ticked',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'dark',
      after: `${fail}
        return (async () => {
          const box = document.querySelector('#route .step[data-id="grelwood-waypoint"] .line').getBoundingClientRect();
          const [x, y] = [box.left + 40, box.top + 10];
          document.elementFromPoint(x, y).closest('button').click();
          await wait(40);
          document.elementFromPoint(x, y)?.closest('button')?.click();
          await wait(40);
          const done = [...document.querySelectorAll('#route .step.done')].map((r) => r.dataset.id).join();
          if (done !== 'grelwood-waypoint') fail('the double click ticked: ' + (done || 'nothing'));
        })()` },
    { name: 'n03-log-lost-locked', note: 'The game log not found, locked: the real idle state (inZone false). Check: the line shows, and goes when the log is back',
      view: { ...idle, log: { connected: false, path: null, message: 'Client.txt not found. Set POE2_CLIENT_LOG to its path.' } },
      status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (!shown('#log-problem') || document.querySelector('#log-problem').textContent !== 'Game log not found') fail('no "Game log not found" while locked');
        if (shown('#settings')) fail('Settings open while locked');
        previewTracker(${js(idle)});
        if (shown('#log-problem')) fail('the line stays with the log back');` },
    { name: 'n20-progress-not-saved', note: 'The Grelwood, locked, the last save failed (by hand: notSaved; the tracker sets it when progress.json cannot be written). Check: "Progress not saved" under the header, with the rows; it goes with the next view that was saved',
      view: view('04-G1_4', (v) => { v.notSaved = true; return v; }), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (!shown('#save-problem') || document.querySelector('#save-problem').textContent !== 'Progress not saved') fail('no "Progress not saved" while locked');
        if (!document.querySelectorAll('#route .step').length) fail('the rows went with the line');
        const line = document.querySelector('#save-problem').getBoundingClientRect();
        if (line.top < document.querySelector('#drag').getBoundingClientRect().bottom || line.bottom > document.querySelector('#route').getBoundingClientRect().top) fail('the line is not between the header and the rows');
        previewTracker(${js(view('04-G1_4'))});
        if (shown('#save-problem')) fail('the line stays after a save that worked');` },
    { name: 'n21-quest-tracker-not-read', note: 'The Grelwood, locked, the quest tracker\'s reader cannot start (by hand: questNotRead; quest_screen::Health sets it). Check: "Quest tracker not read: English OCR not installed" under the header, with the rows; without a reason the short line alone; it goes with the first view after a good read',
      view: view('04-G1_4', (v) => { v.questNotRead = 'English OCR not installed'; return v; }), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const line = document.querySelector('#reader-problem');
        if (!shown('#reader-problem') || line.textContent !== 'Quest tracker not read: English OCR not installed') fail('no "Quest tracker not read" with its reason while locked');
        if (!document.querySelectorAll('#route .step').length) fail('the rows went with the line');
        const box = line.getBoundingClientRect();
        if (box.top < document.querySelector('#drag').getBoundingClientRect().bottom || box.bottom > document.querySelector('#route').getBoundingClientRect().top) fail('the line is not between the header and the rows');
        previewTracker(${js(view('04-G1_4', (v) => { v.questNotRead = ''; return v; }))});
        if (line.textContent !== 'Quest tracker not read') fail('no short line without a reason');
        previewTracker(${js(view('04-G1_4'))});
        if (shown('#reader-problem')) fail('the line stays after a good read');` },
    { name: 'n04-failed-tick-locked', note: 'The Grelwood, locked: a click on "Take the waypoint" failed (the preview\'s toggle_step fails). Check: the line shows below the list, the clicked row does not move, and the line goes with the next view',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'dark',
      after: `${fail}
        previewToggle({ fail: 'toggle_step: could not save progress.json: permission denied' });
        const line = rowOf('grelwood-waypoint').querySelector('.line');
        window.clickedTop = line.getBoundingClientRect().top;
        line.click();
        return new Promise((r) => setTimeout(r, 50))`,
      check: `${fail}
        const top = rowOf('grelwood-waypoint').querySelector('.line').getBoundingClientRect().top;
        if (Math.abs(top - window.clickedTop) > 0.5) fail('the clicked row moved ' + (top - window.clickedTop) + ' px when the line showed');
        if (!shown('#action-error') || !document.querySelector('#action-error').textContent.includes('permission denied')) fail('no line for the failed click');
        previewToggle({});
        previewTracker(${js(view('04-G1_4'))});
        if (shown('#action-error')) fail('the line stays with the next view');` },
    { name: 'n05-unplanned-visit', note: 'The Grelwood on a visit the route does not plan (by hand: visit one past its last). Check: its line',
      view: view('09-G1_4', (v) => { v.visit = 2; v.steps.forEach((s) => { if (s.visit === 0) Object.assign(s, { state: 'done', source: s.source ?? 'log' }); }); return v; }),
      status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (document.querySelector('#route .route-status')?.textContent !== 'Nothing to do here.') fail('no "Nothing to do here."');` },
    { name: 'n06-level-unknown', note: 'The Riverbank at the start: a known character whose level is not seen yet (by hand: level null). Check: the level of the zone without a state, the note says when theirs shows; locked, the level is an input area',
      view: view('01-G1_1', (v) => { v.level = null; return v; }), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        levelIs('none', /^Your level shows after your first level-up$/);
        if (!levelTakesMouse()) fail('locked, the level takes no mouse: no hover for an unknown level');
        const chip = document.querySelector('#zone-level');
        if (!/^lvl \\d+$/.test(chip.textContent) || !chip.classList.contains('unknown')) fail('not the level of the zone, unknown: "' + chip.textContent + '"');` },
    { name: 'n07-fold', note: 'The fold reached: more than 9 rows in one visit (by hand: every required row of the Clearfell Encampment in one visit, the first three done). Check: "3 done" and "+N more"',
      view: view('02-G1_town', (v) => {
        v.steps = route('encampment.json').steps.filter((s) => s.kind === 'objective' && !s.optional).map((s, i) => ({
          id: s.id, kind: s.kind, parts: s.parts, optional: false, target: null, visit: 0, tracked: !!s.trigger,
          state: i < 3 ? 'done' : s.trigger ? 'open' : 'manual', source: i < 3 ? 'log' : null,
        }));
        v.visit = 0;
        return v;
      }), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const summaries = [...document.querySelectorAll('#route .summary')].map((s) => s.textContent);
        if (summaries[0] !== '3 done' || !/^\\+\\d+ more$/.test(summaries[1] ?? '')) fail('fold lines: ' + summaries.join(' | '));` },
    { name: 'n08-grelwood-back', note: 'The Grelwood back from the Grim Tangle, found first (the replay\'s view after "Grim Tangle WP" was logged; by hand: Areagne still open). Its tick was made in the Grim Tangle: nothing passed. Check: the waypoint and Areagne amber with the lines they have at entry; no way drawn: back by the waypoint or on foot, where the player stands is not known',
      view: view('06-G1_4', (v) => open(v, 'kill-areagne')), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        if (document.querySelector('#guide-drawing svg')?.dataset.you) fail('a way drawn from a place the player may not be at');
        const expected = ${linesAt('04-G1_4', ['grelwood-waypoint', 'kill-areagne'])};
        previewTracker(${js(view('06-G1_4', (v) => open(v, 'kill-areagne')))});
        nowWithLines(['grelwood-waypoint', 'kill-areagne'], expected);` },
    { name: 'n14-passed-ring', note: 'The Cemetery with the Memorial Gate opened in this stay (tickedHere): the ring, still to do, is passed. Check: a grey ring (the marker of a later row), its guide lines and its reward\'s colour as when not passed',
      view: view('16-G1_7-said1', (v) => here(v, 'memorial-gate')), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        const look = (id) => { const row = rowOf(id); return { lines: lines(id), reward: getComputedStyle(row.querySelector('.reward')).color, mark: row.querySelector('.mark').innerHTML }; };
        previewTracker(${js(view('16-G1_7-said1', notHere))});
        const before = look('ancient-ruins');
        if (rowOf('ancient-ruins').classList.contains('passed')) fail('passed without a tick made here');
        previewTracker(${js(view('16-G1_7-said1', (v) => here(v, 'memorial-gate')))});
        const row = rowOf('ancient-ruins');
        if (!row.classList.contains('passed') || row.classList.contains('now')) fail('the ring is not passed after the gate ticked here');
        const later = rowOf('enter-hunting-grounds');
        if (later.classList.contains('now')) fail('the row after the arrow is now');
        const markColour = (r) => getComputedStyle(r.querySelector('.mark')).color;
        if (markColour(row) !== markColour(later)) fail('the marker is ' + markColour(row) + ', on a later row ' + markColour(later));
        if (markColour(row) === markColour(rowOf('kill-lachlann'))) fail('the marker is amber');
        if (row.querySelector('.mark').innerHTML === later.querySelector('.mark').innerHTML) fail('an arrow, not a ring');
        const after = look('ancient-ruins');
        if (after.lines !== before.lines) fail(after.lines + ' guide lines passed, ' + before.lines + ' not');
        if (after.reward !== before.reward) fail('the reward is ' + after.reward + ' passed, ' + before.reward + ' not');
        if (after.reward === getComputedStyle(row.querySelector('.text')).color) fail('the reward has the colour of the text');` },
    { name: 'n09-restart-running', note: 'Unlocked, the restart running (the restart-status event): its progress in the panel, "Update and restart" greyed in Settings',
      view: view('04-G1_4'), status: 'unlocked', settings: defaults, backdrop: 'dark',
      after: `previewRestart('Building the new version…', null); document.querySelector('#settings-toggle').click()`,
      check: `${fail}
        if (!shown('#restart-status') || !document.querySelector('#restart').disabled) fail('no progress, or the item not greyed');` },
    { name: 'n10-reset-armed', note: 'Settings open, "Reset progress" clicked once: armed',
      view: view('04-G1_4'), status: 'unlocked', settings: defaults, backdrop: 'dark',
      after: `document.querySelector('#settings-toggle').click(); document.querySelector('#reset-progress').click()` },
    { name: 'n11-shortcut-recording', note: 'Settings open, the show/hide shortcut being recorded',
      view: view('04-G1_4'), status: 'unlocked', settings: defaults, backdrop: 'dark',
      after: `document.querySelector('#settings-toggle').click(); document.querySelector('#shortcut').click()` },
    { name: 'n13-tick-next', note: 'Settings open, "Tick next" set to F8 and View + Up, "Undo" to F9 and View + Down. Check: each shown beside its name; F8 ticks the first open row (as a click: "manual"), and again the next one; F9 takes back the last, then the one before',
      view: view('04-G1_4'), status: 'unlocked', settings: defaults, backdrop: 'dark',
      after: `previewStatus(${js(status(true, { tickShortcut: 'F8', tickButtons: 'View + Up', undoShortcut: 'F9', undoButtons: 'View + Down' }))}); ${openMenu}`,
      check: `${fail}
        const caps = [...document.querySelectorAll('#tick-shortcut, #tick-buttons, #undo-shortcut, #undo-buttons')].map((b) => b.textContent);
        if (caps.join('|') !== 'F8|View + Up|F9|View + Down') fail('the keycaps read ' + caps.join('|'));
        const open = () => [...document.querySelectorAll('#route .step.objective')].filter((row) => !row.classList.contains('done')).map((row) => row.dataset.id);
        const before = open();
        const press = async (key) => {
          document.dispatchEvent(new KeyboardEvent('keydown', { key, code: key, bubbles: true }));
          await new Promise((r) => setTimeout(r, 50));
        };
        await press('F8');
        if (open()[0] !== before[1]) fail('F8 did not tick ' + before[0] + ': open ' + open().join(','));
        await press('F8');
        if (open()[0] !== before[2]) fail('F8 again did not tick ' + before[1]);
        await press('F9');
        if (open()[0] !== before[1]) fail('F9 did not take back ' + before[1] + ': open ' + open().join(','));
        await press('F9');
        if (open().join() !== before.join()) fail('F9 again did not take back ' + before[0] + ': open ' + open().join(','));
        await press('F9');
        if (open().join() !== before.join()) fail('F9 with nothing to take back changed ' + open().join(','));` },
    { name: 'n12-click-pending', note: 'The Grelwood, locked, a click on "Take the waypoint" while the app has not answered yet (the preview\'s toggle_step answers after 1.5 s): the clicked line\'s rectangle shielded (dashed). Check: the rectangle is an input area while the call is pending and for the click guard\'s time, a second click there ticks nothing, and it is released afterwards; the same with an answer quicker than the guard',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'dark',
      after: `${fail}
        previewInputAreas(true);
        previewToggle({ delay: 1500 });
        const line = rowOf('grelwood-waypoint').querySelector('.line');
        window.clickedAt = performance.now();
        line.click();
        window.clickedBox = line.getBoundingClientRect().toJSON();
        if (!line.disabled) fail('the clicked line is not disabled');
        if (!shielded(window.clickedBox)) fail('the clicked line is no input area while the call is pending');
        const [x, y] = [window.clickedBox.left + 40, window.clickedBox.top + 10];
        document.elementFromPoint(x, y)?.closest('button')?.click();
        if (rowOf('grelwood-waypoint').classList.contains('done')) fail('the second click ticked something');`,
      check: `${fail}
        const until = async (from, ms) => wait(Math.max(0, from + ms - performance.now()));
        await until(window.clickedAt, 1000);
        if (!shielded(window.clickedBox)) fail('released after the guard while the call is still pending');
        await until(window.clickedAt, 1650);
        if (!rowOf('grelwood-waypoint').classList.contains('done')) fail('not ticked after the answer');
        if (document.querySelectorAll('#route .step.done').length !== 1) fail('more than one row ticked');
        if (document.querySelector('#input-areas [data-shield]')) fail('not released after the answer');
        // The answer quicker than the guard: the shield stays for the guard's time.
        previewTracker(${js(view('04-G1_4'))});
        previewToggle({ delay: 50 });
        const line = rowOf('grelwood-waypoint').querySelector('.line');
        const at = performance.now();
        line.click();
        const box = line.getBoundingClientRect().toJSON();
        await until(at, 250);
        if (!rowOf('grelwood-waypoint').classList.contains('done')) fail('a quick answer: not ticked');
        if (!shielded(box)) fail('a quick answer: released within the guard time');
        document.elementFromPoint(box.left + 40, box.top + 10)?.closest('button')?.click();
        await wait(100);
        if (!rowOf('grelwood-waypoint').classList.contains('done')) fail('a second click within the guard unticked the row');
        await until(at, 700);
        if (document.querySelector('#input-areas [data-shield]')) fail('a quick answer: not released after the guard');
        previewToggle({});` },
    { name: 'n15-level-good', note: 'The Grelwood at level 3 (area 4, the replay\'s view): the right level. Check: good, and locked the level is no input area; the level the game logged wins over the route\'s',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'bright',
      check: `${fail}
        levelIs('good', /^Right level for this area$/);
        if (levelTakesMouse()) fail('locked, the level takes the mouse for "Right level for this area"');
        previewTracker(${js(view('04-G1_4', (v) => { v.areaLevel = 9; return v; }))});
        if (document.querySelector('#zone-level').textContent !== 'lvl 9') fail('the level is "' + document.querySelector('#zone-level').textContent + '", not the logged 9 (the route says 4)');
        levelIs('under', /^6 levels under this area/);` },
    { name: 'n16-level-under-band', note: 'The Red Vale (area 5) at level 1 (by hand: the level; no level line there): under the area by more than the full-XP band. Check: under, with the gap; locked, the level is an input area',
      view: view('07-G1_5', (v) => { v.level = 1; return v; }), status: 'locked', settings: defaults, backdrop: 'bright',
      check: `${fail}
        levelIs('under', /^4 levels under this area: less XP, harder monsters$/);
        if (!levelTakesMouse()) fail('locked, the level takes no mouse: no hover for "under"');` },
    { name: 'n17-level-over', note: 'Clearfell (area 2) at level 7 (by hand: the level): over the area by more than the band. Check: over, with the gap; locked, the level is an input area',
      view: view('03-G1_2', (v) => { v.level = 7; return v; }), status: 'locked', settings: defaults, backdrop: 'dark',
      check: `${fail}
        levelIs('over', /^5 levels over this area: less XP here$/);
        if (!levelTakesMouse()) fail('locked, the level takes no mouse: no hover for "over"');` },
    { name: 'n18-level-note', note: 'The Red Vale at level 1 as n16, the level hovered: the note on show (previewLevelNote). Check: one line over the panel, inside its box, the panel\'s height unchanged; a hover shows and hides it; locked, the level is an input area',
      view: view('07-G1_5', (v) => { v.level = 1; return v; }), status: 'locked', settings: defaults, backdrop: 'dark',
      after: `${fail}
        const panel = document.querySelector('.panel');
        window.panelBefore = panel.getBoundingClientRect().toJSON();
        previewLevelNote(true);`,
      check: `${fail}
        const panel = document.querySelector('.panel').getBoundingClientRect();
        const note = document.querySelector('#level-note');
        if (!shown('#level-note')) fail('the note does not show');
        if (panel.height !== window.panelBefore.height) fail('the panel is ' + panel.height + ' px high with the note, ' + window.panelBefore.height + ' without');
        const box = note.getBoundingClientRect();
        if (box.left < panel.left || box.right > panel.right || box.bottom > panel.bottom) fail('the note leaves the panel');
        if (box.top < document.querySelector('#drag').getBoundingClientRect().bottom) fail('the note is not under the header');
        if (note.scrollWidth > note.clientWidth || box.height > parseFloat(getComputedStyle(note).lineHeight) + 8) fail('the note is not one line');
        previewInputAreas(true);
        const levels = document.querySelector('#zone-level').getBoundingClientRect();
        if (!areas().some((a) => hits(a, levels))) fail('locked, the level is no input area: no hover');
        previewLevelNote(false);
        if (shown('#level-note')) fail('the note stays without a hover');
        document.querySelector('#zone-level').dispatchEvent(new MouseEvent('mouseenter'));
        if (!shown('#level-note')) fail('a hover does not show the note');
        document.querySelector('#zone-level').dispatchEvent(new MouseEvent('mouseleave'));
        if (shown('#level-note')) fail('the note stays after the hover');` },
    { name: 'n13-restart-failed', note: 'The Grelwood, a failed restart (the restart-status event). Check: the line stays with a view of the same zone and goes at the next zone entry',
      view: view('04-G1_4'), status: 'locked', settings: defaults, backdrop: 'dark',
      after: `previewRestart('', 'git pull: could not resolve host github.com')`,
      check: `${fail}
        const line = () => shown('#restart-status') && document.querySelector('#restart-status').classList.contains('problem');
        if (!line()) fail('no line for the failed restart');
        previewTracker(${js(view('04-G1_4-killed'))});
        if (!line()) fail('the line went without a zone entry');
        previewTracker(${js(view('05-G1_6'))});
        if (shown('#restart-status')) fail('the line stays after the next zone entry');` },
  ];
}

/** The zones with a way (data/guides/act<N>-ways.json). */
const ways = readWays().zones;

/**
 * One state per view of the replay, locked, as the player would see it (`--every-view`). The
 * first view of each stay in a zone (the views of one zone entry: `07-G1_5`, `07-G1_5-said1`)
 * checks the whole stay: nothing jumps, so the way has one height in every view of it, and a zone
 * entered with a talk first (the Riverbank, the Cemetery) shows its way at once, not from the
 * first row with a place on.
 */
export function everyView(views) {
  const names = Object.keys(views);
  const stay = (name) => name.replace(/-(said|killed)\d*$/, '');
  return names.map((name) => {
    const state = { name, note: 'a view of the replay', view: views[name], status: 'locked', settings: defaults, backdrop: 'dark' };
    const same = names.filter((other) => stay(other) === stay(name));
    if (same[0] !== name) return state;
    const first = views[name].steps.find((step) => step.kind === 'objective' && step.state !== 'done');
    const talkFirst = Boolean(ways[views[name].zone?.id] && first?.id.startsWith('talk-'));
    state.check = `${fail}
      const height = () => { const box = document.querySelector('#guide-drawing'); return box.hidden ? 0 : Math.round(box.getBoundingClientRect().height); };
      const heights = [];
      for (const v of ${js(same.map((other) => views[other]))}) { previewTracker(v); heights.push(height()); }
      if (new Set(heights).size > 1) fail('the way changes height within the stay: ' + heights.join(', ') + ' px');
      if (${talkFirst} && !heights[0]) fail('entered with a talk first: no way at once');`;
    return state;
  });
}
