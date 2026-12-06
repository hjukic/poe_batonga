// The guides' direction lines agree with the game's layout graphs (scripts/zone-layout.mjs
// `heading`): a place that lies the same way from the entrance in every layout of its zone has a
// line that says so (under one of its rows, or for the whole zone), and a line that starts with
// a direction says one that holds (docs/act1-zone-tips.md, "Directions").
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import { heading, readPlaces } from './zone-layout.mjs';

// "Right-click …" is no direction.
const DIRECTION = /^(?:Head )?(up-left|up-right|down-left|down-right|up|down|left|right)(?![\w-])/i;
const guides = readdirSync(new URL('../data/guides/', import.meta.url)).filter((name) => /^act\d+\.json$/.test(name))
  .map((name) => JSON.parse(readFileSync(new URL(`../data/guides/${name}`, import.meta.url), 'utf8')));
const zoneGuide = (id) => guides.map((file) => file.zones[id]).find(Boolean) ?? {};
const lines = (hints) => (hints === undefined ? [] : Array.isArray(hints) ? hints : [hints]);
const said = (hint) => hint.text.match(DIRECTION)?.[1].toLowerCase() ?? null;

/** Per zone, each place's heading (null where none holds) and the rows it stands for. */
const headings = Object.entries(readPlaces().zones).map(([id, zone]) => {
  const data = JSON.parse(readFileSync(new URL(`../data/layouts/ggg/${id}.json`, import.meta.url), 'utf8'));
  return { id, places: zone.places.map((place) => ({ ...place, word: heading(data, zone.from, place.node)?.word ?? null })) };
});

test('a place that lies one way in every layout has a line that says so', () => {
  const missing = [];
  let held = 0;
  for (const { id, places } of headings) {
    const guide = zoneGuide(id);
    for (const place of places.filter((p) => p.word)) {
      held++;
      const own = place.steps.flatMap((step) => lines(guide.hints?.[step]));
      const said_ = [...own, ...(guide.general ?? [])].filter((hint) => hint.src.includes('data')).map(said);
      if (!said_.includes(place.word)) missing.push(`${id} ${place.steps.join(',')}: ${place.word}`);
    }
  }
  assert.deepEqual(missing, []);
  assert.ok(held >= 10, `${held} places hold one heading`);
});

test('a line that starts with a direction says one that holds', () => {
  const wrong = [];
  for (const { id, places } of headings) {
    const guide = zoneGuide(id);
    const zoneWords = new Set(places.map((p) => p.word).filter(Boolean));
    for (const hint of guide.general ?? []) {
      const word = said(hint);
      if (word && !zoneWords.has(word)) wrong.push(`${id} general "${hint.text}": no place lies ${word}`);
    }
    for (const [step, hints] of Object.entries(guide.hints ?? {})) {
      const words = new Set(places.filter((p) => p.steps.includes(step)).map((p) => p.word));
      for (const hint of lines(hints)) {
        const word = said(hint);
        if (word && !words.has(word)) wrong.push(`${id} ${step} "${hint.text}": its place does not lie ${word}`);
      }
    }
  }
  // Zones with guide lines but no places file entry: a direction there has nothing to hold to.
  const placed = new Set(headings.map((z) => z.id));
  for (const file of guides) for (const [id, guide] of Object.entries(file.zones)) {
    if (placed.has(id)) continue;
    for (const hint of [...(guide.general ?? []), ...Object.values(guide.hints ?? {}).flatMap(lines)]) {
      if (said(hint)) wrong.push(`${id} "${hint.text}": the zone has no places`);
    }
  }
  assert.deepEqual(wrong, []);
});
