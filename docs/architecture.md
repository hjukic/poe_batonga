# Architecture

What the app is made of, as built (kept current with each version; the radar's parts, the
capture loop to the navigator below, are parked: `RADAR` in `main.rs` is off). The first proposal (2026-11-11) planned more
parts than were needed (SQLite, portal capture, a vision module); this page describes what
is there. Requirements: [scope](scope.md); decisions: [decision log](decisions.md).

The app is a Tauri 2 overlay: a Rust core in `src-tauri/`, two small TypeScript pages in
`src/`. It reads the game's log (`Client.txt`), screenshots of the player's own screen and
data files compiled in from `data/`. It never reads game memory and never sends input.

## Rust (`src-tauri/src/`)

| File | What it does |
| --- | --- |
| `main.rs` | The windows (the panel; the compass, made only while the radar runs: `RADAR`, `tauri.conf.json` has it `"create": false`), settings, the shortcuts (show/hide; "Tick next" and "Undo", `Action`: a key each, the page ticks the first open row or takes back the last ticked by hand), the lock, hiding while the game is off screen, the page's commands |
| `layer_shell.rs` | Wayland (Hyprland): the overlay as a layer surface above a fullscreen game, clicks passing through outside the buttons and rows |
| `restart.rs` | The restart button: pull, rebuild, run the new build |
| `bundle.rs`, `build.rs` | The checklists (`data/routes/`) and layout graphs (`data/layouts/ggg/`) compiled in |
| `tracker.rs` | Tails `Client.txt`; zone entries and NPC lines tick steps (`trigger`), earlier steps are implied, a click ticks or unticks; per-visit lists; saves `progress.json` |
| `gamepad.rs` | Reads the controller (gilrs: evdev on Linux, XInput on Windows, so it answers while the game has the focus) for "Tick next" and "Undo": the buttons set in Settings, held together, do what the action's key does; a pad seen twice (Steam's virtual copy) acts once (`Chords`). Read only |
| `quest_screen.rs` | Reads the game's quest tracker off the screen, about once a second, and ticks the steps its states prove (`screen`); `quest_screen_windows.rs` (Windows' OCR) and `quest_screen_linux.rs` (`grim` and the character screens' models) give it the column's text. `docs/quest-tracker.md` |
| `minimap.rs` | The capture loop (about 8 frames a second): the corner minimap, or the big map while it is open; `minimap_windows.rs` on Windows |
| `bigmap.rs` | Reads the big map: wall lines by colour, icons by the game's sprites (`data/icons/`); `labels.rs` reads exit names with the game's font (`data/fonts/`) |
| `layout.rs` | The recorder: stitches frames into one map per zone visit, keeps named exits, the arrival exit, boss kills (`dead_bosses`), and feeds the navigator |
| `layout/graph.rs` | The zone's layouts from the game's layout graphs |
| `layout/nav.rs` | The navigator: a belief over (layout, position), the picture of the recognised layout, the compass needle |
| `layout/guide.rs` | Targets, the needle the page gets, the turn between world and map |
| `layout/obs.rs` | The flight recorder (`.obs.jsonl`) and its replay (tests only) |
| `layout/nav_sim.rs` | Simulated walks that check the navigator (tests only) |

## Visits (`tracker.rs`, `Route::shown`)

A zone's list covers every pass through it; a visit ends with a step that enters another
zone, unless the step is optional or a detour that returns (`"returns": true`: a waypoint
grab, the Cemetery's Mausoleum and Tomb). The visit on show depends on what is done, not on
the order it was done in (2026-11-13):

1. The high-water mark is the visit after the last finished one (its leaving step done, or
   no longer listed). Skipped detours and older open visits do not hold the list back.
2. A later visit is due once the player has arrived for it: its leaving step's `after` is
   done (the town's visits wait for the zone the route comes from), or, without one, it is
   the visit at the mark. The last due visit from the mark on is shown.
3. Nothing due (a trip the route does not plan): the visit before the mark while it has
   open required rows, else nothing (`visit` is then one past the last visit). When the
   player was not seen leaving that visit (its leaving row only inferred: a start in the
   middle of an act, or "came back from X"), the visit at the mark instead.
4. Every visit finished: the last one.
5. The open required rows of an earlier visit the player never finished (its leaving row
   not done) are listed with the visit on show, its leaving row too unless that waits for
   an `after` not yet done: the Farmlands before Freythorn leaves Crowbell, the ritual and
   "Enter Freythorn" listed; a skipped town trip's Finn's charm comes with the next one.
6. A boss with a reward left alive in a visit that was finished comes with the visit on
   show too, until it is killed or ticked by hand: Crowbell's points back in the Hunting
   Grounds, Areagne's gem with the seals. The app knows whether a boss is dead; a pickup it
   cannot see does not come along (done but never clicked, it would show on every return).
7. A step with `"until": "<step>"` is not listed at all once that step is done (the Grim
   Tangle's waypoint grab, only while the roots still block the way).

What ticks a row (`apply`): a zone entry ticks rows of the list of the zone the player left
only, and of one list only the last row whose `after` holds (`docs/triggers.md`). Coming
into Z from X also takes Z's open row into X as done ("Came back from X", implied).
The exception to "the zone the player left": a row with `"alsoFrom": ["<zone>"]` also
counts from those zones (the Red Vale's "Portal to town" from the Grelwood, for the player
who walks back and takes its waypoint). "Came back from X" is not applied when Z or X is a
town: a town is reached from anywhere. A boss marked `"silent": true` never speaks, so the
app sees no fight: its row is not `tracked` (a hollow marker, it does not hold the arrow).
Nothing of earlier visits comes along on a list nothing was done in yet (a character first
seen in the middle of an act).

A later logged row implies the earlier rows it proves (talks), not what a player may skip
and still need (waypoints, rewards out in a zone, zone entries); a town's hand-in (Renly's
gem, the lute's points) is taken with the visit it belongs to when that visit is left. A
trip to town and back (a "Portal to town" row) implies nothing: it proves none of the
visit's work.

Tests: `tracker.rs`, the Act 1 replays (S1–S8) and `no_log_event_ticks_two_steps_of_one_list`.

## Pages (`src/`)

- `main.ts`: the panel: the zone, the checklist, the recognised layout under it, settings,
  the optional map preview.
- `compass.ts`: the compass window around the character (parked with the radar: the window is
  not made, so this page does not load).

### The panel (`main.ts`, `checklist.ts`)

Its states and their page checks: `scripts/panel-states.mjs`, run by `scripts/render-views.mjs`
(`docs/overlay-test.md`, "The panel's states, without the game").

- **Now.** One block, the same in the list and on the way (`nowSteps`): the open rows
  not passed, from the first through the row with the bright arrow (`headingStep`: the first
  open row the app ticks by itself). Now rows have amber markers: an arrow where the app ticks
  the row or it has the arrow, a ring where only a click does. Later rows keep grey markers.
- **Passed** (`passedSteps`): an open row the app cannot tick, listed before a row the app
  ticked since the player last entered the zone (`StepView.tickedHere`: log, screen, implied,
  likely or map, not a click and not the entry itself). Only such a tick shows the player went
  on: after a detour that returns (the Grelwood's Grim Tangle waypoint, the Cemetery's Mausoleum
  or Tomb) or an app start in the zone nothing is passed until the next tick made here (a kill
  line, the Memorial Gate). A row the app can tick is never passed (the Cemetery's Mausoleum
  after the Tomb keeps the arrow). Nor is a row carried from an earlier visit
  (`StepView.carried`, rules 5 and 6 above): it is listed first, but where it lies on this
  visit's way is not known, so a carried click-only row stays in the now block (an amber ring)
  until it is ticked. The look: a passed row only leaves the now block, a grey ring in place of
  the amber one and a grey mark on the way; its text, its reward in its kind's colour and its
  guide lines stay as on any open row, its lines count for the level target, and a click still
  ticks it. A wrong "passed" costs only the amber.
- **Probably done** (source "likely": a boss quiet for 30 s, or a row whose quest left the
  game's quest tracker, `docs/quest-tracker.md`, "Gone is probably done"; a talk reads "Talk to
  Renly done?", the name in its colour): the row's text becomes the boss's
  name and "done?" ("Areagne done?": the row's parts styled as a boss, in the boss colour, then
  "done?" in the accent colour; a row without such a part keeps its text with " done?" after
  it). The action after the kill stays: a clause after the name that starts with ", " follows,
  capitalised, in the row's text colour ("Ignagduk done? Use Skull", "Lachlann done? Leave his
  ring"); it earns the reward. A place ("at the hut", "(upstairs)") is dropped. The reward
  stays as on an open row, its icon and name in its kind's colour, so the row still says what
  it gives and keeps its lines. A tick in the accent colour, not struck out; a click confirms
  it.
- **The way through the zone** (`src/guide-way.ts`, `data/guides/act1-ways.json` to
  `act4-ways.json`,
  setting "Layout guide"). Under the rows, 292 px wide and always 143 px high: where you come
  in at the bottom ("From Clearfell"), farther in higher up, the zone's farthest place at the
  top (v0.1.136: a zone whose places end halfway into the map left the upper half empty; the
  scale is the zone's, the same in every state). Each place is a checklist row's
  (an exit a square, any other place round; where one place serves several rows, the mark,
  name and colour are those of the row its label names: the Bloated Miller round and red, then
  the Encampment's square). Its height is its depth: the median, over every layout of the zone
  in `data/layouts/ggg`, of its distance from the entrance as a share of the farthest point's.
  A place on the way to the zone's far place in at least 60% of the layouts sits on the line,
  any other at the end of a short branch. No left or right: the game turns and mirrors zones.
  The rows to do now are amber, filled marks, optional or not (a ring is never "optional": in
  the list it is a row only a click ticks; council F6, v0.1.137) with an amber
  way to them from where you stand; later rows grey rings; done rows a small dot without a name. Names of bosses and characters in the rows'
  colours. No clue words (the lines under the rows carry them), no glow.
  Where you stand, a white triangle, only where the app knows it: at the place of the row the
  player was last seen at in this stay (`lastSeen`: a log line, a change on the quest tracker
  read without a break, or a row ticked by hand, by time; ticked by hand, the triangle is
  hollow: `lastSeenByHand`, v0.1.136, since the game sees 41 of the 103 placed rows inside
  zones and none in 16 of the 43 drawn zones; not a row ticked by hand to clear it, one walked
  past or carried from an earlier visit: the position stays as it was, "What the page gets");
  before that, at the door of an area without a
  waypoint the player came back from (the Mausoleum, the Tomb, the Mud Burrow), or at the
  entrance when `cameFrom` is the area the entrance comes from. Once a row of the zone changes by anything that does not
  show where the player is (an untick, a "likely" kill, the map's grey icon, a catch-up reading
  of the quest tracker, implied ticks alone: `changedUnseen`), no triangle and no amber way
  until the next observation or tick by hand: the entrance or door counts only while nothing
  has changed since the entry. The triangle stands just short of the place; on the place itself
  where another place's mark lies there (Kedge Bay's ship and Tombgrowl), so it covers none. Also none after a waypoint or portal in (back from town into a zone entered from town,
  once a row of it is done: a portal or waypoint does not land at the entrance), back from an area with a waypoint, or last
  seen at a row without a place.
  When it shows: where at least two places have rows listed in this visit, done or not, so one
  stay never shows it and then hides it (nothing jumps; `scripts/panel-states.mjs` checks every
  stay of the replay). One place would only say "at the far end". 43 of the 71 zones of Acts 1
  to 4 have a way (10 of 16, 12 of 18, 11 of 18, 10 of 17); each of the others has its reason
  in its act's data file (`without`): one place, a row whose place is in no graph (three seals
  in three directions), or a walk the straight-line depth would draw wrongly (Shrike Island's
  spiral). None under a finished zone or in town.
  Which graph node is a row's place: the route's `navigationTarget`, or what the game's own
  room files show standing in the node's room (a boss's spawner, a named chest, a minimap icon
  or title card of the place; read with `poe_data_tools`); each stop's `note` names its proof
  (`docs/act1-zone-tips.md`, "The way in Acts 2 to 4"). Two marks on the line are never closer
  than their size (`MARKS`): of two places at almost one depth, the nearer moves towards the
  entrance.
  Where a zone's places lie round its middle like a diamond's corners in most layouts (the
  Grelwood, the data's `diamond`; owner, 2026-12-06: "arent the points of interest in kind of
  diamond layout?"), they are drawn so: the Tree of Souls (Una, the waypoint) at the bottom
  corner, nearest the entrance in 10 of the 12 layouts; Gerung at the top, across from it in 9;
  Areagne's hut and the Grim Tangle at the sides, halfway up, the four edges between them, and
  the way to a side corner along the nearer edge (from one side to the other, across the
  middle). The corners stay where they are with optional rows hidden. The three runic seals lie
  scattered round it: a branch as before.
  The depths and "on the way" are measured by `scripts/zone-layout.mjs` against each zone's
  entrance and far place (the data's `measure`), printed by `scripts/zone-layout-stats.mjs`;
  `scripts/guide-way.test.mjs` recomputes every one. `scripts/way-sheet.mjs` draws every way of
  an act on one page, to look at them.
- **What takes a click** (`inputAreas`, sent as `set_input_rects`). Locked: the lock and the
  first line (marker, text, reward) of each row that is open, "probably done", or ticked by hand
  (`takesClickLocked`). Guide lines, rows the app ticked (a stray click would untick them for
  good: `dismissed`), disabled rows and the fold's summary lines pass clicks to the game.
  Unlocked: the top bar, the open Settings and the first line of every row and summary line.
  A row click within 600 ms of the last is ignored (`clickGuard`, `ROW_CLICK_GUARD_MS`): a
  double click ticks one row. For the same 600 ms, and while the app has not answered if
  longer, the rectangle the clicked line had stays an input area that does nothing
  (`clickShields`): the line is disabled, a guide line or a row the app ticked that moved under
  the pointer takes no click, so the second click of a double click never reaches the game.
  Then it is released and the areas are sent again. In the browser preview
  `previewInputAreas(true)` outlines the areas (a shield dashed).
- **Problems** are lines in one look, shown only while true, locked too. Under the header: the
  log not connected ("Game log not found" / "Game log unreadable", `logProblem`; the full
  message stays in Settings), "Progress not saved" while the last save of `progress.json`
  failed (`TrackerView.notSaved`, `saveProblem`; "What it writes"), "Quest tracker not read"
  while the quest tracker's reader cannot start or its reads all fail, with the reason where
  it names the fix (`TrackerView.questNotRead`, `readerProblem`; `docs/quest-tracker.md` "When
  the reader fails"), a failed restart until the next zone entry, a start error. Below
  the list, above the version, so the row just clicked does not move: a failed action
  (`toggle_step`, `select_character`, `reset_progress`, `lastError`) until the next view or
  status. Settings keeps only the shortcut's error.
- **No character, outside a zone.** In a zone before the character is known (on Windows after
  a login; elsewhere after a login that leads straight into the Riverbank, a new character's
  first minute, `docs/character-identity.md`): one muted line "Character not known yet", no rows, no zone
  lines, no way. Outside a zone: the app's
  name and nothing else (a problem line when one is true; "Recognized: X (awaiting zone)" when
  the character screen was read). How the character is found stays in Settings.
- **A visit the route does not plan** (`visit` one past the last): one muted line "Nothing to
  do here." and the zone's own lines, if any.
- **A zone without a checklist** (`zone` null, Acts 5-6 on league day): the app's name with
  the log's area level ("lvl 52", `areaLevel`, coloured as in any zone), and "No checklist
  for this zone yet."
- **Settings**, by use: Optional content, Zone guide, Layout guide; Opacity, Show / hide, Tick next, Undo (each a key and the controller's buttons; Delete clears either);
  Hide when game is off screen (only where `Status.watchesGame`); the
  character (the field, "Use character", the previous-progress option, "Always show character
  name"); Reset progress, Update and restart, Quit. No tooltip explains how the app works.
  The open Settings menu is opaque and hangs under the problem lines (`placeSettings` in
  `main.ts`); Update and restart closes it, its progress shows in the panel.
- **The level** (`levelState`, `headerLevel`): one chip next to the lock, the zone's level
  ("lvl 4": the level the game logged, `areaLevel`; the route's number only without it),
  coloured by the character's level against it (owner, 2026-12-05: "instead of area and you,
  can we only have 1 thing: zone lvl and then color will changes coresponding to our lvl");
  the character's own level is not shown. Amber `under` (below a level target of
  the zone's lines, `levelTargets`, read from the zone's guide whether or not "Zone guide"
  shows its lines, or below the area's level by more than the game's full-XP band,
  `3 + floor(level / 16)` levels, `xpBand`), green `good` (within the band), blue `over`
  (above it by more than the band). A level target the character has reached wins over the
  band: the guide asked for that level here, so the band makes it `good` or `over`, never
  `under` (the Temple of Chaos, area 38, "Level 32 first.": green at 32). No state (the chip muted): no character, or their level unknown. A town
  and a zone whose level is unknown show no chip. Hovered, one line drawn by the page
  says why, with the numbers ("Reach level 7 first", "4 levels under this area: less XP,
  harder monsters", "Right level for this area", "Level target met" (green by a reached target
  though under the band), "5 levels over this area: less XP here",
  "Your level shows after your first level-up"); it lies over the panel under the header, inside
  the panel's box, so nothing moves. Locked, the chip is an input area, for the hover, only
  while the note says something to act on: `under`, `over` or the level unknown (a click on
  them does nothing). "Right level for this area" shows on an unlocked hover; locked, the chip
  then lets clicks through to the game.
- **The header.** Locked: the zone's name, its levels and the lock. Unlocked: the gear appears
  left of the lock (the lock never moves). "Update and restart" and "Quit" are the last items
  of Settings; the restart's progress shows in the panel while it runs. The name is measured
  again whenever the buttons change: no zone name of `data/routes/` wraps while locked.

## Data flow

```
Client.txt ──> tracker ──> checklist (page)
                  │ targets, bosses, ticks
                  v
screen ──> minimap / bigmap ──> recorder ──> navigator ──> layout picture, needle (pages)
                                   │
                                   └──> layouts/<area>/<seed>.json, .nav.json, .obs.jsonl
```

## Following the log

Where the log is looked for (`candidate_logs`; the newest of those there is taken):
`POE2_CLIENT_LOG` alone when it is set; else `steamapps/common/Path of Exile 2/logs/Client.txt`
in each Steam folder (Linux: `~/.local/share/Steam`, `~/.steam/steam`, Flatpak's; Windows:
`C:\Program Files (x86)\Steam`, and the folder Steam registered, `HKCU\Software\Valve\Steam`
`SteamPath`, when it is another one: C3b, type-checked only), in every library those folders'
`steamapps/libraryfolders.vdf` lists (C3, 2026-12-06; before, a game in another library, a
second drive, was not found), and the standalone client's. A folder or library that is one
already, by another name, is not listed twice.

`tracker::follow` reads `Client.txt` read-only, twice a second, from the offset saved in
`progress.json` (on a first run from the latest game start), at most 4 MB a look (`Tail`).
The offset is saved with which file it is in (`logFile`, the `FileId`'s number; C5,
2026-12-06) and a fingerprint of the bytes just before it (`logCheck`, FNV-1a of up to 64
bytes; C4b): at the app's start another file at the path (replaced while the app was off) is
read from its latest game start, as a first run (`Tail::start`); before C5 one grown past the
offset was read from it. A `progress.json` without `logCheck` lets `logFile` alone decide; one
without either (v0.1.137) uses the offset as before. Tests:
`a_log_replaced_while_the_app_was_off_is_read_as_a_first_run`, `the_log_check_is_fnv1a`. Each
look compares the open file with the one at the path:

- **Cut short** (the path's file is shorter than the place read to) or **replaced** (another
  file stands at the path: deleted and made again, rotated): the path is opened again and read
  from 0, once; the player is out of a zone until its lines say otherwise. Before council
  finding F8 (2026-12-05) the old file was read again from 0, or the new one never, while
  the status said the log was connected.
- **History and live** (`Tail::live`): what a file holds when it is first read is history, at
  the app's start and (T2b, 2026-12-05) in a file put in the path's place. Its ticks apply,
  but a zone entry in it is not where the player is, dialogue starts no fight and no event is
  held for a character not known yet. When its end is reached (`Polled::CaughtUp`), lines
  written after that are live. An empty file in the path's place is live from its first
  line. Before T2b a replaced or cut file was read as live play from 0: an old session copied
  or rotated into place showed its zones and could start a fight.
- **Where the player is, at the end of the history** (`Tail::own`, `Polled::CaughtUp {
  restore }`; T2c, 2026-12-06). Only the end of the game's own log says it: the file the app
  found at its start, read on. There the live context is restored (`restore_live_context`,
  `Inner::restore_live`: the last zone of its last login, in a zone only while the game runs).
  The end of a file that took the path's place, or of one cut short, restores nothing: its
  last zone is history too. The player is in no zone (as `set_in_zone(false)` left it at the
  restart) until a zone entry written after that end; so a zone entered in the half second
  before the new file was first looked at is not shown until the next entry. Before T2c such
  a file's last zone was shown as the present one while the game ran.
- **After an error** (a read that failed, the path gone for longer than `LOG_GONE`) the log
  is looked for again and followed on from the tail of the try before (`Kept::again`): the
  same file from where it was read to, what was written meanwhile as history, and its end
  restores the zone as before the error; another file at the path from 0, as history, and
  its end restores nothing. A file that took the path's place is the game's log again once a
  line written after its end was read. Before T2c every new try was read from the saved
  offset and restored, whatever stood at the path.
- **Nothing stays open between an error and the next try** (`Tail::close`, `Kept`; C4,
  2026-12-06): only which file it was, how far it was read, the half line, the bytes before
  the end of its last complete line and whether it is the game's own are kept. Before, the old
  file stayed open, and on Windows a file deleted while a handle is open can stay "delete
  pending", so the game might not make a new log at the path until the overlay closed.
- **How the same file is recognised.** While it is open (each look): the same `FileId` (Unix
  device and inode, Windows creation time), and the path's file not shorter than the place
  read to nor longer than the open one (on Windows a file made within seconds under a name just
  freed can inherit the old one's creation time; a file only grows while it is followed; an
  open file keeps its inode). Taken up again with the file closed, after an error
  (`Kept::again`) or at the app's start (`Tail::start`), an identity can have gone to another
  file (an inode given again; a creation time inherited), so the bytes just before the end of
  the last complete line read (`Tail::before`: 64, fewer at the file's start) must also be the
  same bytes at the same place (C4b, 2026-12-06; after an error they are kept, across a restart
  their FNV-1a, `logCheck`). Across a restart only the `FileId`'s number is kept (`logFile`):
  btrfs numbers a subvolume's device when it is mounted, so it can differ after the machine
  restarts. The Windows rule is type-checked from Linux, not yet run. Test:
  `the_same_identity_with_other_bytes_before_is_another_file`.
- **The path missing** is no problem line for 5 s (`LOG_GONE`: a file being replaced is gone
  for a moment); after that it is "Log read error", and the log is looked for again every 3 s.
- Tests: `a_replaced_log_is_read_from_its_start_once`, `a_replaced_log_is_history_until_its_end`,
  `only_the_games_own_log_says_where_the_player_is`, `again_decides_the_same_with_the_file_closed`,
  `every_steam_library_is_looked_in`.

## What the page gets beside the checklist

- `TrackerView.areaLevel`: the level of the area the player is in, from the log's zone-entry
  line, in every zone, one without a route too (`zone` is null there). Null outside a zone.
- `TrackerView.cameFrom`: the area the player was in just before this one, from this
  session's zone entries (`Session`); the way puts the player at that entrance or door. Null when unknown: the
  first zone after the app starts or after a login. Kept with the session, not in
  `progress.json`; a new instance of the same area keeps where it was entered from.
- `TrackerView.lastSeen`: the row the player was last seen at in this stay: the last one
  ticked, since the zone was entered, by an observation at that moment, a log line or a watched
  change on the quest tracker (`Inner::look`, after each log line and each reading), or by hand
  (a click on an open row or one that confirms a "likely" kill; looked at when made,
  `Inner::click`; `TrackerView.lastSeenByHand` is then true). A tick by hand says where the
  player stands only when the row, as it was listed when clicked, was not walked past and not
  carried from an earlier visit (`Inner::stands_at`; council finding F7 of 2026-12-05: the
  Cemetery's "Sarcophagus by checkpoint" ticked after the gate moved the hollow triangle back
  to the checkpoint, and the amber way started there). Such a row is ticked and noted, and
  `lastSeen`, `lastSeenByHand` and `changedUnseen` stay as they were. "Walked past" is the
  page's rule for the now block (`passedSteps`: an open row the app cannot tick, listed before
  a row the app ticked in this stay), decided in the core too (`tracker::passed`) over the
  rows the panel lists (the visit on show, "Optional content" as set); the file
  `src-tauri/src/passed-cases.json` holds the two to the same answers, a test on each side.
  Just back from a detour that returns (the Mausoleum, the Tomb) nothing is walked past yet,
  so the Sarcophagus ticked by hand there is still where the player stands. A change
  on the tracker is watched only when it was read without a break: the quest's earlier state
  confirmed on the turn of the reading loop just before the new state was first read, and the
  new state read on each turn since (leaving the list: its last state confirmed just before the
  three reads that show it gone). Anything else is a catch-up: the first confirmation since a
  reset (an app start, a character switch), or a change across a turn without a read (the
  tracker covered, the game not in front, a read failing) or a read without the quest or with
  it misread. A catch-up ticks the rows, but is no observation (`quest_screen::Confirmed::watched`,
  `CONFIRM_READS`); a misread on the turn of a change costs only the triangle. Not an implied tick (a later row was seen),
  a "likely" one (a boss quiet for 30 s), the map's grey icon, an untick, or a tick made by the
  entry itself. By time, not route order: ticks are
  applied as they happen, and the last one noted wins (one line ticking two rows: the later in
  the route). Null before the first such tick in the stay, after a login, a game start or a
  character switch in the zone, and when that row was unticked since. The way puts the
  player there (`src/guide-way.ts`, `youAt`).
- `TrackerView.changedUnseen`: a row of this zone changed in this stay since the player was
  last seen there (or since the entry) by anything but an observation or a tick by hand: an
  untick, a "likely" kill, a map tick, a catch-up reading, implied ticks without an
  observation. True until the next observation or tick by hand; false again at the next entry.
  The way then shows no triangle and no amber way (`youAt`). The tracker notes it at each look
  and compares the zone's rows with the ticks as they stood after the last look, so a "likely"
  kill between log lines counts at once; the tick map is copied only when it changed.
- `StepView.carried`: the row belongs to an earlier visit and is listed with the one on show
  because it is still to do ("Visits", rules 5 and 6: Areagne with the seals, Crowbell back
  in the Hunting Grounds). False for the visit's own rows, also when the player is back in a
  visit left unfinished.
- `StepView.tickedHere`: the app ticked the row (log, screen, implied, likely or map; not a
  click) since the player last entered the zone; the page greys the click-only rows before it
  as walked past. A tick made by the entry itself does not count (the rows of the zone just
  left, what the entry implies: the Grim Tangle's waypoint row back in the Grelwood proves
  nothing there). Kept with the session (`Session`, the ticks as they stood at the entry):
  empty after an app start in a zone, a login, or a character switch in the zone; a row
  unticked is out.
- `Status.watchesGame`: the app can tell whether the game is on screen (Hyprland answers,
  decided once at start). False elsewhere: "Hide when game is off screen" can do nothing there.

## What it writes

In the app's data folder (on Linux `~/.local/share/com.poebatonga.overlaytest/`):
`settings.json`, `progress.json` (the tracker), `layouts/`
(recordings, navigator memory, flight recordings, `layout-history.jsonl`) and `samples/`
(a few captures as PPM, for checking the reader).

`settings.json` and `progress.json` are written through a temporary file and a rename
(`write_through_temp`), the temporary file flushed to the disk first (`sync_all`), then the
folder where the system lets a folder be flushed (Unix): after a crash or a power cut the file
is the old one or the new one, whole. Measured on the owner's disk (btrfs, a 12 kB
`progress.json`): about 10 ms a save, 17 ms at most, where the unflushed write took 0.05 ms;
the tracker's lock is held that long, on a tick, a zone entry and every 30 s for the log's
offset. A save that fails leaves the old file, shows "Progress not saved" on the panel
(`Problems::not_saved`; a release build on Windows has no terminal to print to) and is tried
again with the next change and with every batch of log lines until one works; the line goes
then.
