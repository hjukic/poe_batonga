import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const twoLineExceptions = new Set([
  'G1_6/enter-cemetery',
  'G1_11/hunting-grounds-to-freythorn',
  'G1_15/kill-geonor',
]);

for (let act = 1; act <= 4; act++) {
  test(`Act ${act} guide lines fit the checklist`, () => {
    const guide = JSON.parse(readFileSync(new URL(`../data/guides/act${act}.json`, import.meta.url)));
    for (const [zone, entry] of Object.entries(guide.zones)) {
      for (const [step, hint] of Object.entries(entry.hints ?? {})) {
        const lines = Array.isArray(hint) ? hint : [hint];
        const key = `${zone}/${step}`;
        assert.ok(lines.length <= (twoLineExceptions.has(key) ? 2 : 1), `${key}: one line per checklist row`);
        for (const line of lines) {
          assert.ok(line.text.length <= 46, `${zone}/${step}: over 46 characters: ${line.text}`);
        }
      }
      for (const line of entry.general ?? []) {
        assert.ok(line.text.length <= 46, `${zone}/general: over 46 characters: ${line.text}`);
      }
    }
  });
}

test('undrawn boss zones keep the way to the fight', () => {
  for (const [act, zone, step, expected] of [
    [1, 'G1_15', 'kill-geonor', 'Each floor: go the opposite way; far end.'],
    [2, 'G2_7', 'kill-zalmarath', 'Cross the middle bridge; stairs lead to him.'],
    [3, 'G3_17', 'kill-doryani', 'Two crossings, then to the middle.'],
    [4, 'G4_7', 'kill-scourge-of-the-skies', 'Follow the counter-clockwise spiral to him.'],
  ]) {
    const guide = JSON.parse(readFileSync(new URL(`../data/guides/act${act}.json`, import.meta.url)));
    const ways = JSON.parse(readFileSync(new URL(`../data/guides/act${act}-ways.json`, import.meta.url)));
    assert.equal(ways.zones[zone], undefined, `${zone} has no drawn way`);
    const hint = guide.zones[zone].hints[step];
    assert.ok((Array.isArray(hint) ? hint : [hint]).some((line) => line.text === expected), `${zone}/${step}: keep the way line`);
  }
  const act4 = JSON.parse(readFileSync(new URL('../data/guides/act4.json', import.meta.url)));
  assert.equal(act4.zones.G4_5_1.hints['kill-forael'], undefined, 'Forael has no build advice');
});
