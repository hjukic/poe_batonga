# Plan

What has to be made, in order. Tick a step when its "Done when" holds.
The design lives in `docs/architecture.md`, the decisions and their reasons in `docs/decisions.md`.

Names, message wording and Windows VSync compatibility are in the
[scope TODO](docs/scope.md#scope-todo-choose-later) for the owner to choose later.

Open owner requirement (2026-11-13): automatically identify the character on
creation/login and bind its quest history. v0.1.88's manual selector is only a
fallback. Latest recognition order: final creation-name field before the opening
animation, or the selected existing character on Continue; C only as recovery.
Clear identity on return to the main menu. v0.1.89 implements Windows input-triggered
capture, in-process OCR and session/profile binding. Native OCR reads all four
supplied references, including the selected row among three characters and
tooltip completion from unique same-league history. Live creation/Play timing,
menu-return paths and other UI configurations still need gameplay acceptance;
C-screen recovery remains unimplemented. Overwolf is another documented provider route. See
[character identity](docs/character-identity.md).

Live follow-up: v0.1.91 fixes missing focus-changing mouse input and creation
caret noise. One labelled new-character creation through first-zone entry now
binds and persists the correct profile. Existing-character switching remains
under live verification.

## Now: ready for a fast league start (owner, 2026-11-13)

Version 1.0 is out on 2026-12-11: that is the league start this app is for. A council reviewed
v0.1.118 against the fastest players' guides ("so that i can levelup fast when playing") and
found it not ready: [the review](docs/review-2026-11-13-levelling-council.md),
[the benchmark](docs/levelling-benchmark.md). In order:

1. Visits follow the player, whatever order they take.
2. Act 1 follows the fast route: its pickups show by default, what it skips is gone.
3. The character's level from the log, and level targets while under them.
4. The bright arrow is always on what comes next. (A quiet boss was "probably done" until
   2026-12-06; the owner removed every guessed tick: what the app cannot see is a click's.)
5. Town errands, boss lines and place tricks for Act 1; the schematic follows the step.
6. **Guide text for Acts 2–4 from Angormus's 0.5.5 run** (v0.1.125, owner 2026-12-04:
   "now do the same for acts 2-4 from his video"; `docs/act1-zone-tips.md`, "Acts 2–4 from
   Angormus"). On release day: `npm run release:check` (below), then check the routes and the
   Acts 2–4 lines against the first 1.0 guides and add the rows for Acts 5–6.

## Release day (council 2026-12-05)

Once 1.0 is installed, before playing: `npm run release:check` (another game folder:
`npm run release:check -- "<folder>"`). About 2 minutes (on 2026-12-05, Steam build
26744644: 127 s with a fresh `cargo test` build, 80 s with a warm one). It reads the
game's files read-only with `poe_data_tools` and runs, without stopping at the first difference:
the layouts (`layouts:update`), the quest tracker's states (`data/quests/states.json`), the
npcLine triggers (`triggers:check`), each route's zone id, name and level and each way's `from`
and `door` against the game's WorldAreas (`scripts/check-areas.mjs`), `node --test scripts/` and
`cargo test`. It ends with one list: what changed under `data/` and which checks failed, each
with its file and row; exit code 1 when anything did.

What to do with each kind (commit what you keep; `git checkout -- data/` throws a run away):

- **A zone renamed or re-levelled** (areas: `data/routes/<file>: zone <id>: …`): set `zone.name`
  or `zone.level` in that route file to what the game says.
- **A graph changed** (`data/layouts/ggg/` in the list): keep it; if the node tests then name a
  zone of `data/guides/act<N>-ways.json`, remeasure it (`node scripts/zone-layout-stats.mjs data/layouts/ggg <zone>`)
  and update that zone's depths, or move it to `without` with the reason.
- **A quest state gone or reworded** (`data/quests/states.json` in the list; `cargo test` names
  the route file and step whose `screen` condition no longer exists): point the condition at
  the new line, or drop it (the row then ticks by its log line or by click).
- **A trigger line gone or changed** (triggers: `<file> <step>: …`): take the new id, text or
  speaker from the report, or set the trigger to `null` (tick by hand) until a log shows it.
- **`poe_data_tools` cannot read 1.0's tables** (steps 1–3 fail with a read error, nothing
  imported): keep the 0.5.5 data (`git checkout -- data/`). Ticks by log line and by click still
  work. If the quest-tracker reading misreads or costs frames, `BATONGA_SCREEN_RECOGNITION=0`
  turns all screen reading off on both systems; the log still names the character and the
  tracker's rows are ticked by hand (Linux: `BATONGA_SCREEN_RECOGNITION=0
  src-tauri/target/release/poe-batonga`; Windows, in one `cmd`: `set BATONGA_SCREEN_RECOGNITION=0`,
  then `src-tauri\target\release\poe-batonga.exe`). Update the tool (`cargo +nightly install --git
  https://github.com/adamthedash/poe_data_tools`) and run the check again once it reads 1.0.

**After the check:** routes, quest states and guides are compiled into the binary, so a fix under
`data/` reaches no panel until it is rebuilt. Commit and push what you kept with a version bump
(the tests green first: a route that does not parse stops the app at its start). Then:

- **Linux:** "Update and restart" in Settings (it pulls and runs `desktop:build`; the old overlay
  runs meanwhile), or `git pull && npm run desktop:build` and start the new binary.
- **Windows:** close the overlay first (a build cannot replace a running `.exe`: "Access is
  denied"), then `git pull`, then `npm run desktop:build` (two commands: Windows PowerShell 5.1
  has no `&&`), then start `src-tauri\target\release\poe-batonga.exe`. "Update and restart"
  was never run there on a release build: not before one try in the smoke run.

The panel's version shows the change reached it.

**The day's setup** (owner, 2026-12-05: "can we run release build today already?"): both
machines run a release build (`npm run desktop:build`, `src-tauri/target/release/poe-batonga`),
not dev mode (`npm run desktop`), where every saved file under `src-tauri/` or `data/` rebuilds
and restarts the overlay mid-run. A release build keeps its own panel settings: set opacity and
the toggles once at its first start. On the day, look once: the new character's first zone
header reads "The Riverbank" and Settings shows no old character's name (the new-character rule
is bound to `G1_1`); on Windows, `Client.txt` is found (else set `POE2_CLIENT_LOG`).

