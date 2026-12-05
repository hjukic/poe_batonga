# Decisions and proposals

Recorded 2026-11-11. Scope requirements come from the project owner and were
agreed by both contributors on 2026-11-11. Technical proposals below are not
measured results or completion of Phase 2.

| ID | Status | Decision and reason |
| --- | --- | --- |
| D01 | Owner requirement | Target Path of Exile 2 campaign leveling on Windows and Linux, including Hyprland testing. Validate Act 1 first to bound initial data and test coverage. |
| D02 | Owner requirement | Guide mandatory quest items and progress, with optional objectives selectable separately so detours do not obscure campaign requirements. |
| D03 | Owner requirement | Automatic checklist and layout guidance are the desired workflow; manual correction is recovery. Do not treat manual screenshot delivery as the intended product. |
| D04 | Hard constraint | GGG compliance overrides feature scope. No memory reading, injection, client modification, interception or automated game input. Unclear automatic analysis remains gated pending a documented permitted basis. |
| D05 | Proposed | Start the overlay experiment with Tauri 2, Rust and TypeScript. Rust hosts native adapters and shared logic; web UI handles display. Confirm only after step 5; Electron is a tested fallback candidate, not a guaranteed Wayland solution. |
| D06 | Proposed | Use local OS capture adapters: Windows.Graphics.Capture and Linux portal/PipeWire where supported. Initial system permission/source selection may be unavoidable; repeated manual screenshots are not required. |
| D07 | Proposed | Combine read-only verified log evidence with local visible-screen evidence. Neither logs nor APIs are assumed to expose position, inventory, seeds or quest completion until verified. |
| D08 | Proposed | Use evidence-based, reversible progress updates and explicit unknown states. Entering a zone does not prove an objective was completed. Persist character-scoped progress in SQLite. |
| D09 | Proposed | Match multiple layout hypotheses and suppress uncertain/stale guidance. Visible geometry supports estimates, not extraction of hidden map information; arrow feasibility remains open. |
| D10 | Proposed | Keep frames in memory and analysis local, with no cloud backend or image uploads. Plain versioned JSON route/layout data makes review and patch updates straightforward; schemas are step 9. |
| D11 | Deferred | Final toolkit/language selection is step 8 after the overlay experiment. Recognition libraries, accuracy thresholds, exact supported Linux modes and data sources require Phase 2 evidence. |
| D12 | Accepted by owner | Use Qutm as a reference for zone and dialogue/reward parsing, with our own core. Prioritize log-driven automatic progress and a layout panel; keep automatic positioning and the arrow as a separate investigation. (The review of Qutm's source was dropped in v0.1.74: what it found is in [log findings](log-findings.md) and [triggers](triggers.md).). |
| D13 | Owner requirement | Exclude inventory scanning, scan recording/replay and price checking. Continue quest-item and reward tracking using validated log/quest evidence. Acceptance of this direction does not establish log coverage or GGG approval. |
| D14 | Experiment result | Tauri 2.12.5 builds and launches the two-window prototype on Windows 10; interaction and visibility shortcuts update both UIs. Actual mouse pass-through, game stacking and Hyprland behavior still need verification; final toolkit selection remains deferred. See [overlay experiment](overlay-test.md). |
| D15 | Source selection | Use the pinned Domistae campaign text for future route adaptation, our own historical log observations for zone facts and the game's own layout graphs for layouts (Qutm's diagrams and poe2way's terrain were dropped 2026-11-12). Review patch compatibility. This is a private project: licences are not a selection criterion (owner, 2026-11-12). See [data sources](data-sources.md). |
| D16 | Policy evidence | GGG's developer policy explicitly permits informed log reading. Record that basis for the local read-only log workflow; continuous visual inference/navigation remains unresolved. See [map experiment](map-reading.md). |
| D17 | Experiment result | An offline fixed-scale matcher passes synthetic checks, but the default pixel/marker filters fail on two historical real minimaps. Keep live navigation disabled; improve real map-line/player separation and evaluate held-out examples before enabling an arrow. |
| D18 | Windows implementation | Add a foreground-only visible-desktop GDI minimap adapter for windowed/borderless play. Verify client bounds/DPI and pause on focus loss or occlusion. No live game capture is performed by the development checks. OS capture support is separate from GGG permission and navigation accuracy. See [Windows minimap](windows-minimap.md). |
| D19 | Owner requirement | Map reading is core behavior and starts automatically on both platforms, without an on/off setting. Ignore legacy disabled/opt-in keys while preserving other preferences. Keep Windows focus/occlusion checks and suppress stale guidance while paused. |
| D20 | Navigation correction | Use minimap screen axes for bearings, equal orientation priors and continuous landmark alignment. Suppress ambiguous directions. Boss dialogue locates the player's encounter area and does not complete a kill objective; explicit checklist completion drives the next target. See [arrow correction](map-reading.md#live-arrow-correction-2026-11-12). |
| D21 | Owner requirement (2026-11-12) | Target PoE 2 version 1.0, Acts 1–6. Exclude Interludes from implementation. Revalidate existing Act 1–4 rules against 1.0 and establish Act 5–6 coverage from verified sources/gameplay when available; historical Interlude data is not Act 5/6 support. |
| D22 | Owner requirement (2026-11-12) | Park the arrow until the layout is recognised: phase 1 the radar reads exits, phase 2 the layout from named exits, shown under the checklist. Keep it simple: "figure out the layout without too much effort, features, code and overcomplications". |
| D23 | Cleanup (v0.1.74) | Removed what only served dropped work: poe2way's terrain (replaced by the game's layout graphs), the way through the recorded map (worse than a straight line on the only real recording, 16 against 21 of 35), boss icons as navigator evidence (made gold worse in the simulation), the 58 dialogue-panel triggers (panel text is not logged) and the offline map experiment (rejected on real screenshots). |
| D24 | Owner decision (2026-12-05) | The quest-tracker reading runs in live play on Windows and Linux ("do screen reading if needed"; wanted since 2026-12-04). A screenshot of the right column about once a second, read on this machine; nothing sent anywhere, no input to the game. No written GGG clarification was sought and none is claimed; the gate of D04 and D16 stays for any other screen reading (radar and compass parked). See [scope](scope.md#hard-boundaries-and-feasibility). |

See [architecture](architecture.md) for what the app is made of. If automation cannot meet
compliance or feasibility constraints, record an explicit scope revision agreed by both
contributors.
