# The quest tracker: kills and talks the log does not show

Since v0.1.114 (Windows) and v0.1.130 (Linux on Hyprland; owner, 2026-12-04: "i want to have
it back for both windows and linux") the checklist also reads the game's own quest tracker,
the list of quests under the minimap, to tick boss kills and NPC talks the moment they happen.

## Why

The owner's run of 2026-11-13 (character StoNaMeniVidisCurice):

- **The Bloated Miller** died about 16:49. The log has nothing at that moment (only
  `is now level 2` at 16:49:02). Mortimer's line `Well done! Please come inside.`, the
  step's log trigger, came at 16:51:02, when the player reached the gate, two seconds
  before the town loaded. The step stayed open the whole time in between.
- **Talk to Renly**: the reward talk wrote nothing (dialogue panels are never logged,
  `docs/triggers.md`). The step was only implied at 16:53:03, on entering Clearfell.

The tracker changes at once: after the kill, "Kill the Bloated Miller and end his rage"
becomes "Enter the logging encampment".

## Data

`data/quests/states.json` holds the campaign's quests (acts 1–6) and, for each state, the
lines the tracker shows: the state's `MapPinsText` in the game's `QuestStates` table, one
line per `\n` (measured: The Miller's state 4 shows "Enter the logging encampment", its
`Message` is "Enter town"). A completed quest has no text; its `Message` "Quest Complete"
is kept in case the tracker shows it for a moment.

The game shows a quest's first state, by `Order`, whose flags hold. Flags only grow, so a
lower `Order` is further on. A quest with branches (Draven and Asinia in either order, the
Act 4 islands) has states for each branch, so `Order` is not a single line there.

After a game patch (and on 1.0's day): `npm run release:check`. It re-imports
`data/quests/states.json` from the game's Quest and QuestStates tables
(`scripts/import-quest-states.mjs`), runs `cargo test` (which holds
`every_screen_condition_names_real_tracker_lines`) and lists a changed state file or a failed
condition with its route file and step; what to do with each: `PLAN.md`, "Release day".

`poe_data_tools` needs nightly Rust (`cargo +nightly install --git
https://github.com/adamthedash/poe_data_tools`). A condition whose quest or line is gone
fails to load, and the test names the route file and step.

The tables `NPCTalk` (who sets which quest flag: Renly's "Mercy for the Miller Reward" sets
`MillerRewardSeen`, Una gives "Secrets in the Dark", Renly "The Devourer") were used to
work out what each talk step changes.

## Route steps

A step names in `screen` the tracker states that prove it done, any one entry is enough:

```json
"screen": [{ "quest": "TheMiller", "past": "Kill the Bloated Miller and end his rage" }]
"screen": [{ "quest": "FindTheSpearPieces", "from": "Speak to Makoru in Kingsmarch" }]
"screen": [{ "quest": "GraveyardFight", "lines": ["Pick up Draven's Memorial Key Piece", "..."] }]
"screen": [{ "quest": "TheMiller" }]
```

- `past`: every state further on than the first state showing the line, completion
  included. For quests that go one way.
- `from`: the first state showing the line and every state further on. For a line said
  again later in the quest ("Speak to Alva") or the n-th of like steps.
- `lines`: the states showing any of the lines. For branches; "Quest Complete" is the
  quest's completed state: read, it proves the row; reached by the quest leaving the list,
  the row is "probably done" ("Reading").
- quest only: any state (the quest was given).

A read proves a step only when every state it could be is a proving one: "Pick up Asinia's
Memorial Key Piece" is shown with and without Draven dead, so it proves Asinia, not Draven.

`scripts/set-screen-conditions.mjs <mapping.json>` writes the `screen` lines into the
route files without reformatting them.

Covered (v0.1.131): 128 steps in acts 1–4 (`every_screen_condition_names_real_tracker_lines`).
Ticks by `screen` imply the unseen steps before them, as log ticks do.

Added in v0.1.131 (owner: "can you add those tracker for all missing quests?"), each checked
against the flags of the game's `queststates` table (which flags a state needs): the Obelisks
of Rust (next to their log line), Shambrin's quest and Lailuma's letter (Tradition's Toll),
the caravan at the sandstorm, the Trial of the Sekhemas (once the Ascendancy is chosen), the
two clan relics (once both are held: one relic alone reads "Find a use for the Relic" for
either), the way down to the Heart of Keth (Azarian seen), Alva in the Infested Barrens, the
Trial of Chaos (its quest leaves the list: not with a controller's one-quest view) and Alva
in the Temple of Kopec.

**Not covered: bosses outside quests.** Beira, Gerung, Areagne, Ervig, The Crowbell,
Candlemass, The Rotten Druid, Rootdredge, Mighty Silverfist, Blackjaw, Kabala, Ninth
Treasure, Narag, Forael, Mimok, Clawcrunch, Magma Twins and the other optional bosses have
no quest state, so the tracker never mentions them. Also not covered, with the reason:

- No quest at all: chests, caches, shrines, rituals, waypoints, the Sacrificial Heart and
  its altar, the Silent Hall, Doryani's loot.
- A talk that changes no state: Finn after the Cemetery, Ange, Freya's first talk (the
  tracker goes from the ingots straight to Dannig), Alva and Oswald on arriving at the
  Ziggurat (the line "Ask the Hooded One about lowering the water level" shows with and
  without them).
- States that read the same: the four torn maps ("Take the Treasure Map to Dannig in
  Kingsmarch" for each); the first clan relic.
- Balbala: Ascent to Power also starts from any Barya, so its states do not prove the kill
  (her log line ticks the row).
- The Trial of Ngakanu: three quests, one row; a step is proven by one state of one quest.
- The Deshar Barya, the Ancient Seal door, the Chapel Key: no state.
- Zone entries: the log has them exactly.

## Reading

`src-tauri/src/quest_screen.rs` holds what both platforms share: the reading of the lines,
the watcher and the loop (`watch`). `quest_screen_windows.rs` and `quest_screen_linux.rs`
give the loop the column's lines of text.

- Only while the player is in a zone, a character is bound and some step with `screen` is
  open, about once a second.
- The capture is the game window's right column from 0.22 to 0.85 of its height, 0.75
  heights wide (the interface scales with the height). No game memory, no input.
- **Windows:** GDI, like the minimap capture, skipped while the game is not in front or
  another window covers it. Windows.Media.Ocr (en-US) reads it; its engine is made with the
  first read. A line the OCR runs across a
  wide gap is split there.
- **Linux (Hyprland):** `grim` takes the column (`minimap::capture_quest_tracker`), only
  while the game is the focused window: a screenshot shows whatever is on screen. This
  app's panel is painted out where it lies over the column, so its own rows never read as
  the tracker's. The models that read the character screens read it in process
  (`identity_ocr.rs`, `LineReader`: the detector and the small reader), on one thread at the
  lowest CPU priority; they are held only while a step is open to the tracker.
- **The switch, on both systems:** `BATONGA_SCREEN_RECOGNITION=0` in the app's environment
  turns this reading off, and the reading of the character screens with it
  (`identity::switched_off`, looked at in `quest_screen::spawn` and `identity::spawn`): no
  capture, no OCR, no "Quest tracker not read" line; the rows the tracker would tick are
  ticked by hand. It is the way out for a session where the reading misreads or costs
  frames, with no rebuild. Only Linux looked at it before 2026-12-05 (W1). On Windows, in
  one `cmd` window: `set BATONGA_SCREEN_RECOGNITION=0`, then start `poe-batonga.exe` from
  that window (a space after the 0 does no harm). Test:
  `only_zero_switches_the_screen_reading_off`; the Windows start is type-checked only.
- **With the switch set, the rows only the tracker can tick are click-only rows** (W1b,
  2026-12-06). Whether the tracker is read is asked once, when the app starts
  (`quest_screen::reading`: the system reads it and the switch is not set;
  `Inner::quest_reading`). Without it a row with a quest-tracker rule and nothing else (no
  log trigger, no boss fight) is sent as `tracked: false`, state `manual`, like any hand
  row: the ring for "a click ticks it" and not the arrow; the heading goes to the first
  open row the app can tick, as past any hand row; and it can be walked past. Rows the log or a boss fight
  ticks are tracked either way. Before, `tracked` followed the system's constant alone
  (`READS`), so with the switch set such a row kept the marker of a row the app ticks and
  the player waited for a tick that could not come. A reader that fails (the panel's "Quest
  tracker not read") changes no marker: it may read again. Test:
  `rows_only_the_quest_tracker_ticks_are_click_only_while_it_is_not_read`.
- Lines compare normalized (lower case, letters and digits, apostrophes dropped) and within
  one edit per 10 letters (quest names one per 8; none below 8 letters). A quest name starts
  a block; a line said by several quests counts only under its quest's name. A line wrapped
  in two is read joined.
- A quest's state counts when two reads in a row agree.
- A quest that leaves the list counts as gone when it was at one of its last two states
  (a reward talk, or the step before it when the reward is taken in under two reads), three
  reads in a row show other quests but not it, and the list cannot have cut it off: a quest
  that was below it still shows, or at most three quests show.
- **Gone is "probably done", not proof** (council finding F1 of 2026-12-05).
  Missing lines are absence, not a state read: loot labels or a tooltip over the column, or
  a misread on a still screen, look the same as a finished quest. So the rows only a quest's
  completion proves are ticked with source `likely`, as a boss quiet for 30 s is: the panel
  says "Talk to Renly done?", a click confirms, nothing before the row is implied, and it is
  no sighting of the player. The tick names its quest (`questGone` in `progress.json`). When
  that quest is read in the list again (two reads that agree) at a state that does not prove
  the row, the tick is taken back: the row is open as before, with no hold (`dismissed`),
  the app's own tick. A state read later that proves it (the quest's "Quest Complete", should
  the tracker show it) or the row's log line makes it a proven tick; a row confirmed by a
  click stays the player's. The reader keeps reading while such a row waits. 15 rows are
  proven by a quest leaving alone (no later state, no log line for 13 of them): the reward
  talks in the towns (Renly, Una, Finn, Leitis, the Hooded One, Oswald's hammer), the Relic
  Altar, the Trial of Chaos, and the kills of Lachlann, Diamora, Krutog, the Prisoner and the
  Scourge of the Skies. A kill row gone "likely" ends its boss's fight as its proof did (the
  panel comes back); the boss speaking again opens the row and the fight. A talk touches no
  fight.
- A panel over the tracker (inventory) reads as no quests: nothing changes.
- **With a controller** the tracker shows one quest at a time, with "Cycle Quest 1/3" under
  it (the owner's tracker, 2026-12-04). A read with that prompt, and the 60 reads after the
  last one, count no quest as gone: cycling to the next quest would finish the one before.
  The shown quest's states tick as in the list. So with a controller a quest's last step (a
  reward talk) is not ticked by the tracker; it is implied or clicked as before.

Checked on the owner's screenshot (2488×1336): the column reads "Reaching Clearfell",
"Enter the logging encampment" and the Miller's step ticks; with the inventory open the
column reads only the item tooltip.

## When the reader fails

Council finding F4 (2026-12-05): a reader that could not start, or whose every read failed,
said so in the terminal only (a release build on Windows has none), and the player waited for
ticks that never came. Now it is a state of the view (`TrackerView.questNotRead`,
`quest_screen::Health`), shown under the panel's header as one line, locked too: "Quest
tracker not read", with the reason where it names the fix.

- Each turn of the loop ends one of four ways (`Look`): the column's lines (a good read, also
  when it shows no quest), away (the game is not the window in front, or on Windows another
  window covers the column: `minimap::NoColumn::Away`), failed (the game is in front and the
  capture or the text reading gave an error), broken (the reader cannot start).
- **Failing:** the reader cannot start, said at once: Windows has no English text recognition
  ("Quest tracker not read: English OCR not installed"; the fix is the language's "Optical
  character recognition" feature in Windows' settings) or its engine cannot be made; on Linux
  the models do not load (they come with the app: no reason to name). Or the last 10 turns
  in a row failed (`FAILED_READS`, ten seconds) while a step is open to the tracker: `grim`
  missing or not answering, Hyprland not reachable, the screen copy refused. Why is in the
  terminal, once per error, not with every turn.
- **It clears** with the first good read. A start that failed is tried again every 30 s
  (`TRY_AGAIN`, `Health::waits`; before Q2, never), so a recognition installed meanwhile is
  found without a restart, within half a minute. The turns in between are skipped on both
  systems: no capture, no reading. On Linux the retry loads the models before any screenshot
  (Q2b, 2026-12-05: from Q2 until then a reader whose models did not load took a screenshot
  of the column and tried the load every second, for the whole session).
- **No line in ordinary play:** the game not in front or the column covered (neither counted
  as a failure nor as a good read), a column with no quest in it, no step open to the tracker
  (nothing is read, so the count of failures starts over; a reader that cannot start stays
  said).
- **Not built:** a line for "text read, no known quest". The release-day check covers changed
  quest texts.
- Tests: `the_reader_failing_is_said_and_a_good_read_clears_it`,
  `a_reader_that_cannot_start_is_tried_again_every_half_minute`, `readerProblem`
  (`scripts/checklist.test.mjs`), the panel state `n21-quest-tracker-not-read`. The Windows
  code is type-checked from Linux, not run.

## Live test

Run with `BATONGA_QUEST_DIAGNOSTICS=artifacts/quest-tracker.jsonl`: each new read (OCR
lines, the states they fit, what was confirmed) is one JSON line. A captured column can be
checked offline: save it as PPM and run
`BATONGA_QUEST_REFERENCE=<file.ppm> cargo test --release quest_reference -- --ignored --nocapture`.

Open: the tracker's behaviour is assumed from two screenshots (a list on Windows, one quest
with a controller on Linux): whether it ever hides or collapses quests, and whether it caps
how many it shows. Until a run shows it, a quest missing from the list ticks nothing for
good ("Gone is probably done" above). On Linux the reader is checked on the owner's screenshot
(`tests/fixtures/quest-tracker-controller.ppm`), not yet in a live run: whether the
controller's tracker lies inside the captured column, and the list view there.
