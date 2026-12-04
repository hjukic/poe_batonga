# Council review: the panel's design and usability (2026-12-04)

The owner asked to "review it and try to further improve on it, espcialy on design and
usability". Three reviewers (Claude Opus, GPT Sol, and a second Claude Opus standing in for Grok,
which ran out of usage) judged the panel of v0.1.128 (`c45aae1`) from rendered states, then
rechecked the built version three times. GPT was the only reviewer from another provider than the
builders.

- **Question → decision:** is the panel ready for the league start (2026-12-11) as a thing read at
  a glance and clicked while playing? → round 1: not ready (all three). After the build and three
  rechecks: **ready** (all three, on `61e05d9`); merged as v0.1.129 with the last recheck's three
  polish items.
- **Version · spent:** `c45aae1` → `8ffb321` (41 commits) · one round and three rechecks; two
  builders and one build reviewer; 167 agent task-minutes.
- **Checks on the merged version:** tsc clean; Node 135 passed, 1 skipped; cargo 255 passed, 32
  ignored; the Windows type check passes (a type check, not a Windows run); 36 panel states with
  page checks, 0 failed (`scripts/render-views.mjs`, `scripts/panel-states.mjs`).

## Findings

| Id | Finding | Raised by | State |
| --- | --- | --- | --- |
| F1 | Problems (log lost, a failed action, a failed restart) were invisible while locked | all three | fixed: coral lines under the header; a failed click's line below the list |
| F2 | The arrow was not the next thing to do; rows walked past stayed lit | all three | fixed: the amber "now" block in list and schematic. A click-only row is "passed" only after the app ticked a later row during this stay in the zone (`StepView.tickedHere`); it loses the amber and keeps its text, reward and guide lines |
| F3 | Rows and guide lines swallowed game clicks; a double click's second click reached the game | Opus, Opus 2, GPT | fixed: locked, only the lock and the first line of a row a click may change take the mouse; a clicked line keeps swallowing clicks for 0.6 s and until the app answers |
| F4 | Header buttons unusable while locked; zone names wrapped | all three | fixed: locked shows name, levels, lock; restart and quit moved to Settings; 0 of 74 names wrap locked |
| F5 | Optional content did not reach the arrow | Opus | fixed |
| F6 | No character: rows without ticks | Opus, Opus 2 | fixed: one line "Character not known yet" |
| F7 | A zone without a checklist lost the levels | Opus 2 | fixed: `TrackerView.areaLevel` from the log |
| F8 | An unplanned visit showed an empty panel | Opus 2 | fixed: "Nothing to do here." |
| F9 | An optional boss hid the panel with optional content off | Opus 2 | fixed |
| F10 | The schematic drew the first entrance after a return | Opus 2 | fixed: `TrackerView.cameFrom` |
| F11 | Schematic labels in another font; labels touched | Opus 2 | fixed; a bundled font is left for later |
| F12 | "Probably done" dropped the reward and read as confirmed | GPT | fixed: "Areagne done?" with the reward kept, and the action after the kill where the row has one ("Ignagduk done? Use Skull") |
| F13 | Settings: order, tooltips, a switch that does nothing on Windows | Opus, Opus 2 | fixed |
| F14 | "Character: Hero" on every screen | Opus, Opus 2 | with the owner |
| F15 | One colour, several meanings (reward kinds; now also the level's green and blue) | Opus, Opus 2 | with the owner |
| F16 | The panel's height changes as rows tick | GPT | declined, GPT agreed: the panel is anchored top-left and the Linux surface has one size; the Windows edge is a live check |
| F17 | The screen set lacked states | all three | fixed: 36 states with page checks in the repository |
| F18 | Small: unknown level blank, a failed restart stays, stale comments, the fold untested | Opus, Opus 2 | fixed |

Two requests the owner made during the build, built and rechecked with the rest:

- **The level by state.** "you 6" is a chip: amber under a level target of the guide or under the
  area's full-XP band (within 3 + level/16 levels), green when right, blue when over; a line on
  hover says why. From the rechecks: the state does not depend on the "Zone guide" switch (GPT); a
  target that is met wins over the band (Opus); the level the game logged comes before the
  route's; locked, the chip takes the mouse only when amber, blue or unknown (Opus 2).
- **No basic guide lines.** 28 lines removed and 9 shortened of 221 (`docs/act1-zone-tips.md`,
  "Removed 2026-12-04").

## Declined by the chair, the member agreeing

- A reserved empty line under the header for the level's hover note, so it does not cover the
  character line (GPT): a blank line would cost height over the game all the time for a rare hover.
- Restoring "Cross its middle to make them appear" (the crop circle) and "Walk up to the water's
  edge to call it" (the Great White One) (GPT): the owner named this kind of line as unwanted.
  Both stay the owner's to bring back.
- Keeping the gear's slot while locked, so unlocking does not move the levels (Opus 2): eight zone
  names would wrap for good.

## Assumptions that fell

- "Any tick by the app proves the rows before it were walked past": a detour's tick made by the
  entry back proved nothing. The tick has to be made during the stay.
- "No input area while a click is pending" (the first build review): it let the second click of a
  double click through to the game.
- "A done row may drop its text": four boss rows carry the action that earns the reward.

## Still unknown until played

- Legibility at 25% over real bright ground, the chip's colours included: one zone of Act 2.
- The hover note while locked on the real overlay, and whether it hides when the pointer leaves
  (Hyprland's input shape, the Windows watcher): one hover on each machine.
- Windows: fonts ("Lachlann done? Leave his ring" has about 3 px to spare on Linux), the window's
  edge on a resize, the co-owner's screen height.
- Whether a glance finds the next step in a real run.
- The full-XP band under 1.0 (a community source, not the game's).

## Left for later

- A detour that returns could imply the talks before it (`imply_earlier`).
- Area names for zones without a checklist (Acts 5–6 on league day).
- A bundled font, after a Windows screenshot.
- `minimap::labels::tests::the_store_keeps_what_was_drawn_and_only_names` failed once in a full
  run and passed alone (a shared label store).
- The zone name's `title` tooltip does not show on a layer surface.
- For the owner: F14, F15; "Quit" in Settings is one click; the wordings "Nothing to do here." and
  "Character not known yet".
