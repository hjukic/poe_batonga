# Act 1 zone guides: sources and evidence

The panel shows how to cross the zone you are in: under each open checklist row a short line
on how to get there (in the direction colour), and a line or two for the whole zone
(`data/guides/act1.json`: `hints` by step id and `general`). A line says where to go in words
that hold in every layout of the zone: a direction on the map where all of them agree
("Directions" below), otherwise a clue the player can see, from the guides (the river upstream,
the glowing roots). Shown by `src/zone-guides.ts`, setting "Zone guide". The way drawn under the
rows went in v0.1.152 ("Tried and dropped: the way" below). Each line's sources stay in the file (`src`), not in the panel. The Act 1 routes' own direction notes were folded into the hints
(owner, 2026-11-13: "if i have those 1.2.3 comments why do i need the blue ones under kill
beira"). This file keeps what it all rests on. Started 2026-11-13, after the radar and
layout recognition were parked; Act 1 first. Acts 2–4 have lines too
(`data/guides/act2.json` to `act4.json`: "Acts 2–4 from Angormus" and "From Celteron" below).

## How hints are written (owner, 2026-11-13)

For a league start, levelling fast: "very concise and straight to the point". A line is
read in a second, mid-run: a few words, the one thing that matters.

- One short line under the row it is about: under "Enter The Grelwood" "Past the bridge."
  At most 46 characters: what fits on one line of the panel.
- No word for how far in a place lies on its own (v0.1.136, owner: "do it" on the review of
  the drawings): "Far side, past the bridge." is "Past the bridge."; a line that said nothing
  else is gone ("Away from town, far side." under Kill Beira, "Straight on, far wall." under
  Enter Ogham Village, "Often near the end, by the exit." under Kill Blackjaw). With a rule to
  act on it stays: the Lost City's "Second half: hug the far wall to the exit."
- A direction only where it holds in every layout of the zone (v0.1.152, the owner's choice
  "Directions + clues"): "Up-left, behind a long hut with carts.", "Head up-right from the
  entrance." ("Directions" below). A line that starts with a direction is checked against the
  graphs (`scripts/directions.test.mjs`).
- No percentages and no "N of M" counts (owner, 2026-11-13: "we do not need % on the
  text ... its a noise"): how often a pattern holds is kept in the table below, not in
  the hint. Digits only on level lines ("Level 7 first.") and town errands.
- No rewards for what you do anyway ("Kill Beira", not "+10% cold res"). What a place
  gives may be said where it is the point of the line (the Red Vale's weapon racks).
  Areagne's cauldron (medium flasks) is not said: the owner had it removed on 2026-12-06.
- Side content is an optional row of the checklist; its reason stays on the row (the
  reward on the right), the hint says only where it is.
- No lists, no numbered tips, no tooltips on rows or hints.
- Build-neutral: where to stand, what to dodge, what the place gives; no skill or gem
  advice (the fastest guide plays a grenade Mercenary; its gem moves stay out). Except the
  owner's picks (2026-12-07: "add tips about talisman, rune, pounce over farmlands
  blockage"): Renly's talisman, the Storm Rune, Pounce over the Farmlands blockage.
- Fewer, better lines: a boss gets a line only where one move saves a death; most get
  none.
- No basic or vague lines (owner, 2026-12-04: "we dont need that realy basic explanations like
  aragne spawns step into her hut, or that her hut, halfway in, that doesnt help in anyway"). The
  test: would someone who has played the campaign lose time without this line? It goes when it
  says what the game shows or does by itself (a boss that appears when you get there, a general
  game mechanic, "dodge the big hit"), or places something only vaguely ("halfway in", "near the
  entrance", "at the far end") with no landmark, rule or heading to act on. It stays when it
  changes what the player does: a landmark or a rule that holds in every layout, a skip, a
  missable thing, a choice, a move that saves a death, a level target. What went: "Removed
  2026-12-04" below.

`scripts/guides.test.mjs` checks the mechanical part of these rules, that every key and
condition names a step of the zone's route file, the level targets, and the town errands. Of the rule on vague lines it checks only that no line
says "halfway in".

## Kinds and conditions

A hint is `{text, src}` or a list of them under a step id; `general` lines are for the whole
zone, and in town they are the errands. Optional fields:

| Field | Meaning |
|---|---|
| `kind` | `way` (default: how to get there), `boss` (how to fight it; read before the fight, the panel hides during it), `level` (a level target; reads "Level N first."), `tip` (a time saver, what the place gives, a town errand) |
| `below` | only while the character's level is under it (unknown level: shown); every level line has one |
| `from` | only once the character's level is at least this (unknown level: hidden) |
| `after` | only once that step of this zone is done |
| `until` | only until that step of this zone is done |

A level line comes first under its row. Town errands are pinned to a visit by the leaving
steps (zone entries the log ticks), so a visit never shows more than two, at any level:

| Visit (contract 3) | Errands | Gate |
|---|---|---|
| 1, first arrival | boots with movement speed; damage gloves | until the Grim Tangle waypoint |
| 2, from the Red Vale | the same, and a better weapon if sold | after Clearfell, until the Grim Tangle waypoint |
| 3, from the seals | the same two | as above |
| 4, from Freythorn | "Level 10:" the next weapon base; greater flasks from Una if needed | while under level 12 (the line names the level, so it shows under 10 too), until the Hunting Grounds waypoint |
| 4–5 | a cold-resistance ring for Geonor | from level 12, after the Grim Tangle waypoint, until the Ogham Village waypoint (it shows on the trip from Ogham Village also when the one after Freythorn was skipped) |
| 6, after Geonor | none (grand flasks and the next boots come at 16, after Act 1's vendors) | |

Level targets (gtd): 5 leaving the Grim Tangle, 7 before the Mausoleum (Draven), 8 before
Freythorn, 13 before Ogham Manor, 14 before Geonor; 10 is the town's weapon base errand.

## Sources

| Key | Source | Date / version |
|---|---|---|
| gtd | GuyThatDies, *I Spent One Month Making This Campaign Guide* (YouTube `UdIsZHbhXOY`): the fastest route, zone by zone; level targets, the Miller's corner (removed), the Red Vale's weapon racks, the ring left, per-trip errands. Read through the council's benchmark summary. Since 2026-12-06 also his Mobalytics guides *How To: Campaign EXP* and *How To Complete Act 1* / *Act 2*; see "Level targets from GuyThatDies" below. Since 2026-12-07 his video *How I Complete Act 1 in Under 30 Minutes* (YouTube `-Nfyn3U_HYI`, 8 min, the Act 1 guide spoken), read from its auto-captions; see "GuyThatDies' Act 1 video" below. And *How I Complete Act 2 in Under 40 minutes* (`KKwo1IPKgAU`, 2026-12-05; YouTube refused its captions, so read through his written Act 2 guide); see "GuyThatDies' Act 2 video". | 2026-04-23, 0.5; Mobalytics updated 2026-12-01; videos 2026-11-28 and 2026-12-05 |
| angormus | Angormus (speedrunner), *A TOP SPEEDRUNNER Explains Path of Exile 2 \| Complete Campaign Guide* (YouTube `tm2qTidRc2E`, 3:44 h, Acts 1–4, played as a Warrior). Act 1 read in full from its auto-captions (2026-12-04), then Acts 2–4 the same day; see "From Angormus" and "Acts 2–4 from Angormus" below. | 2026-12-01, 0.5.5 |
| celteron | Celteron, *PoE2 Campaign Route* (celteron.github.io/poe2-campaign-route; text source on GitHub, MIT). Acts 1–4, each step with its reward and hints, for league starts and later runs. Read in full 2026-12-04; see "From Celteron" below. | route 0.1.0, 0.5 |
| maxroll-ls | ZiggyD, *The Comprehensive League Start Leveling Guide* (Maxroll): gear and flask checkpoints by level (medium flasks from Areagne's cauldron, greater at 10 from Una, a cold-resistance ring for the Count). | 0.5.5, updated 2026-09-08 |
| maxroll-secrets | ZiggyD, *Act 1 Campaign Secrets Guide* (Maxroll): where each secret is (sarcophagus, workshop chest, gallows, Candlemass's psalm, Forgotten Riches). | 0.3.0, updated 2025-08-27 |
| domistae | Domistae `poe2-leveling`, `poe2_act1_guide.html` at `f682e2b`: the route files' source; its boss notes (Crowbell's slam, the King in the Mists' curses). | 0.5.5 |
| poevault | poe-vault.com, *Act 1 Boss Guide*: each boss's attacks and phases (Asinia's bone cage, Geonor's frost sigils). | no date or version; read 2026-11-13 |
| codex | Mobalytics, *Campaign Layout Guide: Act 1* (Lolcohol; Campaign Codex: Haddoq, Guitaraholic, CrimsonCasts, Angormus). Generalised patterns per zone with confidence levels; 30–40 instances per zone observed. | updated 2026-05-23; warns that 0.5 reworked some zones |
| poe2way | poe2way.com act guide, Act 1: per-chapter cards; environmental clues tagged 0.5.0. | ~2026-05 |
| maxroll | Maxroll, *Path of Exile 2 Campaign Guide*: zone order, waypoints, what is optional. | 2026-06-02 |
| aoeah | AOEAH, *PoE 2 0.5 Campaign Speedrun & Fast Leveling Route Guide*: general habits (wall hugging). | 2026-05-22 |
| data | The game's layout graphs from the owner's install (`data/layouts/ggg`): every layout a zone can have, with its exits and tagged places. | counted 2026-11-13 |

The community guides were written for Early Access 0.4/0.5; the data is from the game as
installed. Where they disagree, the tips follow the data.

## How the data was counted

For every layout of a zone: the node of the exit the player comes in by (campaign order),
the distance from it to every other exit and tagged place, as a share of the farthest
node's distance. "Far side" is beyond 0.6 of it. Distances are on the map as drawn (the
45° turn, up-down at 0.54), so they come out about the same however the zone is turned. A
direction is said only where every layout agrees ("Directions"): most zones' layouts lie
turned round or mirrored (Ogham Farmlands, 2026-11-13).

`node scripts/zone-layout-stats.mjs data/layouts/ggg` prints it for every exit and tagged place
of each zone of Acts 1 to 4 with the heading that holds, if any (`scripts/zone-layout.mjs` is
the one home of the geometry; the directions' test uses the same code).

## Directions

v0.1.152 (owner, 2026-12-06: "since currently it is not really helpfull i would like of you to
improve on it"; asked, the owner chose "Directions + clues"). A place gets a direction when,
seen from the entrance the player comes in by (campaign order), every node that stands for it
in every layout of the zone (at least two) lies within 45° of one of eight headings on the map
as drawn: up, up-right, right, down-right, down, down-left, left, up-left (`heading` in
`scripts/zone-layout.mjs`, over the places in `data/guides/act<N>-places.json`). Where no one
heading holds, two neighbouring ones may (v0.1.155, owner: "can you now review all the zones and
check if we can improve on layout guides"): every node lies from 45° before the first to 45°
past the second, a 135° sector, said "Up-left or up". 25 of the 118 places hold one or two:

| Zone | Place (rows) | Heading | Widest from the mean | Layouts | Line |
|---|---|---|---|---|---|
| Mausoleum of the Praetor | Forgotten Riches | up or up-right | 51° | 12 | "Up or up-right. Pillar switch by a checkpoint." |
| Ogham Farmlands | Una's lute | up-left | 13° | 32 | "Up-left, behind a long hut with carts." |
| | Ogham Village | left or up-left | 53° | 32 | "Left or up-left from the entrance." |
| Valley of the Titans | Relic Altar (the waypoint's room) | up-left or up | 60° | 4 | "Up-left or up: take charges over duration." |
| Jungle Ruins | Venom Crypts | up-left or up | 72° | 16 | "Up-left or up; follow snakes on the ground." |
| | Silverfist | up-left or up | 68° | 16 | "Up-left or up. Cornered? Respawn resets him." |
| | Gwendolyn's camp | up-left | 52° | 16 | "Up-left. Save the camp: they point the way." |
| Infested Barrens | Chimeral Wetlands | left or up-left | 49° | 18 | "Left or up-left, where sand turns to jungle." |
| Jiquani's Machinarium | Blackjaw; the Sanctum | down-left | 20°, 20° | 12 | zone: "Head down-left from the entrance." |
| Jiquani's Sanctum | Medium soul cores | up-left | 33° | 4 | "Up-left. No core? Respawn: they move." |
| Abandoned Prison | Forael; Forgotten Cells; Armoury; Solitary Confinement | up-right; up-right; up-right; up or up-right | 47°, 45°, 10°, 71° | 4 | zone: "Head up or up-right from the entrance." |
| Isle of Kin | Flayed sailor | up | 39° | 8 | "Up from the entrance." |
| | Doomed Mine; Beast Pen; Blind Beast; Volcanic Warrens | up-left or up | 62°, 46°, 48°, 58° | 8 | zone: "Head up-left or up from the entrance." |
| The Excavation | Excavated Cache; Benedictus | up-left or up | 65°, 39° | 5 | zone: "Head up-left or up from the entrance." |
| Ngakanu | Mad Butcher; Heart of the Tribe | up-right | 7°, 27° | 4 | zone: "Head up-right from the entrance." |
| Heart of the Tribe | Tavakai | up-right or right | 62° | 3 | "Up-right or right. Sun blast: hug the edge." |

A zone line where every place of the zone the graphs have (away from the entrance, in two
layouts or more) lies in its sector; a row's line otherwise, merged with the line it had (one
line under a row). Until v0.1.155 the Abandoned Prison's zone line said "up-right", which its
exit to Solitary Confinement leaves in some layouts (238° to 343°); the test now checks a zone
line against every place. The other 93 places lie in more than a quarter of the directions over
their layouts: a direction there would be wrong in some runs, so their rows keep a clue the
player can see where a source gives one. `scripts/directions.test.mjs` fails when a place that
holds a heading has no line whose words cover it, and when a line starts with a direction that
does not hold (a row's for its place, a zone line for every place). A waypoint or portal into
the zone lands elsewhere: the lines say "from the entrance".

Looked at in the same review and not used: a half of the map (every node above the entrance,
say) holds for 12 more places, but mostly where the entrance is at the map's edge, which the
player sees anyway. Rules between places over every layout: Kedge Bay is one chain of rooms in
all 8 layouts (no node with three ways), so Tombgrowl, the Abandoned Ship and the Dead Man's
Chest are all on the way to Journey's End: the zone line "Hug the coastline: everything is on
the way." (`data`, Angormus, Celteron). The Jungle Ruins' exit to the Infested Barrens is within
0.19 of the zone's span from the Venom Crypts' in every layout (Celteron's "Close to the Venom
Crypts' exit.", now also `data`); Aggorat's exit to the Black Chambers is next to the node
tagged `sacrifice_river` in every layout (Celteron's red canal). The graphs' edge kinds are
mostly tile joints (`woods_cliff`, `rooms`), not something the player sees.

### Straight across, and thirds of the map (v0.1.156)

Mobalytics' layout guides for Acts 2 to 4 (source `codex` in act2.json to act4.json; read in the
browser on 2026-12-06, owner: "can you use browser and open those mobalytics layouts") say of
many zones that the boss or exit is "opposite the entrance". Measured: `across` in
`scripts/zone-layout.mjs` holds when, in every layout, every node of the place lies within 25°
of the line from the entrance through the zone's middle (the mean of its nodes) and at least
0.45 of the way to the farthest node. It holds however the zone is turned or mirrored, so it
holds where no compass word does. Said "Straight across" (Mobalytics' visible clue after it
where one fits):

| Zone | Place (row) | Widest off the line | Depth | Line |
|---|---|---|---|---|
| Mud Burrow | The Devourer | 6° | 0.81–1.00 | "Straight across from the entrance." |
| Traitor's Passage | The Halani Gates | 18° | 0.73–1.00 | "Straight across; stairs always lead up." |
| The Halani Gates | Jamanra | 13° | 0.61–0.78 | "Straight across: follow the bridges." |
| The Lost City | Buried Shrines | 8° | 0.79–0.96 | "Straight across; exit tile shaped like wings." |
| The Bone Pits | Iktab & Ekbab | 23° | 0.77–1.00 | "Straight across; green fires mark the path." |
| Deshar | Vultures; Path of Mourning | 22°, 16° | 0.47–0.64, 0.60–0.84 | "Straight across: green, rotten ground."; "Straight across from the entrance." |
| The Spires of Deshar | Tor Gul | 18° | 0.51–0.67 | "Straight across from the entrance." |
| Sandswept Marsh | Ziggurat Encampment; Orok Campsite | 17°, 16° | 0.68–0.95, 0.74–1.00 | "Straight across from the entrance."; "Straight across, at the edge; kill both rares." |
| The Azak Bog | Ignagduk | 10° | 0.80–0.92 | "Straight across from the entrance." |
| Singing Caverns | Diamora | 22° | 0.46–0.82 | "Straight across; louder singing is closer." |

Farmlands, the Infested Barrens, the Machinarium, Ngakanu and the Abandoned Prison have places
straight across too; their compass lines already hold. `mapThirds`: a place in the same third
of the whole map in every layout. Rudja is in the top third of the Mawdun Mine in all 4 layouts
(Mobalytics: "keep moving upward"): "At the top of the map; bring fire resistance." Also from
the graphs: the Valley of the Titans' three seal shrines lie left, up and up-right of the
entrance, one each, in all 4 layouts ("Seals: left, up and up-right of the entrance."), and the
Arastas exit to the Excavation up or up-right ("Up or up-right from the entrance."). New places
for these, with the room files' proof in their notes: the Mud Burrow's `boss`, the Mawdun Mine's
`bossman`, the Bone Pits' `boss`, the Valley's `shrine_1` to `shrine_3`, Arastas'
`exit:G4_10`. Count Geonor is right of the Ogham Manor's entrance in all 16 layouts (`boss`,
the Baron's arena), but the Manor has floors and the graph is drawn flat: not said.

Mobalytics' clues taken without a measure: Buried Shrines' way down, "Look for a crown-shaped
tile past a bridge."; the Spires, "Get Tor Gul's checkpoint first: swarms spawn." (the Sisters'
shrine). The route's note "The boss arena is at the top" (Azak Bog, Domistae) is removed:
Ignagduk is anywhere from 0.17 to 0.95 down the map; he is straight across.

Mobalytics' claims the graphs do not back: the Temple of Chaos "always at the top" of the
Chimeral Wetlands (0.00 to 0.85 down the map); Ignagduk "in the top right quadrant"; Silverfist
"most often in the top third" (no third holds; "most often" is said by Mobalytics too). Not
measurable from the graphs: which way a tile faces (Xyclucian's arena "always faces West", the
Buried Shrines' boss tile "facing Northeast").

`scripts/directions.test.mjs` checks every such line: a line that starts "Straight across" holds
`across` for its place, "… of the map" a third, "Seals: left, up and up-right of the entrance"
one word for each of the row's places and a place for each word; and a place that holds a
heading or `across` has a line that says one that holds.

Clues brought back with the directions, now that nothing else shows where these places are
(B1 had taken them out as vague, "Removed during polish (B1)"): the Hunting Grounds' blood
trails to the Crowbell (a zone line until he is dead; codex, poe2way, Angormus, Celteron), the
Drowned City's bottom path to the Molten Vault (Angormus, Celteron) and Aggorat's red canal to
the Black Chambers (a zone line until the row is ticked; Celteron).

## Where a row's place is

What `data/guides/act1-places.json` holds, and the numbers measured for the way drawn under the
rows (v0.1.133 to v0.1.151), kept as evidence:

- **A place is a row's.** The graph tag or exit a row goes to is the route file's
  `navigationTarget` where it has one (Draven `boss`, Una's lute `quest`, the smithy
  `blacksmith`, the gallows `gallows`); otherwise the tag the row's text names (the Mausoleum's
  `secret_chamber` for Forgotten Riches, the Grelwood's three `tree_root` seals). Where one node
  serves several rows they are one place, named per row (the Miller's exit to town; Draven's
  room has the way back to the Cemetery; the Executioner's arena holds the exit to the
  Ramparts, `teleport1disabled-Arena`). A row whose place no graph tags and no source gives has
  no mark: Delwyn, the crop circle, the Executioner's wall, and waypoints without a graph tag.
  Una and the waypoint in the Grelwood are at the Tree of Souls (`soultree`), so both have a mark.
- **Depth**: the place's distance from the entrance the player comes in by (campaign order) as
  a share of the farthest node's, the median over every layout and every node that stands for
  it (where a layout has several candidates, as the Cemetery's doors, all of them). By hand only
  with a source in `src`, and then not a measurement: one of the two rough positions the
  sources give, 0 at the entrance and 0.9 on the far side. The Wounded Man at the start
  (`game`), the Sarcophagus at the far wall (codex, maxroll, maxroll-secrets).
- **On the way** (the drawing's `way`): going to the place first makes the straight run from the entrance to
  the zone's far place at most 15% longer, in at least 60% of its nodes. The far place
  (`measure` in the data file, per zone): the far exit, or the boss of a dead end. The Cemetery
  has none (its way leads to the two doors and back to the gate at the entrance): only the gate
  is on its line, and the Sarcophagus by its source.
- **Lachlann's gate** (the Cemetery): "Talk to Lachlann" and "Open the Memorial Gate" are at
  the node the player comes in by, which the graphs tag `arena_gate`. In all 12 layouts the
  node tagged `arena` lies straight behind it (the same row or column), on the outward side, at
  the map's edge: behind the player as they come in, not 0.38 of the way into the zone, which is
  what its straight-line depth would say. So "Kill Lachlann" and "Enter Hunting Grounds" share
  the gate's place, at depth 0. The graphs do not model the locked gate: the arena's edges lead
  into a chain of thick-wall rooms that also reaches the rest of the zone, so whether it can be
  entered another way is not known ("Not confirmed" below). Lachlann at the entrance: Angormus,
  the codex.

| Zone | Place (rows) | Depth | Middle half | On the way | Tag or source |
|---|---|---|---|---|---|
| The Riverbank | Wounded Man | entrance (0, by hand) | | on (start) | `game` |
| | Bloated Miller / Encampment | 0.81 | 0.52–0.91 | 100%: on | `exit:G1_town` |
| Clearfell | Campsite | 0.64 | 0.57–0.80 | 45%: off | `campsite` |
| | Beira | 0.66 | 0.55–0.73 | 40%: off | `boss` |
| | Mud Burrow | 0.77 | 0.54–0.89 | 18%: off | `exit:G1_3` |
| | The Grelwood | 0.85 | 0.76–0.89 | 100%: on | `exit:G1_4` |
| The Grelwood | Waypoint | 0.25 | 0.22–0.37 | 83%: on | `soultree` |
| | Areagne | 0.46 | 0.39–0.49 | 75%: on | `witch_hut` |
| | Grim Tangle | 0.48 | 0.46–0.56 | 50%: off | `exit:G1_6` |
| | Runic Seals (three) | 0.53 | 0.44–0.62 | 56%: off | `tree_root_1–3` |
| | Gerung (optional) | 0.62 | 0.56–0.70 | 67%: on | `bossman` |
| | The Red Vale | 0.84 | 0.74–0.89 | 100%: on | `exit:G1_5` |
| The Grim Tangle | Cemetery | 0.98 | 0.89–1.00 | 100%: on | `exit:G1_7` |
| | Ervig | 1.00 | 0.70–1.00 | 50%: off | `boss` |
| Cemetery of the Eternals | Lachlann, Memorial Gate, Hunting Grounds | 0 | | on (entrance) | `arena_gate` (the entrance node; his arena lies behind it) |
| | Tomb (opposite wall) | 0.48 | 0.36–0.79 | no far place | `exit:G1_9`, three candidates; side: codex |
| | Mausoleum | 0.49 | 0.36–0.61 | no far place | `exit:G1_8`, two or three candidates |
| | Sarcophagus | far side (0.9, by hand) | | on (source) | codex, maxroll, maxroll-secrets: "Far wall" |
| Mausoleum of the Praetor | Forgotten Riches (optional) | 0.63 | 0.56–0.73 | 0%: off | `secret_chamber` |
| | Draven / Cemetery | 0.66 | 0.58–0.80 | the far place | `boss` (also the exit) |
| Hunting Grounds | Ritual | 0.42 | 0.32–0.55 | 67%: on | `ritual`, `ritual_ledge_*`, `ritual_wall_cc` |
| | Crowbell | 0.60 | 0.55–0.74 | 17%: off | `crowbell_v1`, `crowbell_v3` |
| | Freythorn | 0.78 | 0.74–1.00 | 100%: on | `exit:G1_12` |
| | Ogham Farmlands | 0.83 | 0.53–0.93 | 25%: off | `exit:G1_13_1` |
| Ogham Farmlands | Una's Lute | 0.27 | 0.23–0.45 | 81%: on | `quest` |
| | Ogham Village | 0.87 | 0.76–0.87 | 100%: on | `exit:G1_13_2` |
| Ogham Village | Smithing Tools / Blacksmith's Chest | 0.47 | 0.42–0.66 | 33%: off | `blacksmith` |
| | Executioner / Leitis / Manor Ramparts | 0.70 | 0.61–0.73 | 100%: on | `exit:G1_14` (in the arena) |
| The Manor Ramparts | Gallows | 0.55 | 0.52–0.70 | 0%: off | `gallows` |
| | Ogham Manor | 0.85 | 0.49–0.96 | 100%: on | `exit:G1_15`, four or five candidates |

Zones the drawing left out (no one place for a row: no direction either):

| Zone | Why |
|---|---|
| Mud Burrow | One place: the Devourer at the far end (1.00, `boss`); the way back is the entrance. |
| Root Hollow | One place: the Rotten Druid (optional; the area opens after Count Geonor). |
| The Red Vale | The Rust King's place is in no graph and no source; the three obelisks are three spots in every direction (`encounter`, 0.44–0.64), no one place. |
| Tomb of the Consort | One place: Asinia with the way back (0.83, `boss`, two candidates). The Haunted Treasure is one of two or three `secret` spots, 0.27 to 0.70 (and not at the junction in the graphs): no one place. |
| Freythorn | The three ritual altars lie in every direction (`ritual_1–3`, 0.27 to 0.68), so no one place stands for the row; the King's arena alone (0.57) would be one place. |
| Ogham Manor | One place: Count Geonor at the far end (1.00, `boss`). Candlemass's room has no tag; the sources say only "first floor, far wall". |

## Places in Acts 2 to 4

`data/guides/act2-places.json` to `act4-places.json` (2026-12-05, v0.1.134; until v0.1.151 the
drawing's `act<N>-ways.json`, with depths, "on the way" and each drawing-less zone's reason): per
zone the area it is entered from, and per place its rows, its node and a `note` with its proof.

How a node was matched to a row, beyond Act 1's rules:

- **The game's room files say what stands in a tagged room.** A graph node's `tag` is the tag
  of the room file (`.arm`) it is made from, and that file lists the room's monsters and boss
  spawners, chests, quest objects, waypoints, area transitions, and objects whose `.ot` file
  names a minimap icon or shows a title card. Read-only, with `poe_data_tools`
  (`extract "metadata/terrain/gallows/act<N>/**"` for the rooms and objects; `dump-tables` for
  Chests, MinimapIcons, NPCs, MonsterVarieties, ClientStrings, WorldAreas). A node is a row's
  place when its room holds the thing the row names and no other room of the zone does: the
  Beckoning Clam's chest and icon in `treasure`, the Meeting House icon in `PaHoldout`, Matiki
  and the well in `sinkhole_entrance`, the "Faridun War Cache" chest in `landmark`. A tag whose
  room proves nothing has no mark (the Lost City's `boss`: an empty arena; the Ninth Treasure's
  room is in no graph).
- **A title object stands in the room of its thing** (`AncientSeal1Title` to `3Title` in the
  three shrine rooms of the Valley of the Titans, the Queen's arena title, the final lever's):
  so the Valley's Relic Altar is the waypoint room (`MedallionTitle`, "Offering to Amrit"); the
  thing the player uses there (`MedallionUI`) is in no room file. To see on one run.
- **An exit named only in a node's keys.** A node's `exit` names its first connection; others
  are `entranceN` keys (the Titan Grotto's door on the Valley's arrival node, the Eye of
  Hinekora's way down at `sinkhole`). Such a stop names the node's tag.
- **A row of several rooms** has one mark, at the room that ends it, and the `note` names the
  others: the Matlan Waterways' pressure pads at the final lever (`boss`, 0.91; the pads before
  it in three rooms on the way there). The Waterways' far place is that lever: the Azak Bog's
  door (0.42) is a branch on the way back. Two rooms with nothing in common are two rows (the
  Abandoned Prison's Armoury and Forgotten Cells, below).
- **A room behind stairs or a way down** is drawn at the stairs: Keth's Abandoned Prayer
  (`landmark_01`), the Buried Shrines' Heart of Keth with Azarian and the Water Goddess
  (`bossentrance`).
- **Two spots, one room** (`a|b`): the Apex of Filth's two pool nodes both carry the key
  `shuffle1`, one room is the Queen's arena and the other empty; read from the key's name, the
  game puts the arena at either spot, so the measure is over both (0.55 either way).
- **No drawing where the straight-line depth would lie** (v0.1.151): Shrike Island is a spiral to the
  centre, and its Scourge (0.25) would be drawn before the Corpse Nest (0.43) that the walk
  reaches first. The same lesson as Lachlann's gate.
- **No `door` in Acts 2 to 4**: every area the player comes back from has a waypoint
  (WorldAreas).

What the room files corrected in the checklists (`data/routes/`):

- Deshar: The Unremembered is the first row (its chest is 0.26 in; the Vultures 0.55).
- Jungle Ruins: the waypoint stands in the entrance room, not by the Venom Crypts; the row says
  so and is the zone's first.
- Jungle Ruins: the row "Jungle Grave: summon Servi" is removed. The game has that event once,
  at the Azak Bog's door in the Matlan Waterways ("Corpse by the Bog: Servi", the same belt).
- Apex of Filth: the Queen's target is `filth_pools`; `boss` is the Cauldron Keeper's room.
- Abandoned Prison (v0.1.135): "Armoury, Forgotten Cells" is two rows. "Kill Fallen
  Quartermaster (Armoury)" gives the Jewel (Domistae: "Armoury (kill the elite for a Jewel +
  Blackstone) & Forgotten Cells (loot)"; the rare's name from the room's guard pack);
  "Forgotten Cells (loot)" is its own room (`boss`, 0.74).

Rows in the order of the walk (v0.1.135, owner: "do recommended changes"): where the list had
an optional place before a nearer one, the nearer comes first, so the way no longer runs out
and back. Keth: Kabala (0.45), then the Abandoned Prayer (0.67). Sandswept Marsh: the Hanging
Tree (0.43), Rootdredge (0.47), then the Orok Campsite (0.84). Traitor's Passage: the Bell
Chest (0.52), then Balbala (0.77). Whakapanu: Clawcrunch (0.54), then the Great White One
(0.76). Abandoned Prison: Forael (0.54), the Forgotten Cells (0.74), the Armoury (0.77). An
optional row is never ticked by a later one, so no tick changes.

v0.1.136: the Hunting Grounds' ritual (0.42, nearer than the Crowbell in 20 of 24 layouts)
comes before the Crowbell (0.6); neither row is ever ticked by another. Left as they are,
since the order changes by layout: Kedge Bay's Tombgrowl, Abandoned Ship and Dead Man's Chest
(0.6, 0.65, 0.7: Tombgrowl nearer than the ship in 3 layouts of 8, the ship nearer than the
chest in 4) and the Excavation's cache and Benedictus (0.85, 0.91: the cache nearer in 3 of
5). A step back of less than about a tenth of the zone between two medians is no order.

Not confirmed, each settled by one run: the Relic Altar at the Valley's waypoint; what
`shuffle1` does (the Apex); Asala's first gate drawn as a branch (on the way in half the
layouts) though the caravan passes it.

Lines the graphs or room files contradict, corrected in v0.1.135: "Go the way the first
titan face looks." (Valley of the Titans) is now "The door is where you came in." (the Titan
Grotto's door is on the node the player arrives at; source `data`). Dropped, since no
direction holds over the layouts: "In the north of the island." (the Great White One: west or
east of the landing in six layouts of eight), "Up and left; up and right if mirrored."
(Ignagduk: four directions over eight layouts), and the route's note "Altar top right, Black
Chambers top left" (Aggorat: both differ by layout). The Azak Bog door's evidence text no
longer says "near the end of the zone" (it is 0.42 in; the far end is the lever).

## Community claims the data does not back

- **Clearfell: "the boss is always in the north"** (codex). On the map as drawn Beira lies
  east or north-east of the town exit in 31 of 48 boss nodes, and on the far side in two of
  three. The tip says "usually on the far side".
- **Grelwood: "the Red Vale is in the same quadrant as the Brambleghast 87% of the time"**
  (codex): not checked (the boss is on the far side in only half the layouts).
- **Mausoleum: Draven on the line through the wheel tile (75%), in the opposite corner**
  (codex, CrimsonCasts, Angormus): the graphs tag the wheel tile (`mausoleum_centre`, 0.34) and
  Draven's arena too (`boss`, the node with the way back to the Cemetery): 0.66, beyond 0.6 in
  two of three layouts, on the far side but not the farthest corner. The way draws him there.

## Tried and dropped: the way (v0.1.133 to v0.1.151)

Under the rows, a zone's places by depth: the entrance at the bottom, the far place at the top,
each place a checklist row's, on the line when on the way to the far place, a branch when off
it, and a triangle where the app last saw the player. The owner, 2026-12-06: "currently it is not
really helpfull". Depth alone says how far, not which side: left and right differ from layout to
layout, and which layout is in play the app cannot tell without reading the map (removed for good
in v0.1.151, `docs/decisions.md` D25). Removed in v0.1.152 (D26) with what only it used:
`src/guide-way.ts`, the setting "Layout guide", where the player was last seen (the view's
`lastSeen`, `lastSeenByHand`, `changedUnseen` and `cameFrom`, the core's rows walked past), the
quest reader's difference between a watched change and a catch-up, `scripts/way-sheet.mjs`. Kept:
each row's place (`act<N>-places.json`) and the directions measured from it.

## Tried and dropped: the schematics (v0.1.107 to v0.1.132)

One drawn pattern per zone, after the Mobalytics layout guide: the zone's usual shape from the
entrance, the route as glass tubes, places in five colours by kind, clue words (river, roots,
mushrooms) on wavy lines. The owner, 2026-12-05: "they are not clear what has to be done, the
style is also strange they are glass cylinders". The layout council of 2026-12-05 found (F1)
that the schematics put places where the layout graphs mostly do not have them (Clearfell's
Mud Burrow drawn near the entrance, at 0.77 in the graphs; the Grelwood's waypoint and Grim
Tangle on opposite sides in 8% of layouts; the Mausoleum's Draven in the far corner); and that
they showed where, not what next (F2), appeared only once the first row had a place and moved
the panel by about 190 px (F3), and repeated the lines under the rows (F8). Replaced by the way
through the zone ("Tried and dropped: the way"). What they held that the graphs or a source back went into it: the
Cemetery's opposite walls, the Ramparts' far exit, Una's lute near the Farmlands entrance;
Freythorn's hub and the Manor's floors are not rows' places and are not drawn.

## Tried and dropped: every layout over each other

v0.1.106 drew every layout of the zone laid over each other from the entrance. The owner:
"that drawing does not help, i was thinking something like those mobalytics, where i get an
idea of the layout and know what to follow or do in each zone". Replaced by the schematics
in v0.1.107. What the overlay showed went into them: the Brambleghast next to the Red Vale
exit, Una's lute in front of the Farmlands entrance, Lachlann's arena behind you as you come
into the Cemetery.

## From Angormus (2026-12-04)

The owner asked to bring the speedrunner's Act 1 into the guide ("he is a profi speedrunner").
Taken in v0.1.124:

- New lines: Areagne appears as you leave her hut (removed); checkpoints refill flasks (Red Vale, until
  the Rust King) (removed); the Cemetery's waypoint is not taken automatically (until the Mausoleum);
  Draven in the opposite corner (merged with the codex's wheel tile); the Haunted Treasure at
  the Tomb's junction, both sides; the crop circle's rares appear when you cross its middle (removed);
  the lever pulled while the Executioner's loot drops; the Manor's third floor past the table;
  Candlemass after Geonor, while his loot drops.
- The row "Talk to Una" at the Tree of Souls is gone: he portals out after the seals and
  talks to her in town (`town-una-roots`); the seals row says so.
- Confirmed (source added): the Red Vale upstream, the weapon racks, Areagne's cauldron (removed 2026-12-06),
  Una's song skipped, Lachlann near the entrance (removed), the Memorial Gate respawn, checkpoint
  travel (removed), the Hunting Grounds' edges, blood trails and signposts, the Executioner's wall, the
  Manor's floors, level 14 for Geonor.

Not taken: his Warrior's weapon steps (a Forge Maul at item level 11, a new instance of the
Mausoleum for item level, the Farmlands blockage jumped with Pounce: build-specific); his
zone order (the Farmlands and Ogham Village before Freythorn, with Freythorn's waypoint
grabbed early; the visits follow either order); "magic packs are worth three times the
experience" (general play, not a place); the Forbidden Rites rituals (gone in 1.0). His
Acts 2–4: next section.

## Acts 2–4 from Angormus (2026-12-04)

The owner asked for the same from his Acts 2–4 ("now do the same for acts 2-4 from his
video"), a week before 1.0: this lifts `PLAN.md`'s hold on Acts 2–4 guide text. Every line is
his 0.5.5 run, read from the auto-captions, with no second source; check them in 1.0. Taken
in v0.1.125 (`data/guides/act2.json`, `act3.json`, `act4.json`; the same text rules as Act 1,
`scripts/guides.test.mjs`):

- **Act 2.** Ways: Rathbreaker toward where the thrown spheres came from, the Faridun war
  cache in an open area by the wall, the Halani Gates' stairs always up, the Bone Pits'
  green fires, Kabala along a wall where the snakes are, the Buried Shrines' far wall, the
  Spires' outside wall, Zalmarath over the middle bridge, Deshar's lanterns and the vultures'
  rotten ground, the Unremembered near the start, Tor Gul at the far end. Bosses: Rudja's
  flamethrower (removed), Jamanra's lightning slam (removed), one of Iktab and Ekbab first (removed), the vultures pulled
  one at a time, Tor Gul's breath (removed). Tips: the raider camp chest (a level 2 support gem), the
  Mastodon Badlands before Keth (Kabala's gem is better), talks skipped with Esc (removed), the Mawdun
  lift skipped by a checkpoint respawn, impaled corpses drop weapons, the Trial's blue chests,
  the resistance you lack from the water goddess (removed), the relic's charges, log out from the
  Dreadnought to land in town. Level 27 before the Dreadnought.
- **Act 3.** Ways: Rootdredge through the middle, the Orok basket at the very edge, the
  Ziggurat along the edge, Silverfist in the middle (removed), the Jungle Ruins' waypoint straight
  out, the snakes to the Venom Crypts, the Wetlands where sand turns to jungle, Blackjaw by
  the exit, the medium soul cores around the outside, the Molten Vault's bottom path, frost
  cores past the lava, Napuatzi across the water, Doryani after two crossings. Bosses:
  Silverfist reset by a checkpoint, Xyclucian off his pillar, Mektul's molten gold, the
  Queen of Filth up close, Ketzuli's channel. Tips: log out while Oswald walks over, the
  thawing charm from the spear, the waypoint to the Drowned City, the troubled camps point
  the way, the Trial of Chaos' last monsters on the minimap (removed), soul cores lost to a respawn,
  portal out from Alva's lore at Kopec, the four idols sold together, the Black Chambers'
  checkpoint back. Levels 32 before the Trial of Chaos, 39 before Aggorat.
- **Act 4.** Ways: Kedge Bay's coastline, Journey's End's edge, the necromancers' chapel
  key and the outside wall to the chapel, Solitary Confinement's outside wall, Shrike
  Island's spiral and its cave checkpoint for the map piece, the Isle of Kin's wall and its
  first part for the map piece (removed), the Volcanic Warrens' lava flow, the shark called at the
  water's edge (removed), the coral to the Singing Caverns, Diamora's singing, the Eye of Hinekora's
  inside wall then the outer wall for the Silent Hall, the Halls of the Dead's outside wall
  for the trials, Arastas' bells, Ngakanu's outside wall, Heart of the Tribe's mid-zone
  checkpoint as the wrong way. Bosses: the Prisoner's ballista, the Scourge's slam, Torvian's
  rocks onto the casters, Tavakai up close. Tips: the exploding boat, the chapel key lost by
  leaving, life recovery from flasks, levers rolled out of, the spire's speed buff, the
  magma twins' ring by kill order, Clawcrunch only once, talk to Matiki before leaving,
  right-click the tattoos, the Hooded One in town before Arastas, the church pack cleared
  before a respawn, Arastas and Ngakanu vendors sell only rares.
- **Rows he skips are optional now** (hidden on the fast list, shown with "Optional
  content"): Act 2's Hooded One in the Vastiri Outskirts, the first trip to the Halani Gates
  and Asala's talks about the gates and Risu (he goes to Mawdun Quarry first); Act 4's
  Hooded One after each weapon piece (the Singing Caverns, Shrike Island, Solitary
  Confinement, the Excavation: "you don't need to speak to him"). The Act 2 town's first
  visit now leaves to Mawdun Quarry.

Not taken: his Warrior's build (Smith of Kitava, Shield Wall supports, gear taken off for
rolling slam, the armour chest taken off for its hidden movement-speed penalty, gambling at
Tujen at 46, flasks bought with spare gold, Tavakai's lesson); leap and Pounce gaps (the
Prison gate, Solitary Confinement's gates, Ngakanu's dock, the Excavation's wolf-form walk);
Act 3's portal skip at the canal mechanism (a timing trick); his Act 4 island order (Kedge
Bay first; he says the order does not matter and 1.0 moves the rewards; the visits follow
either order); league-mechanic rewards per zone (Expedition, delve, abyss: they change with
the league); the Excavation's sections by clock direction (the captions are unclear);
Kaimana's and the pearl amulet's trips; skipping Alva in Jiquani's Sanctum (her row stays).

## Level targets from GuyThatDies (2026-12-06)

The owner asked to review the sources and look for newer speedrunner guides, then said "pls
apply". GuyThatDies' Mobalytics guides (*How To: Campaign EXP*, *How To Complete Act 1* and
*Act 2*, all updated 2026-12-01) were read in the browser; they are the newest source. His EXP
guide gives the level to be close to when entering each zone; taken where he says the level
matters, as "Level N first." (shown only while under N) on the row that enters the zone, first
on its row (v0.1.157):

| Zone entered | Row | Level |
|---|---|---|
| Ogham Manor | `G1_14/enter-ogham-manor` | 12 (was 13, from his April video) |
| Buried Shrines | `G2_4_2/enter-buried-shrines` | 21 |
| Valley of the Titans | `G2_town/travel-valley-titans` | 22 |
| The Titan Grotto | `G2_6/enter-titan-grotto` | 23 |
| Deshar | `G2_town/travel-deshar` | 24 |
| Path of Mourning | `G2_8/enter-path-of-mourning` | 25 |
| Jungle Ruins ("reach 29 in the Sandswept Marsh") | `G3_town/enter-jungle-ruins` | 29 |
| Infested Barrens ("30 after the Jungle Ruins and the Venom Crypts") | `G3_3/enter-infested-barrens` | 30 |
| Chimeral Wetlands ("31 by completing the Infested Barrens") | `G3_2_1/enter-chimeral-wetlands` | 31 |
| Arastas | `G4_town/sail-arastas` | 46 |
| Ngakanu | `G4_town/sail-ngakanu` | 47 |

Not taken: Act 2's first half ("very difficult to have problems with EXP" there), the Spires
(25, as the Path of Mourning before it), the Dreadnought (26; Celteron's 28 before it stayed
until v0.1.160, see "GuyThatDies' Act 2 video"), Act 4's islands (40 to 44 in his island order; the six islands
are all zone level 46, so the order decides, and the route's order is not his), the half levels
(rounded down where a line stands, so 28.5 is the existing 28).

The Azak Bog (zone level 40) is his XP farm: clear the open area with the fire-resistance and
rarity buff, respawn at the checkpoint, clear it again. A zone line "XP farm: clear the buff
area, respawn, repeat." shows while the character is under 35: his penalty threshold from
level 32 is 5 levels, and he farms there "until you're back within the EXP penalty threshold".

Ways from his guides: Mawdun Quarry "Only take bridges that start at a checkpoint." (replaces
Celteron's "After bridges: cross open areas diagonally."); Deshar's exit "Straight across;
follow the brick path." (his brick path added to the measured line).

Where he disagrees with a line kept (for the owner to settle in play): Rathbreaker, "head in
the direction [the spears] point", where the line says the way the thrown spears came from
(Angormus, Celteron); the Relic Altar's charm, 30% increased charm charges gained, where the
line says charges over duration (Angormus).

## GuyThatDies' Act 1 video (2026-12-07)

The owner asked "can we learn from this and further improve our guides?" with his video *How I
Complete Act 1 in Under 30 Minutes* (`-Nfyn3U_HYI`, 2026-11-28), the spoken form of his
Mobalytics Act 1 guide. Taken in v0.1.158:

- **Changed:** `G1_6/kill-ervig` "By the exit; his room has a checkpoint." is "Off the exit
  path; his room has a checkpoint." He says the Rotten Druid "isn't always on the way to the
  exit"; the layout graphs agree: in all 8 layouts the boss room is off the shortest path from
  the entrance to the Cemetery exit (a detour of one to three rooms), and in two of them it is
  as far from the exit as the entrance is.
- **New:** `G1_town/finn-charm` "Take the Sapphire Charm: Geonor's cold beams." (a choice that
  saves a death; his Geonor: "his most dangerous attack is his cold beams").
- **Confirmed (source added):** the Haunted Treasure's ghost killed first, Freythorn's trails
  from a finished ritual to the next, the Hunting Grounds' edges.

Taken next, at the owner's word (v0.1.159: "add tips about talisman, rune, pounce over
farmlands blockage", "add that una skip, i like it more than respawn"):

| Row | Line | Was |
|---|---|---|
| `G1_town/talk-renly` | Renly's talisman: wolf form between fights. | (none) |
| `G1_13_2/blacksmiths-chest` | Orb sockets your weapon; Renly: Storm Rune. | Keep the orb and rune for your next weapon. |
| `G1_13_1` zone line | Road blocked? Pounce over it with a talisman. | (none) |
| `G1_6/enter-cemetery` | Una sings: stand by the checkpoint, go early. | Talk to Una, then respawn: skips her song. |

The Storm Rune is his "Lesser Storm Rune ... the most damage on your weapon" for the Blank Rune
Renly swaps; Pounce needs a spare level 3 skill gem and the talisman's Strength and
Intelligence (no digits outside level lines, so the line names only the talisman).

Not taken: not identifying magic items (a general habit); the Executioner's three one-shot
attacks (no one move); Geonor's pause at half life and Raise Shield, and the Miller's one-shot
punch (their rows have their one line); the Frostblood Ritual to find Beira (not checked that
it shows before you reach her).

## GuyThatDies' Act 2 video (2026-12-07)

The owner: "then check this and improve if possible" with *How I Complete Act 2 in Under 40
minutes* (`KKwo1IPKgAU`, 2026-12-05). YouTube answered the caption download with "429 Too Many
Requests" twice; the video is his written *How To Complete Act 2* spoken ("There will be a
video soon"), read in full on 2026-12-06, so that text was the source. Taken in v0.1.160:

| Row | Line | Was |
|---|---|---|
| `G2_2/kill-balbala` | Follow the trail of papers to her. | (none) |
| `G2_3/summon-asala-gates` | Pounce over gates; else respawn: Asala comes. | Respawn at the gate's checkpoint: Asala comes. |
| `G2_4_3` zone line, while under 22 | XP: both bridges hold magic packs. | (none) |
| `G2_town/travel-dreadnought` | Level 26 first. | Level 28 first. (Celteron) |
| `G2_12/kill-jamanra-abomination` | Level 28 first. | (none) |

The Dreadnought is one of his best XP zones: enter at 26 and reach 28.5 there, before Jamanra
("If you enter Act 3 at below level 28.5, you're going to start getting a harsh EXP penalty").
Confirmed (source added): the Mawdun lift skip, the Badlands' wall, Kabala's better gem after
the Badlands, hyenas for the relic, the raider camp's support gem.

Checked and not taken: the Sisters of Garukhan "in line with the entrance": in the graphs 3 of
4 layouts have them within 12° of the line from the entrance through the zone, the fourth 54°
off (all early, a fifth to a third of the way), so not a line that holds in every layout. Not
taken either: the Lightless Passage's Well of Souls waypoint (not in the route), the Titan
Grotto's giant sword (a Lesser Iron Rune; no row), Keth "the way the entrance faces"
("usually").

Then, at the owner's word ("add the gear tips too", v0.1.161):

| Where | Line | Shown |
|---|---|---|
| `G2_town` errand | Shambrin: speed boots; craft a weapon at 16. | the visit after the Mawdun Mine (after `travel-mawdun-quarry`, until `travel-traitors-passage`) |
| `G2_town` errand | Buy grand life and mana flasks. | the visit after the Halani Gates (after `travel-traitors-passage`, until `travel-mastodon-badlands`) |
| `G2_9_1` zone line | Pounce across the bridges to save time. | always |
| `G2_5_2` zone line | Kill Iktab first: the loot drops sooner. | always (`boss`) |

Each Act 2 visit shows at most two town lines with the identify line. Digits are allowed in
the errands of every town now, not only Act 1's (`scripts/guides.test.mjs`).
Still open for the owner: the Relic Altar's charm (he takes increased charm charges gained;
the line says charges over duration) and Rathbreaker's spears.

## From Celteron (2026-12-04)

The owner liked Celteron's route ("i like the style of that it also says about skill gems,
support gems, etc"): a zone-by-zone list of Acts 1–4 where each step names what it gives, with
short hints under it. Compared row by row with ours and taken in v0.1.127 (source `celteron`,
in all four guide files):

- **Rewards on every row again** (the council's decision 5 undone): Beira's +10% cold res, the
  Rust King's skill gem, Lachlann's and the Executioner's support gems, Draven's and Asinia's
  key pieces (ours from before 2026-11-13; Lachlann's was a skill gem, Celteron's newer route
  says support gem); Zarka's skill gem and three support gems in the Ardura Caravan, the bell
  chest's skill gem, Ketzuli's skill gem, a gem with Xyclucian's Ultimatum and Zicoatl's core,
  the offering's ring and rune, the clam's resistance amulet, the totems' stats or resistances.
- **New lines (50)**, e.g. a second starter weapon by respawning at the Wounded Man, the
  Miller's slam (removed), the Rust King's obelisks humming, the ring transmuted at once, the Crowbell
  stunned into his bell, Geonor's swings, identify everything with Ctrl+click on the Hooded
  One, Asala summoned by a respawn at the Halani gate, hyenas only for the relic, Kabala's tile
  with ears, the first titan face, Zalmarath's armpit, the Spires in line with the start, the
  Trial of Chaos' rares and altar, Frost Cores' altars, Vaal Goliaths only for the heart, the
  red canal to the Black Chambers, Doryani's lightning, Act 4's resistance drop, the Blind
  Beast's cages, the Great White in the north, Diamora's statues, the waterfall chest between
  the second and third test, the Excavation's exit opposite the entrance, Tavakai's sun blast.
- **Changed:** Rathbreaker's thrown "spheres" were the captions mishearing spears; Arastas
  needs the Hooded One and Makoru first; Shrike Island's spiral is counter-clockwise; Heart of
  the Tribe: always uphill.
- **Confirmed (source added):** 71 lines, among them most of Angormus's Acts 2–4.

Not taken: his split into league start and later runs, vendor checks, Pounce and wolf-form
skips, a new Mausoleum instance for item level, Lachlann's ring (ours is left). His Rotten
Druid with a support gem is our Ervig.

Where he and ours differed, decided in v0.1.128 (owner: "decide yourself of those
disagrees"); 1.0 settles them for good:

- **"2 Weapon Set Points"**, not "2 Passive Points", for the Crowbell, the lute, Kabala,
  Shambrin, Silverfist, the heart, Tujen and Navali: his reading, and Angormus says weapon set
  points for Tujen and Navali.
- **Risu's town talk gives the skill gem**, not Rudja; **Rathbreaker drops one** besides
  Zarka's; **the waterfall chest is a skill gem**, not a spirit gem (Angormus: "a level 12
  skill gem"): ours had no evidence for any of them.
- **The Azak Bog's arena is at the top**, up-left or up-right when the zone is mirrored, not
  "always top right".
- **The Dreadnought at level 28** (his "28 to 29"), not Angormus's speedrun 27: a league start
  is safer there.
- **Kept ours:** the Volcanic Warrens' lava followed with its flow (Angormus walks through it
  in detail; his "upstream" is one line).

The rewards show his icons, one per kind before the name, in the kind's colour
(`src/rewards.ts`; skill, support and spirit gems, ring, amulet, flask, charm, rune, jewel,
currency, a lasting boon, a town upgrade, rare gear, a quest item). The kind is read from the
reward's own words; `scripts/rewards.test.mjs` fails on a reward with no icon.

On 2026-12-06, the 233 objective rows without a reward were checked against the installed game's
`QuestRewards` and `QuestRewardOffers` tables. Those tables tie offers to quests, not exact route
steps; a row names a reward only when a guide places it at that step.

## Removed 2026-12-04

The rule is in "How hints are written". Kept here so a line can be brought back: zone, step
(`general`: the zone's own lines), the line.

**Removed (28)**

| Zone | Step | Line |
|---|---|---|
| G1_1 | kill-bloated-miller | Far corner fight: then walk past into town. |
| G1_1 | kill-bloated-miller | Drink a flask for his big slam. |
| G1_3 | kill-devourer | At the far end. |
| G1_4 | kill-areagne | Her hut, halfway in. |
| G1_4 | kill-areagne | Step into the hut: she appears as you leave. |
| G1_4 | runic-seals | At the Tree of Souls. |
| G1_5 | general | Checkpoints refill flasks: respawn at one. |
| G1_5 | obelisks-of-rust | Loop round the zone. |
| G1_5 | kill-rust-king | Spawns at the last obelisk. |
| G1_6 | kill-ervig | Off to one side near the end. |
| G1_7 | general | Click a checkpoint to travel to another. |
| G1_7 | talk-lachlann | Near the entrance. |
| G1_13_1 | crop-circle | Cross its middle to make them appear. |
| G1_13_1 | enter-ogham-village | One blockade per layout: go around it. |
| G1_14 | enter-ogham-manor | One way from the start is a dead end. |
| G2_town | general | Talks: press Esc, or click and roll away. |
| G2_10_2 | kill-rudja | Stay out of her flamethrower. |
| G2_3 | kill-jamanra-halani | Roll out of his big lightning slam. |
| G2_5_2 | kill-iktab-ekbab | Kill one of the pair first. |
| G2_4_3 | choose-offering | Take the resistance you lack. |
| G2_9_2 | kill-tor-gul | Never stand in his flame breath. |
| G2_12 | kill-jamanra-abomination | Raise a shield or roll through his big hit. |
| G3_10 | general | Last monsters? Look at the minimap. |
| G3_11 | kill-queen-of-filth | At the far end. |
| G4_1_1 | flayed-sailor | In the first part of the zone. |
| G4_3_1 | kill-great-white-one | Walk up to the water's edge to call it. |
| G1_13_2 | enter-manor-ramparts | Behind his arena. |
| G3_3 | kill-silverfist | In the middle of the zone. |

**Shortened (9)**, sources and conditions unchanged

| Zone | Step | Was | Is |
|---|---|---|---|
| G1_2 | enter-mud-burrow | By the waypoint, to one side of the start. | By the waypoint. |
| G1_2 | abandoned-stash | Campsite, the other side of the start. | Campsite: the side away from the waypoint. |
| G1_4 | grelwood-grim-tangle-wp | Follow the mushrooms, halfway in. | Follow the mushrooms. |
| G1_4 | enter-red-vale | River upstream, far end. | River upstream. |
| G1_6 | enter-cemetery | Follow the caskets, far end. | Follow the caskets. |
| G1_6 | kill-ervig | His room has a checkpoint, by the exit. | By the exit; his room has a checkpoint. |
| G1_7 | enter-mausoleum | Halfway in, on a side wall. | On a side wall. |
| G1_7 | enter-tomb | Halfway in, on the other side wall. | On the opposite side wall. |
| G4_7 | kill-scourge-of-the-skies | Keep moving behind him: dodge his slam. | Stay behind him. |

## Removed during polish (B1)

| Zone | Step | Line |
|---|---|---|
| G1_2 | enter-mud-burrow | By the waypoint. |
| G1_7 | ancient-ruins | By a checkpoint. |
| G1_7 | general | Click the waypoint at the entrance. |
| G1_8 | kill-draven | Big ribs mark his arena. |
| G1_11 | kill-crowbell | Follow the blood trails. |
| G1_11 | small-ritual | In the middle. |
| G1_12 | kill-king-in-the-mists | Arena often opposite the entrance. |
| G1_15 | kill-geonor | Roll behind his swings; keep him mid-arena. |
| G1_town | general | A better weapon, if a vendor has one. |
| G2_4_1 | kill-kabala | Snakes mean you are on her way. |
| G2_4_1 | kill-kabala | Along a wall, rarely in the middle. |
| G2_8 | kill-vultures | Hug the edge: pull them one at a time. |
| G2_8 | the-unremembered | Hug the walls. |
| G2_9_2 | kill-tor-gul | Hug the wall. |
| G3_1 | kill-rootdredge | Through the middle of the zone. |
| G3_1 | enter-ziggurat-encampment | Along the edge, often over a bridge. |
| G3_8 | molten-vault-wp | Bottom path, straight out; up when forced. |
| G3_14 | sacrificial-heart | Only Vaal Goliaths drop it. |
| G3_16 | enter-black-chambers | Follow the red canal. |
| G4_5_1 | kill-forael | Hug the outside wall to the chapel door. |
| G4_7 | kill-scourge-of-the-skies | Stay behind him. |
| G4_3_2 | beckoning-clam | Hug the outside wall. |
| G4_11_1b | enter-heart-of-the-tribe | Hug the outside wall. |

**Shortened during polish (B1)**

| Zone | Step | Was | Is |
|---|---|---|---|
| G1_town | general | Level 10: greater flasks from Una, if needed. | Level 10: Una sells greater flasks. |

## Removed during polish (B2)

Three rows keep two lines: `G1_6/enter-cemetery` (level target and Una skip), `G1_11/hunting-grounds-to-freythorn` (level target and locust route), and `G1_15/kill-geonor` (level target and the route through the manor). Zone lines remain separate. Since v0.1.157 six rows of Acts 2–4 also keep a level target over their way line ("Level targets from GuyThatDies"; `scripts/guide-line-limits.test.mjs`).

| Zone | Step | Line |
|---|---|---|
| G1_5 | obelisks-of-rust | Open weapon racks on the way: better weapons. |
| G1_6 | enter-cemetery | Follow the caskets. |
| G1_7 | enter-mausoleum | On a side wall. |
| G1_7 | kill-lachlann | Stand between him and the arena's centre. |
| G1_9 | haunted-treasure | At the junction: check both sides. |
| G1_9 | kill-asinia | Through the middle, far side. |
| G1_11 | kill-crowbell | Stun him into the bell: a shorter bell phase. |
| G1_13_2 | blacksmiths-chest | In the workshop with the smithing tools. |
| G1_14 | enter-ogham-manor | Follow the U round. |
| G1_14 | gallows-secret | Midway, by a checkpoint: up to the hanged man. |
| G1_15 | kill-candlemass | Or after Geonor, while his loot drops. |
| G1_15 | kill-geonor | Floor three: past the table; else dead end. |
| G2_4_3 | ignite-water-goddess | Walk to the far edge of her bed first. |
| G3_10 | chaos-trial-complete | Kill rares: they lower the timer. |
| G3_6_2 | medium-soul-cores | Around the outside: the layout is fixed. |
| G3_9 | kill-mektul | Keep out of the molten gold; kite him off it. |
| G3_14 | kill-viper-napuatzi | Cross water whenever you can. |
| G4_5_1 | chapel-key | Only necromancers drop it. |
| G4_5_2 | kill-the-prisoner | Hug the outside wall. |
| G4_3_2 | kill-diamora | Deepest section; statues line the way. |
| G4_8b | kill-torvian | Hug the outside wall to him. |
| G4_11_2 | kill-tavakai | Go uphill; a mid-zone checkpoint: wrong way. |
| G4_11_2 | kill-tavakai | Stay on top of him; dodge phase two's shots. |
| G4_10 | kill-benedictus | The exit is opposite the entrance. |
| G1_15 | kill-geonor | Keep off his frost sigils: they freeze you. |
| G2_7 | kill-zalmarath | Stand in his armpit; his cold ghosts freeze. |
| G3_17 | kill-doryani | Bring lightning res; circle in phase two. |
| G4_7 | kill-scourge-of-the-skies | Found him? Respawn to the shrine first. |
| G4_5_1 | kill-forael | Pick life recovery from flasks. |

## Not confirmed for 0.5.5 (check in 1.0)

- Boss lines from poevault (Asinia's bone cage, the King in the Mists'
  two curses): the page gives no version; the moves are old ones and may have changed.
- Where-lines from maxroll-secrets (0.3.0): the workshop chest, the gallows by a checkpoint,
  Candlemass's psalm, Forgotten Riches' pillar switch.
- The Miller's far corner: gtd (0.5), read only through the benchmark's summary, not the
  video (Angormus fights him "in this nice little nook"). Line removed.
- Angormus's lines come from auto-captions with gaps; the Haunted Treasure's junction and
  the Manor's table are the least clear.
- Left without a way line: the Grim Tangle waypoint grab (no source says where it is).
- Whether Lachlann's arena can be entered from its far side before the Memorial Gate opens
  (the graphs join it to the edge rooms, but do not model the gate): one Cemetery run settles
  it. The places file puts the arena at the gate ("Where a row's place is").
- Acts 2–4: every line has one source, one 0.5.5 run. Act 4's rewards move between islands
  from patch to patch (he expects it again in 1.0): the map-piece and reward lines first.

## Next

- On 1.0 (11 December): check the Acts 2–4 lines and the skipped rows, then Acts 5–6.
