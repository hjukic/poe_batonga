// The guides' direction lines agree with the game's layout graphs (scripts/zone-layout.mjs
// `heading`, `fits`): a place that lies one way from the entrance in every layout of its zone (one
// heading, or two neighbouring ones) has a line that says so (under one of its rows, or for the
// whole zone), and a line that starts with a direction says one that holds: a row's for its place,
// a zone line for every place of the zone (docs/act1-zone-tips.md, "Directions").
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import { fits, heading, layoutsWith, readPlaces, HEADINGS } from './zone-layout.mjs';

// "Up-left or up, …", "Head up-right from …"; "Right-click …" is no direction.
const WORD = `(?:${[...HEADINGS].sort((a, b) => b.length - a.length).join('|')})(?![\\w-])`;
const DIRECTION = new RegExp(`^(?:Head )?(${WORD})(?: or (${WORD}))?`, 'i');
const guides = readdirSync(new URL('../data/guides/', import.meta.url)).filter((name) => /^act\d+\.json$/.test(name))
  .map((name) => JSON.parse(readFileSync(new URL(`../data/guides/${name}`, import.meta.url), 'utf8')));
const zoneGuide = (id) => guides.map((file) => file.zones[id]).find(Boolean) ?? {};
const lines = (hints) => (hints === undefined ? [] : Array.isArray(hints) ? hints : [hints]);
/** The words of a line's direction (one or two), or null. */
const said = (hint) => {
  const m = hint.text.match(DIRECTION);
  return m ? [m[1], m[2]].filter(Boolean).map((word) => word.toLowerCase()) : null;
};

/** Per zone, its layouts and each place's heading (null where none holds). */
const zones = Object.entries(readPlaces().zones).map(([id, zone]) => {
  const data = JSON.parse(readFileSync(new URL(`../data/layouts/ggg/${id}.json`, import.meta.url), 'utf8'));
  return { id, data, from: zone.from, places: zone.places.map((place) => ({ ...place, heading: heading(data, zone.from, place.node) })) };
});

test('a place that lies one way in every layout has a line that says so', () => {
  const missing = [];
  let held = 0;
  for (const { id, data, from, places } of zones) {
    const guide = zoneGuide(id);
    for (const place of places.filter((p) => p.heading)) {
      held++;
      const own = place.steps.flatMap((step) => lines(guide.hints?.[step]));
      const told = [...own, ...(guide.general ?? [])].filter((hint) => hint.src.includes('data')).map(said).filter(Boolean)
        .some((words) => fits(data, from, place.node, words));
      if (!told) missing.push(`${id} ${place.steps.join(',')}: ${place.heading.word}`);
    }
  }
  assert.deepEqual(missing, []);
  assert.ok(held >= 25, `${held} places hold a heading`);
});

test('a line that starts with a direction says one that holds', () => {
  const wrong = [];
  for (const { id, data, from, places } of zones) {
    const guide = zoneGuide(id);
    // A zone line holds for every place the graphs have away from the entrance in two layouts or more.
    const measured = places.filter((p) => layoutsWith(data, from, p.node) >= 2);
    for (const hint of guide.general ?? []) {
      const words = said(hint);
      if (!words) continue;
      if (!measured.length) wrong.push(`${id} general "${hint.text}": no place to hold to`);
      for (const p of measured.filter((q) => !fits(data, from, q.node, words))) {
        wrong.push(`${id} general "${hint.text}": ${p.steps[0]} does not lie ${words.join(' or ')}`);
      }
    }
    for (const [step, hints] of Object.entries(guide.hints ?? {})) {
      for (const hint of lines(hints)) {
        const words = said(hint);
        if (words && !places.some((p) => p.steps.includes(step) && fits(data, from, p.node, words))) {
          wrong.push(`${id} ${step} "${hint.text}": its place does not lie ${words.join(' or ')}`);
        }
      }
    }
  }
  // Zones with guide lines but no places file entry: a direction there has nothing to hold to.
  const placed = new Set(zones.map((z) => z.id));
  for (const file of guides) for (const [id, guide] of Object.entries(file.zones)) {
    if (placed.has(id)) continue;
    for (const hint of [...(guide.general ?? []), ...Object.values(guide.hints ?? {}).flatMap(lines)]) {
      if (said(hint)) wrong.push(`${id} "${hint.text}": the zone has no places`);
    }
  }
  assert.deepEqual(wrong, []);
});
