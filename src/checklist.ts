interface ChecklistContext {
  inZone: boolean;
  character: string | null;
  zone: unknown | null;
  steps: { kind: string; optional: boolean; state: string }[];
}

/** Completion covers the zone's selected objectives across all visits; notes are not tasks. */
export function panelMode(view: ChecklistContext, includeOptional: boolean) {
  if (!view.inZone) return 'idle';
  if (!view.character) return 'choose-character';
  if (!view.zone) return 'unknown-zone';
  const objectives = view.steps.filter((s) => s.kind === 'objective' && (includeOptional || !s.optional));
  return objectives.length > 0 && objectives.every((s) => s.state === 'done') ? 'completed' : 'checklist';
}

/** The game's full-XP band: a character within this many levels of the area's level gets full
 *  experience there. */
export const xpBand = (level: number) => 3 + Math.floor(level / 16);

export type LevelState = 'under' | 'good' | 'over';
const levels = (n: number) => `${n} level${n === 1 ? '' : 's'}`;

/**
 * The character's level against where they are, the header's one signal: `under` below a level
 * target of the zone's lines (`levelTargets`, met or not) or below the area's level by more than
 * the full-XP band; `over` above it by more than the band; `good` otherwise, in an area with a
 * level. A target the character has reached wins over the band: the guide asked for that level
 * here, so the band can make it `good` or `over`, never `under`. Null when the level is unknown,
 * or with no area level and no unmet target (a town). `note` says why with the numbers, one
 * line, shown on hover; null where there is nothing to say.
 */
export function levelState(level: number | null, areaLevel: number | null, targets: number[] = []): { state: LevelState | null; note: string | null } {
  if (level === null) return { state: null, note: 'Your level shows after your first level-up' };
  const unmet = targets.filter((target) => level < target);
  if (unmet.length) return { state: 'under', note: `Reach level ${Math.max(...unmet)} first` };
  if (areaLevel === null) return { state: null, note: null };
  const gap = level - areaLevel;
  if (-gap > xpBand(level)) {
    // Under the band with the zone's target reached: green, and the note says why.
    return targets.length ? { state: 'good', note: 'Level target met' } : { state: 'under', note: `${levels(-gap)} under this area: less XP, harder monsters` };
  }
  if (gap > xpBand(level)) return { state: 'over', note: `${levels(gap)} over this area: less XP here` };
  return { state: 'good', note: 'Right level for this area' };
}

/** The header's level: the zone's ("lvl 4"), coloured by the character's level against it
 *  (`levelState`). None in a town, which has no monsters, or while the zone's level is unknown.
 *  Without a state: no character, or a known character whose level is not seen yet (`unknown`,
 *  the note says so). */
export function headerLevel(zoneLevel: number | null, level: number | null, targets: number[] = [], town = false, known = true) {
  const area = town ? null : zoneLevel;
  if (area === null) return { text: null, unknown: false, state: null, note: null };
  const { state, note } = known ? levelState(level, area, targets) : { state: null, note: null };
  return { text: `lvl ${area}`, unknown: level === null && known, state, note };
}

interface HeadingCandidate {
  id: string; kind: string; state: string; optional: boolean;
  /** false: the app cannot tick it by itself (a click or an implied tick only). Missing: tracked. */
  tracked?: boolean;
  /** What ticked a done row: "manual" is a click, anything else the app ("log", "screen",
   *  "implied", "likely", "map"). "likely" is probably done: a boss quiet for 30 s, or the row's
   *  quest gone from the game's quest tracker. */
  source?: string | null;
  /** Listed from an earlier visit because it is still to do (rules 5 and 6 of "Visits"). */
  carried?: boolean;
  /** The app ticked it (not a click) since the player last entered this zone, not by the
   *  entry itself. Missing: false. */
  tickedHere?: boolean;
  target?: string | null;
}
const isOpen = (step: HeadingCandidate) => step.kind === 'objective' && step.state !== 'done';
/** Ticked by the app in this stay in the zone: proof the player got that far. */
const tickedHere = (step: HeadingCandidate) => step.kind === 'objective' && step.state === 'done' && step.tickedHere === true;

