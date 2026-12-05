// Where exits and tagged places lie, over every layout of the Act 1 zones: the evidence of
// docs/act1-zone-tips.md and of data/guides/act1-ways.json. Per place: the nodes counted, the
// median depth (0 the entrance, 1 the farthest node), the share beyond 0.6, the share of them on
// the way to the zone's far place (scripts/zone-layout.mjs, ZONES) and the directions from the
// entrance on the map as drawn. Usage: node scripts/zone-layout-stats.mjs data/layouts/ggg
import { readFileSync } from 'node:fs';
import { ZONES, ON_THE_WAY, measure, directions } from './zone-layout.mjs';

const dir = process.argv[2] ?? new URL('../data/layouts/ggg', import.meta.url).pathname;
const PLACE = /^(boss|bossman|arena|arena_gate|campsite|witch_hut|soultree|blacksmith|gallows|hamlet|quest|tomb_mid|secret|secret_chamber|mausoleum_centre|hub|highhut|boss_entry|encounter(_mid)?)$/;
const ways = JSON.parse(readFileSync(new URL('../data/guides/act1-ways.json', import.meta.url), 'utf8')).zones;
const pct = (x) => (x === null ? '   –' : `${String(Math.round(100 * x)).padStart(3)}%`);

for (const [area, zone] of Object.entries(ZONES)) {
  let data; try { data = JSON.parse(readFileSync(`${dir}/${area}.json`)); } catch { continue; }
  const names = Object.fromEntries(data.connections.map((c, i) => [c, data.connectionNames[i]]));
  const places = new Set();
  for (const t of data.topologies) for (const q of t.nodes) {
    if (q.exit && q.exit !== zone.from) places.add(`exit:${q.exit}`);
    else if (PLACE.test(q.tag || '')) places.add(q.tag);
  }
  for (const stop of ways[area]?.stops ?? []) if (stop.node) places.add(stop.node);
  console.log(`\n## ${area} ${data.name} (${data.topologies.length} layouts) from ${names[zone.from] ?? 'the start'}, the way to ${zone.far ?? 'nothing named'}`);
  console.log(`  ${'place'.padEnd(40)}   n  depth  middle half  far side  on the way (${Math.round(100 * ON_THE_WAY)}%+: way)  directions`);
  for (const place of places) {
    const m = measure(data, zone.from, place, zone.far);
    if (!m) continue;
    const label = place.startsWith('exit:') ? `exit ${names[place.slice(5)] ?? place.slice(5)}` : place;
    console.log(`  ${label.slice(0, 40).padEnd(40)} ${String(m.n).padStart(3)}   ${m.depth.toFixed(2)}  ${m.middleHalf.map((d) => d.toFixed(2)).join('–')}    ${pct(m.farSide)}        ${pct(m.onWay)}            ${directions(data, zone.from, place)}`);
  }
}
