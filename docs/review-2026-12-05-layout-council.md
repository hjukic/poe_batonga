# Council: the layout drawing (2026-12-05)

The owner on the zone schematics: "i do not like how they are currently made they are not clear what
has to be done, the style is also strange they are glass cylinders, pls spawn a council and thing
about better way to do it". Three members (Claude Opus, GPT Sol, and a second Claude Opus standing in
for Grok, which stopped seven minutes in) each judged the schematics of v0.1.132 (`35245ef`) from
rendered states and the game's layout graphs, and each built a prototype. The owner chose one: "i
want c, decide yourself on the optimal for rest". It was built for all of Act 1, reviewed by GPT
(the only reviewer from another provider than the builder), and merged as v0.1.133.

- **Question → decision:** what should the drawing under the rows be, so that it says what to do?
  → the owner: design C, "the way" (one line from the named entrance, each place at its measured
  depth, a place off the way on a branch). The rest was the chair's: see "Decided by the chair".
- **Version · spent:** `35245ef` → `22fd247` and the version commit (15 commits) · one round (the cross-review was not
  run: the members' panes had been closed), one build with four fix passes, one review and two
  rechecks, the last one ready; 122 agent task-minutes.
- **Checks on the merged version:** tsc clean; Node 133 passed, 1 skipped; cargo 259 passed, 33
  ignored; the Windows type check passes (a type check, not a Windows run); 73 panel states with page checks, 0 failed
  (`scripts/render-views.mjs`, `scripts/panel-states.mjs`).

## Findings

| Id | Finding | State |
| --- | --- | --- |
| F1 | The schematics placed things where the layout graphs mostly don't have them | fixed: every depth and every "on the way" is measured on the graphs (`scripts/zone-layout.mjs`) and recomputed by a test; the reviewer recomputed five zones from the raw layouts, all 12 marks match. Two depths are by hand, each one of two rough positions with its source |
| F2 | The schematic showed where, not what next: a fan of arrows, no order, no mark for where you are | fixed: depth order on one line, the rows to do now amber with the way to them, a white triangle where the app knows the player stands |
| F3 | The drawing was hidden while the first row had no place, then appeared and moved the panel by about 190 px | fixed: drawn for the whole stay wherever two places have rows listed, always 143 px; a page check holds it for every stay of the replay |
| F4 | After a return the entrance and ways were dropped and the marks floated; both Cemetery doors read "Mausoleum or Tomb" | fixed: back from the Mausoleum, the Tomb or the Mud Burrow the triangle stands at that door; each door has its own name |
| F5 | Glass tubes, sheen, glints, glow, wavy clue lines | fixed: hairlines and flat marks; a test rejects glow, gradients and dimmed groups |
| F6 | Five and more colours for kinds of place next to the amber of "now" | fixed: amber now, grey later; names of bosses and characters in the rows' colours |
| F7 | Rows to do now without a place on the drawing | partly, by decision: every row the route sends to a graph tag or exit has its place; a row no graph or source places has no mark (waypoints, Una in the Grelwood, Delwyn, the crop circle) |
| F8 | The drawing repeated the lines under the rows | fixed: no clue words in the drawing |

From the build review (GPT):

| Id | Finding | State |
| --- | --- | --- |
| R1 | Lachlann's arena is drawn at the Cemetery's entrance; its node's depth is 0.38 | declined as worded, the reviewer agreeing: in all 12 layouts the arena lies straight behind the gate the player comes in by, on the outward side, at the map's edge; the 0.38 is the way round through other rooms. The stop stays at the gate; the geometry is pinned by a test |
| R2 | The triangle followed route order and ticks that do not locate the player | fixed in three passes: the tracker names the row the game last saw the player at (`TrackerView.lastSeen`: a log line, or a quest-tracker change read without a break); after any other change of a row of the zone the position is unknown (`changedUnseen`): no triangle, no amber way, until the next sighting |
| R3 | Texts still said "schematic"; `act1.json` named the deleted file | fixed |
| R4 | The Sarcophagus's 0.9 read as a measurement | fixed: a hand depth is one of two rough positions, 0 or 0.9 |

## Decided by the chair

1. No clue words in the drawing (river, roots, mushrooms): the lines under the rows carry them.
2. Where you stand is drawn only when the app knows it.
3. A zone, or a visit, with fewer than two places has no drawing. Five Act 1 zones have none, each
   with its reason in `data/guides/act1-ways.json` (`without`): the Mud Burrow, the Red Vale, the
   Tomb, Freythorn, Ogham Manor.
4. A mark is its row's: the Miller round and red while his row is open, then the Encampment's
   square.
5. A depth set by hand names its source; a row no source places has no mark.
6. The old schematic is removed entirely (`guide-svg.ts`, `act1-drawings.json`, its tests and
   styles).
7. Not taken from the other prototypes: A's ring on the next place, "you" as a word and the band
   below the entrance; B's strip of clue words.

## The other two proposals

- **A (Opus): a line from where you stand**, up deeper in, down behind the entrance. Its author:
  not ready (Clearfell's order holds in only about half its layouts; "you" after a waypoint trip
  may be wrong).
- **B (GPT): no drawing, lines of "clue → place"** in walking order. Its author: not ready (it
  repeats the rows in four of five zones, F8).

## Assumptions that fell

- "The community's left and right hold": the game turns and mirrors zones; only depth and "on the
  way" hold across layouts.
- "A tick says where the player is": an implied tick, a boss gone quiet, a map icon, a click and a
  quest-tracker reading after a gap do not.
- "The graphs do not tag Draven's arena" (`docs/act1-zone-tips.md`): they do, on the node that
  also holds the exit.

## Still unknown until played

- Whether a glance at the way finds the next place in a real run (Linux, the league start).
- Whether Lachlann's arena can be entered from its far side before the Memorial Gate opens (the
  graphs join it to the edge rooms but do not model the gate): one Cemetery run.
- The Tomb line "At the junction: check both sides": the graphs put the secret spots away from
  the junction.
- How often the triangle is missing in play: it shows only at the entrance, a door, or a place the
  game just saw the player at.

## Left for later

- Ways for Acts 2–4 from the same script (62 zones).
- Guide lines the graphs do not back: the Mausoleum's "Opposite corner, past the wheel tile" (far
  side in two of three layouts, not the corner), Clearfell's "Campsite: the side away from the
  waypoint", the Hunting Grounds' "Places sit in the corners" beside "In the middle", the Azak
  Bog's "Up and left; up and right if mirrored" (the members' measurement; the last not rechecked
  by the chair).
- The Farmlands' `boss` tag (two candidates per layout, 0.68): perhaps the crop circle's rares; no
  source says so.
