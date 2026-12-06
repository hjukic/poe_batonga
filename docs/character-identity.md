# Automatic character identity

## Class-independent names: v0.1.113

Creation no longer requires an OCR class title from a fixed list. The Continue
button and text in the league field identify the creation layout, including when
the name is empty. Neither the spelling nor presence of a class title matters.
A candidate still requires exactly one valid name in the name field, matching
between the full-frame and focused OCR reads. An empty/ambiguous field clears
the pending name under the existing session rules; actual activation and zone
entry are still required to bind a profile.

Existing-character selection already ignored class names. Its level-line evidence
now also accepts `LEVEL 17` without any class text, so row double-clicks and learning
complete names work even if OCR drops both the class and league. Level boundaries
remain 1–100. Diagnostics list menu buttons as anchors without a class whitelist.
Both Windows and Linux use this shared recognizer; their capture/OCR paths are
unchanged.

Regression cases cover Assassin, Duelist, an unknown future title, a corrupt title
and no title, using separate full/focused frames. They also cover empty fields,
conflicting/stale name reads, highlighted selection, row double-click entry and
learning. This removes class-dependent logic; live acceptance on new game classes
and any changed 1.0 screen layout still needs gameplay testing.

Validation on Windows: 216 Rust tests passed (27 ignored), 76 Node tests passed
(1 skipped), and TypeScript passed. Five saved native OCR references (creation,
creation with caret, Witch with caret, single selection and multiple selection)
returned identical name candidates after removing creation class titles and the
class text after selection levels. No live game input or profile changes were
performed by these offline checks.
The Windows release build passed and v0.1.113 was restarted with identity
diagnostics enabled; live recognition acceptance is still pending.

Owner clarification, 2026-11-13: both a newly created character and a login with
an existing one must select the correct quest history automatically. Repeated
manual profile selection is not the requested product. v0.1.88 implements
separate storage and an explicit selector, not automatic recognition.

## Current implementation: v0.1.89

Windows now has an input-triggered screen recognizer and automatic profile
binding. The shared recognizer in `src/character-screen.mjs` is used by both
the diagnostic CLI and the application. Native code captures the foreground
PoE 2 window and uses Windows.Media.Ocr in process, with no PowerShell startup
or network OCR. Images remain in memory; only names, league, provenance and
this application's progress are saved. Raw key/text input is not logged.

Passive OS hooks observe real keyboard/mouse input and always forward it.
Menu edits and selection clicks are debounced to read their rendered result;
Play/Continue or Enter requests the pre-transition frame. Capture and OCR run
outside the hook callback. An immediately preceding name frame may finish OCR
after activation; any intervening edit, a newer request or session invalidation
rejects an older result. Frames are queued with a small bound. Identity OCR
does not run from a screen-reading timer or on ordinary bound gameplay input.
Escape and its following menu click provide a probe for return to selection.

A name is only pending until activation and actual zone entry. The selected
profile then restores its own ticks, and pending observations remain local to
that login. Complete creation names are remembered after entry; complete list
names may be learned without selecting those profiles. Inferred tooltip names
are never learned as new complete observations. The saved `activeSource`
distinguishes manual, complete-screen and history-prefix bindings.

Logged login/disconnect boundaries, game closure and recognized menu returns
clear identity. An application restart keeps all profiles but clears the live
binding, since the character might have changed while the overlay was closed.
Start the overlay before character selection/creation; if recognition is missed,
manual selection remains available. C-screen recovery needs a representative
screen and is not implemented. Linux retains manual selection.

Validation on 2026-11-13: the **native** OCR path plus shared recognizer returns
the expected candidate for all four owner-provided images, including the
tooltip case after learning its complete predecessor. The screenshots and
OCR dumps remain local/ignored. Frontend and Rust checks also cover ambiguity,
case changes, activation/entry gating, stale frames and isolated quest history.
Live hook/capture timing, fast create/Play, cancelled/rejected creation,
Escape-menu returns (including paths without a log boundary), double-click
entry and other aspect ratios/UI scales still need real gameplay acceptance.
No immutable character ID is available: rename/name reuse remains a limitation
of these name-based profiles. This implements the requested route for testing;
it does not claim all live paths have been accepted.

## Creation failure and diagnostic build: v0.1.90

The owner's first live v0.1.89 test did not identify either creation or Continue.
The in-zone panel stayed at the waiting message. The menu had shown no status
because the frontend rendered identity messages only for an unbound live zone;
v0.1.90 also renders them while idle/in menus. This display fix does not by
itself establish why the live name read failed.

Opt-in `BATONGA_IDENTITY_DIAGNOSTICS=<local .log path>` records a bounded local
JSON-lines trace of initialization, hook installation, consumed input requests,
capture failures/dimensions, OCR timing/menu anchors, selected name-field text,
frontend results, stale-result rejection, session/zone changes and binding.
It does not log raw keys, arbitrary full-screen OCR/chat or screenshots. The
file rotates at 2 MB. The current debug session uses an ignored artifact log.

