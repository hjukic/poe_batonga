// Where exits and tagged places lie, over every layout of a zone: the evidence of
// data/guides/act<N>-ways.json (and of docs/act1-zone-tips.md). Per place: the nodes counted, the
// median depth (0 the entrance, 1 the farthest node), the share beyond 0.6, the share of them on
// the way to the zone's far place and the directions from the entrance on the map as drawn
// (scripts/zone-layout.mjs; the entrance and the far place from the data's `measure`).
//
//   node scripts/zone-layout-stats.mjs data/layouts/ggg                    every zone of the data
//   node scripts/zone-layout-stats.mjs data/layouts/ggg G2_4_1             one zone, every tag
//   node scripts/zone-layout-stats.mjs data/layouts/ggg G2_4_1 G2_town exit:G2_4_2
//       a zone not in the data yet: the area it is entered from ("start": where the character
//       starts) and its far place ("-": none)
import { readFileSync } from 'node:fs';
import { ON_THE_WAY, measure, directions, readWays } from './zone-layout.mjs';

const [dir = new URL('../data/layouts/ggg', import.meta.url).pathname, only, fromArg, farArg] = process.argv.slice(2);
const PLACE = /^(boss|bossman|arena|arena_gate|campsite|witch_hut|soultree|blacksmith|gallows|hamlet|quest|tomb_mid|secret|secret_chamber|mausoleum_centre|hub|highhut|boss_entry|encounter(_mid)?)$/;
const ways = readWays();
const pct = (x) => (x === null ? '   –' : `${String(Math.round(100 * x)).padStart(3)}%`);
const zones = only
  ? { [only]: fromArg ? { from: fromArg === 'start' ? null : fromArg, far: !farArg || farArg === '-' ? null : farArg } : ways.measure[only] }
  : ways.measure;

for (const [area, zone] of Object.entries(zones)) {
  if (!zone) { console.error(`${area}: not in the data's measure; name the area it is entered from`); process.exit(1); }
  let data; try { data = JSON.parse(readFileSync(`${dir}/${area}.json`)); } catch { continue; }
  const names = Object.fromEntries(data.connections.map((c, i) => [c, data.connectionNames[i]]));
  const places = new Set();
  for (const t of data.topologies) for (const q of t.nodes) {
    if (q.exit && q.exit !== zone.from) places.add(`exit:${q.exit}`);
    else if (q.tag && (only || PLACE.test(q.tag))) places.add(q.tag);
  }
  for (const stop of ways.zones[area]?.stops ?? []) if (stop.node) places.add(stop.node);
  console.log(`\n## ${area} ${data.name} (${data.topologies.length} layouts) from ${zone.from === null ? 'the start' : names[zone.from] ?? zone.from}, the way to ${zone.far ?? 'nothing named'}`);
  console.log(`  ${'place'.padEnd(40)}   n  depth  middle half  far side  on the way (${Math.round(100 * ON_THE_WAY)}%+: way)  directions`);
  for (const place of places) {
    const m = measure(data, zone.from, place, zone.far);
    if (!m) continue;
    const label = place.startsWith('exit:') ? `exit ${names[place.slice(5)] ?? place.slice(5)}` : place;
    console.log(`  ${label.slice(0, 40).padEnd(40)} ${String(m.n).padStart(3)}   ${m.depth.toFixed(2)}  ${m.middleHalf.map((d) => d.toFixed(2)).join('–')}    ${pct(m.farSide)}        ${pct(m.onWay)}            ${directions(data, zone.from, place)}`);
  }
}
