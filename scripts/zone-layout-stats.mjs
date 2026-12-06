// Where exits and tagged places lie, over every layout of a zone: the evidence of the guides'
// direction lines (docs/act1-zone-tips.md, "Directions"). Per place: the nodes counted, the median
// depth (0 the entrance, 1 the farthest node), the share beyond 0.6, the heading that holds in
// every layout (if any) and the headings from the entrance per node (scripts/zone-layout.mjs; the
// entrance from data/guides/act<N>-places.json).
//
//   node scripts/zone-layout-stats.mjs data/layouts/ggg                    every zone of the data
//   node scripts/zone-layout-stats.mjs data/layouts/ggg G2_4_1             one zone, every tag
//   node scripts/zone-layout-stats.mjs data/layouts/ggg G2_4_1 G2_town
//       a zone not in the data yet: the area it is entered from ("start": where the character
//       starts)
import { readFileSync } from 'node:fs';
import { measure, heading, directions, readPlaces } from './zone-layout.mjs';

const [dir = new URL('../data/layouts/ggg', import.meta.url).pathname, only, fromArg] = process.argv.slice(2);
const PLACE = /^(boss|bossman|arena|arena_gate|campsite|witch_hut|soultree|blacksmith|gallows|hamlet|quest|tomb_mid|secret|secret_chamber|mausoleum_centre|hub|highhut|boss_entry|encounter(_mid)?)$/;
const known = readPlaces().zones;
const pct = (x) => `${String(Math.round(100 * x)).padStart(3)}%`;
const zones = only
  ? { [only]: fromArg ? { from: fromArg === 'start' ? null : fromArg, places: [] } : known[only] }
  : known;

for (const [area, zone] of Object.entries(zones)) {
  if (!zone) { console.error(`${area}: not in the places files; name the area it is entered from`); process.exit(1); }
  let data; try { data = JSON.parse(readFileSync(`${dir}/${area}.json`)); } catch { continue; }
  const names = Object.fromEntries(data.connections.map((c, i) => [c, data.connectionNames[i]]));
  const places = new Set();
  for (const t of data.topologies) for (const q of t.nodes) {
    if (q.exit && q.exit !== zone.from) places.add(`exit:${q.exit}`);
    else if (q.tag && (only || PLACE.test(q.tag))) places.add(q.tag);
  }
  for (const place of zone.places) places.add(place.node);
  console.log(`\n## ${area} ${data.name} (${data.topologies.length} layouts) from ${zone.from === null ? 'the start' : names[zone.from] ?? zone.from}`);
  console.log(`  ${'place'.padEnd(40)}   n  depth  middle half  far side  heading         per node`);
  for (const place of places) {
    const m = measure(data, zone.from, place);
    if (!m) continue;
    const label = place.startsWith('exit:') ? `exit ${names[place.slice(5)] ?? place.slice(5)}` : place;
    const h = heading(data, zone.from, place);
    const held = h ? `${h.word} ±${h.spread}°` : '–';
    console.log(`  ${label.slice(0, 40).padEnd(40)} ${String(m.n).padStart(3)}   ${m.depth.toFixed(2)}  ${m.middleHalf.map((d) => d.toFixed(2)).join('–')}    ${pct(m.farSide)}      ${held.padEnd(15)} ${directions(data, zone.from, place)}`);
  }
}