`BATONGA_IDENTITY_REFERENCE=<local P6 PPM path>` runs a one-shot diagnostic after
the actual frontend listener registers. Native OCR sends the reference through
the webview event and IPC path with `dryRun: true`; its result is logged without
learning names, selecting a profile or changing progress. This runtime probe
successfully returned the expected creation name/league from the supplied
reference in v0.1.90. Both OS hooks reported successful installation. A labelled
live creation attempt is still needed to locate the failure in the remaining
input/capture/transition path.

The subsequent labelled live attempt read the creation name correctly, but its
zone-entry trace still had `submitted: false`. A click departing the game had
advanced the input sequence, while no activation request was recorded for the
later Continue action. The foreground-only mouse filter could ignore the very
click that focuses the game and activates its button. v0.1.91 instead checks the
root window under the real click, ignores clicks outside the game, and briefly
waits for OS focus metadata before the one requested capture. Screenshot and
focus-switch modifier shortcuts no longer count as name edits.

Live field reads also sometimes appended `I` while the input caret was visible.
v0.1.91 masks only narrow pixel bars that rise above the text and are taller
than real glyphs, then repeats both full/crop OCR on those pixels. It never
strips an OCR string's final character. Tests preserve a real letter I and
read the supplied Druid and Witch creation references correctly after adding
a synthetic tall caret.

The repeated v0.1.91 live creation now passed: real typing produced caret-mask
events and the correct final name, Continue was recorded as activation, and the
first Riverbank entry bound and saved the profile with source `screen-complete`.
The progress file contains that active profile and `G1_1`, with legacy progress
preserved. This validates one labelled creation-to-zone flow; the specific
focus-changing Continue path, other entry/cutscene inputs and existing-character
switch/progress isolation still need live acceptance. Raw names remain in the
ignored runtime trace, not these committed examples.

v0.1.93 follow-up: selection OCR sometimes merges a title and its league tooltip
into one line, dropping that row from name selection. The recognizer now separates
the title using word positions and detects tooltip words within merged lines.
Potentially clipped titles still require unique same-league history. Regression
tests exercise every one of five visible rows, merged tooltips, ambiguity and
the supplied second/third-row captures. Live acceptance of the updated build is
still pending.

## Evidence checked on 2026-11-13

- Read the local Client.txt login/zone records from the recent sessions, and
  searched relevant configuration keys without copying account names into this
  repository. The observed login sequence contains login-server connections and
  zone generation, but no character-selection name. The configuration includes
  an account name and league preferences, not a verified active-character name.
- Level-up/death/reward messages can contain names, but are not emitted on every
  login. A named message also needs evidence that it describes the local player.
  Waiting for a level-up does not satisfy detection on login or creation.
