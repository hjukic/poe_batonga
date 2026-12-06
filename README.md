# poe_batonga

A Path of Exile 2 campaign levelling overlay for Windows and Linux, for the league start of
PoE 2 version 1.0 (2026-12-11). It covers Acts 1 to 4 (75 zones); Acts 5 and 6 and the
interludes are not in it yet ([scope](docs/scope.md)). It is a Tauri 2 overlay: a small panel
over the game that says what to do in the zone you are in.

- **A checklist** for the zone: one file per zone in [data/routes/](data/routes/), each row
  with what it gives (a gem, a passive point, a resistance). Rows tick by themselves where the
  app can see them happen: entering a zone or an NPC's line in the game's `Client.txt`
  (read-only), a boss's last line, and the game's own quest tracker read off the screen about
  once a second (Windows and Linux; `BATONGA_SCREEN_RECOGNITION=0` turns all screen reading off).
  A row the app cannot see is ticked with **a click**; a click also unticks. Nothing is ticked
  on a guess (a boss gone quiet, a quest gone from the tracker). With "Optional content" off
  (the default) optional rows are not listed. A town shows one visit at a time.
- **One guide line** under a row where it saves time ([data/guides/](data/guides/)): a
  direction where it holds in every layout of the zone (measured on the game's own layout
  graphs), otherwise a clue you can see (the river, the glowing roots).
- **Vendor regexes** in town: set them in Settings ("Regex", one per line); in a town each is a
  line you click to copy, then paste into the vendor's search.
- **The level chip** beside the zone's name: the character's level, coloured by whether it
  suits the zone.
- **Characters:** progress is kept per character. The app learns the name from the character
  selection and creation screens and from the log; until then it says "Character not known
  yet" and holds the ticks for it. Settings → Character sets it by hand.

On Hyprland the overlay hides while the game is closed or its workspace is not shown (a
setting). Problems are said under the top bar ("Game log not
found", "Quest tracker not read", "Progress not saved"). The app reads no map: the radar
(minimap and big-map reading, layout recognition, the compass) was removed in v0.1.151
([decisions](docs/decisions.md), D25).

The log is looked for in every Steam library and the standalone client's folder; set
`POE2_CLIENT_LOG` if it is elsewhere. The app
never reads game memory and never sends input to the game.

## Run it

Install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (on Linux also
`gtk-layer-shell`; Arch: `pacman -S gtk-layer-shell`), then:

```sh
npm ci
npm run desktop:build
src-tauri/target/release/poe-batonga        # Windows: src-tauri\target\release\poe-batonga.exe
```

`npm run desktop` runs it in dev mode instead (rebuilds on every change; for development).

**Ctrl+Space** shows and hides the overlay. The lock button unlocks the panel to move it and
open the settings (gear): optional content, the zone guide, the drawing, opacity, the
shortcuts (show / hide; "Tick next" and "Undo", each a key and controller buttons held
together: the first open row ticked, the last row ticked by hand taken back), hiding, the character, reset progress, **Update and restart** (pulls the latest
commit, builds it and starts it; on Windows close the overlay and rebuild by hand, see
[PLAN.md](PLAN.md) "Release day") and quit. While locked, only the lock button and the rows
take clicks. On Wayland the overlay is a layer-shell surface above a fullscreen game; on
Hyprland the shortcut works while the game has focus. Checks on both systems:
[test procedure](docs/overlay-test.md).

Before playing on a new game version: `npm run release:check` (the game's layouts, quest states,
log lines and areas against `data/`, then the tests; [PLAN.md](PLAN.md) "Release day").

## Project documents

- [Plan](PLAN.md): ordered work and completion criteria.
- [Scope](docs/scope.md): requirements, boundaries and conditional features.
- [Architecture](docs/architecture.md): what the app is made of; [decisions](docs/decisions.md).
- [Documentation](docs/README.md): documentation status and repository setup checks.
- [Data sources](docs/data-sources.md): route, zone, layout, icon, font and dialogue data.

## Contributing

Clone the repository and create a branch for your change:

```sh
git clone https://github.com/hjukic/poe_batonga.git
cd poe_batonga
git switch -c your-change
```

After editing, commit the relevant files and push your branch:

```sh
git add <changed-files>
git commit -m "Describe your change"
git push -u origin your-change
```

Open a pull request into `main` on GitHub. Collaborators need write access before
they can push branches to this repository.

### Version number

The overlay shows the app version bottom right (`v0.1.1`). It comes from `version` in
`package.json` (Tauri reads the same field). Raise the patch version
(`0.1.0` → `0.1.1` → `0.1.2` → …) with every update you push, and name it in the
commit message, so a running app shows whether it has the latest change.
