// The guides' where-to-go lines agree with the game's layout graphs (scripts/zone-layout.mjs):
// a place that lies one way from the entrance in every layout of its zone (one heading or two
// neighbouring ones, `heading`; or straight across the zone, `across`) has a line that says so
// (under one of its rows, or for the whole zone), and a line that claims a direction, "straight
// across" or a third of the map says one that holds: a row's for its place, a zone line for every
// place of the zone (docs/act1-zone-tips.md, "Directions").
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import { across, fits, heading, layoutsWith, mapThirds, readPlaces, HEADINGS } from './zone-layout.mjs';

// "Up-left or up, …", "Head up-right from …"; "Right-click …" is no direction.
const WORD = `(?:${[...HEADINGS].sort((a, b) => b.length - a.length).join('|')})(?![\\w-])`;
const SECTOR = new RegExp(`^(?:Head )?(${WORD})(?: or (${WORD}))?`, 'i');
// "Seals: left, up and up-right of the entrance.": one of the words for each of the row's places.
const EACH = new RegExp(`^(?:[A-Z][a-z]+: )?((?:${WORD}, )*${WORD} and ${WORD}) (?:of|from) the entrance`, 'i');
const ACROSS = /^Straight across/i;
const THIRD = /\b(top|bottom|left|right) of the map\b/i;

const guides = readdirSync(new URL('../data/guides/', import.meta.url)).filter((name) => /^act\d+\.json$/.test(name))
  .map((name) => JSON.parse(readFileSync(new URL(`../data/guides/${name}`, import.meta.url), 'utf8')));
const zoneGuide = (id) => guides.map((file) => file.zones[id]).find(Boolean) ?? {};
const lines = (hints) => (hints === undefined ? [] : Array.isArray(hints) ? hints : [hints]);

/** What a line claims about where its place is, or null. */
function claim(hint) {
  const text = hint.text;
  let m = text.match(EACH);
  if (m) return { kind: 'each', words: m[1].toLowerCase().split(/, | and /), say: m[0] };
  m = text.match(SECTOR);
  if (m) return { kind: 'sector', words: [m[1], m[2]].filter(Boolean).map((w) => w.toLowerCase()), say: m[0] };
  if (ACROSS.test(text)) return { kind: 'across', say: 'straight across' };
  m = text.match(THIRD);
  if (m) return { kind: 'third', word: m[1].toLowerCase(), say: m[0] };
  return null;
}

/** Does the claim hold for one place? */
function holds(c, data, from, node) {
  if (c.kind === 'sector') return fits(data, from, node, c.words);
  if (c.kind === 'each') return c.words.some((word) => fits(data, from, node, [word]));
  if (c.kind === 'across') return across(data, from, node);
  return mapThirds(data, from, node).includes(c.word);
}

/** Per zone, its layouts and each place with what holds for it. */
const zones = Object.entries(readPlaces().zones).map(([id, zone]) => {
  const data = JSON.parse(readFileSync(new URL(`../data/layouts/ggg/${id}.json`, import.meta.url), 'utf8'));
  return {
    id, data, from: zone.from,
    places: zone.places.map((place) => ({ ...place, heading: heading(data, zone.from, place.node), across: across(data, zone.from, place.node) })),
  };
});

test('a place that lies one way in every layout has a line that says so', () => {
  const missing = [];
  let held = 0;
  for (const { id, data, from, places } of zones) {
    const guide = zoneGuide(id);
    for (const place of places.filter((p) => p.heading || p.across)) {
      held++;
      const own = place.steps.flatMap((step) => lines(guide.hints?.[step]));
      const told = [...own, ...(guide.general ?? [])].filter((hint) => hint.src.includes('data')).map(claim).filter(Boolean)
        .some((c) => holds(c, data, from, place.node));
      if (!told) missing.push(`${id} ${place.steps.join(',')}: ${place.heading?.word ?? 'straight across'}`);
    }
  }
  assert.deepEqual(missing, []);
  assert.ok(held >= 35, `${held} places hold a direction`);
});

test('a line that says where its place is says what holds', () => {
  const wrong = [];
  for (const { id, data, from, places } of zones) {
    const guide = zoneGuide(id);
    // A zone line holds for every place the graphs have away from the entrance in two layouts or more.
    const measured = places.filter((p) => layoutsWith(data, from, p.node) >= 2);
    for (const hint of guide.general ?? []) {
      const c = claim(hint);
      if (!c) continue;
      if (!measured.length) wrong.push(`${id} general "${hint.text}": no place to hold to`);
      for (const p of measured.filter((q) => !holds(c, data, from, q.node))) wrong.push(`${id} general "${hint.text}": not for ${p.steps[0]}`);
    }
    for (const [step, hints] of Object.entries(guide.hints ?? {})) {
      const own = places.filter((p) => p.steps.includes(step));
      for (const hint of lines(hints)) {
        const c = claim(hint);
        if (!c) continue;
        if (c.kind === 'each') {
          // Every place of the row lies one of the ways, and every way has a place.
          const unplaced = own.filter((p) => !holds(c, data, from, p.node));
          const unused = c.words.filter((word) => !own.some((p) => fits(data, from, p.node, [word])));
          if (own.length < 2 || unplaced.length || unused.length) wrong.push(`${id} ${step} "${hint.text}": ${unplaced.map((p) => p.node).join(',')} ${unused.join(',')}`);
        } else if (!own.some((p) => holds(c, data, from, p.node))) {
          wrong.push(`${id} ${step} "${hint.text}": its place is not ${c.say}`);
        }
      }
    }
  }
  // Zones with guide lines but no places file entry: a claim there has nothing to hold to.
  const placed = new Set(zones.map((z) => z.id));
  for (const file of guides) for (const [id, guide] of Object.entries(file.zones)) {
    if (placed.has(id)) continue;
    for (const hint of [...(guide.general ?? []), ...Object.values(guide.hints ?? {}).flatMap(lines)]) {
      if (claim(hint)) wrong.push(`${id} "${hint.text}": the zone has no places`);
    }
  }
  assert.deepEqual(wrong, []);
});