- A subsequent labelled new-character test at 01:09–01:10 also contains no
  character name/ID from login through zone entry, item pickup and checkpoint
  activation. The `[Client …]` number was verified as the OS process ID, not a
  character ID. See [the test findings](log-findings.md#labelled-new-character-test-2026-11-13-01090110-local).
- The official [Account Characters API](https://www.pathofexile.com/developer/docs/reference#characters)
  documents `GET /character/poe2`, requiring `account:characters`. Character
  objects have a unique `id`, a `name` and an optional `current` flag. The listed
  flag alone does not establish its freshness or behaviour across live character
  switches; validate those before trusting it to bind progress.
- The official [authorization guide](https://www.pathofexile.com/developer/docs/authorization)
  requires a registered public OAuth client and Authorization Code with PKCE
  for desktop applications. No client configuration or API adapter exists in
  this repository. Do not use someone else's client ID or browser session cookie.
- GGG's [registration page](https://www.pathofexile.com/developer/docs/index#gettingstarted)
  currently says it cannot process new applications. An existing registered
  client for this project would permit testing the API route; its availability
  is an outstanding question, not an assumed prerequisite already met.

## Acceptance before enabling automatic binding

1. Establish a verified identity source available on every creation/login,
   including switching between two characters of the same class and level in
   the same zone. A successful zone match alone is insufficient.
2. If using the API, validate `current` and cache/update timing against labelled
   creation, login, logout, reconnect and character-switch sequences. A stale
   response from an earlier session must never bind the new one. Respect the
   returned rate limits; network errors leave identity unresolved.
3. Persist by account/realm plus immutable character ID when available. A
   rename should retain progress; a deleted character's reused name must not
   inherit the old character's quests. Existing name-only profiles require
   explicit migration rather than an automatic guess.
4. Keep pending observations scoped to the login session. Bind them only after
   that session's identity is confirmed, and preserve separate histories after
   application restart and zone revisits.

At the initial investigation, screen recognition was a separate possible source.
It needs representative selection/creation screens, a trustworthy
selection-to-entry link and a permitted trigger. The current
[GGG overlay rules](https://www.pathofexile.com/developer/docs/index#policy)
limit screen/clipboard reads to a manual key press. Do not introduce periodic
OCR, simulated game inputs, memory access or packet interception as an implicit
solution to the missing login identity.

The initial investigation did not complete automatic recognition. The current
implementation and remaining acceptance checks are described above.

## Repository review and the C-screen proposal (2026-11-13)

Public source was cloned to temporary folders and read, not executed. Reviewed
revisions and relevant behaviour:

| Project / source | What it actually does | Limit for our requirement |
| --- | --- | --- |
| [Qutm, `File.ts`](https://github.com/Vyary/qutm/blob/d18b4e6abee3f87c90342222918c6b08422967c5/src/lib/File.ts#L75) | Extracts name/class/level from `is now level`; fills an empty character name. Settings also accept a typed name. | Does not establish the character at each login. The existing stored name can remain selected. |
| [poe2-upgrade-checker, route parser](https://github.com/ets-public/poe2-upgrade-checker/blob/ed897954ab11f49d851eb807ee6efa89f4638a1b/src/core/route.js#L55) and [profile switching](https://github.com/ets-public/poe2-upgrade-checker/blob/ed897954ab11f49d851eb807ee6efa89f4638a1b/src/features/gear.js#L208) | Reads named level-up/reward/death lines and login boundaries; switches linked profiles from evidence, with area/level heuristics. Its code explicitly notes that a party member's death has the same log format. | A useful reference for event parsing/session invalidation, but area/level guesses cannot distinguish two similar characters reliably at login. |
| [PoENavi OCR helper](https://github.com/buri34/poenavi/blob/e90a4e6492544b8337c88a0cf00c57fe811c2352/tools/ExpeditionWindowsOcr/Program.cs) | Uses local `Windows.Media.Ocr` and `RecognizeAsync` on image data for other PoE2 OCR features. | Evidence that a local Windows OCR adapter is practical, not an implementation of character-name recognition. |
| [Overwolf PoE2 events](https://dev.overwolf.com/ow-electron/live-game-data-gep/supported-games/path-of-exile-2/#me) | Documents `me.character_name` for the local player, and character-sheet open state. [dIVa's own docs](https://myla-llc.github.io/tutorials/docs/dIVa/class-detection/) describe its Overwolf-based PoE2 detection. | A distinct provider/integration route, not information supplied by Client.txt. It is not installed or integrated here; platform, distribution and compatibility work would need separate assessment. |

The OAuth path is therefore not the only conceivable source. The missing piece
for our existing standalone overlay is a verified identity adapter, rather than
an assumption that all automatic tools get their names from Client.txt.

### Earlier C-screen probe

The owner suggested manually opening the character sheet with C. First verify
that this exact panel in the current client displays the actual character name,
and locate it. A class label, account name or build name is not enough.

If the name is present:

1. Observe the user's real, unmodified character-sheet key while PoE2 has focus;
   let it reach the game normally. Do not synthesize or consume game input.
2. Take one delayed screenshot per key press, after the sheet opens. Validate
   panel landmarks before reading the name crop; pressing C to close the sheet,
   typing C into chat or a rebinding must not select a profile accidentally.
3. Run OCR locally on that frame. Microsoft's
   [OCR API](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine)
   returns words and positions, but does not expose a generic per-word
   confidence score. Validate exact character-name reads on representative
   names (underscores, similar letters/digits, Unicode) rather than inventing a
   confidence threshold or silently fuzzy-matching the nearest saved profile.
4. Associate the result only with the request's still-current login session and
   game window. Discard a result that returns after logout or character switch.
   Then select/create that name's local profile and attach that session's pending
   observations. Do not carry the binding across a new login without new evidence.
5. Compare two characters in the same zone and test existing/new profiles,
   closing the sheet, chat, Alt+Tab, different UI scales and app restart.

The capture trigger must remain one per manual key press under the current GGG
overlay rules. OCR can process multiple crops of that same frame without adding
periodic captures. This is also a small, bounded workload, but its actual latency
and effect on gameplay are not yet measured. Linux needs its own OCR adapter;
Windows OCR is not a cross-platform implementation.

Opening C once per login would remove typing/selecting the character manually,
but it is not recognition before that screen has been opened. A name read from
pixels also does not provide an immutable ID: renames/reused names remain a
separate identity/migration limitation.

### Current owner workflow: creation/Continue first

This supersedes C as the first check. The owner initially proposed C first,
then explicitly changed the priority on 2026-11-13:

1. **New character:** recognize the creation screen and read its name field.
   The final accepted candidate must come from the field before the transition
   into the opening animation. Replace earlier candidates after edits, including
   backspace/paste/Unicode input. Do not infer the final name from the first or
   penultimate OCR result, keyboard text, an animation frame or a name rejected
   as unavailable.
2. **Existing character:** recognize the character-selection/Continue screen
   and read the character actually selected for entry. A list containing several
   names is not enough; the selected row/portrait must be identified. Selection
   changes invalidate the preceding candidate.
3. **Entry:** retain that candidate through the animation/loading screen and
   bind the session's pending progress after confirmed entry into a zone. A
   delayed OCR result from another screen/session cannot replace the identity.
4. **Return to main menu:** invalidate the active binding, outstanding OCR
   requests and candidate, while preserving every saved profile. Resume creation
   or Continue recognition for the next character, even within the same game
   process. Zone loading or Alt+Tab alone is not a main-menu transition.
5. **Recovery only:** if the entry candidate is absent, ambiguous or stale, leave
   identity unresolved and use a user-opened C sheet as a fallback. Do not make
   C a required first step in the normal flow.

Creation cancellation and failed name validation must never bind a profile.
The recognizer needs reference captures of the creation name field, the selected
existing character, and the main menu/transition states. Capturing the correct
last pre-transition frame and distinguishing those states are unverified; this
document records the required behaviour, not a completed implementation.

Use the manual-input-triggered capture constraint described above. A rolling
timer-based screen capture is not implicitly authorized as the implementation
of "read the last frame". The exact event/capture timing must be validated so
normal typing/Continue input is not delayed or intercepted.

### Probe status

- Local Windows OCR recognizers `en-US` and `hr-HR` are installed (queried through
  the OS API).
- The live-screen computer-use helper could not connect, including after its
  documented recovery: `Computer Use native pipe is unavailable` (OS error 2).
  No character-screen screenshot or OCR result was obtained in this review.
- The owner subsequently supplied creation and single-character selection
  screenshots. Their offline OCR probe is recorded below. Main-menu/transition,
  multi-character selection and C recovery references are still unverified.

## Supplied-screen OCR probe (2026-11-13)

The owner supplied two PNGs (2559×1439): an existing character on the Play
screen, and a different name in the creation field above Continue. Both were
read locally with Windows OCR, using both the full image and focused crops.

Results:

- Both names were transcribed with the expected letters. The focused reads
  capitalized both names; one full-image read used mixed case. Compare names
  without case differences and retain any existing profile's display spelling.
- The league was also readable on both screens.
- Full-image menu anchors distinguish selection (`PLAY`, `CREATE`, `DELETE`)
  from creation (`CONTINUE` with the central league field).
- Crops agreed with the full-image name after case normalization. No account
  API, game log, memory access or network OCR was involved.

The reproducible offline prototype is:

```sh
node scripts/read-character-screen.mjs <screenshot.png>
node --test scripts/character-screen.test.mjs
```

`probe-character-screen.ps1` provides local OCR words and pixel rectangles.
`read-character-screen.mjs` validates screen anchors and name-field positions,
then returns a **candidate**, not a confirmed active character. It invokes OCR
on the provided file only and never captures or controls the game. The initial
seven tests covered both screens, an empty field, multiple names, full/crop
disagreement, unrecognized screens and case normalization. Both supplied images
produced the correct screen kind, normalized name and league. The expanded
multi-character/tooltip tests below supersede the initial multiple-name rejection.

The regions are calibrated to these references: selection crop now covers the
visible list at `(0.788, 0.215, 0.202, 0.510)` and creation crop is `(0.397, 0.723,
0.210, 0.110)` as x/y/width/height fractions. Other UI scales/aspect ratios remain
unmeasured. The first selection image has only one character; the subsequent
three-character references establish the highlight measurements below.

Remaining integration work is the real manual-input capture trigger, retention
of the final pre-animation frame and session-safe binding on zone entry/main-menu
return. Selected-row discrimination is tested on the supplied images, not yet
live gameplay. OCR processing may finish after the
transition if its captured frame and session are still valid; capture timing
and live latency cannot be established from static screenshots. The standalone
PowerShell probe's process startup is diagnostic overhead, not a design for
spawning a new OCR process on every key press. No production listener or
automatic binding was enabled by this offline test.

## Multiple characters and a league tooltip (2026-11-13)

The owner supplied two more 2559×1439 selection images: three visible character
rows with the middle row selected, and the same selection partly covered by the
league tooltip. The offline prototype correctly identifies that selected row on
both. The first image reads the complete name and records it in a local cache;
the second restores that name using the visible prefix and that cache.

Selected-row evidence is measured from gold glyph pixels, excluding neutral
white tooltip text. The selected name has mean gold brightness about 159–160
and a bright-glyph fraction of 0.67–0.69; the other names are about 103 and 0.
The prototype requires a clear lead over the other rows. No clear lead or two
bright rows means no selected candidate. Mouse hover on a different row and
other graphics/UI configurations still need real references before broad use.

History completion rules:

- Only use the selected row's text. A different complete name in the list is
  never a substitute for the obscured selected one.
- Detect another text block overlapping the name-title band geometrically;
  do not depend on OCR spelling the league tooltip correctly.
- Require agreement between full-frame and focused reads. For a known tooltip
  edge, ignore at most the final OCR glyph, which can be half hidden/misread.
  Do not allow general edit-distance correction or arbitrary substring matches.
- Require at least six visible prefix characters and at least half the known
  name, one unique case-insensitive prefix match, and the same league. Similar
  known names, insufficient text or absent history leave identity unresolved.
- Cache only complete, unobstructed names whose two reads agree. Never add the
  truncated read or a history-inferred completion as a new complete observation.
- A completion remains a candidate with provenance `history-prefix`, not an
  immutable ID or independently confirmed login. Unknown characters can share
  prefixes with remembered ones; live binding must retain that distinction.

Reproduce the sequential image test with an explicitly selected local cache:

```sh
node scripts/read-character-screen.mjs <unobstructed.png> --history artifacts/character-identity/screen-test-history.log
node scripts/read-character-screen.mjs <tooltip.png> --history artifacts/character-identity/screen-test-history.log
node --test scripts/character-screen.test.mjs
```

All 18 tests pass, including selected first/middle/last rows, two highlighted
rows, tooltip recovery, corrupted tooltip OCR, unknown/ambiguous/wrong-league
history, short prefixes, mismatched frames and case normalization. Unit-test
names are synthetic; supplied image files and the name cache stay local. The
`.log` cache is ignored by Git. This expands the offline recognizer; it does not
yet add live game capture or write quest progress from inferred names.

v0.1.95 follow-up: the owner's live v0.1.92 trace showed why the **first** row
failed. The league tooltip opens under the mouse, over the clicked title, and
OCR turned the half-hidden last glyph into a symbol (`FOULWICTHCOVEN&`). The
row was dropped as "not a name", leaving the selection ambiguous. A title with
one or two trailing symbols is now kept as a clipped prefix: it resolves only
by unique same-league history (`history-prefix`) and is never learned as a
complete name. Second/third rows already used the same history path. A test
covers the symbol edge on rows 1–3; live acceptance is pending.

v0.1.96, from the owner's live v0.1.95 test (Forbidden Rites list and a
five-row Standard list with a slider):

- First row still failed: the tooltip text can glue onto the title word
  (`NAME&orbidden`). A symbol inside or after a title now yields a clipped
  prefix (history only); a leading icon symbol (`•NAME`, `i' NAME`) is dropped.
- OCR reads the small-caps title font inconsistently (`EvoTllZV0Ll`,
  `EvoTllZVOL1`, `FÉMBOY`/`FEMBOY`). Comparisons now use `matchKey` (diacritics
  removed, 0→o, 1/l/|→i); the displayed/saved spelling stays the known one.
- A tooltip only hides a title when its text starts within 1.5% of the frame
  width of the title's right edge; one opening well to the right of a short
  title no longer forces the history-only path.
- A row without measurable gold (half scrolled, misread) no longer makes the
  whole list ambiguous; the highlight must still lead every measured row.
- Diagnostics now log each list line's width, word count and gold style for
  both the full frame and the focused crop.

v0.1.97, from the owner's live v0.1.96 test (Standard list scrolled with the
slider, then entering Clearfell):

- Entering by **double-clicking** a row lost the name: the second click cleared
  the pending candidate and its own frame was already the loading screen. A
  second click within 500 ms/8 px on the list now counts as activation, and the
  first click's frame is captured before it and stays current
  (`superseding_input`, `Recognition::current`).
- A long title under the tooltip was split by OCR into pieces
  (`SCH U MACH ERG EWINTWStandard`). Pieces closer than 0.8 glyph height join
  into one clipped title. Clipped reads resolve from their **common** prefix,
  or when the remainder is exactly the start of `<league> League`.
- `Æ`/`Œ` read for `E` folds in `matchKey`; without a remembered spelling the
  plainer read is kept.
- Not supported: Hangul/CJK names (only the en-US OCR language is installed).

v0.1.98, from the owner's live v0.1.97 test across all leagues:

- Joining OCR pieces at up to 0.8 glyph height also glued the tooltip's
  `Standard` onto `MOBILEDEPROVISIONINC` (G misread as C), so no prefix
  matched. Pieces now join only within 0.5 glyph height, and a clipped read
  falls back to the first OCR piece of each frame.
- With the tooltip over the first row the focused crop sometimes drops that
  title line. The crop now starts at y 0.205 instead of 0.215. A clipped title
  missing from the crop resolves from the full frame alone, history only; a
  complete name still needs both reads. A lone unhighlighted row in a read is
  no longer taken as the selection.

v0.1.99, from the owner's live v0.1.98 run (20 of 29 selection clicks
recognized; the rest were an open league dropdown, a selection scrolled out of
view or the unsupported Hangul name, plus the two cases below):

- An open league dropdown lights the hovered item; items have under 250 gold
  pixels against 950+ for titles, so only rows with 300+ are ranked.
- Disagreeing reads of an unclipped title (`AAAABATONGA`/`ANAABATONGA`) resolve
  only when exactly one read equals a remembered same-league name of the same
  length; otherwise ambiguous.
- Earlier versions remembered OCR variants as separate names. Variants equal
  under `matchKey` are no longer learned. The owner's local known list was
  cleaned of `ANAABATONGA`, `ODNÆSENNASINE`, `EVOTllZV0L1` (backup:
  `progress.json.bak-before-0.1.99`). A misread on which both reads agree can
  still be learned; there is no immutable ID to arbitrate.


## A turning screen, row double-clicks and any league (v0.1.109)

From the owner's live v0.1.108 run (pid 19224 in the diagnostics log):

- **The selection screen turns as a whole** at times: -3.9° on the double-click
  (frames 32/33), about -2° just after login, +10.4° with the league dropdown
  open. PLAY, CREATE and DELETE fit one rotation plus shift within a few pixels,
  so the fixed DELETE box missed by 1 px and the frame was `unknown`.
  `steadyView` finds the three buttons anywhere near their places, fits rotation,
  scale and shift (least squares), checks all three fit, and moves every word back
  to the still layout. On such a `moved` frame the crop is no second read and
  OCR is worse, so only a name already remembered is taken (`complete-moved`) and
  nothing is learned. The native gold measure and the diagnostics fields cover a
  wider area for the turned titles.
- **Row double-click:** the hook detected it (v0.1.108), but neither frame was
  readable. The double-click's point now travels with its frames (`click`); when
  the highlight cannot be told, the character row under the click is taken
  (`…-clicked-row`). Only a row with a level line under it: a league dropdown item
  lying over the list has none. Single clicks send no point.
- **Leagues are no condition any more.** A character name is unique across all
  leagues, and leagues change every few months and are cut short by the game
  (`HC SSF Forbidden Rites Lea...`: the OGLEDALO character was never accepted).
  - A row is shown to be a character's by its `LEVEL <1-100> <CLASS>` line
    (also as misread: `I_EVEL`, `[EVEL`), not by its league.
  - `leagueText` reads `<league> League` with a misread or cut "League"
    (`i_eague`, `Lea...`), or the row's cut last line by position. It knows no
    league name.
  - A candidate or a learned name may come without a league (remembered empty;
    a later read fills it in). Leagues compare by prefix and case-free
    (`sameLeague`); an unread league narrows nothing, the history match must still
    be unique.
  - A character moved to Standard when its league ends is learned again under
    Standard from any whole read; the old entry stays.

Limits: the buttons must read `PLAY`/`CREATE`/`DELETE` (English client, en-US
OCR) on a 16:9 layout; the creation screen still needs one of the twelve class
names; a covered title on a turning screen resolves only from history.

## The game log names the character (v0.1.117, every platform)

The game writes the character's name nowhere at login, but on every level-up and death:
`: <name> (<Class>) is now level <n>` and `: <name> has been slain.` (the owner's
Client.txt, 2026-11-13; chat lines carry a channel mark instead of `] : `).
`tracker::character_in_line` reads them; `Characters::bind_from_log` makes that character
the active profile, live and when the app starts (the last name since the session's login
line). It is the main source (owner, 2026-11-13: "log as main source"): the first level-up of
a new character (about a minute into the Riverbank) names it exactly, with no screen read.
A "Default" profile (progress kept before any name was known) becomes the profile of the
first character the log names that has none of its own, while "Default" is the profile in use
("Which name gets "Default"" below). The screen recognition (Windows, and Linux
since v0.1.120) still binds at Play; a log line naming another character switches to it. Not
known yet: whether the log writes these lines for party members.

The log alone does not name a character that neither levels nor dies: the owner's Linux log
(2026-11-13) named only the levelling Ranger, in 17 lines, and never the level 93-97
characters. That is what the screen is read for.

### A new character where the last one is kept (council finding F5, 2026-12-05)

Everywhere but on Windows the last character stays chosen after a login (`keep_chosen`,
source `kept`) until the screen or the log names another. A new character made at the league
start played its first minute on the old one's profile: the Riverbank showed the old
character's finished rows, its first ticks went into the old profile and were open again when
the level-up made the new one.

- **The sign:** a login that leads straight into the Riverbank: `G1_1` is the first zone
  entered after a login or game start line, while the binding is only `kept`. The game puts a
  character back where it left; only one that has not reached the encampment starts in the
  Riverbank (`Inner::meets_new_character`, `Session::login`).
- **Whatever the kept profile holds** (T4b, 2026-12-05). At first the sign also asked that the
  kept profile be past the Riverbank (a tick of another zone, or "Enter Clearfell
  Encampment"), so that a character still in its Riverbank stayed known over a login. That
  left one case open: the last character was itself left in the Riverbank (a test character,
  an abandoned one), a new one is made, and its first ticks go into that profile. The owner's
  log has 13 logins into the Riverbank. The condition is gone.
- **The price:** the same character logging in again in its Riverbank (one that has not left
  it yet, or one that walked back from the encampment and left the game there) is "not known
  yet" until the screen names it or its next level-up or death does. It loses no tick: the
  ticks held merge into its own profile when it is named (`Characters::select`; its own
  earlier ticks stay as they were). Until then the panel says "Character not known yet" and
  lists no rows.
- **Not the sign:** any entry into the Riverbank. A character can walk back into it from the
  encampment (the game's connections: `data/layouts/ggg/G1_town.json` lists The Riverbank;
  the removed map-reading doc had the owner doing it). The owner's log (2026-11-11 to 2026-12-05):
  13 logins led into the Riverbank, each a character not yet in the encampment; the 5 other
  Riverbank entries followed a death there, with no login before them.
- **What happens:** the kept binding is dropped before the entry's ticks
  (`Characters::expect_new`), as on Windows after a login. The panel says "Character not known
  yet"; the ticks are held (the progress of no character, and `unbound` for live lines) and go
  to the character named next: by the screen at once where the creation screen was read
  (`bind_pending`), else by the log at its first level-up or death (about a minute in). That
  character starts with those ticks only: no profile is in use then, so it does not take over
  "Default" or the progress from before profiles ("Which name gets "Default"" below). The kept
  profile is unchanged.
- **How long:** until a character is named or chosen, or the login ends (`new_character`,
  cleared by `new_session` and `select`); it is saved, so a restart of the app in that minute
  does not bring the old character back. A disconnect before anything named it: the old one is
  kept again and dropped again at the Riverbank entry; what was ticked before the disconnect
  is not carried over (as on Windows), a later tick implies it.
- **Never dropped:** a binding by the log, the screen or by hand; a character kept in a later
  zone (a restart of the app or the game mid-run ticks at once, as before); the first entry
  the app reads after its own start without a login line before it (a restart of the app
  with the character in the Riverbank, then a death there).
- Windows is unchanged: no binding is `kept` there.
- Tests: `a_login_into_the_riverbank_past_it_is_a_new_character`,
  `a_login_into_the_riverbank_is_a_new_character_wherever_the_kept_one_is`,
  `the_kept_character_ticks_at_once_where_no_new_one_shows`.
- Tests: `a_login_into_the_riverbank_past_it_is_a_new_character`,
  `the_kept_character_ticks_at_once_where_no_new_one_shows`.

### Which name gets "Default" (T5, follow-up of 2026-12-05)

"Default" holds the ticks made while no name was known (where the last character is kept, and
none was chosen yet). `Characters::bind_from_log` gave it to the first character the log named
that had no profile, whichever profile was in use. The owner's file had a "Default" with 21
ticks beside four named profiles: the next new name would have started with them (the class
of finding F5, a new character with another's ticks).

- **Now:** "Default" becomes the named character's profile only while "Default" is the
  profile in use when the name comes: the ticks being made are that character's. As before
  there: its ticks, the ones made since, the name kept from then on.
- **Otherwise** (another profile in use, or none: Windows after a login, a new character of
  T4) a name without a profile starts empty, with the ticks held since no character was known,
  and "Default" and the profile in use stay as they are.
- **The progress from before profiles** (`legacy`) followed the same reasoning and is no
  longer given by the log's name either (it was, where the last character is kept, to the
  first name without a profile). It has no known owner. It still goes to "Default" at a start
  with no profile to keep (`keep_chosen_anyway`), and from there to the first name as above;
  otherwise it waits for the choice by hand in Settings.
- A name that has a profile of its own gets that profile, as before; "Default" stays.
- Tests: `a_new_name_does_not_take_default_while_it_is_not_in_use`,
  `default_in_use_becomes_the_first_names_profile`,
  `the_log_names_who_plays_and_takes_over_the_default_profile`.

## Linux screen recognition (v0.1.120): PaddleOCR's models, in process

Linux reads the creation and selection screens again, under Hyprland, as Windows does: one
screenshot per real input (and one a second in the menus since v0.1.142, below), the same
recognizer (`src/character-screen.mjs`), the same binding at zone entry.
`src-tauri/src/identity_linux.rs` watches the input and `identity_ocr.rs` reads.

- **Input:** non-consuming Hyprland binds while the player is in the menus (left click,
  Enter, the keys that edit a name), sent as `custom>>batonga-…` events on Hyprland's event
  socket; through `hl.bind` in `eval` where the config is Lua (Hyprland 0.56). Removed in a
  zone. The game gets every click and key.
- **Capture:** `grim`, the game window.
- **Reading:** PaddleOCR's PP-OCRv6 models on ONNX Runtime (`paddle-ocr-rs`; `ort` pinned to
  `=2.0.0-rc.10`, later release candidates do not compile with it). The models are in
  `src-tauri/models/ocr` (27.5 MB) and built into the Linux binary with ONNX Runtime (about
  30 MB; its static library is downloaded on the first build). Nothing to install, no
  network at run time.
  - `PP-OCRv6_det_tiny` finds the lines of text in the right panel and the bottom middle
    (`AREAS`), looking at a crop no larger than 960 px.
  - `PP-OCRv6_rec_small` reads each line of the whole frame; `PP-OCRv6_rec_tiny` reads the
    focused crop (the name list or the name field). Two models, so the two reads the
    recognizer compares are independent.
  - A frame under 2160 px high is enlarged first (`scale_for`): at 1080 px one name lost a
    letter until enlarged.
  - Each line found is cut to its letters (`letters`: the detector's boxes have a margin, and
    the recognizer measures in title heights and compares the buttons' places with Windows
    OCR's) and split into words by letter count (`words`).
  - The creation screen's input caret is masked as on Windows (`without_creation_caret`, now
    in `identity_native.rs`).
- **Out of the game's way:** one thread at the lowest CPU priority; a read of the selection
  screen takes about 1 s. The models hold about 300 MB and are let go in a zone
  (`keep_binds`); loading them again takes about 60 ms.
- **The last character stays chosen** on Linux while nothing names another
  (`identity::keeps_last`, as since v0.1.117): a screen read or a log line replaces it, and a
  login that leads straight into the Riverbank drops it ("A new character where the last one
  is kept"). On Windows a login still leaves the character unknown until one of them names it.
- `BATONGA_SCREEN_RECOGNITION=0` turns the reading off, on Windows too since 2026-12-05 (W1;
  before, only Linux looked at it). One rule for both systems (`identity::switched_off`,
  looked at in `identity::spawn` before either system's reader starts, and in
  `quest_screen::spawn`): no input hooks or binds, no capture, no OCR; the character note says
  "Screen recognition is switched off (BATONGA_SCREEN_RECOGNITION=0); your character is taken
  from the game log, or chosen in settings". On Windows, in one `cmd` window: `set
  BATONGA_SCREEN_RECOGNITION=0`, then start `poe-batonga.exe` from that window.

Measured on the owner's selection screenshot (3840x2160, five characters, the fourth
selected; also made 2560x1440 and 1920x1080): all five names, the level and league lines,
Create, Delete and Play read; the recognizer returns the selected name (`complete`) and
learns all five. The highlighted title measures gold 168 with 0.78 bright, the others 108-110
with 0.00. tesseract 5.5 on the same screenshot lost two of the five names even one title
row at a time, the selected one among them.

Offline check, as the app reads: `BATONGA_IDENTITY_PPM=<shot.ppm>
BATONGA_IDENTITY_OUT=<frames.json> cargo test read_a_screenshot -- --ignored --nocapture`
(prints the time and the memory), then `recognizeScreen` on `frames.json` in Node.
`the_models_read_a_drawn_selection_screen` runs the models in every `cargo test` on Linux, on
a screen drawn in the game's font.

Not yet seen on Linux: the creation screen, a title under the league tooltip, a turning
screen, a live Play and double-click entry with these models (the input and capture were
live in v0.1.113). Names in Hangul or other scripts are not checked.

History: v0.1.112-v0.1.116 read with `tesseract`; on the owner's PC `keyword` binds were
refused (v0.1.113: `eval`), Play was missed (v0.1.116: Create and Delete are enough), and the
gold small-caps names read unstably whatever the preparation. Removed in v0.1.117 (owner:
"remove that linux tesseract"); read again with these models in v0.1.120 (owner: "build it
for linux then").

## Looks in the menus: a controller's choice (v0.1.142, Windows and Linux)

A controller's buttons reach the game alone: no click or key the app sees, so with one the
screens were never read and the last character stayed chosen until the log named the new one
(the owner's play on 2026-12-06: "make it be able to read on controller or make it on regular
intervals"). Now the screen is also looked at once a second while the game runs, is in front
and the player is not in a zone (`identity_native.rs`, `looks`); never in a zone.

- A look is no input. It belongs to the newest input (no new seq), so it supersedes no frame
  and is dropped while a frame waits to be read, or once a zone was entered; it never replaces
  an input's capture. Each captured look has a number (`LOOKS`): the page hands reads back in no
  promised order, and an older look's name never replaces a newer one's (`takes_look`).
- A look without a name says nothing: the login, the loading after Play, a name a tooltip or
  the fade hides. The name read before it stands, also when its read comes back first.
- The log wins: once a level-up or death has named who plays (since the last login), a look's
  read is dropped, also one captured before the zone entry that arrives after it.
- After three looks in a row that cannot capture or read, a look comes every 30 s, and every
  second again as soon as a read works (a look's or an input's); inputs still read at once.
- A look's name waits for the next zone entry as a name read before Play does
  (`Recognition::observe` marks it submitted): with a controller no Play is seen.
- A look after a new session (`invalidate`) starts empty; a real input starts over as before.
  The note in Settings changes only with what was read; the panel is sent again only then.
- The limit: a highlight moved and started within the second between two looks enters with the
  name read before it. The first level-up or death in the log names the right one.
- Cost: in the menus the models read about one frame a second, on one thread at the lowest
  priority (Linux); in a zone nothing.
- Test: `a_look_reads_what_a_controller_highlights_and_it_enters_with_the_next_zone`.
- Review: GPT Sol (high), two rechecks: reads coming back out of order (a loading screen's or a
  hidden name's dropping the name before it), a late look overruling the log, a single failed
  look pausing the looks; all fixed. Declined: making a look's bind provisional until the log confirms it (a new panel
  state; the gap above is the only case it covers).
