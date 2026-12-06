import { guideFor, setPreviewGuide, type ZoneGuide } from './zone-guides';
import { wayDrawable, waySvg, type Way } from './guide-way';
import { kindOf, levelTargets, shownHints, type Hint, type HintContext } from './hints';
import { clickGuard, confirmedClick, twoStep } from './two-step';
import { rewardNodes } from './rewards';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { emit, listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import './style.css';
import { headerLevel, headingStep, logProblem, nowSteps, panelMode, passedSteps, readerProblem, saveProblem, takesClickLocked } from './checklist';
import { recognizeScreen, learnKnownCharacters, matchKey, type OcrFrame, type KnownCharacter } from './character-screen.mjs';

interface Status {
  visible: boolean;
  /** The app can tell whether the game is on screen (Linux, the layer surface): only then is
   *  "Hide when game is off screen" a choice. Missing (an older app): false. */
  watchesGame?: boolean;
  /** false = locked: click-through except the lock and the rows a click may change (`inputAreas`). */
  interactive: boolean;
  toggleShortcut: string;
  /** "Tick next" and "Undo" (`Action`): each one's key and controller buttons ("View + Up");
   *  null: not set. */
  tickShortcut?: string | null;
  tickButtons?: string | null;
  undoShortcut?: string | null;
  undoButtons?: string | null;
  /** The action whose controller buttons are being set. */
  settingButtons?: Action | null;
  shortcutError: string | null;
  lastError: string | null;
  /** Wayland layer surface: moved with move_overlay_by instead of window dragging. */
  layerShell: boolean;
}

/** What a key or the controller's buttons do to the list on show besides show/hide: "Tick next"
 *  ticks its first open row, "Undo" takes back the last row ticked by hand. */
type Action = 'tick' | 'undo';
const ACTIONS: Action[] = ['tick', 'undo'];

interface StepPart { text: string; style?: string }
interface StepView {
  id: string; kind: string; parts: StepPart[]; optional: boolean;
  /** The compass target this step stands for, if any. */
  target: string | null;
  state: 'done' | 'open' | 'manual' | 'note';
  /** What ticked it: "log", "screen", "implied", "manual", or "likely" (a boss quiet for 30 s,
   *  or the row's quest gone from the game's quest tracker: done but unconfirmed; a click
   *  confirms it). */
  source: string | null;
  /** false: the app cannot tick this row by itself here (a click or an implied tick only). */
  tracked?: boolean;
  /** Which visit to the zone the step belongs to. */
  visit: number;
  /** Listed from an earlier visit because it is still to do (rules 5 and 6 of "Visits");
   *  missing: false. Never passed (`passedSteps`). */
  carried?: boolean;
  /** The app ticked it (not a click) since the player last entered this zone, not by the
   *  entry itself; missing: false. Only such a tick passes the rows before it (`passedSteps`). */
  tickedHere?: boolean;
}
interface TrackerView {
  /** The zone's checklist: null in a zone without a route. */
  zone: { id: string; name: string; level: number } | null;
  /** The level of the area the player is in, from the log's zone-entry line, route or not.
   *  Missing (an older app): unknown. */
  areaLevel?: number | null;
  /** The area entered from (`G1_2`); null or missing when unknown (the first zone after a start
   *  or a login). */
  cameFrom?: string | null;
  /** The row the player was last seen at in this stay (a log line, a watched change on the quest
   *  tracker or a tick by hand, by time); null or missing when none since the zone was entered.
   *  The way puts the player there. */
  lastSeen?: string | null;
  /** `lastSeen` is a row ticked by hand, not seen by the game: the way's triangle is hollow. */
  lastSeenByHand?: boolean;
  /** A row of this zone changed in this stay since the player was last seen (or since the
   *  entry) by something that does not show where they are (an untick, a "likely" kill, a map
   *  tick, a catch-up reading of the quest tracker): where they stand is not known. */
  changedUnseen?: boolean;
  /** The character's level, from its last level-up line; null until one was seen. */
  level?: number | null;
  currentArea: string | null;
  inZone: boolean;
  character: string | null;
  recognizedCharacter: string | null;
  characters: string[];
  legacyAvailable: boolean;
  identityNote: string;
  steps: StepView[];
  /** The visit under way: only its steps are listed. */
  visit: number;
  log: { connected: boolean; path: string | null; message: string };
  /** The last save of the progress failed: "Progress not saved" until one works. Missing: false. */
  notSaved?: boolean;
  /** The quest tracker's reader is failing: "Quest tracker not read", with this reason where it
   *  names the fix (else empty). Null or missing: the reader is fine. */
  questNotRead?: string | null;
}

interface MinimapView {
  enabled: boolean;
  visible: boolean;
  message: string;
  player: [number, number] | null;
}

/** The layout the app recognised: its paths and exits in the map's screen axes. */
interface LayoutPicture {
  known: boolean; id: string; share: number; sure: boolean; candidates: number; noFit: boolean; fromPath: boolean;
  /** Exits: name, place, and whether this is the place (false: one of its possible places). */
  paths: [number, number][][]; exits: [string, [number, number], boolean][]; player: [number, number] | null;
  /** Other places the layout marks: "boss", "campsite", "bridge". */
  places: [string, [number, number]][];
}
/** The stitched map of the current zone visit, scaled to a cols x rows grid. */
interface LayoutView {
  area: string;
  seed: number | null;
  part: number;
  frames: number;
  matched: number;
  cols: number;
  rows: number;
  walls: [number, number][];
  trail: [number, number][];
  player: [number, number];
  pois: { kind: string; label: string; x: number; y: number }[];
  guide: GuideView | null;
  /** Only the needle is new: keep the map drawn. */
  light: boolean;
  /** The recognised layout (full views only). */
  layout?: LayoutPicture;
}

/** The compass needle (drawn in its own window): the way to the step's target. */
interface GuideView {
  variant: string;
  targetKind: string;
  target: string;
  /** Screen direction: 0 = right, 90 = down. */
  degrees: number | null;
  source: 'estimated' | 'rough' | 'unconfirmed';
  /** Minimap cells. */
  distance: number;
  /** 0-1: how sure the needle is. */
  confidence: number;
}

const icon = (paths: string) => `<svg viewBox="0 0 24 24" aria-hidden="true">${paths}</svg>`;
const LOCKED = icon('<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>');
const UNLOCKED = icon('<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.75-1.4"/>');
const GEAR = icon('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>');
/** Step markers: an arrow in front of an open step the app ticks by itself, a hollow ring in
 *  front of one it cannot (a click ticks it), a tick when done. Amber for the rows to do now
 *  (`nowSteps`), grey for later and passed rows. */
const mark = (path: string) => `<svg viewBox="0 0 12 12" aria-hidden="true"><path d="${path}"/></svg>`;
const STEP_ARROW = mark('M1.5 6h8M6.2 2.6 9.6 6 6.2 9.4');
const STEP_HOLLOW = mark('M9.4 6a3.4 3.4 0 1 1-6.8 0a3.4 3.4 0 1 1 6.8 0z');
const STEP_DONE = mark('M2 6.5 4.8 9.2 10 3.2');

// Working copy; final application name and status wording are in the scope TODO.
const APP_NAME = 'Leveling batonge';
const COMPLETED_MESSAGE = 'quests completed';
document.body.className = 'overlay';
document.body.dataset.inZone = 'false';
document.querySelector<HTMLElement>('#app')!.innerHTML = `
  <section class="panel" aria-label="Campaign guide">
    <header id="drag">
      <span class="zone">${APP_NAME}</span>
      <!-- The zone's level in a chip coloured by the character's level against it (levelState);
           hovered, one line under the header says why (#level-note, over the panel). -->
      <span class="zone-level" id="zone-level" hidden></span>
      <p class="level-note" id="level-note" role="tooltip" hidden></p>
      <!-- Locked: the lock alone. Unlocked: the gear appears left of it; the lock never moves. -->
      <div class="header-actions">
        <button id="settings-toggle" class="icon" type="button" title="Settings" aria-label="Settings" aria-expanded="false" aria-controls="settings">${GEAR}</button>
        <button id="lock" class="icon" type="button"></button>
      </div>
    </header>
    <div class="problems">
      <p class="problem" id="log-problem" role="alert" hidden></p>
      <p class="problem" id="save-problem" role="alert" hidden></p>
      <p class="problem" id="reader-problem" role="alert" hidden></p>
      <p class="restart-status" id="restart-status" role="status" hidden></p>
      <p class="problem" id="start-error" role="alert" hidden></p>
    </div>
    <p id="character-display" class="character-display" role="status" hidden></p>
    <div class="route" id="route"></div>
    <div class="zone-guide" id="zone-guide" hidden>
      <ul class="guide-general" id="guide-general"></ul>
      <div class="guide-drawing" id="guide-drawing"></div>
    </div>
    <div class="layout-pick" id="layout-pick" hidden>
      <p class="layout-name" id="layout-name"></p>
      <canvas id="layout-canvas" width="584" height="400"></canvas>
    </div>
    <div class="minimap" id="minimap" hidden>
      <canvas id="minimap-canvas" width="300" height="260"></canvas>
    </div>
    <!-- A failed action (a row click, Reset): below the list, so the row just clicked stays put. -->
    <p class="problem action-error" id="action-error" role="alert" hidden></p>
    <div class="version" title="App version: goes up with every update">v${__APP_VERSION__}</div>
  </section>
  <!-- Settings, by use: what the list shows; look and keys; when it hides; the character;
       the rare actions. No tooltip explains how the app works. -->
  <div id="settings" class="dropdown" aria-label="Settings" hidden>
    <label class="row"><span>Optional content</span><input id="optional-content" type="checkbox" /></label>
    <label class="row"><span>Zone guide</span><input id="zone-guide-enabled" type="checkbox" /></label>
    <label class="row"><span>Layout guide</span><input id="layout-guide-enabled" type="checkbox" /></label>
    <label class="row radar-only"><span>Compass (parked)</span><input id="compass-enabled" type="checkbox" /></label>
    <label class="row radar-only"><span>Map preview</span><input id="map-preview" type="checkbox" /></label>
    <hr />
    <label class="row"><span>Opacity</span><input id="opacity" type="range" min="10" max="90" value="25" /><output id="opacity-value" for="opacity">25%</output></label>
    <div class="row"><span>Show / hide</span><button id="shortcut" class="keycap" type="button" title="Click, then press a new shortcut"></button></div>
    <div class="row keys"><span>Tick next</span><button id="tick-shortcut" class="keycap key" type="button" title="Click, then press a key; Delete clears it"></button><button id="tick-buttons" class="keycap pad" type="button" title="Click, then hold buttons on the controller; Delete clears them"></button></div>
    <div class="row keys"><span>Undo</span><button id="undo-shortcut" class="keycap key" type="button" title="Click, then press a key; Delete clears it"></button><button id="undo-buttons" class="keycap pad" type="button" title="Click, then hold buttons on the controller; Delete clears them"></button></div>
    <p id="shortcut-error" class="warning" hidden></p>
    <hr />
    <!-- Only where the app can tell whether the game is on screen (Status.watchesGame). -->
    <label class="row" id="auto-hide-row" hidden><span>Hide when game is off screen</span><input id="auto-hide" type="checkbox" checked /></label>
    <hr />
    <form id="character-form" class="character-form">
      <label for="character-name">Character</label>
      <input id="character-name" list="characters" maxlength="80" autocomplete="off" placeholder="Character name" />
      <datalist id="characters"></datalist>
      <button id="use-character" type="submit">Use character</button>
      <label id="legacy-option" class="legacy-option" hidden><input id="import-legacy" type="checkbox" />Use previous saved progress</label>
      <p id="character-hint" class="character-hint" hidden></p>
    </form>
    <label class="row"><span>Always show character name</span><input id="show-character-name" type="checkbox" checked /></label>
    <hr />
    <button id="reset-progress" class="item" type="button">Reset progress</button>
    <button id="restart" class="item" type="button">Update and restart</button>
    <button id="quit" class="item" type="button">Quit</button>
    <p id="log-warning" class="warning" hidden></p>
  </div>`;

const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const settings = $('#settings');
const settingsToggle = $('#settings-toggle');
const lockButton = $<HTMLButtonElement>('#lock');
const shortcutButton = $<HTMLButtonElement>('#shortcut');
/** Each action's key and controller-buttons keycaps in Settings. */
const actionKey = (action: Action) => $<HTMLButtonElement>(`#${action}-shortcut`);
const actionPad = (action: Action) => $<HTMLButtonElement>(`#${action}-buttons`);
const keyOf = (next: Status, action: Action) => (action === 'tick' ? next.tickShortcut : next.undoShortcut) ?? null;
const buttonsOf = (next: Status, action: Action) => (action === 'tick' ? next.tickButtons : next.undoButtons) ?? null;
const optionalContent = $<HTMLInputElement>('#optional-content');
let status: Status | undefined;
/** The key being set: Show / hide's or an action's. */
let recording: 'toggle' | Action | null = null;

const shortcutLabel = (accelerator: string) =>
  accelerator.split('+').map((key) => key.replace(/^Key(?=.)/, '').replace(/^Digit(?=.)/, '')).join(' + ');

function showMessage(selector: string, message: string | null) {
  const element = $(selector);
  element.textContent = message ?? '';
  element.hidden = !message;
}

function render(next: Status) {
  status = next;
  document.body.dataset.interactive = String(next.interactive);
  lockButton.innerHTML = next.interactive ? UNLOCKED : LOCKED;
  lockButton.title = next.interactive ? 'Lock' : 'Unlock';
  lockButton.setAttribute('aria-label', lockButton.title);
  lockButton.setAttribute('aria-pressed', String(!next.interactive));
  syncStepControls();
  markHeading();
  if (!next.interactive) setSettingsOpen(false);
  // The gear comes and goes with the lock: the name has more or less room.
  measureName();
  if (recording !== 'toggle') shortcutButton.textContent = shortcutLabel(next.toggleShortcut);
  for (const action of ACTIONS) {
    const key = keyOf(next, action);
    if (recording !== action) actionKey(action).textContent = key ? shortcutLabel(key) : 'Key';
    const setting = next.settingButtons === action;
    actionPad(action).classList.toggle('recording', setting);
    actionPad(action).textContent = setting ? 'Hold buttons…' : buttonsOf(next, action) ?? 'Controller';
  }
  $('#auto-hide-row').hidden = !next.watchesGame;
  showMessage('#shortcut-error', next.shortcutError);
  // A failed action shows until the next status or view arrives without one.
  showMessage('#action-error', next.lastError);
  syncInput();
}

/** A checklist longer than this is folded: done steps become one line, later ones "+N more". */
const MAX_ROWS = 9;
/** Open steps shown while folded. */
const MAX_OPEN = 6;
/** Unfolded by a click on the summary line (to untick a hidden step). A completed zone's
 *  "quests completed" line unfolds its steps the same way, so a wrong tick can be undone. */
let unfolded = false;
let lastTracker: TrackerView | null = null;
/** The rows listed now, in order (this visit's, after the optional filter): the bright arrow
 *  is chosen among them. */
let listedSteps: StepView[] = [];
/** Rows the player walked past (`passedSteps`): out of the now block (a grey ring), otherwise
 *  as any open row. */
let passedIds = new Set<string>();

/** A click on a row within this many ms of the last is the second half of a double click, or
 *  lands on the row that moved up under the pointer: ignored (`rowClick`). For as long, and
 *  while the app has not answered, the rectangle the clicked line had stays an input area that
 *  does nothing (`clickShields`), so that second click never reaches the game. */
const ROW_CLICK_GUARD_MS = 600;
const rowClick = clickGuard(ROW_CLICK_GUARD_MS);
/** The rectangles of rows just clicked, kept as input areas that do nothing (`inputAreas`). */
const clickShields = new Set<DOMRect>();
/** Shields the line's rectangle for the guard's time; the returned function says the app has
 *  answered. Released when both are over, and the input areas sent again. */
function shieldClick(line: HTMLElement): () => void {
  const rect = line.getBoundingClientRect();
  clickShields.add(rect);
  let waiting = 2;
  const release = () => {
    waiting -= 1;
    if (waiting > 0) return;
    clickShields.delete(rect);
    syncInput();
  };
  setTimeout(release, ROW_CLICK_GUARD_MS);
  return release;
}
/** Ticks or unticks a row (`toggle_step`). The browser preview, without the app, flips it in
 *  the view on show, so a design check can click; it answers as `previewToggle` says: after
 *  `delay` ms, with `fail` as the error when set. */
let previewToggleAnswer: { delay?: number; fail?: string | null } = {};
function toggleStep(id: string): Promise<TrackerView> {
  if (isTauri() || !lastTracker) return invoke<TrackerView>('toggle_step', { id });
  const view: TrackerView = structuredClone(lastTracker);
  const step = view.steps.find((entry) => entry.id === id);
  if (step) Object.assign(step, step.state === 'done' && step.source !== 'likely' ? { state: 'open', source: null } : { state: 'done', source: 'manual' });
  const { delay = 0, fail = null } = previewToggleAnswer;
  return new Promise((resolve, reject) => setTimeout(() => (fail ? reject(fail) : resolve(view)), delay));
}

/**
 * A row: its first line (marker, text, reward) and under it the zone guide's lines. Only the
 * first line is a button: the guide lines never take a click (`inputAreas`).
 */
function stepRow(step: StepView) {
  const row = document.createElement('div');
  // "Probably done" (a boss quiet for 30 s, or the row's quest gone from the quest tracker):
  // ticked, not struck out, until a click confirms it.
  const likely = step.state === 'done' && step.source === 'likely';
  const passed = passedIds.has(step.id);
  row.className = `step ${step.kind} ${step.state}${likely ? ' likely' : ''}${step.optional ? ' optional' : ''}${passed ? ' passed' : ''}`;
  row.dataset.id = step.id;
  if (step.tracked === false) row.dataset.tracked = 'false';
  if (step.target) row.dataset.target = step.target;
  const line = document.createElement(step.kind === 'objective' ? 'button' : 'div');
  line.className = 'line';
  if (line instanceof HTMLButtonElement) {
    line.type = 'button';
    line.setAttribute('aria-pressed', String(step.state === 'done'));
    // Locked, only a row a click may change takes the mouse: open, "probably done" or ticked by hand.
    line.dataset.lockedClick = String(takesClickLocked(step));
    line.addEventListener('click', () => {
      if (!rowClick()) return;
      // Disabled until the app answers; its rectangle shielded meanwhile and for the guard's
      // time, so the second click of a double click lands on the panel, not in the game.
      const answered = shieldClick(line);
      line.disabled = true;
      syncInput();
      void toggleByHand(step.id).catch((error) => {
        showMessage('#action-error', String(error));
        syncStepControls();
      }).finally(answered);
    });
  }
  // The first line: marker, text (wraps under itself), reward and "optional" on the right.
  const marker = document.createElement('span');
  marker.className = 'mark';
  if (step.kind === 'objective') marker.innerHTML = step.state === 'done' ? STEP_DONE : step.tracked === false ? STEP_HOLLOW : STEP_ARROW;
  const text = document.createElement('span');
  text.className = 'text';
  const side = document.createElement('span');
  side.className = 'side';
  for (const part of step.parts) {
    if (part.style === 'reward') {
      side.append(...rewardNodes(part.text));
      continue;
    }
    const span = document.createElement('span');
    span.textContent = part.text;
    if (part.style) span.className = part.style;
    text.append(span);
  }
  if (likely) {
    // "Probably done": the boss's name and "done?" ("Areagne done?") in place of the row's text,
    // then the action after the kill when the row has one (the clause after ", ": "Ignagduk
    // done? Use Skull"); a place ("at the hut") goes. The reward as on an open row; shorter
    // than the text, so the row keeps its lines. A row without a boss keeps its text, "done?"
    // after it.
    const boss = Array.from(text.querySelectorAll('.boss'));
    if (boss.length) {
      const after = Array.from(text.children).slice(Array.from(text.children).indexOf(boss[boss.length - 1]) + 1);
      const action = document.createElement('span');
      action.className = 'action';
      if (after[0]?.textContent?.startsWith(', ')) {
        const first = after[0].textContent.slice(2);
        after[0].textContent = first.charAt(0).toUpperCase() + first.slice(1);
        action.append(' ', ...after);
      }
      text.replaceChildren(...boss, ' ', tag('done?', 'unsure'), ...(action.textContent ? [action] : []));
    } else {
      text.append(' ', tag('done?', 'unsure'));
    }
  } else if (step.optional) {
    // Optional rows say so, after their reward.
    if (side.childElementCount) side.append(' · ');
    side.append(tag('optional', 'opt'));
  }
  line.append(marker, text);
  if (side.textContent) line.append(side);
  row.append(line);
  // The zone guide's lines for this row (the way, the boss, a level target, a tip), under it
  // while it is open (passed too: a wrong "passed" costs only the amber).
  if (step.state !== 'done' && guide && hintContext) {
    for (const hint of shownHints(guide.hints[step.id], hintContext)) row.append(hintLine(hint, 'span'));
  }
  return row;
}

function tag(text: string, className: string) {
  const span = document.createElement('span');
  span.className = className;
  span.textContent = text;
  return span;
}

/** One guide line, in its kind's look. */
function hintLine(hint: Hint, tag: 'span' | 'li') {
  const line = document.createElement(tag);
  line.className = `hint kind-${kindOf(hint)}`;
  line.textContent = hint.text;
  return line;
}

/** A muted line that stands for folded steps; a click (unlocked) unfolds or folds the list. */
function summaryRow(text: string, done: boolean, onClick = () => { unfolded = !unfolded; }) {
  const row = document.createElement('div');
  row.className = 'step summary';
  const line = document.createElement('button');
  line.type = 'button';
  line.className = 'line';
  const marker = document.createElement('span');
  marker.className = 'mark';
  if (done) marker.innerHTML = STEP_DONE;
  const label = document.createElement('span');
  label.className = 'text';
  label.textContent = text;
  line.append(marker, label);
  row.append(line);
  line.addEventListener('click', () => {
    onClick();
    if (lastTracker) renderTracker(lastTracker);
  });
  return row;
}

/** The guide of the zone on show (`zone-guides.ts`): the zone's own lines and the lines
 *  `stepRow` puts under the checklist rows. Null when "Zone guide" is off. */
let guide: ZoneGuide | null = null;
/** The same guide whether or not its lines are shown: the level's state reads its level targets
 *  (`renderHeader`), so the "Zone guide" switch does not change it. */
let guideData: ZoneGuide | null = null;
/** The zone's way (guide-way.ts). Null when "Layout guide" is off: the two are switched apart. */
let way: Way | null = null;
/** What the guide's conditions are evaluated against (hints.ts). */
let hintContext: HintContext | null = null;
function renderGuide(view: TrackerView) {
  const found = view.inZone ? guideFor(view.zone?.id) : null;
  guideData = found;
  guide = zoneGuide.checked ? found : null;
  way = layoutGuide.checked ? found?.way ?? null : null;
  hintContext = { level: view.level ?? null, steps: view.steps };
  $('#zone-guide').hidden = !guide && !way;
  // The zone's lines (in town: the errands) follow the level and the steps on every update.
  $('#guide-general').replaceChildren(...(guide ? shownHints(guide.general, hintContext) : []).map((hint) => hintLine(hint, 'li')));
}

/** The markup the way was last drawn with: an unchanged drawing is not drawn again. */
let drawnGuide = '';
/**
 * The way follows the rows: the places of the rows to do now (`nowSteps`) amber with the way to
 * them from where the player stands, later rows grey, done rows a dot, places of rows not listed
 * in this visit (optional content off) left out. Shown for the whole stay where at least two
 * places have rows listed (`wayDrawable`); none under a finished zone.
 */
function renderDrawing(now: Set<string>) {
  const view = lastTracker;
  const box = $('#guide-drawing');
  // No zone line on show and no way: no empty block under the rows.
  const hideEmpty = () => { if (box.hidden && !$('#guide-general').childElementCount) $('#zone-guide').hidden = true; };
  if (view && way && panelMode(view, optionalContent.checked) !== 'completed') {
    const listedNow = new Set(listedSteps.filter((step) => optionalContent.checked || !step.optional).map((step) => step.id));
    const byId = new Map(view.steps.map((step) => [step.id, step]));
    const wayState = {
      current: (id: string) => listedNow.has(id), lit: (id: string) => now.has(id),
      done: (id: string) => byId.get(id)?.state === 'done',
      style: (id: string) => {
        const styles = byId.get(id)?.parts.map((part) => part.style) ?? [];
        return styles.includes('boss') ? 'boss' as const : styles.includes('npc') ? 'npc' as const : null;
      },
      seen: view.lastSeen ?? null, byHand: view.lastSeenByHand === true, unseen: view.changedUnseen === true, cameFrom: view.cameFrom ?? null,
    };
    box.hidden = !wayDrawable(way, wayState);
    hideEmpty();
    // Our own data (data/guides): no outside text reaches this markup.
    const markup = box.hidden ? '' : waySvg(way, wayState);
    if (markup !== drawnGuide) {
      drawnGuide = markup;
      box.innerHTML = markup;
    }
    return;
  }
  box.hidden = true;
  hideEmpty();
}

function renderTracker(view: TrackerView) {
  if (lastTracker && (lastTracker.currentArea !== view.currentArea || lastTracker.character !== view.character || lastTracker.inZone !== view.inZone)) {
    unfolded = false;
    renderLayout(null);
  }
  const entered = view.inZone && view.currentArea !== lastTracker?.currentArea;
  lastTracker = view;
  document.body.dataset.inZone = String(view.inZone);
  // The log not connected: a short line on the panel, the full message (with the
  // POE2_CLIENT_LOG hint) in Settings. A failed action's line goes with a new view.
  showMessage('#log-problem', logProblem(view.log));
  showMessage('#save-problem', saveProblem(view));
  showMessage('#reader-problem', readerProblem(view));
  showMessage('#log-warning', view.log.connected ? null : view.log.message);
  showMessage('#action-error', null);
  // A failed restart's line goes at the next zone entry.
  if (restartFailed && entered) renderRestart('', null);
  renderCharacter(view);
  renderGuide(view);
  const rows: HTMLElement[] = [];
  // A zone's list covers every visit of the route; only this visit's steps are shown.
  // Speedrun (the default): optional steps are left out of the list.
  const wanted = optionalContent.checked ? view.steps : view.steps.filter((step) => !step.optional);
  const mode = panelMode(view, optionalContent.checked);
  // Only this visit's steps (owner, 2026-11-13: the count of other visits' steps is noise).
  const steps = wanted.filter((step) => step.visit === view.visit);
  passedIds = new Set(mode === 'checklist' ? passedSteps(steps) : []);
  // The level targets come from the zone's guide whether or not its lines are shown.
  const targets = mode === 'checklist' && guideData && hintContext
    ? levelTargets(steps.filter((step) => step.state !== 'done').map((step) => guideData?.hints[step.id]), guideData.general, hintContext)
    : [];
  renderHeader(view, targets);
  // The zone's lines and way go with the rows: none for a finished zone (its rows fold
  // into one line), outside a zone, or before the character is known (the character line
  // says so; rows without a character's ticks would mislead).
  if (mode !== 'checklist') $('#zone-guide').hidden = true;
  // A visit the route does not plan (the tracker's `visit` one past the last): nothing listed.
  const unplanned = mode === 'checklist' && !steps.some((step) => step.kind === 'objective');
  const message = mode === 'unknown-zone' ? 'No checklist for this zone yet.'
    : unplanned ? 'Nothing to do here.' : null;
  if (mode === 'completed' && !unfolded) {
    rows.push(summaryRow(COMPLETED_MESSAGE, true, () => { unfolded = true; }));
  }
  listedSteps = mode === 'checklist' || (mode === 'completed' && unfolded) ? steps : [];
  if (unplanned || (mode !== 'checklist' && !(mode === 'completed' && unfolded))) {
    if (message) {
      const line = document.createElement('p');
      line.className = 'route-status';
      line.role = 'status';
      line.textContent = message;
      rows.push(line);
    }
    $('#route').replaceChildren(...rows);
    markHeading();
    syncStepControls();
    return;
  }
  if (steps.length <= MAX_ROWS || unfolded) {
    rows.push(...steps.map(stepRow));
    if (unfolded) rows.push(summaryRow('Show less', false));
  } else {
    // Folded: the next open steps, each with the note in front of it; the rest as counts.
    const objectives = steps.filter((step) => step.kind === 'objective');
    const open = objectives.filter((step) => step.state !== 'done');
    const shown = new Set(open.slice(0, MAX_OPEN));
    // The row with the bright arrow is never folded away.
    const heading = open.find((step) => step.id === headingStep(steps, guideTarget, optionalContent.checked));
    if (heading) shown.add(heading);
    const done = objectives.length - open.length;
    if (done) rows.push(summaryRow(`${done} done`, true));
    steps.forEach((step, index) => {
      const next = step.kind === 'objective' ? step : steps.slice(index).find((later) => later.kind === 'objective');
      if (next && shown.has(next)) rows.push(stepRow(step));
    });
    if (open.length > shown.size) rows.push(summaryRow(`+${open.length - shown.size} more`, false));
  }
  $('#route').replaceChildren(...rows);
  markHeading();
  syncStepControls();
}

/**
 * The header: the zone's name and its level ("lvl 4") in a chip coloured by the character's
 * level against it (`levelState`: under, good, over), the reason in the note on hover. A long
 * name gives way (two smaller lines), the level never.
 */
function renderHeader(view: TrackerView, targets: number[]) {
  const zone = $('.zone');
  const named = view.inZone && view.zone !== null;
  zone.textContent = named ? view.zone!.name : APP_NAME;
  zone.title = named ? view.zone!.name : APP_NAME;
  const chip = $('#zone-level');
  chip.hidden = !view.inZone;
  if (view.inZone) {
    // The level the game logged ("Generating level N") is what it made; the route's number is
    // the fallback. A zone without a checklist (Acts 5-6 on league day) has the log's alone.
    const zoneLevel = view.areaLevel ?? view.zone?.level ?? null;
    // A town (G1_town …) has no monsters: no level to be right for.
    const town = (view.zone?.id ?? view.currentArea ?? '').endsWith('_town');
    const shown = headerLevel(zoneLevel, view.level ?? null, targets, town, !!view.character);
    chip.textContent = shown.text ?? '';
    chip.hidden = shown.text === null;
    chip.dataset.state = shown.state ?? 'none';
    chip.classList.toggle('unknown', shown.unknown);
    $('#level-note').textContent = shown.note ?? '';
  }
  showLevelNote();
  measureName();
}
/** The level's note, while the pointer is over it (or `previewLevelNote` forces it): one line
 *  laid over the panel under the header, so nothing moves. */
let levelHovered = false;
let levelNoteForced = false;
function showLevelNote() {
  const note = $('#level-note');
  note.hidden = !(levelHovered || levelNoteForced) || $('#zone-level').hidden || !note.textContent;
}
/** Locked, the level takes the mouse for the hover (`inputAreas`) only when the note says
 *  something to act on: under, over, or the character's level unknown. "Right level for this
 *  area" waits for an unlocked hover, so the chip does not swallow game clicks for nothing. */
function levelTakesHoverLocked() {
  const chip = $('#zone-level');
  if (chip.hidden || !$('#level-note').textContent) return false;
  return chip.dataset.state === 'under' || chip.dataset.state === 'over' || chip.classList.contains('unknown');
}
$('#zone-level').addEventListener('mouseenter', () => { levelHovered = true; showLevelNote(); });
$('#zone-level').addEventListener('mouseleave', () => { levelHovered = false; showLevelNote(); });
/** Measured on one line: a name that does not fit wraps onto two. Again whenever the header's
 *  buttons change (locked: the lock alone; unlocked: the gear too). */
function measureName() {
  const zone = $('.zone');
  zone.classList.remove('wrap');
  zone.classList.toggle('wrap', zone.scrollWidth > zone.clientWidth);
}

/** Where the compass points, as a step's target label; null when it has no target. */
let guideTarget: string | null = null;
/**
 * "Now" is one block, the same in the list and on the way (`nowSteps`): the open rows not
 * passed, from the first through the row with the bright arrow (`headingStep`: the first open
 * row the app ticks by itself, so a row only a click can tick does not hold it). Now rows are
 * amber: an arrow where the app ticks the row (or it has the arrow), a ring where only a click
 * does. Later rows keep the grey marker; passed rows a grey ring.
 */
function markHeading() {
  const heading = headingStep(listedSteps, guideTarget, optionalContent.checked);
  const now = new Set(nowSteps(listedSteps, heading));
  for (const row of Array.from(document.querySelectorAll<HTMLElement>('#route .step.objective'))) {
    const id = row.dataset.id ?? '';
    const isHeading = id === heading;
    row.classList.toggle('heading', isHeading);
    row.classList.toggle('now', now.has(id));
    if (row.classList.contains('done')) continue;
    const arrow = !row.classList.contains('passed') && (isHeading || row.dataset.tracked !== 'false');
    row.querySelector('.mark')!.innerHTML = arrow ? STEP_ARROW : STEP_HOLLOW;
  }
  renderDrawing(now);
}
function setGuideTarget(target: string | null) {
  if (target === guideTarget) return;
  guideTarget = target;
  markHeading();
}

/** A click on a step marks it done or not done (locked: see `inputAreas`); the arrow then
 *  heads for the first step that is still open. */
function syncStepControls() {
  document.querySelectorAll<HTMLButtonElement>('#route .step:not(.summary) button.line').forEach((line) => {
    line.disabled = !lastTracker?.inZone || !lastTracker.character;
  });
  syncInput();
}

// ---- Live minimap ----
const minimapBox = $('#minimap');
const minimapCanvas = $<HTMLCanvasElement>('#minimap-canvas');
let minimapTracking = false;
function renderMinimap(view: MinimapView) {
  // The radar parked (the app's `RADAR`): its settings are hidden.
  document.body.dataset.radar = String(view.enabled);
  minimapTracking = view.enabled && view.visible && view.player !== null;
  minimapBox.hidden = !view.enabled || !lastTracker?.inZone;
  // The preview is the map recorded so far: a frame without the player (a fight, the map
  // closed) leaves it as it is. Cleared here, it blinked: wiped up to 8 times a second and
  // drawn again with the next full view (the owner, 2026-11-12).
}

const POI_COLORS: Record<string, string> = { arrived: '#7fd18b', start: '#7fd18b', left: '#8edce8', npc: '#f2d36b' };
// ---- The recognised layout ----
const layoutBox = $('#layout-pick');
const layoutCanvas = $<HTMLCanvasElement>('#layout-canvas');
/** Draws the layout the app recognised under the checklist, or says that it does not
 *  know it yet. Up on screen is up on the in-game map. */
function renderPicture(picture: LayoutPicture | undefined) {
  layoutBox.hidden = !picture;
  if (!picture) return;
  const name = $('#layout-name');
  const context = layoutCanvas.getContext('2d');
  context?.clearRect(0, 0, layoutCanvas.width, layoutCanvas.height);
  layoutCanvas.hidden = !picture.known;
  if (!picture.known) {
    name.textContent = picture.noFit
      ? 'Layout not known: the exits seen fit none of the zone\'s layouts'
      : `Layout not known yet · ${picture.candidates} possible`;
    return;
  }
  name.textContent = picture.fromPath
    ? `Layout ${picture.id} · from your path (no two exits read)`
    : `Layout ${picture.id} · ${picture.sure ? 'sure' : `likely, ${Math.round(picture.share * 100)}%`}`;
  if (!context) return;
  const points = [...picture.paths.flat(), ...picture.exits.map(([, at]) => at), ...(picture.player ? [picture.player] : [])];
  const xs = points.map(([x]) => x), ys = points.map(([, y]) => y);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const pad = 40;
  const scale = Math.min((layoutCanvas.width - 2 * pad) / Math.max(x1 - x0, 1), (layoutCanvas.height - 2 * pad) / Math.max(y1 - y0, 1));
  const ox = (layoutCanvas.width - (x1 - x0) * scale) / 2, oy = (layoutCanvas.height - (y1 - y0) * scale) / 2;
  const at = ([x, y]: [number, number]): [number, number] => [ox + (x - x0) * scale, oy + (y - y0) * scale];
  context.lineCap = 'round';
  context.lineJoin = 'round';
  context.strokeStyle = picture.sure ? 'rgb(185 180 230 / .9)' : 'rgb(185 180 230 / .55)';
  context.lineWidth = 7;
  for (const path of picture.paths) {
    context.beginPath();
    path.forEach((point, i) => (i ? context.lineTo(...at(point)) : context.moveTo(...at(point))));
    context.stroke();
  }
  context.font = '600 20px "Segoe UI", system-ui, sans-serif';
  context.textAlign = 'center';
  // The boss's arena, the campsite and the bridges, under the exits.
  for (const [kind, point] of picture.places ?? []) {
    const [x, y] = at(point);
    if (kind === 'bridge') {
      context.fillStyle = 'rgb(239 233 255 / .7)';
      context.fillRect(x - 5, y - 5, 10, 10);
      continue;
    }
    context.fillStyle = kind === 'boss' ? '#e5484d' : '#7fd18b';
    context.beginPath();
    context.arc(x, y, 9, 0, Math.PI * 2);
    context.fill();
    context.fillStyle = kind === 'boss' ? '#ffb3b5' : '#c8f2cf';
    context.fillText(kind === 'boss' ? 'Boss' : 'Campsite', x, y + 30);
  }
  // An exit not yet seen with several possible places: hollow boxes, its name once and dim.
  const named = new Set<string>();
  for (const [exit, point, certain] of picture.exits) {
    const [x, y] = at(point);
    const labelX = Math.min(Math.max(x, 70), layoutCanvas.width - 70);
    const labelY = y > 40 ? y - 14 : y + 32;
    if (certain) {
      context.fillStyle = '#ff9a3c';
      context.fillRect(x - 7, y - 7, 14, 14);
      context.fillStyle = '#efe9ff';
      context.fillText(exit, labelX, labelY);
      continue;
    }
    context.strokeStyle = '#ff9a3c';
    context.lineWidth = 2;
    context.strokeRect(x - 6, y - 6, 12, 12);
    if (!named.has(exit)) {
      named.add(exit);
      context.fillStyle = 'rgba(239, 233, 255, 0.55)';
      context.fillText(`${exit}?`, labelX, labelY);
    }
  }
  if (picture.player) {
    const [x, y] = at(picture.player);
    context.fillStyle = '#ffd27a';
    context.beginPath();
    context.arc(x, y, 9, 0, Math.PI * 2);
    context.fill();
  }
}

/** The last full layout view, for drawing the map preview when it is switched on. */
let lastFullView: LayoutView | null = null;
/** What the panel last drew: a view that changes nothing is not drawn again (each redraw
 *  makes the compositor draw the overlay over the game anew). */
let drawnPicture = '';
let drawnPreview = '';
function renderLayout(view: LayoutView | null) {
  if (view && (!lastTracker?.inZone || view.area !== lastTracker.currentArea)) return;
  // With the compass parked the bright arrow marks the first open step, not its target.
  setGuideTarget(compassEnabled.checked ? view?.guide?.target || null : null);
  if (view?.light) return;
  const picture = JSON.stringify(view?.layout ?? null);
  if (picture !== drawnPicture) {
    drawnPicture = picture;
    renderPicture(view?.layout);
  }
  lastFullView = view;
  // The preview (up to 300x260 cells) is drawn only while it is shown.
  if (mapPreview.checked) drawPreview(view);
}
function drawPreview(view: LayoutView | null, force = false) {
  const drawn = view ? `${view.part}:${view.walls.length}:${view.trail.length}:${view.pois.length}:${view.player}` : '';
  if (drawn === drawnPreview && !force) return;
  drawnPreview = drawn;
  const context = minimapCanvas.getContext('2d');
  if (!context) return;
  context.clearRect(0, 0, minimapCanvas.width, minimapCanvas.height);
  if (!view) return;
  const scale = Math.min(minimapCanvas.width / view.cols, minimapCanvas.height / view.rows);
  context.fillStyle = '#b9b4e6';
  for (const [x, y] of view.walls) context.fillRect(x * scale, y * scale, Math.max(scale, 1.5), Math.max(scale, 1.5));
  if (view.trail.length > 1) {
    context.strokeStyle = 'rgb(255 138 42 / .45)';
    context.lineWidth = 1.5;
    context.beginPath();
    view.trail.forEach(([x, y], i) => (i ? context.lineTo(x * scale, y * scale) : context.moveTo(x * scale, y * scale)));
    context.stroke();
  }
  for (const poi of view.pois) {
    context.fillStyle = POI_COLORS[poi.kind] ?? '#fff';
    context.fillRect(poi.x * scale - 3, poi.y * scale - 3, 6, 6);
  }
  const [x, y] = view.player;
  if (view.guide && minimapTracking && view.guide.degrees !== null) {
    // The arrow's direction from the player, on the map.
    const r = (view.guide.degrees * Math.PI) / 180;
    context.strokeStyle = '#ffd27a';
    context.lineWidth = 2;
    context.beginPath();
    context.moveTo(x * scale, y * scale);
    context.lineTo(x * scale + Math.cos(r) * 40, y * scale + Math.sin(r) * 40);
    context.stroke();
  }
  context.fillStyle = '#ff8a2a';
  context.beginPath();
  context.arc(x * scale, y * scale, 4, 0, Math.PI * 2);
  context.fill();
}
/** The open menu hangs under the problem lines (and the restart's), so it covers none of them;
 *  with none shown, under the header (style.css `.dropdown`). */
function placeSettings() {
  const problems = $('.problems');
  if (!problems.offsetHeight) return settings.style.removeProperty('top');
  const below = problems.getBoundingClientRect().bottom - $('#app').getBoundingClientRect().top;
  settings.style.top = `${Math.ceil(below) + 6}px`;
}
function setSettingsOpen(open: boolean) {
  const wasOpen = !settings.hidden;
  if (open) placeSettings();
  settings.hidden = !open;
  if (!open) resetConfirm.disarm();
  settingsToggle.setAttribute('aria-expanded', String(open));
  syncInput();
  if (open || !wasOpen) return;
  stopRecording();
}

async function call(command: string, args?: Record<string, unknown>) {
  try { render(await invoke<Status>(command, args)); }
  catch (error) { showMessage('#action-error', String(error)); }
}

// ---- Opacity ----
const slider = $<HTMLInputElement>('#opacity');
function setOpacity(value: number) {
  const opacity = Number.isFinite(value) ? Math.min(90, Math.max(10, value)) : 25;
  document.documentElement.style.setProperty('--panel-opacity', String(opacity / 100));
  slider.value = String(opacity);
  $('#opacity-value').textContent = `${opacity}%`;
}
try { setOpacity(Number(localStorage.getItem('panel-opacity') ?? 25)); }
catch { setOpacity(25); }
slider.addEventListener('input', () => {
  setOpacity(slider.valueAsNumber);
  try { localStorage.setItem('panel-opacity', slider.value); } catch { /* Optional preference. */ }
});

// ---- Switches kept between starts ----
function stored(key: string, fallback: boolean) {
  try { return (localStorage.getItem(key) ?? String(fallback)) === 'true'; } catch { return fallback; }
}
function keep(key: string, value: boolean) {
  try { localStorage.setItem(key, String(value)); } catch { /* Optional preference. */ }
}
// Optional content: off is the speedrun default (optional steps not listed); on lists them and
// they count as required for the bright arrow (`headingStep`).
optionalContent.checked = stored('optional-content', false);
const showCharacterName = $<HTMLInputElement>('#show-character-name');
showCharacterName.checked = stored('show-character-name', true);
showCharacterName.addEventListener('change', () => {
  keep('show-character-name', showCharacterName.checked);
  if (lastTracker) renderCharacter(lastTracker);
});
const sendCompassOptional = () =>
  isTauri() && void invoke('set_compass_optional', { follow: optionalContent.checked }).catch(console.error);
optionalContent.addEventListener('change', () => {
  keep('optional-content', optionalContent.checked);
  sendCompassOptional();
  if (lastTracker) renderTracker(lastTracker);
});
const autoHide = $<HTMLInputElement>('#auto-hide');
autoHide.checked = stored('auto-hide', true);
const sendAutoHide = () => isTauri() && void invoke('set_auto_hide', { enabled: autoHide.checked }).catch(console.error);
autoHide.addEventListener('change', () => { keep('auto-hide', autoHide.checked); sendAutoHide(); });
// The compass is parked (roadmap, 2026-11-12): off unless switched on here. The compass
// window reads the same stored value at start and follows this event.
const compassEnabled = $<HTMLInputElement>('#compass-enabled');
compassEnabled.checked = stored('compass-enabled', false);
// Off, the app also hides the compass window and stops sending the needle every frame.
const sendCompassEnabled = () => {
  if (!isTauri()) return;
  void emit('compass-enabled', compassEnabled.checked).catch(console.error);
  void invoke('set_compass_enabled', { enabled: compassEnabled.checked }).catch(console.error);
};
compassEnabled.addEventListener('change', () => { keep('compass-enabled', compassEnabled.checked); sendCompassEnabled(); });
const mapPreview = $<HTMLInputElement>('#map-preview');
mapPreview.checked = stored('map-preview', false);
const zoneGuide = $<HTMLInputElement>('#zone-guide-enabled');
zoneGuide.checked = stored('zone-guide', true);
zoneGuide.addEventListener('change', () => {
  keep('zone-guide', zoneGuide.checked);
  if (lastTracker) renderTracker(lastTracker);
});
// Split from "Zone guide" (owner, 2026-12-04): starts as that setting was, so nothing changes.
const layoutGuide = $<HTMLInputElement>('#layout-guide-enabled');
layoutGuide.checked = stored('layout-guide', zoneGuide.checked);
layoutGuide.addEventListener('change', () => {
  keep('layout-guide', layoutGuide.checked);
  if (lastTracker) renderTracker(lastTracker);
});
const showMapPreview = () => { document.body.dataset.mapPreview = String(mapPreview.checked); };
showMapPreview();
mapPreview.addEventListener('change', () => {
  keep('map-preview', mapPreview.checked);
  showMapPreview();
  if (mapPreview.checked) drawPreview(lastFullView, true);
});

// ---- Shortcuts: Show / hide, Tick next, Undo ----
function acceleratorFrom(event: KeyboardEvent): string | null {
  if (['Control', 'Alt', 'Shift', 'Meta', 'OS'].includes(event.key)) return null;
  const mods = [event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift', event.metaKey && 'Super'].filter(Boolean);
  // A shortcut needs a modifier, except function keys, so plain typing in game isn't caught.
  if (!mods.length && !/^F\d{1,2}$/.test(event.code)) return null;
  return [...mods, event.code].join('+');
}
function stopRecording() {
  recording = null;
  for (const button of [shortcutButton, ...ACTIONS.map(actionKey)]) button.classList.remove('recording');
  if (status?.settingButtons) void call('set_buttons_mode', { action: null });
  else if (status) render(status);
}
function startRecording(which: 'toggle' | Action) {
  stopRecording();
  recording = which;
  const button = which === 'toggle' ? shortcutButton : actionKey(which);
  button.classList.add('recording');
  button.textContent = 'Press keys…';
  showMessage('#shortcut-error', null);
}
shortcutButton.addEventListener('click', () => startRecording('toggle'));
for (const action of ACTIONS) {
  actionKey(action).addEventListener('click', () => startRecording(action));
  actionPad(action).addEventListener('click', () => {
    stopRecording();
    showMessage('#shortcut-error', null);
    void invoke<Status>('set_buttons_mode', { action }).then(render).catch((error) => showMessage('#shortcut-error', String(error)));
  });
}
const settingKeys = (command: string, args: Record<string, unknown>) =>
  void invoke<Status>(command, args)
    .then((next) => { render(next); stopRecording(); })
    .catch((error) => { stopRecording(); showMessage('#shortcut-error', String(error)); });
document.addEventListener('keydown', (event) => {
  const clears = event.key === 'Delete' || event.key === 'Backspace';
  if (status?.settingButtons) {
    event.preventDefault();
    if (event.key === 'Escape') return stopRecording();
    if (clears) settingKeys('clear_buttons', { action: status.settingButtons });
    return;
  }
  if (recording) {
    event.preventDefault();
    if (event.key === 'Escape') return stopRecording();
    if (recording !== 'toggle' && clears) return settingKeys('set_action_shortcut', { action: recording, accelerator: null });
    const accelerator = acceleratorFrom(event);
    if (!accelerator) return;
    if (recording === 'toggle') settingKeys('set_toggle_shortcut', { accelerator });
    else settingKeys('set_action_shortcut', { action: recording, accelerator });
    return;
  }
  if (event.key === 'Escape') return setSettingsOpen(false);
  // While the overlay itself has focus the global shortcuts may not reach it.
  const pressed = acceleratorFrom(event)?.toLowerCase();
  if (status && pressed === status.toggleShortcut.toLowerCase()) {
    event.preventDefault();
    void call('set_visibility', { visible: false });
  } else {
    const action = status && ACTIONS.find((a) => pressed && pressed === keyOf(status!, a)?.toLowerCase());
    if (!action) return;
    event.preventDefault();
    act(action);
  }
});

/** An action, by its key or the controller's buttons (`panel-action`). */
function act(action: Action) {
  if (action === 'tick') tickNext();
  else undoTick();
}

/** Rows ticked by hand (a click, "Tick next"), the latest last: what "Undo" takes back. */
const handTicks: string[] = [];
/** A row clicked or ticked by "Tick next": kept as ticked by hand while it is, dropped once not. */
function noteHandTick(id: string, view: TrackerView) {
  const at = handTicks.indexOf(id);
  if (at >= 0) handTicks.splice(at, 1);
  const step = view.steps.find((entry) => entry.id === id);
  if (step?.state === 'done' && step.source === 'manual') handTicks.push(id);
  if (handTicks.length > 50) handTicks.shift();
}
/** Ticks or unticks a row by hand, as a click does. */
function toggleByHand(id: string): Promise<void> {
  return toggleStep(id).then((view) => { noteHandTick(id, view); renderTracker(view); });
}

/** "Tick next": the first open row of the list on show is ticked, as a click on it would.
 *  Nothing outside a zone's checklist. */
function tickNext() {
  if (!lastTracker || panelMode(lastTracker, optionalContent.checked) !== 'checklist') return;
  const next = listedSteps.find((step) => step.kind === 'objective' && step.state !== 'done');
  if (!next) return;
  void toggleByHand(next.id).catch((error) => showMessage('#action-error', String(error)));
}

/** "Undo": the row of this visit last ticked by hand is open again, as a click on it would make
 *  it; also when that tick finished the zone ("quests completed"). */
function undoTick() {
  const view = lastTracker;
  if (!view?.inZone) return;
  const shown = view.steps.filter((step) => step.visit === view.visit && (optionalContent.checked || !step.optional));
  const ticked = (id: string) => shown.some((step) => step.id === id && step.state === 'done' && step.source === 'manual');
  const last = [...handTicks].reverse().find(ticked);
  if (!last) return;
  void toggleByHand(last).catch((error) => showMessage('#action-error', String(error)));
}

// ---- Window size and the clickable areas ----
const panel = $('.panel');
const header = $('#drag');
let lastSize = '';
let lastRects = '';
/**
 * The elements that take the mouse; the rest of the panel is click-through to the game.
 * Locked: the lock and the first line of each row a click may change (open, "probably done"
 * or ticked by hand); guide lines, rows the app ticked, disabled rows and the fold's summary
 * lines pass clicks to the game. Unlocked: the top bar, the open menu, and the first line of
 * every row and summary line.
 */
type Area = { x: number; y: number; width: number; height: number; shield?: boolean };
const area = (box: DOMRect, shield = false): Area => ({ x: box.left, y: box.top, width: box.width, height: box.height, ...(shield ? { shield } : {}) });
/**
 * The areas that take the mouse; elsewhere clicks pass to the game (`set_input_rects`).
 * Locked: the lock, the level while its note says something to act on (under, over, the
 * character's level unknown: `levelTakesHoverLocked`; for the hover, a click on it does nothing; "Right
 * level for this area" shows on an unlocked hover), and the first line of each row a click may change (`takesClickLocked`: open,
 * "probably done", ticked by hand); never a guide line or a row the app ticked. Unlocked:
 * the top bar, the open Settings and every row's first line. A disabled line is none, but the
 * rectangle a row had when clicked stays an area that does nothing for the click guard's time
 * and until the app answers (`clickShields`).
 */
function inputAreas(interactive: boolean): Area[] {
  const lines = Array.from(document.querySelectorAll<HTMLButtonElement>('#route .step button.line'))
    .filter((line) => !line.disabled && (interactive || line.dataset.lockedClick === 'true'));
  const locked = [lockButton, ...(levelTakesHoverLocked() ? [$('#zone-level')] : [])];
  const elements = [...(interactive ? [header, ...(settings.hidden ? [] : [settings])] : locked), ...lines];
  return [...elements.map((element) => area(element.getBoundingClientRect())), ...Array.from(clickShields, (box) => area(box, true))];
}
/** Browser preview: the input areas outlined (`previewInputAreas(true)`), for a design check. */
let outlineAreas = false;
function syncInput() {
  if (!status) return;
  const areas = inputAreas(status.interactive);
  if (outlineAreas) drawAreas(areas);
  if (!isTauri()) return;
  const rects = areas.map(({ x, y, width, height }) => ({ x, y, width, height }));
  const json = JSON.stringify(rects);
  if (json === lastRects) return;
  lastRects = json;
  void invoke('set_input_rects', { rects }).catch(console.error);
}
function drawAreas(rects: Area[]) {
  let layer = document.querySelector<HTMLElement>('#input-areas');
  if (!layer) {
    layer = document.createElement('div');
    layer.id = 'input-areas';
    document.body.append(layer);
  }
  layer.replaceChildren(...rects.map(({ x, y, width, height, shield }) => {
    const box = document.createElement('div');
    if (shield) box.dataset.shield = 'true';
    Object.assign(box.style, { left: `${x + scrollX}px`, top: `${y + scrollY}px`, width: `${width}px`, height: `${height}px` });
    return box;
  }));
}
function fitWindow() {
  if (!isTauri()) return;
  const boxes = [panel, settings].filter((element) => !element.hidden).map((element) => element.getBoundingClientRect());
  const width = Math.ceil(Math.max(...boxes.map((box) => box.right))) + 1;
  const height = Math.ceil(Math.max(...boxes.map((box) => box.bottom))) + 1; // body padding
  if (`${width}x${height}` !== lastSize) {
    lastSize = `${width}x${height}`;
    // Rust picks the right way: GTK sizing for a layer surface, a window resize elsewhere.
    void invoke('resize_overlay', { width, height }).catch(console.error);
  }
  syncInput();
}
const observer = new ResizeObserver(fitWindow);
observer.observe(panel);
observer.observe(settings);
// A problem line that comes or goes while the menu is open: the menu follows, so no error is
// covered (the window fits its new bottom).
new ResizeObserver(() => {
  if (settings.hidden) return;
  placeSettings();
  fitWindow();
}).observe($('.problems'));

// ---- Dragging the top bar (unlocked) ----
// A layer surface can't be dragged by the compositor. On Hyprland the app follows the
// real cursor (smooth). Elsewhere the overlay moves itself by pointer deltas: each move
// shifts the window under the pointer by the same amount, so the pointer's offset from
// where the drag started is the distance still to go.
let drag: { native: boolean; x: number; y: number; busy: boolean } | null = null;
header.addEventListener('mousedown', (event) => {
  if ((event.target as Element).closest('button')) return;
  if (!status?.interactive || event.button !== 0 || !isTauri()) return;
  if (!status.layerShell) {
    void getCurrentWindow().startDragging().catch(console.error);
    return;
  }
  const current = { native: false, x: event.clientX, y: event.clientY, busy: true };
  drag = current;
  void invoke<boolean>('start_overlay_drag')
    .then((native) => { current.native = native; })
    .catch(console.error)
    .finally(() => { current.busy = false; });
});
document.addEventListener('mousemove', (event) => {
  if (!drag || drag.native || drag.busy) return;
  const dx = Math.round(event.clientX - drag.x), dy = Math.round(event.clientY - drag.y);
  if (!dx && !dy) return;
  const current = drag;
  current.busy = true;
  void invoke('move_overlay_by', { dx, dy })
    .catch(console.error)
    // Let the compositor apply the move before measuring again.
    .finally(() => requestAnimationFrame(() => { current.busy = false; }));
});
function endDrag() {
  if (!drag) return;
  drag = null;
  // end_overlay_drag also saves the position; harmless when the drag wasn't native.
  void invoke('end_overlay_drag').catch(console.error);
}
document.addEventListener('mouseup', endDrag);
window.addEventListener('blur', endDrag);
lockButton.addEventListener('click', () => void call('set_interaction', { interactive: !status?.interactive }));
// Settings only take clicks while unlocked (see inputAreas).
settingsToggle.addEventListener('click', () => {
  if (status?.interactive) setSettingsOpen(settings.hidden);
});
document.addEventListener('mousedown', (event) => {
  const target = event.target as Element;
  if (!settings.hidden && !settings.contains(target) && !settingsToggle.contains(target)) setSettingsOpen(false);
});
// ---- Update and restart (pull, build, replace this process), in Settings; its progress
// shows in the panel while it runs ----
const restartButton = $<HTMLButtonElement>('#restart');
/** A failed restart: its line stays until the next zone entry (`renderTracker`). */
let restartFailed = false;
function renderRestart(step: string, error: string | null) {
  restartFailed = !!error;
  restartButton.disabled = !!step;
  const box = $('#restart-status');
  box.classList.toggle('problem', !!error);
  box.textContent = error ? `Restart failed: ${error}` : step;
  box.hidden = !step && !error;
}
restartButton.addEventListener('click', () => {
  if (!status?.interactive || restartButton.disabled) return;
  // The menu closes: the restart's progress shows in the panel, where the menu would cover it.
  setSettingsOpen(false);
  renderRestart('Starting update…', null);
  void invoke('restart_latest').catch((error) => renderRestart('', String(error)));
});
$('#quit').addEventListener('click', () => { if (status?.interactive) void invoke('quit').catch(console.error); });
// Reset progress wipes the character's run: the first click arms it, a deliberate second click
// resets (a double click does not). It disarms after a few seconds or when the menu closes.
const resetButton = $<HTMLButtonElement>('#reset-progress');
const RESET_LABEL = resetButton.textContent ?? 'Reset progress';
const resetConfirm = twoStep(4000, (armed) => {
  resetButton.textContent = armed ? 'Click again to reset' : RESET_LABEL;
  resetButton.classList.toggle('armed', armed);
});
resetButton.addEventListener('click', confirmedClick(resetConfirm, () => {
  void invoke<TrackerView>('reset_progress').then(renderTracker).catch((error) => showMessage('#action-error', String(error)));
}));

const characterInput = $<HTMLInputElement>('#character-name');
let shownCharacter: string | null = null;
/**
 * The character line: "Character: Hero" in a zone (the setting "Always show character name"),
 * "Recognized: Hero (awaiting zone)" before the zone binds it, and in a zone without a
 * character one muted line in place of the rows. Outside a zone nothing else: how the
 * character is found stays in Settings (`#character-hint`).
 */
function renderCharacter(view: TrackerView) {
  const nameDisplay = $('#character-display');
  const unknown = view.inZone && !view.character && !view.recognizedCharacter;
  const text = view.character ? (view.inZone ? `Character: ${view.character}` : null)
    : view.recognizedCharacter ? `Recognized: ${view.recognizedCharacter} (awaiting zone)`
    : unknown ? 'Character not known yet' : null;
  nameDisplay.textContent = text ?? '';
  nameDisplay.hidden = !text || (!unknown && !showCharacterName.checked);
  nameDisplay.classList.toggle('unknown', unknown);
  if (view.character !== shownCharacter) {
    characterInput.value = view.character ?? '';
    shownCharacter = view.character;
  }
  const options = view.characters.map((name) => {
    const option = document.createElement('option');
    option.value = name;
    return option;
  });
  $('#characters').replaceChildren(...options);
  characterInput.disabled = !view.inZone;
  $<HTMLButtonElement>('#use-character').disabled = !view.inZone;
  $('#legacy-option').hidden = !view.legacyAvailable;
  // How the character is found, under the field; not "Tracking: Hero" when it only repeats the field.
  const hint = view.identityNote === `Tracking: ${view.character}` ? ''
    : view.identityNote || (view.character ? '' : 'Character creation and selection are read automatically. Manual choice is available after zone entry.');
  showMessage('#character-hint', hint || null);
  $<HTMLButtonElement>('#reset-progress').disabled = !view.character;
}
$('#character-form').addEventListener('submit', (event) => {
  event.preventDefault();
  void invoke<TrackerView>('select_character', {
    name: characterInput.value,
    importLegacy: $<HTMLInputElement>('#import-legacy').checked,
  }).then((view) => {
    $<HTMLInputElement>('#import-legacy').checked = false;
    renderTracker(view);
  }).catch((error) => showMessage('#action-error', String(error)));
});

// Shown only in a plain browser (npm run dev without Tauri), where no log can be read: the
// tracker's own view of the Grelwood's first visit in a replayed Act 1 run (dump_act_one_views).
const browserPreview: TrackerView = {
  zone: {"id": "G1_4", "level": 4, "name": "The Grelwood"},
  level: 3,
  currentArea: "G1_4",
  inZone: true,
  character: "Hero",
  recognizedCharacter: null,
  characters: ["Hero"],
  legacyAvailable: false,
  identityNote: "",
  visit: 0,
  log: {"connected": true, "message": "", "path": null},
  steps: [
    {"id": "grelwood-talk-una", "kind": "objective", "optional": false, "parts": [{"text": "Find and talk to "}, {"style": "npc", "text": "Una"}], "source": null, "state": "manual", "target": null, "tracked": false, "visit": 0},
    {"id": "grelwood-waypoint", "kind": "objective", "optional": false, "parts": [{"text": "Take the waypoint"}], "source": null, "state": "manual", "target": "Waypoint", "tracked": false, "visit": 0},
    {"id": "kill-areagne", "kind": "objective", "optional": false, "parts": [{"text": "Kill "}, {"style": "boss", "text": "Areagne"}, {"text": " at the hut"}, {"style": "reward", "text": "Support Gem"}], "source": null, "state": "manual", "target": "Areagne's hut", "tracked": true, "visit": 0},
    {"id": "grelwood-grim-tangle-wp", "kind": "objective", "optional": false, "parts": [{"text": "Grim Tangle WP, return"}], "source": null, "state": "open", "target": "The Grim Tangle", "tracked": true, "visit": 0},
    {"id": "kill-gerung", "kind": "objective", "optional": true, "parts": [{"text": "Kill "}, {"style": "boss", "text": "Gerung"}, {"style": "reward", "text": "Skill Gem"}], "source": null, "state": "manual", "target": "Gerung", "tracked": true, "visit": 0},
    {"id": "enter-red-vale", "kind": "objective", "optional": false, "parts": [{"text": "Enter The Red Vale"}], "source": null, "state": "open", "target": "The Red Vale", "tracked": true, "visit": 0},
    {"id": "runic-seals", "kind": "objective", "optional": false, "parts": [{"text": "Activate 3 Runic Seals"}], "source": null, "state": "manual", "target": null, "tracked": false, "visit": 1},
    {"id": "grelwood-portal-town", "kind": "objective", "optional": false, "parts": [{"text": "Portal to town"}], "source": null, "state": "open", "target": null, "tracked": true, "visit": 1},
  ],
};

// The webview has no visible console: page errors go to the app's terminal.
function report(message: string) {
  if (isTauri()) void invoke('client_log', { message }).catch(() => {});
}
window.addEventListener('error', (event) => report(`error: ${event.message} (${event.filename}:${event.lineno})`));
window.addEventListener('unhandledrejection', (event) => report(`unhandled rejection: ${String(event.reason)}`));

async function start() {
  if (!isTauri()) {
    render({ visible: true, interactive: true, toggleShortcut: 'Ctrl+Space', shortcutError: null, lastError: null, layerShell: false });
    renderTracker(browserPreview);
    // The radar is parked (as in the app). A script or a design check can show any state:
    // `previewTracker(view)` with a TrackerView, `previewStatus(status)` for locked/unlocked.
    document.body.dataset.radar = 'false';
    // `previewGuide(zone, { hints, general })` lays sample guide lines over the zone's file.
    Object.assign(window, {
      previewTracker: renderTracker,
      previewStatus: render,
      // The restart's progress or failure, as the app's `restart-status` event sends it.
      previewRestart: renderRestart,
      // How a row click is answered, as the app's `toggle_step` can: after `delay` ms, failing
      // with `fail` when set. `previewToggle({})`: at once, ticked.
      previewToggle: (answer: { delay?: number; fail?: string | null }) => { previewToggleAnswer = answer; },
      // Shows the level's note as on hover, for a design check.
      previewLevelNote: (on = true) => { levelNoteForced = on; showLevelNote(); },
      // Outlines the areas that take the mouse in the state on show (`inputAreas`).
      previewInputAreas: (on = true) => {
        outlineAreas = on;
        document.querySelector('#input-areas')?.remove();
        syncInput();
      },
      previewGuide: (zone: string, sample: Parameters<typeof setPreviewGuide>[1]) => {
        setPreviewGuide(zone, sample);
        if (lastTracker) renderTracker(lastTracker);
      },
    });
    return;
  }
  // Each startup call on its own: one that fails is named in the panel, the others still
  // run, and the window is shown whatever happened (it stayed hidden for good before).
  const failed: string[] = [];
  const step = async (name: string, run: () => Promise<unknown>) => {
    try { await run(); } catch (error) { failed.push(`${name}: ${String(error)}`); }
  };
  try {
    await step('restart-status', () => listen<{ step: string; error: string | null }>('restart-status', (event) => renderRestart(event.payload.step, event.payload.error)));
    await step('overlay-status', () => listen<Status>('overlay-status', (event) => render(event.payload)));
    await step('tracker-state', () => listen<TrackerView>('tracker-state', (event) => renderTracker(event.payload)));
    await step('panel-action', () => listen<Action>('panel-action', (event) => act(event.payload)));
    await step('identity-frame', () => listen<{ epoch: number; seq: number; full: OcrFrame; focused: OcrFrame; known: KnownCharacter[]; dryRun: boolean; click: [number, number] | null; look: number | null }>('identity-frame', (event) => {
      const { epoch, seq, full, focused, known, dryRun, click, look } = event.payload;
      try {
        const result = recognizeScreen(full, focused, known, click ?? null);
        // An OCR variant of a name already remembered (I/l/1, O/0, Æ/E) is not new,
        // unless it brings the league of a name remembered without one.
        const learned = learnKnownCharacters(full, focused).filter((entry) =>
          !known.some((prior) => matchKey(prior.name) === matchKey(entry.name) && (prior.league || !entry.league)));
        void invoke('identity_observed', { epoch, seq, result, learned, dryRun: dryRun ?? false, look: look ?? null }).catch((error) => report(`Character recognition: ${String(error)}`));
      } catch (error) { report(`Character recognition frame: ${String(error)}`); }
    }));
    await step('identity-ready', () => invoke('identity_ready'));
    await step('minimap-state', () => listen<MinimapView>('minimap-state', (event) => renderMinimap(event.payload)));
    await step('minimap_state', async () => renderMinimap(await invoke<MinimapView>('minimap_state')));
    await step('layout-state', () => listen<LayoutView>('layout-state', (event) => renderLayout(event.payload)));
    await step('layout_state', async () => renderLayout(await invoke<LayoutView | null>('layout_state')));
    await step('overlay_status', async () => render(await invoke<Status>('overlay_status')));
    await step('tracker_state', async () => renderTracker(await invoke<TrackerView>('tracker_state')));
    sendCompassOptional();
    sendAutoHide();
    sendCompassEnabled();
    fitWindow();
  } catch (error) {
    failed.push(String(error));
  } finally {
    if (failed.length) {
      showMessage('#start-error', `Start: ${failed.join('; ')}`);
      report(`start: ${failed.join('; ')}`);
    }
    // The window is first shown now that the page has something to draw.
    await invoke('page_ready').catch((error) => {
      showMessage('#start-error', `Start: page_ready: ${String(error)}`);
      report(`start: page_ready: ${String(error)}`);
    });
  }
}
void start().catch((error) => showMessage('#start-error', String(error)));