/**
 * The row with the bright arrow, among the rows listed now (this visit's, after the optional
 * filter), in walking order: the one the compass points to (parked), else the first open
 * required row the app can tick by itself, else the first open required row, else the first
 * open row. With "Optional content" on (`includeOptional`) an optional row counts as required:
 * the player chose the side content. A "probably done" row is done and passed over. Null when
 * nothing is open.
 */
export function headingStep(listed: HeadingCandidate[], compassTarget: string | null = null, includeOptional = false): string | null {
  const open = listed.filter(isOpen);
  const wanted = (step: HeadingCandidate) => includeOptional || !step.optional;
  const pick = (compassTarget !== null ? open.find((step) => step.target === compassTarget) : undefined)
    ?? open.find((step) => wanted(step) && step.tracked !== false)
    ?? open.find(wanted)
    ?? open[0];
  return pick?.id ?? null;
}

/**
 * The rows the player walked past: an open row the app cannot tick (`tracked` false) listed
 * before a row the app ticked since the player last entered the zone (`tickedHere`). A tick
 * from before, or the entry itself, proves nothing about where the player has been: after a
 * detour that returns (the Grelwood's Grim Tangle waypoint, the Cemetery's Mausoleum) or an
 * app start in the zone nothing is passed until the next tick made here. A passed row only
 * leaves the now block. A row the app can tick is never passed: it may still come (the
 * Cemetery's Mausoleum after the Tomb). Nor is a row carried from an earlier visit: it is
 * listed first, but where it lies on this visit's way is not known.
 */
export function passedSteps(listed: HeadingCandidate[]): string[] {
  let last = listed.length - 1;
  while (last >= 0 && !tickedHere(listed[last])) last -= 1;
  return listed.slice(0, Math.max(last, 0)).filter((step) => isOpen(step) && step.tracked === false && !step.carried).map((step) => step.id);
}

/**
 * The rows to do now, one block for the list and the way: the open rows not passed, from
 * the first one through the row with the bright arrow (rows the arrow passed over because only
 * a click ticks them come first on the way). Empty when nothing has the arrow.
 */
export function nowSteps(listed: HeadingCandidate[], heading: string | null): string[] {
  if (heading === null) return [];
  const passed = new Set(passedSteps(listed));
  const now: string[] = [];
  for (const step of listed) {
    if (!isOpen(step) || passed.has(step.id)) continue;
    now.push(step.id);
    if (step.id === heading) return now;
  }
  return [];
}

/** Locked, a row takes a click only where a click may change it: open, "probably done" (a click
 *  confirms it) or ticked by hand. A row the app ticked passes clicks to the game: a stray click
 *  would untick it, and the app would never tick it again. */
export function takesClickLocked(step: { state: string; source?: string | null }): boolean {
  return step.state !== 'done' || step.source === 'likely' || step.source === 'manual';
}

/** The last save of the progress failed (`TrackerView.notSaved`), as one short line for the
 *  panel: ticks made since are not on disk. Null while saves work. */
export function saveProblem(view: { notSaved?: boolean }): string | null {
  return view.notSaved ? 'Progress not saved' : null;
}

/** The quest tracker's reader failing (`TrackerView.questNotRead`: it cannot start, or its last
 *  reads all failed), as one short line for the panel, with the reason where it names the fix.
 *  Null while the reader is fine: the game not in front or no quest shown is no problem. */
export function readerProblem(view: { questNotRead?: string | null }): string | null {
  if (view.questNotRead == null) return null;
  return view.questNotRead ? `Quest tracker not read: ${view.questNotRead}` : 'Quest tracker not read';
}

/** The game log not connected, as one short line for the panel (the full message stays in
 *  Settings): not found, or found but unreadable. Null while connected, and while the app is
 *  still looking at its start. */
export function logProblem(log: { connected: boolean; path: string | null; message: string }): string | null {
  if (log.connected) return null;
  if (log.path) return 'Game log unreadable';
  return /not found/i.test(log.message) ? 'Game log not found' : null;
}
