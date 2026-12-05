// Tests for scripts/check-areas.mjs (part of `npm run release:check`):
//   node --test scripts/check-areas.test.mjs
import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { areaTable, checkRepo, checkRoutes, checkWays } from './check-areas.mjs';

const repo = fileURLToPath(new URL('..', import.meta.url));

const table = areaTable([
  { Id: 'G1_town', Name: 'Clearfell Encampment', AreaLevel: 15 },
  { Id: 'G1_1', Name: 'The Riverbank', AreaLevel: 1 },
  { Id: 'G1_2', Name: 'Clearfell', AreaLevel: 2 },
  { Id: 'G1_3', Name: 'Mud Burrow', AreaLevel: 3 },
]);
const route = (file, zone) => ({ file, data: { zone } });

test('a route whose zone matches the table passes', () => {
  assert.deepEqual(checkRoutes(table, [route('data/routes/clearfell.json', { id: 'G1_2', name: 'Clearfell', level: 2 })]), []);
});

test('a wrong level, name or id is reported with its file', () => {
  const problems = checkRoutes(table, [
    route('data/routes/clearfell.json', { id: 'G1_2', name: 'Clearfell', level: 3 }),
    route('data/routes/riverbank.json', { id: 'G1_1', name: 'Riverbank', level: 1 }),
    route('data/routes/gone.json', { id: 'G1_99', name: 'Gone', level: 9 }),
  ]);
  assert.deepEqual(problems, [
    { file: 'data/routes/clearfell.json', row: 'zone G1_2', message: 'level 3, the game says 2' },
    { file: 'data/routes/riverbank.json', row: 'zone G1_1', message: 'name "Riverbank", the game says "The Riverbank"' },
    { file: 'data/routes/gone.json', row: 'zone G1_99', message: 'G1_99 is not in WorldAreas' },
  ]);
});

test("a way's from and door must be areas of the table and connections of the zone's graph", () => {
  const graphs = (id) => ({ G1_2: { connections: ['G1_town', 'G1_3'] } })[id] ?? null;
  const ok = { zones: { G1_2: { from: 'G1_town', stops: [{ door: 'G1_3' }, {}] } }, measure: { G1_2: { from: 'G1_town' } } };
  assert.deepEqual(checkWays(table, [{ file: 'data/guides/act1-ways.json', data: ok }], graphs), []);

  const bad = {
    zones: { G1_2: { from: 'G1_1', stops: [{ door: 'G1_77' }] }, G1_3: { from: 'G1_2', stops: [] } },
    measure: {},
    without: { G1_88: 'gone' },
  };
  const problems = checkWays(table, [{ file: 'data/guides/act1-ways.json', data: bad }], graphs);
  assert.deepEqual(
    problems.map((p) => `${p.file}: ${p.row}: ${p.message}`),
    [
      'data/guides/act1-ways.json: zones.G1_2: from G1_1 is not a connection of G1_2 (G1_town, G1_3)',
      'data/guides/act1-ways.json: zones.G1_2.stops[0]: door G1_77 is not in WorldAreas',
      'data/guides/act1-ways.json: zones.G1_3: G1_3 has no graph in data/layouts/ggg',
      'data/guides/act1-ways.json: without.G1_88: G1_88 is not in WorldAreas',
    ],
  );
});

// Without the game: the committed graphs' index holds each campaign area's id, name and level
// from the same table, so the routes and ways must agree with it (hideouts and sub-areas the
// index does not hold are left to the release check).
function indexTable() {
  const index = JSON.parse(readFileSync(join(repo, 'data/layouts/ggg/index.json'), 'utf8'));
  return index.areas.map((a) => ({ Id: a.id, Name: a.name, AreaLevel: a.level }));
}

test("the committed routes and ways agree with the committed graphs' index", () => {
  const rows = indexTable();
  const ids = new Set(rows.map((r) => r.Id));
  const { routes, ways, problems } = checkRepo(repo, rows);
  assert.ok(routes > 70 && ways >= 4, `${routes} routes, ${ways} way files read`);
  const real = problems.filter((p) => !(p.file.startsWith('data/routes/') && / is not in WorldAreas$/.test(p.message) && !ids.has(p.row.slice(5))));
  assert.deepEqual(real, []);
});

test('a copy of the repository with a re-levelled route is reported with its file', () => {
  const copy = mkdtempSync(join(tmpdir(), 'check-areas-'));
  try {
    cpSync(join(repo, 'data/routes'), join(copy, 'data/routes'), { recursive: true });
    cpSync(join(repo, 'data/guides'), join(copy, 'data/guides'), { recursive: true });
    cpSync(join(repo, 'data/layouts/ggg'), join(copy, 'data/layouts/ggg'), { recursive: true });
    const rows = indexTable();
    const ids = new Set(rows.map((r) => r.Id));
    const game = rows.find((r) => r.Id === 'G1_2').AreaLevel;
    const file = join(copy, 'data/routes/clearfell.json');
    const data = JSON.parse(readFileSync(file, 'utf8'));
    data.zone.level = game + 1;
    writeFileSync(file, JSON.stringify(data));
    const problems = checkRepo(copy, rows).problems.filter((p) => ids.has(p.row.slice(5)) || !p.file.startsWith('data/routes/'));
    assert.deepEqual(problems, [{ file: 'data/routes/clearfell.json', row: 'zone G1_2', message: `level ${game + 1}, the game says ${game}` }]);
  } finally {
    rmSync(copy, { recursive: true, force: true });
  }
});
