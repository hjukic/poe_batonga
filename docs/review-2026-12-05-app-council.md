# Council: the app before the league start (2026-12-05)

The owner: "spawn the council, they should review our app now". Three members (Claude Opus, GPT
Sol, and a second Claude Opus standing in for Grok, which was out of usage) reviewed v0.1.136
(`4090439`): the code, the data, 73 rendered panel states and the way sheets of all four acts.
All three said not ready. The owner: "build it", "we dont need party play", "do screen reading if
needed", and "can we run release build today already?". Two builders (Claude Fable for the
tracker, Claude Opus for the release check) and the chair built the fixes; the same three members
rechecked the assembled candidate three times. Merged as v0.1.137.

- **Question → decision:** is the app, as it is in v0.1.136, fit to level a new character through
  Acts 1 to 4 at the league start on 2026-12-11, on the owner's Linux machine and the co-owner's
  Windows machine, and if not, what has to change first? → not as it was; the owner had the
  findings below built. After recheck 3 all three members say ready for `0c2d54c`
  (recheck 1: Opus ready; recheck 2: Opus ready; recheck 3: Opus, GPT and Opus2 ready).
- **Version · spent:** `4090439` → `0c2d54c` and the version commit · one round, three rechecks;
  one build with five fix passes (tracker three, release check one, the chair's docs); 160 agent
  task-minutes (55 review, 105 build), 3 h 50 min of wall time. The members' panes of round 1 had
  ended before recheck 1; each was resumed with its own session.
- **Checks on the merged version:** tsc clean; Node 146 passed, 1 skipped; cargo 277 passed, 33
  ignored; the Windows type check passes (a type check, not a Windows run); 76 panel states, 0
  failed; `npm run release:check` all green on Steam build 26744644 with `data/` unchanged.

## Findings

| Id | Finding (who) | State |
| --- | --- | --- |
| F1 | A quest gone from the game's tracker for three reads near its end was ticked done: loot labels over the column could tick a reward talk not done (GPT, Opus2; blocking) | fixed (Q1): such a tick is "probably done" ("done?", a click confirms, no earlier row implied, no sighting) and is taken back when the quest is read again. GPT wanted the arrow held on it; declined on the owner's rule of 2026-11-13 for "probably done", GPT agreed |
| F2 | The release-day steps skipped the quest tracker's data (108 of 337 rows are ticked by the tracker alone); no area check (Opus, Opus2, GPT; blocking) | fixed (S1, S2): `npm run release:check`; `PLAN.md` "Release day". Not built: a panic-free `load_routes`, a "route unverified" panel state (the check runs before play) |
| F3 | Dev mode on the day: any saved file or "Update and restart" rebuilds mid-run (all) | the owner runs a release build from v0.1.137; `PLAN.md` says how a data fix reaches both machines. "Update and restart" unchanged |
| F4 | The quest reader failed silently (all) | fixed (Q2, Q2b): "Quest tracker not read" with the reason where it names the fix; a reader that cannot start is tried again every 30 s without a capture |
| F5 | Linux: a new character played on the last character's profile until its first level-up (Opus, Opus2) | fixed (T4, T4b, T5): a login straight into the Riverbank expects a new character; "Default" is taken over only while in use |
| F6 | The ring meant "tick by hand" in the list and "optional" in the drawing (Opus, Opus2) | fixed (P1): the drawing fills every place to do now |
| F7 | A tick by hand of a row walked past or carried moved the triangle there (Opus2) | fixed (T1); just back from the Tomb the Sarcophagus is "now" on the page, so its click still moves it (the raiser agreed) |
| F8 | A replaced `Client.txt` was replayed or never read again while "connected" (all) | fixed (T2, T2b, T2c): the file's identity is compared each poll; a file that took the path's place is history to its end and does not say where the player is |
| F9 | Saves were not flushed; a failed save only printed (GPT, Opus, Opus2) | fixed (T3): synced before the rename; "Progress not saved" until one works |
| F10 | A party member's death line would bind the profile (Opus) | declined: the owner, "we dont need party play" |
| F11 | Page settings per origin: a release build starts with the defaults (Opus, Opus2) | not built: set once on the release build |
| F12 | An untick of one's own tick leaves no `dismissed` (GPT, blocking) | declined as deliberate; GPT withdrew it |
| F13 | The scope's gate: a permitted basis for screen reading before live use (GPT) | the owner's decision recorded (`scope.md`, `decisions.md` D24); no GGG clarification is claimed |
| F18 | Windows had no switch to turn the screen reading off (Opus2, recheck 1) | fixed (W1, W1b): `BATONGA_SCREEN_RECOGNITION=0` on both systems; tracker-only rows are click-only then |
| F19 | 12 rows only a quest's leaving can prove end "done?" until a click (Opus2, polish) | not built |
| F21 | Windows: "Update and restart" cannot replace a running release `.exe` (Opus2, recheck 2) | `PLAN.md`: close the overlay, pull, build, start; the button gets one try in the smoke run |

Found by the builders on the way: a stale "Default" profile with 21 ticks in the owner's file that
the next new name would have taken (T5); `triggers:check` red on the Red Vale's Rust King, whom the
log names "Ghostly Voice" (S2: a recorded exception, both sides pinned).

## Assumptions that fell

"The app makes no network request" (the button runs `git pull`); "a misread never ticks" (the
gone rule); "release day needs three commands" (the quest states were missing); "dev mode is fine
on the day"; "only Windows reads the character screens" (Linux does too).

## Still unknown (what settles each)

- **Windows:** nothing since about v0.1.11x was built or run there; T2, Q2 and W1's Windows parts
  are type-checked only. The co-owner's smoke run, Riverbank to Clearfell on a release build with
  `BATONGA_QUEST_DIAGNOSTICS`: it builds; the log is found; the Miller's row ticks without a click;
  the diagnostics show matched quests; the panel over the right column is not read as tracker
  text; no input lag with the hooks; one "Update and restart".
- **Frame cost:** the once-a-second capture runs whenever a tracker row is open anywhere in Acts 2
  to 4. MangoHud, two minutes in Clearfell, the reading on and with `BATONGA_SCREEN_RECOGNITION=0`.
- **The quest tracker in play:** whether it ever hides a near-end quest without completing it (a
  "done?" that never reopens on a quest not done), the most quests shown at once: a run with
  `BATONGA_QUEST_DIAGNOSTICS`.
- **The drawings in play**, and the first zone of 1.0 (the new-character rule is bound to `G1_1`).
- **The first log batch:** a click within two seconds of the app's start waits for the tracker's
  lock (Opus 16).

## Follow-ups, not built

Page settings into `settings.json` (F11); a gone tick proven in the next area (F19); the Windows
button renaming the running binary aside; the log's identity saved beside its offset (a log
replaced while the app is off); a way to remove a profile (the stale "Default"); the commit beside
the version; the polish list of round 1 (Settings translucent over the list, Una's place in the
Grelwood, lines that restate their row, `step-observations.jsonl` unbounded, the Windows log search
in other Steam libraries, crowded labels in four drawings, the hidden compass window).
From recheck 3, polish: after a log error the tail keeps the old file open (`tracker::spawn`), which
on a Windows without POSIX delete could keep a deleted `Client.txt`'s name taken until the overlay
closes (keep its identity, not the file; the smoke run can try it: start the app, delete
`Client.txt`, start the game); the label store's tests share one static and failed once
(`labels.rs`), which can turn `release:check` red without cause (`PLAN.md` says to run it again).

## Process

The longest chain was the tracker package (91 minutes, three follow-up passes, each from a
recheck). Two of the three were defects of the fix before (the replaced log read as live, then its
last zone restored): a reviewer of another provider on the first tracker commits, before the
council's recheck, would have found the first a pass earlier. The members' panes ended between the
round and the first recheck; resuming each session (`claude --resume`, `codex resume`) kept the
same members with what they had read.
