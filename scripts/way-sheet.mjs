// Every way of an act on one page, to look at the drawings (data/guides/act<N>-ways.json, drawn by
// src/guide-way.ts with the panel's stylesheet): per zone, just entered, then each row with a place
// to do now in turn (the rows before it done, the player last seen at the one before), and once
// more with optional rows hidden where the zone has any.
//
//   node scripts/way-sheet.mjs 2 /tmp/act2.html        (no act: every act)
//   chromium --headless=new --hide-scrollbars --window-size=1700,<height> --screenshot=/tmp/act2.png /tmp/act2.html
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import ts from 'typescript';
import { readWays } from './zone-layout.mjs';

/** The views the sheet draws of one zone, [caption, WayState]: just entered, then each row with a
 *  place to do now in turn (the rows before it done, the player last seen at the one before), and
 *  once more with optional rows hidden. scripts/guide-way.test.mjs walks the same views. */
export function sheetViews(way, route) {
  const byId = new Map(route.steps.map((step, at) => [step.id, { ...step, at }]));
  const placed = way.stops.flatMap((stop) => stop.steps).sort((a, b) => byId.get(a).at - byId.get(b).at);
  const text = (id) => byId.get(id).parts.filter((part) => part.style !== 'reward').map((part) => part.text).join('');
  const state = (current, done, now, seen, cameFrom) => ({
    current: (id) => current.includes(id), lit: (id) => now.includes(id), done: (id) => done.includes(id),
    style: (id) => { const styles = byId.get(id).parts.map((part) => part.style); return styles.includes('boss') ? 'boss' : styles.includes('npc') ? 'npc' : null; },
    seen, unseen: false, cameFrom,
  });
  const views = [];
  const walk = (current, note) => current.forEach((id, k) => views.push([
    `${note}${k ? `now: ${text(id)}` : `entered · now: ${text(id)}`}`,
    state(current, current.slice(0, k), [id], k ? current[k - 1] : null, way.from),
  ]));
  walk(placed, '');
  const required = placed.filter((id) => !byId.get(id).optional);
  if (required.length < placed.length) walk(required, 'optional off · ');
  return views;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();

async function main() {
  const [act, out = 'ways.html'] = process.argv.slice(2);
  const source = readFileSync(new URL('../src/guide-way.ts', import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } });
  const { waySvg, wayDrawable } = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);

  const routes = {};
  const routesDir = new URL('../data/routes/', import.meta.url);
  for (const name of readdirSync(routesDir)) {
    const route = JSON.parse(readFileSync(new URL(name, routesDir), 'utf8'));
    routes[route.zone.id] = route;
  }
  const esc = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const files = readWays().files.filter((file) => !act || String(file.act) === act);

  const cards = [];
  /** The drawing with ids of its own: this page holds many drawings, the panel one. */
  let drawings = 0;
  const own = (svg) => { drawings += 1; return svg.replace(/(id="|url\(#)([\w-]+)/g, `$1$2-${drawings}`); };
  let rows = 0;
  for (const file of files) {
    for (const [zone, way] of Object.entries(file.zones)) {
      const route = routes[zone];
      const views = sheetViews(way, route);
      cards.push(`<h2>${zone} ${esc(route.zone.name)} <small>${esc(way.entrance)}</small></h2><div class="row">${views.map(([caption, s]) =>
        `<figure><figcaption>${esc(caption)}</figcaption><div class="guide-drawing">${wayDrawable(way, s) ? own(waySvg(way, s)) : '<p>no drawing: fewer than two places on show</p>'}</div></figure>`).join('')}</div>`);
      rows += Math.ceil(views.length / 5);
    }
    for (const [zone, why] of Object.entries(file.without)) cards.push(`<h2>${zone} ${esc(routes[zone]?.zone.name ?? '')} <small>no drawing: ${esc(why)}</small></h2>`);
  }
  writeFileSync(out, `<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="${new URL('../src/style.css', import.meta.url)}">
<style>html, body { background: #23222c !important; overflow: auto !important; height: auto !important; margin: 0; padding: 8px 16px; color: #efeaff; }
h2 { font-size: 14px; margin: 14px 0 6px; } h2 small { color: #a7a1bf; font-weight: 400; margin-left: 8px; }
.row { display: flex; flex-wrap: wrap; gap: 10px; } figure { margin: 0; width: 320px; background: rgb(13 12 18 / .9); border-radius: 8px; padding: 6px 14px 8px; box-sizing: border-box; }
figcaption { font-size: 11px; color: #a7a1bf; margin-bottom: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } figure p { font-size: 11px; color: #a7a1bf; height: 143px; margin: 0; }</style>
${cards.join('\n')}`);
  console.log(`${out}: ${cards.length} zones; a window about 1700 x ${200 + rows * 200 + cards.length * 40} shows all of it`);
}
