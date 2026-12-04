// Renders the panel's named states (scripts/panel-states.mjs) with headless Chromium, each to
// <outdir>/<name>.png on a 380x720 canvas at 2x (the panel at its real size), and runs their page
// checks. It fails on a page exception, a console error or a failed check. Not part of
// `node --test scripts/`: it needs Chromium and the page served in a plain browser.
//
// The views come from the tracker itself (in src-tauri):
//   BATONGA_VIEWS_OUT=<views.jsonl> cargo test dump_act_one_views -- --ignored
// Serve the page (`npm run dev`, or `npx vite --host 127.0.0.1 --port <port> --strictPort`), then:
//   node scripts/render-views.mjs <views.jsonl> <outdir> [url] [--port=<debug port>]
//     [--dark=<image>] [--bright=<image>] [--only=<name>,...] [--every-view]
// The backdrops are plain colours (dark, sand) unless an image is given. --every-view also
// renders every view of the replay, locked, as the player would see it.
import { readFileSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { resolve } from 'node:path';
import { everyView, panelStates } from './panel-states.mjs';

const args = process.argv.slice(2);
const flag = (name) => args.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
const [viewsFile, out, url = 'http://127.0.0.1:1420/'] = args.filter((arg) => !arg.startsWith('--'));
if (!viewsFile || !out) throw new Error('usage: render-views.mjs <views.jsonl> <outdir> [url] [--port=] [--dark=] [--bright=] [--only=] [--every-view]');
const views = Object.fromEntries(readFileSync(viewsFile, 'utf8').split('\n').filter(Boolean)
  .map((line) => JSON.parse(line)).map(({ name, view }) => [name, view]));
const only = (flag('only') ?? '').split(',').filter(Boolean);
const states = [...panelStates(views), ...(args.includes('--every-view') ? everyView(views) : [])]
  .filter((state) => !only.length || only.includes(state.name));
const image = (file) => `url(data:image/jpeg;base64,${readFileSync(file).toString('base64')}) 0 0 / cover`;
const backdrops = {
  dark: flag('dark') ? image(flag('dark')) : '#23252a',
  bright: flag('bright') ? image(flag('bright')) : '#cbb38a',
};
mkdirSync(out, { recursive: true });

const port = Number(flag('port') ?? 9351);
const profile = `${resolve(out)}/.profile`;
const chrome = spawn('chromium', ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, '--hide-scrollbars', 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let target;
for (let i = 0; i < 50 && !target; i++) {
  await sleep(200);
  try { target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === 'page'); } catch { /* not up yet */ }
}
if (!target) { chrome.kill(); throw new Error(`no headless Chromium on port ${port}`); }
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let seq = 0;
const waiting = new Map();
const problems = [];
ws.addEventListener('message', (m) => {
  const d = JSON.parse(m.data);
  if (d.id && waiting.has(d.id)) { waiting.get(d.id)(d); waiting.delete(d.id); return; }
  if (d.method === 'Runtime.exceptionThrown') problems.push(`exception: ${d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text}`);
  if (d.method === 'Runtime.consoleAPICalled' && ['error', 'assert'].includes(d.params.type)) problems.push(`console.${d.params.type}: ${d.params.args.map((a) => a.value ?? a.description).join(' ')}`);
});
const send = (method, params = {}) => new Promise((res, rej) => {
  const id = ++seq;
  waiting.set(id, (d) => (d.error ? rej(new Error(`${method}: ${d.error.message}`)) : res(d.result)));
  ws.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (expression) => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description?.split('\n')[0] ?? 'evaluation failed');
  return r.result.value;
};
/** Page code (a state's `after` or `check`) as an async function body: a throw is a failed check. */
const run = async (code) => {
  try { await evaluate(`(async () => { ${code}\n })()`); } catch (error) { problems.push(String(error.message)); }
};
await send('Page.enable');
await send('Runtime.enable');
const W = 380, H = 720, pad = 16;
await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 2, mobile: false });
const status = (interactive) => ({ visible: true, interactive, toggleShortcut: 'Ctrl+Space', shortcutError: null, lastError: null, layerShell: false });
await send('Page.navigate', { url }); await sleep(900);
let bad = 0;
for (const state of states) {
  problems.length = 0;
  await evaluate(`localStorage.clear(); ${Object.entries(state.settings ?? {}).map(([k, v]) => `localStorage.setItem(${JSON.stringify(k)}, ${JSON.stringify(String(v))});`).join(' ')} 1`);
  await send('Page.navigate', { url }); await sleep(1000);
  await evaluate(`(() => { const s = document.body.style; s.padding = '${pad}px'; s.minHeight = '100vh'; s.background = ${JSON.stringify(backdrops[state.backdrop ?? 'dark'])}; return 1; })()`);
  await evaluate(`previewStatus(${JSON.stringify(status(state.status === 'unlocked'))}); previewTracker(${JSON.stringify(state.view)}); 1`);
  if (state.after) await run(state.after);
  await sleep(300);
  const box = await evaluate(`(() => { const b = [...document.querySelectorAll('.panel, #settings:not([hidden])')].map((e) => e.getBoundingClientRect()); return { h: Math.ceil(Math.max(...b.map((r) => r.bottom))) }; })()`);
  const shot = await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: W, height: H, scale: 1 } });
  writeFileSync(`${out}/${state.name}.png`, Buffer.from(shot.data, 'base64'));
  if (state.check) await run(state.check);
  if (problems.length) bad += 1;
  console.log(state.name, `content ${box.h}px of ${H}`, box.h > H ? 'CUT' : '', state.check || state.after ? 'checked' : '', problems.length ? `FAILED: ${problems.join(' | ')}` : 'ok');
}
ws.close();
chrome.kill();
await sleep(300);
rmSync(profile, { recursive: true, force: true });
console.log(`${states.length} states, ${bad} failed`);
process.exit(bad ? 1 : 0);
