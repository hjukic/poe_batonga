#!/usr/bin/env node
// Checks the areas the checklists and the places files name against the game's WorldAreas table, so a
// patch that renames, re-levels, re-ids or reconnects a zone shows up before play does.
// Part of `npm run release:check` (scripts/release-check.sh), which dumps the table:
//
//   node scripts/check-areas.mjs <tables> [--repo <dir>]
//
// <tables> holds data/balance/worldareas.datc64.json (poe_data_tools dump-tables --mode json).
// Checks:
// - each route in data/routes/*.json: its zone's id is in the table, with the same Name and
//   AreaLevel;
// - each zone in data/guides/act*-places.json: the zone is in the table, with a graph in
//   data/layouts/ggg; its `from` is an area of the table and a connection of the zone's graph.
// Prints one line per problem, "<file>: <row>: <what differs>"; exit code 1 when there is any.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** WorldAreas rows by Id. */
export function areaTable(rows) {
  return new Map(rows.map((row) => [row.Id, row]));
}

/** Problems of the routes: [{ file, row, message }]. routes: [{ file, data }]. */
export function checkRoutes(areas, routes) {
  const problems = [];
  for (const { file, data } of routes) {
    const zone = data.zone;
    if (!zone?.id) {
      problems.push({ file, row: 'zone', message: 'no zone id' });
      continue;
    }
    const row = `zone ${zone.id}`;
    const area = areas.get(zone.id);
    if (!area) {
      problems.push({ file, row, message: `${zone.id} is not in WorldAreas` });
      continue;
    }
    if (area.Name !== zone.name) problems.push({ file, row, message: `name "${zone.name}", the game says "${area.Name}"` });
    if (area.AreaLevel !== zone.level) problems.push({ file, row, message: `level ${zone.level}, the game says ${area.AreaLevel}` });
  }
  return problems;
}

/** Problems of the places files: [{ file, row, message }]. files: [{ file, data }];
 *  graphs(areaId) gives the zone's graph file (data/layouts/ggg/<id>.json) or null. */
export function checkPlaces(areas, files, graphs) {
  const problems = [];
  for (const { file, data } of files) {
    const known = (row, id, what) => {
      if (id != null && !areas.has(id)) problems.push({ file, row, message: `${what} ${id} is not in WorldAreas` });
    };
    const connected = (zone, row, id, what) => {
      if (id == null || !areas.has(id)) return;
      const graph = graphs(zone);
      if (graph && !(graph.connections ?? []).includes(id)) {
        problems.push({ file, row, message: `${what} ${id} is not a connection of ${zone} (${(graph.connections ?? []).join(', ')})` });
      }
    };
    for (const [zone, entry] of Object.entries(data.zones ?? {})) {
      const row = `zones.${zone}`;
      if (!areas.has(zone)) {
        problems.push({ file, row, message: `${zone} is not in WorldAreas` });
        continue;
      }
      if (!graphs(zone)) {
        problems.push({ file, row, message: `${zone} has no graph in data/layouts/ggg` });
        continue;
      }
      known(row, entry.from, 'from');
      connected(zone, row, entry.from, 'from');
    }
  }
  return problems;
}

/** Reads the repository's routes, places files and graphs and checks them against the table. */
export function checkRepo(repo, worldAreaRows) {
  const areas = areaTable(worldAreaRows);
  const read = (dir, match) =>
    readdirSync(join(repo, dir))
      .filter((name) => match.test(name))
      .sort()
      .map((name) => ({ file: `${dir}/${name}`, data: JSON.parse(readFileSync(join(repo, dir, name), 'utf8')) }));
  const cache = new Map();
  const graphs = (id) => {
    if (!cache.has(id)) {
      const path = join(repo, 'data/layouts/ggg', `${id}.json`);
      cache.set(id, existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : null);
    }
    return cache.get(id);
  };
  const routes = read('data/routes', /\.json$/);
  const places = read('data/guides', /^act\d+-places\.json$/);
  return {
    routes: routes.length,
    places: places.length,
    problems: [...checkRoutes(areas, routes), ...checkPlaces(areas, places, graphs)],
  };
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const args = process.argv.slice(2);
  const tables = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--repo');
  const repoAt = args.indexOf('--repo');
  const repo = repoAt >= 0 ? args[repoAt + 1] : join(fileURLToPath(new URL('.', import.meta.url)), '..');
  if (!tables) {
    console.error('usage: node scripts/check-areas.mjs <tables> [--repo <dir>]');
    process.exit(2);
  }
  const rows = JSON.parse(readFileSync(join(tables, 'data/balance/worldareas.datc64.json'), 'utf8'));
  const result = checkRepo(repo, rows);
  for (const p of result.problems) console.log(`error: ${p.file}: ${p.row}: ${p.message}`);
  console.log(`${result.routes} routes, ${result.places} places files, ${result.problems.length} problems`);
  process.exit(result.problems.length ? 1 : 0);
}