## Zone tips (owner, 2026-11-13)

"general guides/speedrun tips how to traverse the zones best and fastest ... gather few
campaign guides/speedrun guides and similar layout tips and maybe create our own layout
setups ... check the possible layouts from datamined zones ... for start focus on act 1".
Acts 1–4 done: a zone guide under the checklist (settings "Zone guide" for the lines, "Layout guide" for the drawing, apart since 2026-12-04): one short line under a row
and a drawing of the zone's way from where you come in (design C, 2026-12-05). Act 1's lines are
community patterns checked against the layout graphs (`data/guides/act1.json`, `act1-ways.json`,
`docs/act1-zone-tips.md`); Acts 2–4's lines are from Angormus (item 6 above), their drawings in
`act2-ways.json` to `act4-ways.json`. Acts 5–6: after 1.0.

## Removed: radar and layout recognition (owner, 2026-12-06)

Parked since 2026-11-13 ("pls park those radar and layout recognition feature"), removed in
v0.1.151 ("pls completely remove that compass feature"; the owner chose the whole radar):
minimap and big-map reading, layout recognition and its drawing, boss kills from the map, the
map preview and the compass. Decision D25 in [decisions](docs/decisions.md); the code is in
git history before v0.1.151.

## Later

- Checklists for Acts 5–6 when 1.0 is out.
- Later Windows compatibility: investigate visible-overlay stutter with VSync;
  the owner confirmed VSync Off as a workaround. Start with a bounded
  `noRedirectionBitmap` A/B test, not a renderer rewrite. Evidence and checks:
  [overlay test](docs/overlay-test.md#windows-overlay-and-vsync-deferred-investigation).

## Earlier plan (2026-11-11), in short

Release target (owner, 2026-11-12): **PoE 2 1.0, Acts 1–6**, no Interludes; Act 1 first.
The thirteen steps of the first plan, and where they stand:

- Done: the repository (1), the agreed scope (2, `docs/scope.md`), the first architecture
  (3, now `docs/architecture.md`), the data sources (6, `docs/data-sources.md`).
- Partly: the log (4: what it records is in `docs/log-findings.md` and `docs/triggers.md`;
  dialogue-panel text is not logged), the overlay window (5: Tauri, a layer surface on
  Hyprland; Windows mouse routing over the game not verified, `docs/overlay-test.md`), the
  checklist (10: 97 zones, ticks from the log, the quest tracker, by inference or a click).
- Settled by building: the language (8: Tauri 2, Rust and TypeScript), the data files (9:
  `data/routes/`, `data/layouts/ggg/`).
- Removed: map reading (7), the map panel (11) and the arrow (12): "Removed" above.
- Done: the patch-day routine (13: `npm run release:check`, "Release day" above).
