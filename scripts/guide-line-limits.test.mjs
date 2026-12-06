import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const twoLineExceptions = new Set([
  'G1_6/enter-cemetery',
  'G1_11/hunting-grounds-to-freythorn',
  'G1_15/kill-geonor',
  // GuyThatDies' level targets (2026-12-01) on rows that already had a way line.
  'G2_4_2/enter-buried-shrines',
  'G2_6/enter-titan-grotto',
  'G2_8/enter-path-of-mourning',
  'G3_3/enter-infested-barrens',
  'G3_2_1/enter-chimeral-wetlands',
  'G4_town/sail-arastas',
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
