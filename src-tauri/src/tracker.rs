//! Read-only Client.txt tracking for the campaign checklists (one per zone).
//!
//! The game's log is only read, never written. Lines become events (zone entered,
//! NPC dialogue), and events complete route steps whose trigger they match exactly.
//! Progress, including how far the log has been read, is saved locally so events
//! that happen while the overlay is closed are picked up on the next start.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

const PROGRESS_FILE: &str = "progress.json";
/// On first run, look this far back for the latest game start to replay from.
const FIRST_RUN_LOOKBACK: u64 = 8 * 1024 * 1024;
/// Upper bound on bytes read per poll, so a huge backlog can't stall the UI.
const MAX_READ: u64 = 4 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(500);
/// How long the log's path may be missing before it is a problem: a file being replaced is
/// gone for a moment.
const LOG_GONE: Duration = Duration::from_secs(5);

// ---------- Route data ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub level: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

/// One NPC line a trigger waits for. `text` is kept in its shown form (`shown_text`).
/// An unknown field fails to load, so a misspelt key is not silently ignored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpcLine {
    pub speaker: String,
    pub text: String,
    /// The game-table row the line comes from (NPCTextAudio or NPCTalkDialogueTextAudio),
    /// for scripts/check-triggers.mjs. Not used to match.
    #[serde(default)]
    pub id: Option<String>,
    /// The boss of the next kill step rises on this line, though he may not speak: the
    /// line starts his fight (`boss_after_line`). Only lines marked so; any other line
    /// before a boss (the Wounded Man's "Find the Miller...", live v0.1.115) does not.
    #[serde(default)]
    pub emerges: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "RawTrigger")]
pub enum Trigger {
    /// Any of `lines`, said while the player is in `area`. With `after`, the line
    /// only counts once that step is done (before this line, not by it).
    NpcLine { area: String, lines: Vec<NpcLine>, after: Option<String> },
    /// Entering `area`. With `after`, the entry only counts once that step is done
    /// (done before this entry, not by it): for moves back to a zone entered before.
    ZoneEntered { area: String, after: Option<String> },
}

/// A trigger as written in `data/routes/`. An `npcLine` names its line either as
/// `speaker` + `text` (one line) or as `lines` (several: random or class variants,
/// several speakers), not both.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum RawTrigger {
    NpcLine {
        area: String,
        #[serde(default)]
        speaker: Option<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        lines: Vec<NpcLine>,
        #[serde(default)]
        after: Option<String>,
    },
    ZoneEntered {
        area: String,
        #[serde(default)]
        after: Option<String>,
    },
}

impl TryFrom<RawTrigger> for Trigger {
    type Error = String;

    fn try_from(raw: RawTrigger) -> Result<Self, String> {
        match raw {
            RawTrigger::ZoneEntered { area, after } => Ok(Trigger::ZoneEntered { area, after }),
            RawTrigger::NpcLine { area, speaker, text, lines, after } => {
                let lines = match (speaker, text, lines.is_empty()) {
                    (Some(speaker), Some(text), true) => vec![NpcLine { speaker, text, id: None, emerges: false }],
                    (None, None, false) => lines,
                    _ => return Err("npcLine needs either speaker and text, or lines".into()),
                };
                let lines: Vec<NpcLine> = lines
                    .into_iter()
                    .map(|l| NpcLine { speaker: shown_text(&l.speaker), text: shown_text(&l.text), id: l.id, emerges: l.emerges })
                    .collect();
                // An empty speaker or text would match nothing real, or an empty log line.
                if lines.iter().any(|l| l.speaker.is_empty() || l.text.is_empty()) {
                    return Err("npcLine: a line has an empty speaker or text".into());
                }
                Ok(Trigger::NpcLine { area, lines, after })
            }
        }
    }
}

/// A line's text as the log shows it, so table text and log text compare equal:
/// `<i>{word}` (and `<b>`, `<italic>`) becomes `word`, other tags (`<continue>`,
/// `<br/>`) and every run of whitespace (line breaks too) become one space.
/// The table texts carry this markup; no `[Tag|shown]` links occur in them (game
/// data, 2026-11-12). Whether the log keeps markup is not known: both sides are
/// normalised, so it matches either way.
pub fn shown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(close) = rest.find('>') else { break };
        rest = &rest[close + 1..];
        match rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            Some((inner, after)) => {
                out.push_str(inner);
                rest = after;
            }
            None => out.push(' '),
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Deserialize)]
pub struct Step {
    pub id: String,
    pub kind: String,
    pub parts: Vec<Part>,
    /// Not needed to progress; shown dimmer.
    #[serde(default)]
    pub optional: bool,
    /// A detour that returns (a waypoint grab, a side zone the route comes back from): its
    /// zone entry ends no visit (`Route::visits`) and is never implied.
    #[serde(default)]
    pub returns: bool,
    /// Listed only until this step is done: a row for one order of play (the Grim Tangle's
    /// waypoint grab before the Red Vale). Once it is done the row is not listed at all.
    #[serde(default)]
    pub until: Option<String>,
    /// A boss that never speaks (the game's tables have no line for it: Areagne, Ervig,
    /// the Crowbell, Candlemass): the app cannot see its fight, so its row is not `tracked`.
    #[serde(default)]
    pub silent: bool,
    /// Other zones a zone-entry trigger also counts from, besides the list's own: the Red
    /// Vale's "Portal to town" when the player walks back and takes the Grelwood's waypoint.
    #[serde(default, rename = "alsoFrom")]
    pub also_from: Vec<String>,
    #[serde(default)]
    pub trigger: Option<Trigger>,
    #[serde(default, rename = "navigationTarget")]
    pub navigation_target: Option<NavigationTarget>,
    /// Quest-tracker states that prove the step done (`quest_screen::Condition`): kills
    /// and talks the log does not show.
    #[serde(default)]
    pub screen: Vec<crate::quest_screen::Condition>,
}

/// Where the compass heads for this step: a zone exit (`exit`: the area it leads
/// to) or a tagged point of the layout graph (`tag`, e.g. "boss", "campsite").
#[derive(Debug, Clone, Deserialize)]
pub struct NavigationTarget {
    pub area: String,
    pub label: String,
    #[serde(default)]
    pub exit: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    /// A map icon the step leads to instead ("waypoint": the zone's waypoint).
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Route {
    /// Position in the campaign: checklists are kept in this order.
    #[serde(default)]
    pub order: u32,
    pub zone: Zone,
    pub steps: Vec<Step>,
}

/// Every checklist in `data/routes/`, one per zone, in campaign order: by the
/// route's `order`, so the first is where a new character starts.
pub fn load_routes() -> Vec<Route> {
    let mut routes: Vec<Route> = crate::bundle::ROUTES
        .iter()
        .map(|(name, json)| {
            let mut route: Route = serde_json::from_str(json).unwrap_or_else(|e| panic!("data/routes/{name}.json: {e}"));
            for step in &mut route.steps {
                for condition in &mut step.screen {
                    condition
                        .resolve(crate::quest_screen::quests())
                        .unwrap_or_else(|e| panic!("data/routes/{name}.json, {}: {e}", step.id));
                }
            }
            route
        })
        .collect();
    routes.sort_by_key(|route: &Route| route.order);
    routes
}

// ---------- Log parsing ----------

#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    ZoneEntered { area: String, level: u32, seed: Option<u64> },
    Dialogue { speaker: String, text: String },
}

/// Parses one Client.txt line, e.g.
/// `2026/11/11 22:41:55 547102231 3ef23348 [INFO Client 308] Wounded Man: Reach...`.
/// Returns the line's timestamp and the event, or None for anything else.
pub fn parse_line(line: &str) -> Option<(String, LogEvent)> {
    let timestamp = line.get(..19)?.to_string();
    let open = line.find(" [")?;
    let close = open + line[open..].find("] ")?;
    let tag = &line[open + 2..close];
    let message = line[close + 2..].trim_end();

    if let Some(rest) = message.strip_prefix("Generating level ") {
        let (level, rest) = rest.split_once(" area \"")?;
        let (area, rest) = rest.split_once('"')?;
        let level = level.trim().parse().ok()?;
        let seed = rest.trim().strip_prefix("with seed ").and_then(|s| s.trim().parse().ok());
        return Some((timestamp, LogEvent::ZoneEntered { area: area.to_string(), level, seed }));
    }

    // Dialogue is logged like chat, but without a channel prefix. Player chat
    // starts with #, &, @, %, $ (and system lines with [), so it is dropped here.
    // What keeps a player from ticking a step is that prefix and the exact text a
    // trigger needs, not the speaker: single-word speakers (Renly, Una, Alva) can
    // be player names too.
    if !tag.starts_with("INFO ") {
        return None;
    }
    let first = message.chars().next()?;
    if "#&@%$[".contains(first) {
        return None;
    }
    let (speaker, text) = message.split_once(": ")?;
    if speaker.is_empty() || speaker.contains(':') || is_system_line(speaker, text) {
        return None;
    }
    Some((
        timestamp,
        LogEvent::Dialogue { speaker: speaker.to_string(), text: text.trim().to_string() },
    ))
}

/// The game's own `INFO` lines of the form "X: Y" that are no one speaking. Seen in the
/// owner's Client.txt (2026-11-12, 1.5 MB, every "X: Y" line read): passive allocation
/// ("Successfully allocated passive skill id: projectiles15, name: …"), the graphics
/// adapter lines, tile and doodad hashes and a disconnect. "Successfully unallocated" is
/// assumed to be logged the same way. An NPC's name can have spaces ("The Bloated
/// Miller", "Beira of the Rotten Pack"), so it is these known starts, not a shape.
const SYSTEM_SPEAKERS: &[&str] = &["Successfully ", "Enumerated ", "Tile hash", "Doodad hash", "Abnormal disconnect"];

fn is_system_line(speaker: &str, text: &str) -> bool {
    // A number alone is a value being logged ("Tile hash: 1435737370"), not a line said.
    let number = !text.trim().is_empty() && text.trim().chars().all(|c| c.is_ascii_digit());
    number || SYSTEM_SPEAKERS.iter().any(|start| speaker.starts_with(start))
}

// ---------- Progress ----------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Completion {
    pub at: String,
    /// "log", "screen" (the quest tracker), "implied" (a later step was logged or read),
    /// "map" (a boss's grey icon), "manual", or "likely" (`LIKELY`: probably done).
    pub source: String,
    pub evidence: String,
    /// Set on a "likely" tick made because this quest left the tracker's list
    /// (`apply_screen`, `gone`): the quest read in the list again takes the tick back.
    #[serde(default, rename = "questGone", skip_serializing_if = "Option::is_none")]
    pub quest_gone: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(default)]
    pub current_area: Option<String>,
    /// The level of `current_area`, from its zone-generation line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_level: Option<u32>,
    /// The character's level, from its last level-up line (`level_up_in_line`). Progress is
    /// kept per character, so this is that character's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// Zone of the checklist on show: the last zone entered that has one.
    #[serde(default)]
    pub shown_zone: Option<String>,
    #[serde(default)]
    pub completed: BTreeMap<String, Completion>,
    /// Steps the player unticked by hand; the log won't tick them again.
    #[serde(default)]
    pub dismissed: BTreeSet<String>,
    #[serde(default)]
    pub log_path: Option<String>,
    #[serde(default)]
    pub log_offset: Option<u64>,
    /// Which file `log_offset` was read to in (C5 of 2026-12-06), its number (`FileId`: Unix
    /// inode, Windows creation time): another file at `log_path` at the next start is read as a
    /// first run reads the log (`Tail::start`). Absent from files saved before: the offset is
    /// used as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_file: Option<u64>,
    /// `fnv1a` of the bytes just before `log_offset` (C4b of 2026-12-06): at the next start the
    /// file at `log_path` must have them there too. Absent from files saved before: `log_file`
    /// alone decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_check: Option<u64>,
    /// Rows into town opened again by a trip to town and back (`reopen_town_trip`), with their
    /// ticks: put back when the player leaves the zone another way than by that row.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reopened: BTreeMap<String, Completion>,
}

/// Applies one event to progress. Returns true if anything visible changed.
///
/// A zone entry ticks only rows of the list of the zone the player came from (R-F1 of
/// 2026-11-13): "Portal to town" in Freythorn's list waits for an entry into town from
/// Freythorn, not from Ogham Village. Where the player came from is not known (the first
/// entry seen, or an area without a checklist): any list, as before.
pub fn apply(routes: &[Route], progress: &mut Progress, timestamp: &str, event: &LogEvent) -> bool {
    let mut changed = false;
    let origin = match event {
        LogEvent::ZoneEntered { .. } => progress.current_area.clone().filter(|area| routes.iter().any(|r| &r.zone.id == area)),
        LogEvent::Dialogue { .. } => None,
    };
    if let LogEvent::ZoneEntered { area, level, .. } = event {
        if progress.current_area.as_deref() != Some(area) || progress.area_level != Some(*level) {
            progress.current_area = Some(area.clone());
            progress.area_level = Some(*level);
            changed = true;
        }
        if routes.iter().any(|r| &r.zone.id == area) && progress.shown_zone.as_deref() != Some(area) {
            progress.shown_zone = Some(area.clone());
            changed = true;
        }
    }
    if let (Some(from), LogEvent::ZoneEntered { area, .. }) = (&origin, event) {
        if from != area {
            leave_reopened(routes, progress, from, area);
        }
        if is_town(from) {
            changed |= reopen_town_trip(routes, progress, from, area);
        }
    }
    // What was done before this event: an `after` step ticked by this very event doesn't count.
    let done_before: BTreeSet<String> = progress.completed.keys().cloned().collect();
    // A line in the form the triggers keep (`shown_text`), worked out once per event.
    let heard = match event {
        LogEvent::Dialogue { speaker, text } => Some((shown_text(speaker), shown_text(text))),
        LogEvent::ZoneEntered { .. } => None,
    };
    // One event ticks at most one row of a list (R-F4 of 2026-11-13): when several match,
    // the last whose `after` holds. Skip the Trial's early waypoint grab, and the late entry
    // ticks "Waypoint to the Trial" alone.
    let mut ticks: BTreeMap<&str, (&Step, String, &str)> = BTreeMap::new();
    for (route, step) in routes.iter().flat_map(|r| r.steps.iter().map(move |s| (r, s))) {
        let Some(trigger) = &step.trigger else { continue };
        // A kill only "likely" is still open to its kill line.
        if !unconfirmed(progress, &step.id) || progress.dismissed.contains(&step.id) {
            continue;
        }
        let (evidence, source) = match (trigger, event) {
            (Trigger::ZoneEntered { area, after }, LogEvent::ZoneEntered { area: got, level, .. })
                if area == got && after.as_ref().is_none_or(|step| done_before.contains(step)) =>
            {
                match &origin {
                    Some(from) if *from == route.zone.id || step.also_from.contains(from) => {
                        (format!("Entered {got} (level {level})"), "log")
                    }
                    // A town's "Waypoint to X" says where to go next: X entered another way
                    // (on foot through the Grelwood) does that. Other lists' rows say how to
                    // leave their zone: from there only.
                    Some(from) if is_town(&route.zone.id) => (format!("Entered {got} from {from}"), "log"),
                    Some(_) => continue,
                    // Where from is not known: any list, but only as inferred (`Route::shown`
                    // does not take it for the player seen leaving).
                    None => (format!("Entered {got} (level {level}); where from is not known"), "implied"),
                }
            }
            (Trigger::NpcLine { area, lines, after }, LogEvent::Dialogue { speaker: who, text: said })
                if progress.current_area.as_deref() == Some(area.as_str())
                    && after.as_ref().is_none_or(|step| done_before.contains(step))
                    && heard.as_ref().is_some_and(|(s, t)| lines.iter().any(|l| &l.speaker == s && &l.text == t)) =>
            {
                (format!("{who}: {said}"), "log")
            }
            _ => continue,
        };
        ticks.insert(route.zone.id.as_str(), (step, evidence, source));
    }
    // Coming into Z from X proves Z's way to X was taken (R-F6): a start in the middle of an
    // act, or X reached another way (a waypoint from town). Z's open row into X, the last whose
    // `after` holds, is taken as done.
    // Not for a town on either side (council round 2): a town is reached from anywhere, so
    // arriving from X proves nothing about its row to X (Kingsmarch from Journey's End took
    // the later "Waypoint to Journey's End" as done), nor does arriving from town.
    if let (Some(from), LogEvent::ZoneEntered { area: got, .. }) = (&origin, event) {
        if let Some(route) = routes.iter().find(|r| &r.zone.id == got).filter(|_| !is_town(got) && !is_town(from)) {
            let back = route.steps.iter().rev().find(|step| {
                matches!(&step.trigger, Some(Trigger::ZoneEntered { area, after }) if area == from
                    && after.as_ref().is_none_or(|id| done_before.contains(id)))
                    && !progress.completed.contains_key(&step.id)
                    && !progress.dismissed.contains(&step.id)
            });
            if let Some(step) = back {
                ticks.entry(route.zone.id.as_str()).or_insert((step, format!("Came back from {from}"), "implied"));
            }
        }
    }
    for (step, evidence, source) in ticks.into_values() {
        progress.completed.insert(
            step.id.clone(),
            Completion { at: timestamp.to_string(), source: source.into(), evidence, quest_gone: None },
        );
        changed = true;
    }
    imply_earlier(routes, progress, timestamp, &done_before);
    changed
}

/// Judges the log events read while no character was bound against the progress of the one
/// now bound, each in the area it happened in. Returns true if anything visible changed.
pub fn replay_unbound(inner: &mut Inner) -> bool {
    if inner.characters.active.is_none() {
        return false;
    }
    let events = std::mem::take(&mut inner.characters.unbound);
    let Inner { routes, progress, characters, .. } = inner;
    let (area, shown) = (progress.current_area.clone(), progress.shown_zone.clone());
    let mut changed = false;
    for (timestamp, event, was_in) in &events {
        progress.current_area = was_in.clone();
        changed |= apply(routes, progress, timestamp, event);
    }
    if !events.is_empty() {
        progress.current_area = area;
        progress.shown_zone = shown;
        characters.remember(progress);
    }
    changed
}

/// The log shows zone entries and a few spoken lines; a talk in a dialogue panel, a
/// pick-up or a waypoint leaves no line (measured 2026-11-12: talks with Renly and Una
/// in the Clearfell Encampment wrote nothing). The lists are in walking order, so when
/// the log ticks a step, the steps before it in its list that the log cannot see are
/// taken as done too (source "implied"): only what the later step proves, talks and the like.
/// Not optional steps, boss kills, detours that return, steps no longer listed, and not what
/// a player may skip and still need (R-F5 of 2026-11-13): steps the compass leads to ("Take
/// the waypoint"), steps with a reward out in a zone (the campsite stash, the small ritual;
/// a town's hand-in of the visit being left is implied: Renly's gem when Clearfell is
/// entered) and zone entries (the log would have shown them: "Enter Freythorn" when the
/// Farmlands came first).
/// Those stay open until they are logged or ticked by hand; the panel keeps rows the app
/// cannot tick (`tracked`) from holding the arrow.
fn imply_earlier(routes: &[Route], progress: &mut Progress, timestamp: &str, done_before: &BTreeSet<String>) {
    for route in routes {
        let newly = |step: &Step| {
            !done_before.contains(&step.id)
                && progress.completed.get(&step.id).is_some_and(|c| c.source == "log" || c.source == "screen")
        };
        // A trip to town and back proves nothing about the visit's work (council round 2): a
        // portal from the Grelwood before the seals does not strike them. Such rows wait for
        // another step (`after`); the walk on into a town (the Riverbank's exit) does not.
        let to_town = |step: &Step| matches!(&step.trigger, Some(Trigger::ZoneEntered { area, after: Some(_) }) if is_town(area));
        let Some(last) = route.steps.iter().rposition(|step| newly(step) && !to_town(step)) else { continue };
        let visits = route.visits();
        for (at, step) in route.steps[..last].iter().enumerate() {
            // A town's hand-in (Renly's gem, the lute's points) is taken with the visit it
            // belongs to: the player stood by the NPC. A reward out in a zone is not.
            let hand_in = is_town(&route.zone.id) && visits[at] == visits[last];
            let unseen = step.kind == "objective"
                && !step.optional
                && !step.returns
                && listed(step, progress)
                && !is_boss(step)
                && step.navigation_target.is_none()
                && (hand_in || !has_reward(step))
                && !matches!(step.trigger, Some(Trigger::ZoneEntered { .. }));
            if !unseen || progress.completed.contains_key(&step.id) || progress.dismissed.contains(&step.id) {
                continue;
            }
            progress.completed.insert(
                step.id.clone(),
                Completion { at: timestamp.to_string(), source: "implied".into(), evidence: format!("Before {}", route.steps[last].id), quest_gone: None },
            );
        }
    }
}

/// Ticks the steps a confirmed quest-tracker state proves done (`quest_screen`), and the
/// unseen steps before them as the log does. True when a row changed. A step unticked
/// by hand stays unticked; a "likely" row becomes proven ("screen"), a confirmed one stays.
///
/// `gone`: the state was not read; the quest was missing from the list (`Confirmed::gone`).
/// Loot labels or a tooltip over the column and a misread look the same as a finished quest,
/// so the rows it would prove are only "probably done" (`LIKELY`, council F1 of 2026-12-05):
/// the panel asks "done?", a click confirms, nothing before them is implied. Such a tick
/// names its quest (`Completion::quest_gone`); when that quest is read in the list again at
/// a state that does not prove the row, the tick is taken back: the row is open as before
/// (the app's own tick: no `dismissed`). A state read later that proves it makes it "screen".
// The quest tracker is read on Windows and Linux (`quest_screen.rs`).
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub fn apply_screen(routes: &[Route], progress: &mut Progress, quest: &str, orders: &BTreeSet<u32>, evidence: &str, gone: bool) -> bool {
    let done_before: BTreeSet<String> = progress.completed.keys().cloned().collect();
    let at = now_label();
    let (mut ticked, mut changed) = (false, false);
    for step in routes.iter().flat_map(|r| &r.steps) {
        if !step.screen.iter().any(|c| c.proves(quest, orders)) {
            // The quest is in the list after all: what its leaving ticked is open again.
            let by_leaving = progress.completed.get(&step.id).is_some_and(|done| done.source == LIKELY && done.quest_gone.as_deref() == Some(quest));
            if by_leaving && !gone {
                progress.completed.remove(&step.id);
                changed = true;
            }
            continue;
        }
        // A "probably done" row is still open to proof (R-F7); a confirmed one stays.
        if !unconfirmed(progress, &step.id) || progress.dismissed.contains(&step.id) {
            continue;
        }
        if gone {
            // Already "probably done" (a quiet boss, or this quest gone before): as it is.
            if !progress.completed.contains_key(&step.id) {
                let done = Completion { at: at.clone(), source: LIKELY.into(), evidence: evidence.to_string(), quest_gone: Some(quest.to_string()) };
                progress.completed.insert(step.id.clone(), done);
                changed = true;
            }
            continue;
        }
        progress.completed.insert(
            step.id.clone(),
            Completion { at: at.clone(), source: "screen".into(), evidence: evidence.to_string(), quest_gone: None },
        );
        ticked = true;
    }
    if ticked {
        imply_earlier(routes, progress, &at, &done_before);
    }
    ticked || changed
}

/// Ticks or unticks a step by hand; a click on a "likely" kill confirms it (it stays done).
pub fn toggle(routes: &[Route], progress: &mut Progress, id: &str) -> Result<(), String> {
    let step = routes.iter().flat_map(|r| &r.steps).find(|s| s.id == id).ok_or("Unknown step")?;
    if step.kind != "objective" {
        return Err("Only objectives can be ticked".into());
    }
    if progress.completed.get(id).is_some_and(|done| done.source == LIKELY) {
        // A click on a "probably done" kill confirms it.
        progress.completed.insert(id.to_string(), Completion { at: now_label(), source: "manual".into(), evidence: "Confirmed by hand".into(), quest_gone: None });
    } else if let Some(done) = progress.completed.remove(id) {
        // Unticking what the app ticked tells it not to tick that step again. Taking
        // back one's own click does not: the step is simply open again.
        if done.source != "manual" {
            progress.dismissed.insert(id.to_string());
        }
    } else {
        progress.dismissed.remove(id);
        progress.completed.insert(
            id.to_string(),
            Completion { at: now_label(), source: "manual".into(), evidence: "Ticked by hand".into(), quest_gone: None },
        );
    }
    Ok(())
}

fn now_label() -> String {
    let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("unix:{secs}")
}

// ---------- View model ----------

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    id: String,
    kind: String,
    parts: Vec<Part>,
    optional: bool,
    /// The compass target this step stands for (its navigation target's label), if any.
    target: Option<String>,
    /// "done", "open" (watched in the log) or "manual" (no log trigger known).
    state: String,
    /// "log", "screen", "implied", "map", "manual", or "likely" (a boss quiet for 30 s).
    source: Option<String>,
    /// The app can tick this row by itself on this platform (`tracked`).
    tracked: bool,
    /// Which visit to the zone the step is listed with (see `Route::visits`).
    visit: usize,
    /// The row belongs to an earlier visit and is listed with the one on show because it is
    /// still to do (rules 5 and 6 of `Route::shown`). False for the visit's own rows.
    carried: bool,
    /// The app ticked this row (not a click) since the player last entered the zone; a tick made
    /// by the entry itself does not count (`Inner::ticked_here`).
    ticked_here: bool,
}

/// What `passed` needs to know of a listed row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowFacts {
    /// An objective not done.
    open: bool,
    /// The app can tick it by itself (`tracked`).
    tracked: bool,
    /// Listed from an earlier visit (`StepView::carried`).
    carried: bool,
    /// Done, by the app, in this stay in the zone (`Inner::ticked_here`).
    ticked_here: bool,
}

impl RowFacts {
    fn new(kind: &str, state: &str, tracked: bool, carried: bool, ticked_here: bool) -> Self {
        let objective = kind == "objective";
        Self { open: objective && state != "done", tracked, carried, ticked_here: objective && state == "done" && ticked_here }
    }

    fn of(step: &StepView) -> Self {
        Self::new(&step.kind, &step.state, step.tracked, step.carried, step.ticked_here)
    }
}

/// The rows the player walked past, among the rows listed now, in list order: an open row the
/// app cannot tick, not carried, listed before a row the app ticked in this stay in the zone.
/// The page's rule for the now block (`passedSteps` in `src/checklist.ts`), decided here for
/// where the player stands (`Inner::stands_at`); `passed-cases.json` holds the two to the same
/// answers (a test on each side).
fn passed<'a>(listed: impl Iterator<Item = (&'a str, RowFacts)>) -> Vec<&'a str> {
    let listed: Vec<(&str, RowFacts)> = listed.collect();
    let Some(last) = listed.iter().rposition(|(_, row)| row.ticked_here) else { return Vec::new() };
    listed[..last].iter().filter(|(_, row)| row.open && !row.tracked && !row.carried).map(|(id, _)| *id).collect()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogStatus {
    pub connected: bool,
    pub path: Option<String>,
    pub message: String,
}

/// Back from `town` in `zone`: a trip to town and back is not the way on (owner, 2026-12-06: to
/// town 20 s into the Red Vale and back, "Portal to town" stayed ticked, and the finished zone
/// said "quests completed" instead of where to go). The zone's row into that town, ticked by the
/// entry, opens again while its visit has work the app can tick still open (a log or tracker
/// row, a boss that speaks); the next entry into town from the zone ticks it again. Its tick is
/// kept in `Progress::reopened`: left another way (on foot to the next zone), the row is
/// ticked as before, so the town's rows after it still follow (`leave_reopened`). Not where
/// the town plans the way back (a town row into the zone about to tick: Kingsmarch's "Waypoint
/// to Journey's End"), nor for a row ticked by hand. True when a row opened.
fn reopen_town_trip(routes: &[Route], progress: &mut Progress, town: &str, zone: &str) -> bool {
    let done = |id: &str| progress.completed.contains_key(id) || progress.dismissed.contains(id);
    let planned = routes.iter().filter(|r| r.zone.id == town).flat_map(|r| &r.steps).any(|step| {
        matches!(&step.trigger, Some(Trigger::ZoneEntered { area, after }) if area == zone && after.as_ref().is_none_or(|id| progress.completed.contains_key(id)))
            && !done(&step.id)
    });
    let mut open = Vec::new();
    for route in routes.iter().filter(|r| r.zone.id == zone && !planned) {
        // The latest row into that town that is done: the trip just made (Journey's End's
        // first "Waypoint to town" is not opened by a trip from its second visit).
        let to_town = |step: &Step| matches!(&step.trigger, Some(Trigger::ZoneEntered { area, after: Some(_) }) if area == town);
        let Some(at) = route.steps.iter().rposition(|step| to_town(step) && progress.completed.contains_key(&step.id)) else { continue };
        let step = &route.steps[at];
        let by_entry = progress.completed.get(&step.id).is_some_and(|c| c.source == "log" || c.source == "implied");
        let visits = route.visits();
        let work = |(i, earlier): (usize, &Step)| {
            visits[i] == visits[at]
                && earlier.kind == "objective"
                && !earlier.optional
                && (earlier.trigger.is_some() || !earlier.screen.is_empty() || (is_boss(earlier) && !earlier.silent))
                && listed(earlier, progress)
                && !done(&earlier.id)
        };
        if by_entry && route.steps[..at].iter().enumerate().any(work) {
            open.push(step.id.clone());
        }
    }
    for id in &open {
        if let Some(tick) = progress.completed.remove(id) {
            progress.reopened.insert(id.clone(), tick);
        }
    }
    !open.is_empty()
}

/// Leaving `zone` for `to`: its rows opened again by a trip to town (`reopen_town_trip`) get
/// their tick back unless they were ticked or unticked meanwhile. Left by the row itself (into
/// its town), its trigger ticks it afresh in this event instead.
fn leave_reopened(routes: &[Route], progress: &mut Progress, zone: &str, to: &str) {
    let rows: Vec<(String, bool)> = routes
        .iter()
        .filter(|r| r.zone.id == zone)
        .flat_map(|r| &r.steps)
        .filter(|step| progress.reopened.contains_key(&step.id))
        .map(|step| (step.id.clone(), matches!(&step.trigger, Some(Trigger::ZoneEntered { area, .. }) if area == to)))
        .collect();
    for (id, by_itself) in rows {
        let Some(tick) = progress.reopened.remove(&id) else { continue };
        if !by_itself && !progress.dismissed.contains(&id) {
            progress.completed.entry(id).or_insert(tick);
        }
    }
}

/// Whether a step is listed at all: a step with `until` is not, once that step is done.
pub fn listed(step: &Step, progress: &Progress) -> bool {
    step.until.as_ref().is_none_or(|id| !progress.completed.contains_key(id))
}

/// Whether a zone is an act's town (`G1_town`…): the hub its list's waypoint rows leave from.
fn is_town(zone: &str) -> bool {
    zone.ends_with("_town")
}

/// Whether a step shows a reward: the reward is the reason for the row (a pickup, a boss
/// with a permanent bonus, a hand-in).
fn has_reward(step: &Step) -> bool {
    step.parts.iter().any(|p| p.style.as_deref() == Some("reward"))
}

/// Whether a step is a boss kill (it has a boss part).
fn is_boss(step: &Step) -> bool {
    step.parts.iter().any(|p| p.style.as_deref() == Some("boss"))
}

/// Whether the app can tick a step by itself in this run: a log trigger, a boss kill (its
/// fight starts when the boss speaks and ends with the kill line or as "likely" after
/// `FIGHT_QUIET`; not a boss marked `silent`: it never speaks, so no fight is seen), and
/// while the quest tracker is read (`quest_reading`: `Inner::quest_reading`) a quest-tracker
/// rule. Otherwise a click or an implied tick only.
pub fn tracked(step: &Step, quest_reading: bool) -> bool {
    step.kind == "objective"
        && (step.trigger.is_some() || (is_boss(step) && !step.silent) || (quest_reading && !step.screen.is_empty()))
}

/// Whether a step's trigger is a zone entry into another area: it leaves the zone.
fn leaves(step: &Step, zone: &str) -> bool {
    matches!(&step.trigger, Some(Trigger::ZoneEntered { area, .. }) if area != zone)
}

/// The visit on show (`Route::shown`).
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// The visit whose steps are listed. One past the last visit when no planned visit is
    /// due (a town trip the route does not plan): nothing is listed then.
    pub visit: usize,
    /// Open required steps of earlier visits the player left unfinished, listed with the
    /// visit on show (rule 5 of `Route::shown`): Finn's charm when the town trip after
    /// Freythorn was skipped, Crowbell when the Farmlands came before Freythorn.
    pub carried: Vec<usize>,
}

impl Route {
    /// Each step's visit to the zone, from 0. A zone's list covers every time the route
    /// passes through it (the town's: six times). A visit ends with the step that leaves
    /// the zone (a zone-entry trigger for another area); the steps after it belong to the
    /// next time the player is there. An optional step that leaves (a side trip such as
    /// the Mud Burrow) and a detour that returns (`returns`: a waypoint grab, the Cemetery's
    /// Mausoleum and Tomb) end nothing: what follows is still this visit.
    pub fn visits(&self) -> Vec<usize> {
        let mut visit = 0;
        self.steps
            .iter()
            .map(|step| {
                let this = visit;
                if leaves(step, &self.zone.id) && !step.optional && !step.returns {
                    visit += 1;
                }
                this
            })
            .collect()
    }

    /// The visit on show, from what is done, never from the order it was done in (R1 of
    /// 2026-11-13; `docs/architecture.md`, "Visits"):
    /// 1. A visit is finished when its leaving step is done or no longer listed. The
    ///    high-water mark is the visit after the last finished one: skipped detours and
    ///    earlier open visits do not hold the list back.
    /// 2. A later visit is due when the player has arrived for it: its leaving step's
    ///    `after` is done (the town's visits wait for the zone the route comes from), or,
    ///    with no `after`, it is the visit at the mark. The last due visit from the mark
    ///    on is shown.
    /// 3. Nothing due (a trip the route does not plan): the visit before the mark while it
    ///    has open required steps (back in the Grelwood for Areagne), else nothing. When the
    ///    player was not seen leaving that visit (its leaving step only inferred, R-F6), the
    ///    visit at the mark: first seen in the Red Vale, back in the Grelwood, the seals.
    /// 4. Every visit finished: the last one.
    /// 5. The open required steps of an earlier visit the player never finished (its leaving
    ///    step not done) come with the visit on show, its leaving step too unless that waits
    ///    for something not yet done (`after`) (R-F2): the Farmlands entered before
    ///    Freythorn, back in the Hunting Grounds Crowbell, the ritual and "Enter Freythorn"
    ///    are still listed; Finn's charm comes with the town visit after Ogham Village.
    /// 6. A boss with a reward left alive in a visit that was finished (the player went on
    ///    without it) comes with the visit on show too, until it is killed or ticked by
    ///    hand: back in the Hunting Grounds from town, Crowbell's points; with the seals,
    ///    Areagne's gem. The app knows whether a boss is dead; it does not know that of a
    ///    pickup, so other open steps of a finished visit do not come along (a pickup done
    ///    but never clicked would show again on every return).
    pub fn shown(&self, progress: &Progress) -> Shown {
        let visits = self.visits();
        let last = visits.last().copied().unwrap_or(0);
        let done = |i: usize| progress.completed.contains_key(&self.steps[i].id);
        let is_leaving = |i: usize| leaves(&self.steps[i], &self.zone.id) && !self.steps[i].optional && !self.steps[i].returns;
        // A visit's leaving step is its last step, when that step leaves.
        let leaving = |v: usize| visits.iter().rposition(|&x| x == v).filter(|&i| is_leaving(i));
        let finished = |v: usize| leaving(v).is_some_and(|i| done(i) || !listed(&self.steps[i], progress));
        let mark = (0..=last).rev().find(|&v| finished(v)).map_or(0, |v| v + 1);
        let waits = |i: usize| {
            matches!(&self.steps[i].trigger, Some(Trigger::ZoneEntered { after: Some(id), .. }) if !progress.completed.contains_key(id))
        };
        let left_open = |i: usize| {
            let step = &self.steps[i];
            step.kind == "objective" && !step.optional && !done(i) && listed(step, progress) && !waits(i)
        };
        // Rules 5 and 6: the steps of visits before `upto` to list with the visit on show:
        // everything open of a visit never finished, and the reward bosses left alive in one that was.
        // Nothing comes along on a list nothing was done in yet (a character first seen in
        // the middle of an act, or after a reset): its earlier visits were never seen.
        let touched = (0..self.steps.len()).any(done);
        let carry = |upto: usize| -> Vec<usize> {
            (0..self.steps.len())
                .filter(|&i| touched && visits[i] < upto && left_open(i))
                .filter(|&i| !finished(visits[i]) || (has_reward(&self.steps[i]) && is_boss(&self.steps[i])))
                .collect()
        };
        if mark > last {
            return Shown { visit: last, carried: carry(last) };
        }
        let after = |v: usize| match leaving(v).and_then(|i| self.steps[i].trigger.as_ref()) {
            Some(Trigger::ZoneEntered { after, .. }) => after.clone(),
            _ => None,
        };
        let due = |v: usize| match after(v) {
            Some(id) => progress.completed.contains_key(&id),
            None => v == mark,
        };
        let open = |i: usize| {
            let step = &self.steps[i];
            step.kind == "objective" && !done(i) && listed(step, progress) && !leaves(step, &self.zone.id)
        };
        if let Some(visit) = (mark..=last).rev().find(|&v| v == 0 || due(v)) {
            return Shown { visit, carried: carry(visit) };
        }
        let back = mark - 1;
        // The player was not seen leaving the visit before (its leaving step only inferred:
        // a start in the middle of an act, or back from where it leads): the next visit.
        let seen = leaving(back).and_then(|i| progress.completed.get(&self.steps[i].id)).is_none_or(|c| c.source != "implied");
        if !seen {
            return Shown { visit: mark, carried: carry(mark) };
        }
        let unfinished = (0..self.steps.len()).any(|i| visits[i] == back && open(i) && !self.steps[i].optional);
        Shown { visit: if unfinished { back } else { last + 1 }, carried: carry(mark) }
    }

    /// The visit on show (`shown`), without the carried steps.
    pub fn current_visit(&self, progress: &Progress) -> usize {
        self.shown(progress).visit
    }

    /// The steps listed now, each with the visit the page files it under and whether it is
    /// carried: every listed step with its own visit, the carried ones (rules 5 and 6 of
    /// `shown`, from another visit) with the visit on show.
    pub fn listed_steps<'a>(&'a self, progress: &Progress) -> Vec<(&'a Step, usize, bool)> {
        let shown = self.shown(progress);
        self.steps
            .iter()
            .zip(self.visits())
            .enumerate()
            .filter(|(_, (step, _))| listed(step, progress))
            .map(|(i, (step, visit))| {
                // `carry` may name rows of the visit on show itself (back in a visit left
                // unfinished): those are its own.
                let carried = shown.carried.contains(&i) && visit != shown.visit;
                (step, if carried { shown.visit } else { visit }, carried)
            })
            .collect()
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerView {
    /// The zone's level is the log's zone line's when known, else the route file's.
    zone: Option<Zone>,
    /// The level of the area the player is in, from the log's zone-entry line, whether or not
    /// the area has a route (`zone` is None without one). None outside a zone.
    area_level: Option<u32>,
    /// The area the player was in just before this one (`Session`). None when unknown.
    came_from: Option<String>,
    /// The row the player was last seen at in this stay: the last one ticked, since the zone was
    /// entered, by an observation at that moment or by hand (`Inner::last_seen`). None when none.
    last_seen: Option<String>,
    /// `last_seen` is a row ticked by hand: where the player says they are, not where the game
    /// saw them (the way draws its triangle hollow).
    last_seen_by_hand: bool,
    /// A row of this zone changed in this stay, since the player was last seen there (or since
    /// the entry), by something that does not show where they are: an untick, a "likely" kill,
    /// the map's grey icon, a catch-up reading of the quest tracker, an implied tick without an
    /// observation (`Inner::changed_unseen`). Where the player stands is then not known: neither
    /// the last place seen nor the entrance or door.
    changed_unseen: bool,
    /// The character's level, from its last level-up line; None until one was seen.
    level: Option<u32>,
    current_area: Option<String>,
    in_zone: bool,
    character: Option<String>,
    recognized_character: Option<String>,
    characters: Vec<String>,
    legacy_available: bool,
    identity_note: String,
    steps: Vec<StepView>,
    /// The visit under way: the page lists its steps only (`StepView::visit`).
    visit: usize,
    log: LogStatus,
    /// The last save of `progress.json` failed (`Inner::save`): the panel says "Progress not
    /// saved" until one works.
    not_saved: bool,
    /// The quest tracker's reader is failing (`quest_screen::Health`): the panel says "Quest
    /// tracker not read", with this reason where it names the fix (else empty). None while the
    /// reader is fine.
    quest_not_read: Option<String>,
}

pub struct Inner {
    pub routes: Vec<Route>,
    pub progress: Progress,
    pub characters: crate::characters::Characters,
    pub identity: crate::identity::Recognition,
    pub log: LogStatus,
    pub save_path: Option<PathBuf>,
    /// The page's "Optional content" is off: the compass passes over optional steps, and an
    /// optional boss starts no fight (`hear_boss`).
    pub skip_optional: bool,
    /// Whether the quest tracker is read in this run (`quest_screen::reading`, asked once at
    /// the start): the system reads it and `BATONGA_SCREEN_RECOGNITION=0` is not set. Without
    /// it a row only the quest tracker can tick is a click-only row: not `tracked`, state
    /// "manual" (W1b, 2026-12-06: with the switch set such a row kept the marker of a row the
    /// app ticks, and the player waited for a tick that could not come).
    pub quest_reading: bool,
    /// A boss fight under way (see `Fight`).
    pub fight: Option<Fight>,
    /// The player is in a zone: false from a game start (login, character selection)
    /// until the first zone is entered. The compass shows only in a zone.
    pub in_zone: bool,
    /// When `progress.json` was last written (`save`).
    pub saved_at: std::cell::Cell<Option<std::time::Instant>>,
    /// What this session's zone entries tell (`Session`).
    pub session: Session,
    /// What the panel shows in its problems block, beside the log's state (`Problems`).
    pub problems: Problems,
}

/// Trouble the player must know of, shown as short lines under the panel's header
/// (`TrackerView`); each is true only while it lasts.
#[derive(Debug, Default)]
pub struct Problems {
    /// The last save of `progress.json` failed; cleared by the next one that works.
    pub not_saved: std::cell::Cell<bool>,
    /// The quest tracker's reader is failing (`quest_screen::Health`): the reason where it
    /// names the fix, else empty. None while it is fine.
    pub quest_not_read: Option<String>,
}

/// What this session's zone entries tell: where the player came from and what the app ticked
/// since the last entry. Kept with the session, not in `progress.json`: like `in_zone`, it starts
/// unknown when the app starts and again at each login or game start.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Session {
    /// The area entered last, and the one entered before it (`TrackerView::came_from`). An entry
    /// into the same area again (a new instance) keeps where it was entered from, but not after
    /// a death (`died`): the player is back at a checkpoint, not where they came in. Not a
    /// character's: a character switch does not move it.
    last: Option<String>,
    came_from: Option<String>,
    /// The player died since the last zone entry (`is_death`, read live).
    died: bool,
    /// A login or a game start was read and no zone entered since: the next entry is where the
    /// game puts the character (`Inner::meets_new_character`). False when the app starts.
    login: bool,
    /// The ticks as they stood just after the last zone entry (with the entry's own ticks), and
    /// the character they are of (`Inner::ticked_here`).
    entered: Option<(Option<String>, BTreeMap<String, Completion>)>,
    /// The row last ticked in this stay by an observation at that moment or by hand, and which
    /// of the two; whether a row of this zone changed by anything else after it; the ticks as
    /// they stood after the last look (`Inner::look`).
    seen: Option<String>,
    by_hand: bool,
    unseen: bool,
    observed: BTreeMap<String, Completion>,
}

/// A tick that observes the player at that moment: a log line (a kill, a talk, an entry) or a
/// watched change on the quest tracker (`Inner::apply_screen`). Not an implied tick (a later row
/// was seen: it says nothing about where the player is), a boss gone quiet ("likely", 30 s after
/// the fight) or the map's grey icon (read whenever the map is opened). A tick by hand is the
/// player's word for it (`by_hand`).
fn observes(done: &Completion) -> bool {
    done.source == "log" || done.source == "screen"
}

/// A tick by hand: a click on an open row, or one that confirms a "likely" kill (`toggle`).
fn by_hand(done: &Completion) -> bool {
    done.source == "manual"
}

impl Inner {
    /// One line of the game's log, in the order `process` reads them: who is playing, a login,
    /// the line's ticks, the session. `live`: not the backlog read on start; `running`: the
    /// game's process is there. Returns whether anything to show or save changed, and the
    /// line's event.
    pub fn read_line(&mut self, line: &str, live: bool, running: bool) -> (bool, Option<LogEvent>) {
        if live && is_death(line) {
            self.fight = None;
            self.session.died = true;
        }
        // Who is playing, from the log (the main source on every platform), and its level.
        let mut changed = note_character(self, line);
        if session_boundary(line) {
            self.identity.invalidate();
            let Inner { progress, characters, .. } = self;
            changed |= characters.new_session(progress, Some(line.to_string()));
            characters.keep_chosen(progress);
            self.in_zone = false;
            self.fight = None;
        }
        let parsed = parse_line(line);
        if let Some((timestamp, event)) = &parsed {
            if let LogEvent::ZoneEntered { area, .. } = event {
                changed |= self.meets_new_character(area);
            }
            let Inner { routes, progress, fight, in_zone, characters, skip_optional, .. } = self;
            // Not the backlog read on start: it may be another character's.
            if live && characters.active.is_none() {
                if characters.unbound.len() == crate::characters::UNBOUND_EVENTS {
                    characters.unbound.remove(0);
                }
                characters.unbound.push((timestamp.clone(), event.clone(), progress.current_area.clone()));
            }
            changed |= apply(routes, progress, timestamp, event);
            match event {
                // A new zone: whatever fight there was is behind the player.
                LogEvent::ZoneEntered { .. } => {
                    *fight = None;
                    *in_zone = running && live;
                }
                LogEvent::Dialogue { speaker, text } if live && *in_zone => {
                    changed |= hear_boss(routes, progress, fight, *skip_optional, speaker, text);
                }
                LogEvent::Dialogue { .. } => {}
            }
        }
        // After the line's ticks: an entry's own ticks are not made in the zone entered.
        self.follow_session(line);
        (changed, parsed.map(|(_, event)| event))
    }

    /// T4 (council F5): where the last character is kept (`identity::keeps_last`), a login or
    /// game start that leads straight into the Riverbank is taken to be a new character: the
    /// game puts a character back where it left, and only one that has not reached the
    /// encampment starts there. The kept binding is dropped (`Characters::expect_new`) before
    /// the entry's ticks, so the new character's Riverbank does not show the old one's rows and
    /// its ticks do not go into the old profile. Whatever the kept profile holds (T4b,
    /// 2026-12-05): at first only a kept profile past the Riverbank was dropped, and a new
    /// character made after one left in the Riverbank ticked into that one's profile. Not any
    /// entry into the Riverbank: a character can walk back to it from the encampment (the
    /// game's connections, `data/layouts/ggg/`). The price: the same character logging in
    /// again in its Riverbank (one that has not left it yet, or one that walked back and left
    /// the game there) is "not known yet" until the screen names it or its next level-up or
    /// death does; it loses no tick, the ones held merge into its own profile then
    /// (`Characters::select`). A binding by the log, the screen or by hand in this login is
    /// never dropped. True when it was dropped.
    fn meets_new_character(&mut self, area: &str) -> bool {
        let kept = self.characters.active_source.as_deref() == Some("kept");
        if area != FIRST_ZONE || !self.session.login || !kept {
            return false;
        }
        self.characters.expect_new(&mut self.progress);
        true
    }

    /// The live context as the end of the game's own log gives it (`current_zone`): the login,
    /// who the log named in it, the zone entered last and whether the player is in it
    /// (`in_zone`: the last game start led into a zone; `running`: the game's process is
    /// there). Only for the game's own log (`Tail::own`): the last zone of a file put in its
    /// place is history.
    fn restore_live(&mut self, zone: Option<&LogEvent>, in_zone: bool, session: Option<String>, named: Option<&str>, running: bool) {
        let Inner { progress, characters, identity, .. } = self;
        let new_session = characters.new_session(progress, session);
        characters.keep_chosen(progress);
        if new_session {
            identity.invalidate();
        }
        if let Some(name) = named {
            characters.bind_from_log(progress, name);
            tracking_note(identity, characters, name);
        }
        if let Some(event @ LogEvent::ZoneEntered { area, level, .. }) = zone {
            let Inner { routes, progress, .. } = self;
            // Restoring an already-read entry is not another visit. In particular,
            // do not satisfy a later town-return trigger merely by restarting the app.
            if progress.current_area.as_deref() != Some(area.as_str()) {
                apply(routes, progress, "on start", event);
            } else {
                progress.area_level = Some(*level);
            }
            // The zone the player is in now: where the next one is entered from (kept when the
            // lines just read entered it), and no tick of the lines read before counts as made here.
            self.entered_zone(area.clone());
        }
        self.in_zone = running && in_zone && zone.is_some();
        if !running {
            let Inner { progress, characters, .. } = self;
            characters.new_session(progress, None);
            characters.keep_chosen(progress);
        }
    }

    /// Follows one log line, after its ticks are applied: a login or game start forgets the
    /// session, a zone entry is noted (`entered_zone`).
    pub fn follow_session(&mut self, line: &str) {
        if session_boundary(line) {
            self.session = Session { login: true, ..Default::default() };
        }
        if let Some((_, LogEvent::ZoneEntered { area, .. })) = parse_line(line) {
            self.entered_zone(area);
        } else {
            self.look(true, None);
        }
    }

    /// The player is in `area`, just entered (its entry's ticks applied) or found there on start.
    fn entered_zone(&mut self, area: String) {
        let session = &mut self.session;
        if session.last.as_deref() != Some(area.as_str()) {
            session.came_from = session.last.replace(area);
        } else if session.died {
            // Back after a death, at a checkpoint: not where the zone was entered (2026-12-06:
            // the drawing put the player at the Grelwood's entrance after each death there).
            session.came_from = None;
        }
        session.died = false;
        session.login = false;
        session.entered = Some((self.characters.active.clone(), self.progress.completed.clone()));
        session.seen = None;
        session.by_hand = false;
        session.unseen = false;
        session.observed = self.progress.completed.clone();
    }

    /// A click on a row (`toggle`), as the app makes it. Its change is looked at at once, so a
    /// row ticked by hand is where the player stands before the next log line; not a row ticked
    /// to clear it (`stands_at`, asked before the click changes the row).
    pub fn click(&mut self, id: &str) -> Result<(), String> {
        let stands = self.stands_at(id);
        toggle(&self.routes, &mut self.progress, id)?;
        self.look(false, (!stands).then_some(id));
        Ok(())
    }

    /// Whether a tick by hand of row `id` says where the player stands (T1, council finding F7
    /// of 2026-12-05): not when the row was walked past (`passed`) or is carried from an earlier
    /// visit, as it is listed now. Such a row is ticked to clear it: the player went on long
    /// ago, or it lies on another visit's way. The rows are the ones the panel lists: the visit
    /// on show, without the optional ones when "Optional content" is off.
    fn stands_at(&self, id: &str) -> bool {
        let view = self.view();
        let listed: Vec<&StepView> =
            view.steps.iter().filter(|step| step.visit == view.visit && !(self.skip_optional && step.optional)).collect();
        let carried = listed.iter().any(|step| step.id == id && step.carried);
        !carried && !passed(listed.iter().map(|step| (step.id.as_str(), RowFacts::of(step)))).contains(&id)
    }

    /// The rows of the zone the player is in, in route order.
    fn zone_steps(&self) -> &[Step] {
        let area = self.progress.current_area.as_deref();
        self.routes.iter().find(|r| Some(r.zone.id.as_str()) == area).map_or(&[], |r| &r.steps)
    }

    /// After a log line's ticks (`observing`) or a reading of the quest tracker (`observing`: a
    /// watched change): what changed in this zone since the last look. A row ticked by the
    /// observation (`observes`) is where the game saw the player, the last of them in route order
    /// where one line ticks several; the implied ticks that come with it say nothing more.
    /// Without one, a row ticked by hand (`by_hand`) is where the player says they are: a click
    /// is looked at when made (`click`), so it is later than any other change found with
    /// it. Any other change (an untick, a "likely" kill, a map tick, a catch-up reading, implied
    /// ticks alone) leaves where the player is unknown until the next observation or tick by
    /// hand. Ticks are applied as they happen (the log line by line, the tracker when read), so
    /// the last one noted is the last by time; the two kinds of `Completion::at` (the log's local
    /// time, the tracker's Unix seconds) are not compared. The tick map is copied only when it
    /// changed. `cleared`: the row just ticked by hand that is not where the player stands
    /// (`click`): it is noted and the position stays as it was.
    fn look(&mut self, observing: bool, cleared: Option<&str>) {
        if self.session.entered.is_none() || self.session.observed == self.progress.completed {
            return;
        }
        let (mut seen, mut hand, mut other) = (None, None, false);
        for step in self.zone_steps() {
            let now = self.progress.completed.get(&step.id);
            if now == self.session.observed.get(&step.id) {
                continue;
            }
            match now {
                Some(done) if observing && observes(done) => seen = Some(step.id.clone()),
                Some(done) if by_hand(done) && cleared == Some(step.id.as_str()) => {}
                Some(done) if by_hand(done) => hand = Some(step.id.clone()),
                _ => other = true,
            }
        }
        if seen.is_some() || hand.is_some() {
            self.session.by_hand = seen.is_none();
            self.session.seen = seen.or(hand);
            self.session.unseen = false;
        } else if other {
            self.session.unseen = true;
        }
        self.session.observed = self.progress.completed.clone();
    }

    /// The row the player was last seen at in this stay (`TrackerView::last_seen`): none before
    /// the first observation or tick by hand since the entry, after a character switch in the
    /// zone, or when that row was unticked since (or ticked again in the other way).
    fn last_seen(&self) -> Option<String> {
        let (character, _) = self.session.entered.as_ref()?;
        let id = self.session.seen.as_ref()?;
        let how = if self.session.by_hand { by_hand } else { observes };
        (*character == self.characters.active && self.progress.completed.get(id).is_some_and(how)).then(|| id.clone())
    }

    /// A row of this zone changed in this stay since the player was last seen (or since the
    /// entry) by something else than an observation or a tick by hand
    /// (`TrackerView::changed_unseen`): noted at a look, or changed since the last one (a
    /// "likely" kill or a map tick between log lines). Also after a character switch in the zone
    /// (the ticks are another character's).
    fn changed_unseen(&self) -> bool {
        let Some((character, _)) = &self.session.entered else { return false };
        self.session.unseen
            || *character != self.characters.active
            || self.zone_steps().iter().any(|step| self.progress.completed.get(&step.id) != self.session.observed.get(&step.id))
    }

    /// The app ticked this row (not a click) since the player last entered the zone: the walk
    /// past it is proven here (`StepView::ticked_here`). A tick made by the entry itself does not
    /// count (a detour that returns proves nothing about this zone), nor one made before the
    /// app started in the zone. Another character's ticks are not compared: after a switch in
    /// the zone, nothing until the next entry.
    fn ticked_here(&self, id: &str) -> bool {
        let Some((character, at_entry)) = &self.session.entered else { return false };
        *character == self.characters.active
            && self.progress.completed.get(id).is_some_and(|done| done.source != "manual" && at_entry.get(id) != Some(done))
    }
}

/// With nothing else new, the log offset is written at most this often: the log grows
/// every few seconds with chat and system lines.
const SAVE_OFFSET_EVERY: Duration = Duration::from_secs(30);

/// Whether a log batch writes `progress.json`: when the progress changed, else when the
/// file's offset is `SAVE_OFFSET_EVERY` old (or was never written).
fn save_due(changed: bool, saved_at: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    changed || saved_at.is_none_or(|at| now.duration_since(at) >= SAVE_OFFSET_EVERY)
}

/// The log line of a game start.
const GAME_START: &str = "[STARTUP] Game Start";

/// The zone a new character starts in: the Riverbank.
const FIRST_ZONE: &str = "G1_1";

/// Login/reconnect boundaries observed in Client.txt. They do not identify a character.
fn session_boundary(line: &str) -> bool {
    let Some((_, message)) = line.split_once("] ") else { return false };
    message == GAME_START
        || (message.starts_with("Async connecting to ") && message.contains(".login.pathofexile2.com"))
        || message.starts_with("Abnormal disconnect")
}

/// Whether the log's last game start already led into a zone (true too when the log
/// shows no game start at all).
fn zone_since_start(text: &str) -> bool {
    let last = text.lines().rev().find(|line| session_boundary(line));
    let after = last.and_then(|line| text.rfind(line)).map_or(text, |at| &text[at..]);
    after.contains("Generating level ") || last.is_none()
}

/// A boss fight under way, for the kill it may tick "likely" (`settle_fight`). It starts
/// when a boss of the zone whose kill step is open speaks (live lines only), and ends
/// when that step is ticked, the player dies or changes zone, or the boss has said
/// nothing for `FIGHT_QUIET` (bosses bark every few seconds while they fight; one that
/// never speaks starts no fight).
#[derive(Debug, Clone, PartialEq)]
pub struct Fight {
    /// The boss's kill step.
    pub step: String,
    /// When the boss last spoke.
    pub last_line: std::time::Instant,
    /// Other bosses of the zone heard before this one, each with its last line: their kills
    /// are settled on their own timers (`Inner::settle_fight`). Cleared with the fight.
    pub earlier: Vec<(String, std::time::Instant)>,
}

/// A boss silent for this long is taken to be dead or left behind. The Bloated Miller's
/// lines came at most 19 s apart in two logged fights.
pub const FIGHT_QUIET: Duration = Duration::from_secs(30);

/// The open kill step in `area` of the boss who is speaking. As in the layout recorder,
/// the speaker must contain the checklist's boss name (at least four letters), so
/// "Beira" matches "Beira of the Rotten Pack". Where the kill row has a line trigger whose
/// speakers carry the boss's name, only those speakers count (R-F3 of 2026-11-13): "Lachlann
/// the Lost", the man at the gate, is not "Lachlann of Endless Lament", the boss. A trigger
/// spoken by someone else (Mortimer for the Miller) leaves the name rule as it was.
pub fn boss_step<'a>(routes: &'a [Route], progress: &Progress, area: &str, speaker: &str) -> Option<&'a Step> {
    let speaker = speaker.to_lowercase();
    routes.iter().filter(|r| r.zone.id == area).flat_map(|r| &r.steps).find(|step| {
        let Some(name) = boss_name(step) else { return false };
        let own = own_speakers(step);
        unconfirmed(progress, &step.id)
            && name.len() >= 4
            && speaker.contains(&name)
            && (own.is_empty() || own.contains(&speaker))
    })
}

/// A kill row's boss name, lower case.
fn boss_name(step: &Step) -> Option<String> {
    step.parts.iter().find(|p| p.style.as_deref() == Some("boss")).map(|p| p.text.trim().to_lowercase())
}

/// The speakers of a kill row's own line trigger that carry the boss's name, lower case:
/// the boss's own forms. Empty when the row has no line trigger or others say it.
fn own_speakers(step: &Step) -> Vec<String> {
    match (&step.trigger, boss_name(step)) {
        (Some(Trigger::NpcLine { lines, .. }), Some(name)) => {
            lines.iter().map(|l| l.speaker.to_lowercase()).filter(|s| s.contains(&name)).collect()
        }
        _ => Vec::new(),
    }
}

/// A step not yet known done: open, or only "likely" (`LIKELY`).
fn unconfirmed(progress: &Progress, id: &str) -> bool {
    progress.completed.get(id).is_none_or(|done| done.source == LIKELY)
}

/// The source of a step taken as probably done: a kill whose boss was quiet for `FIGHT_QUIET`
/// (`Inner::probably_done`), or a step whose quest left the tracker's list (`apply_screen`,
/// `gone`). The panel shows "done?", a click confirms; proof (a kill line, a tracker state)
/// makes it a proven tick. Only a boss's fight starts or ends by it (`hear_boss`,
/// `settle_fight` work on kill rows): a talk probably done touches no fight.
pub const LIKELY: &str = "likely";

/// A live line in the current zone: a boss of the zone whose kill is not confirmed speaks
/// (or emerges): its fight starts, or resumes. A row ticked as "likely" opens again: the
/// boss is not dead. True when a row opened again.
///
/// With `skip_optional` ("Optional content" off) an optional boss starts no fight: its row is
/// not listed, so it is not ticked "likely" (Kedge Bay's Doran). Its kill
/// line, when it has one, still ticks it (`apply`).
pub fn hear_boss(routes: &[Route], progress: &mut Progress, fight: &mut Option<Fight>, skip_optional: bool, speaker: &str, text: &str) -> bool {
    let area = progress.current_area.clone().unwrap_or_default();
    let step = boss_step(routes, progress, &area, speaker).or_else(|| boss_after_line(routes, progress, &area, text));
    let Some(step) = step.filter(|step| !(skip_optional && step.optional)) else {
        return false;
    };
    // Another boss heard before keeps its own timer (R-F8): Areagne, then Gerung.
    let mut earlier = Vec::new();
    if let Some(current) = fight.take() {
        earlier = current.earlier;
        if current.step != step.id {
            earlier.push((current.step, current.last_line));
        }
    }
    earlier.retain(|(id, _)| *id != step.id);
    *fight = Some(Fight { step: step.id.clone(), last_line: std::time::Instant::now(), earlier });
    let reopened = progress.completed.get(&step.id).is_some_and(|done| done.source == LIKELY);
    if reopened {
        progress.completed.remove(&step.id);
    }
    reopened
}

/// The open kill step that follows the step this line triggers, in `area`, when the line
/// is marked `emerges`: the line a boss emerges on starts his fight though he does not say it (the Rust King rises at the third
/// obelisk with a "Ghostly Voice" line, then may say nothing: the owner's fight of 2026-11-13).
pub fn boss_after_line<'a>(routes: &'a [Route], progress: &Progress, area: &str, text: &str) -> Option<&'a Step> {
    let route = routes.iter().find(|r| r.zone.id == area)?;
    let said = |step: &Step| matches!(&step.trigger, Some(Trigger::NpcLine { lines, .. }) if lines.iter().any(|l| l.emerges && l.text == text));
    let at = route.steps.iter().position(said)?;
    route.steps[at + 1..]
        .iter()
        .filter(|step| step.kind == "objective")
        .find(|step| step.parts.iter().any(|p| p.style.as_deref() == Some("boss")))
        // A boss with lines of its own starts its fight by them only (R-F3): Lachlann's
        // fight does not start at the Memorial Gate's line.
        .filter(|step| unconfirmed(progress, &step.id) && own_speakers(step).is_empty())
}

/// The character a log line names: a level-up (`: <name> (<Class>) is now level <n>`) or a
/// death (`: <name> has been slain.`). The game writes the character's name nowhere at login;
/// these lines are where it appears (the owner's Client.txt, 2026-11-13). Chat lines carry
/// their sender after `] ` with a channel mark (`#`, `@`, `$`, `%`, `&`), never `] : `.
pub fn character_in_line(line: &str) -> Option<String> {
    let (_, message) = line.split_once("] : ")?;
    let name = match message.trim_end().strip_suffix(" has been slain.") {
        Some(name) => name.to_string(),
        None => return level_up_in_line(line).map(|(name, _)| name),
    };
    valid_name(&name).then_some(name)
}

/// The character and its new level in a level-up line (`: <name> (<Class>) is now level <n>`).
pub fn level_up_in_line(line: &str) -> Option<(String, u32)> {
    let (_, message) = line.split_once("] : ")?;
    let (name, rest) = message.trim_end().split_once(" (")?;
    let (_, level) = rest.split_once(") is now level ")?;
    let level = level.trim().parse::<u32>().ok().filter(|l| (1..=100).contains(l))?;
    valid_name(name).then(|| (name.to_string(), level))
}

fn valid_name(name: &str) -> bool {
    (2..=80).contains(&name.chars().count()) && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// A line that names the character (`character_in_line`) binds that character's profile;
/// a level-up line also keeps the new level in it, so another character's level-up changes
/// only its own. True when the profile, its level or the note in Settings changed.
pub fn note_character(inner: &mut Inner, line: &str) -> bool {
    let Some(name) = character_in_line(line) else { return false };
    let Inner { progress, characters, identity, .. } = inner;
    let mut changed = characters.bind_from_log(progress, &name);
    let bound = characters.active.as_deref().is_some_and(|active| active.to_lowercase() == name.to_lowercase());
    changed |= tracking_note(identity, characters, &name);
    if let (true, Some((_, level))) = (bound, level_up_in_line(line)) {
        changed |= progress.level != Some(level);
        progress.level = Some(level);
    }
    changed
}

/// The note in Settings once the log has named who is playing: no longer what it waited for
/// (2026-12-06: with a controller the character screens are never read on Linux, as no
/// click or key starts a read, and Settings said "Waiting for the character creation or
/// selection screen" beside the character the log had named). Only when that character is
/// the one in use (`bind_from_log` may not have made it so). True when it changed.
fn tracking_note(identity: &mut crate::identity::Recognition, characters: &crate::characters::Characters, named: &str) -> bool {
    let Some(active) = characters.active.as_deref().filter(|active| active.to_lowercase() == named.to_lowercase()) else { return false };
    let note = format!("Tracking: {active}");
    let changed = identity.note != note;
    identity.note = note;
    changed
}

/// The log line of the player's death: `: <character> has been slain.`
fn is_death(line: &str) -> bool {
    line.trim_end().ends_with(" has been slain.") && line.contains("] : ")
}


impl Inner {
    /// Ends the fight when its step is ticked or the boss has been quiet too long. A boss
    /// quiet that long, with the player still alive in the zone (a death or a zone change
    /// ends the fight first), is taken as probably killed: ticked as "likely" (owner,
    /// decision 4 of 2026-11-13: the arrow moves on, a click confirms). The same boss
    /// speaking again opens it again (`hear_boss`). Unticking it by hand keeps it open.
    /// A kill ticked in any way ends its boss's fight: proven, or "likely" because its quest
    /// left the tracker's list while the fight was on (`apply_screen`; a kill "likely" from
    /// before opened again when the boss spoke, `hear_boss`). Only a boss's own kill row does:
    /// a talk "probably done" ends no fight.
    /// True when a fight ended.
    pub fn settle_fight(&mut self) -> bool {
        let Some(fight) = self.fight.take() else { return false };
        // Bosses heard earlier in the fight, each on its own timer (R-F8 of 2026-11-13).
        let mut earlier = Vec::new();
        for (step, last_line) in fight.earlier {
            if self.progress.completed.contains_key(&step) {
                continue;
            }
            if last_line.elapsed() > FIGHT_QUIET {
                self.probably_done(&step);
                continue;
            }
            earlier.push((step, last_line));
        }
        let killed = self.progress.completed.contains_key(&fight.step);
        if !killed && fight.last_line.elapsed() <= FIGHT_QUIET {
            self.fight = Some(Fight { earlier, ..fight });
            return false;
        }
        if !killed {
            self.probably_done(&fight.step);
        }
        // The kill came while another boss heard before is not yet quiet: its fight goes on.
        if let Some(at) = (0..earlier.len()).max_by_key(|&i| earlier[i].1) {
            let (step, last_line) = earlier.remove(at);
            self.fight = Some(Fight { step, last_line, earlier });
            return false;
        }
        true
    }

    /// A boss quiet for `FIGHT_QUIET`: its kill is ticked as "likely", unless unticked by hand.
    fn probably_done(&mut self, step: &str) {
        if !self.progress.dismissed.contains(step) {
            self.progress.completed.insert(
                step.to_string(),
                Completion { at: now_label(), source: LIKELY.into(), evidence: "The boss fell silent for 30 s: probably killed".into(), quest_gone: None },
            );
        }
    }

    /// Ticks the kill steps of the current zone's bosses the map shows dead
    /// (`Recorder::dead_bosses`: the boss's own icon seen alive, then grey at the same
    /// place). True when a step was ticked. A step unticked by hand stays unticked.
    pub fn tick_dead_bosses(&mut self, dead: &[String]) -> bool {
        let Inner { routes, progress, .. } = self;
        let Some(area) = progress.current_area.clone() else { return false };
        let mut ticked = false;
        for step in routes.iter().filter(|r| r.zone.id == area).flat_map(|r| &r.steps) {
            let Some(boss) = step.parts.iter().find(|p| p.style.as_deref() == Some("boss")).map(|p| p.text.trim()) else {
                continue;
            };
            if !dead.iter().any(|name| name == boss)
                || !unconfirmed(progress, &step.id)
                || progress.dismissed.contains(&step.id)
            {
                continue;
            }
            progress.completed.insert(
                step.id.clone(),
                Completion { at: now_label(), source: "map".into(), evidence: format!("The map shows {boss}'s icon grey"), quest_gone: None },
            );
            ticked = true;
        }
        ticked
    }

    /// The character whose quest tracker is worth reading now: in a zone, bound, with a
    /// step open that the tracker can tick.
    #[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
    pub fn screen_watch(&self) -> Option<String> {
        let character = self.characters.active.clone()?;
        let open = self.routes.iter().flat_map(|r| &r.steps).any(|step| {
            // A "likely" row is still open to the tracker: to its proof, and to being taken
            // back when its quest is read in the list again (`apply_screen`).
            !step.screen.is_empty()
                && unconfirmed(&self.progress, &step.id)
                && !self.progress.dismissed.contains(&step.id)
        });
        (self.in_zone && open).then_some(character)
    }

    /// A state the quest tracker confirmed: its rows ticked (`apply_screen`). A `watched` change
    /// is an observation of the player (`Inner::look`); a catch-up (the first reading after a
    /// start or a character switch, one after the tracker was covered) ticks the rows all the
    /// same, but leaves where the player is unknown (`quest_screen::Confirmed::watched`). So
    /// does a quest that left the list (`gone`): its rows are only "probably done", and a row
    /// opened again (the quest read in the list after all) is no sighting either. True when a
    /// row changed.
    #[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
    pub fn apply_screen(&mut self, quest: &str, orders: &BTreeSet<u32>, evidence: &str, watched: bool, gone: bool) -> bool {
        let changed = apply_screen(&self.routes, &mut self.progress, quest, orders, evidence, gone);
        if changed {
            self.look(watched, None);
        }
        changed
    }

    /// Gives the layout recorder the checklist's targets, bosses and ticks, for the radar's
    /// drawing and the compass. Parked (`RADAR` off), nothing is worked out (C1 of 2026-12-06).
    pub fn sync_navigation(&self, app: &AppHandle) {
        if !crate::RADAR {
            return;
        }
        let completed = self.routes.iter().flat_map(|r| &r.steps)
            .filter(|s| self.progress.completed.contains_key(&s.id))
            .filter_map(|s| s.navigation_target.as_ref())
            .map(|t| (t.area.clone(), t.label.clone())).collect();
        // Open steps with a target, in checklist order: what the compass may head for.
        // Only the steps of each zone's visit on show: what the list shows.
        let targets = self.routes.iter()
            .flat_map(|r| {
                let now = r.current_visit(&self.progress);
                r.listed_steps(&self.progress).into_iter().filter(move |(_, visit, _)| *visit == now).map(|(step, _, _)| step)
            })
            .filter(|s| !self.progress.completed.contains_key(&s.id))
            .filter(|s| !(self.skip_optional && s.optional))
            .filter_map(|s| s.navigation_target.as_ref().map(|t| (t.area.clone(), crate::layout::guide::NavTarget {
                label: t.label.clone(),
                exit: t.exit.clone(),
                // An icon target travels as a tag the layouts do not have ("icon:waypoint").
                tag: t.tag.clone().or_else(|| t.icon.as_ref().map(|icon| format!("icon:{icon}"))),
                optional: s.optional,
            })))
            .collect();
        // Which targets the log completed (the player was there at that moment).
        let by_log = self.routes.iter().flat_map(|r| &r.steps)
            .filter(|s| self.progress.completed.get(&s.id).is_some_and(|c| c.source == "log"))
            .filter_map(|s| s.navigation_target.as_ref())
            .map(|t| (t.area.clone(), t.label.clone())).collect();
        // The zones' bosses (steps with a boss part), with the step's target as their place.
        let bosses = self.routes.iter().flat_map(|r| r.steps.iter().map(move |s| (r, s)))
            .filter_map(|(route, step)| {
                let name = step.parts.iter().find(|p| p.style.as_deref() == Some("boss"))?.text.trim().to_string();
                let target = step.navigation_target.as_ref();
                Some((route.zone.id.clone(), crate::layout::Boss {
                    name,
                    exit: target.and_then(|t| t.exit.clone()),
                    tag: target.and_then(|t| t.tag.clone()),
                }))
            })
            .collect();
        let recorder = app.state::<crate::layout::Recorder>();
        recorder.set_bosses(bosses);
        recorder.set_targets(targets);
        recorder.set_log_completed(by_log);
        if let Some(view) = recorder.set_completed(completed) {
            crate::minimap::send_layout(app, view);
        }
    }

    pub fn view(&self) -> TrackerView {
        let route = self.routes.iter().find(|r| self.in_zone && Some(r.zone.id.as_str()) == self.progress.current_area.as_deref());
        // Steps not listed at all (`listed`) are left out; carried ones come under the visit on show.
        let steps = route.into_iter().flat_map(|r| r.listed_steps(&self.progress))
            .map(|(step, visit, carried)| {
                let done = self.progress.completed.get(&step.id);
                let state = if step.kind != "objective" {
                    "note"
                } else if done.is_some() {
                    "done"
                } else if step.trigger.is_some() || (self.quest_reading && !step.screen.is_empty()) {
                    "open"
                } else {
                    "manual"
                };
                StepView {
                    id: step.id.clone(),
                    kind: step.kind.clone(),
                    parts: step.parts.clone(),
                    optional: step.optional,
                    target: step.navigation_target.as_ref().map(|t| t.label.clone()),
                    state: state.into(),
                    source: done.map(|c| c.source.clone()),
                    tracked: tracked(step, self.quest_reading),
                    visit,
                    carried,
                    ticked_here: self.ticked_here(&step.id),
                }
            })
            .collect();
        TrackerView {
            zone: route.map(|r| Zone { level: self.progress.area_level.unwrap_or(r.zone.level), ..r.zone.clone() }),
            area_level: self.in_zone.then_some(self.progress.area_level).flatten(),
            came_from: self.in_zone.then(|| self.session.came_from.clone()).flatten(),
            last_seen: self.in_zone.then(|| self.last_seen()).flatten(),
            last_seen_by_hand: self.in_zone && self.session.by_hand && self.last_seen().is_some(),
            changed_unseen: self.in_zone && self.changed_unseen(),
            level: self.characters.active.as_ref().and(self.progress.level),
            current_area: self.in_zone.then(|| self.progress.current_area.clone()).flatten(),
            in_zone: self.in_zone,
            character: self.characters.active.clone(),
            recognized_character: self.identity.pending.as_ref().map(|c| c.name.clone()),
            characters: self.characters.profiles.keys().cloned().collect(),
            legacy_available: self.characters.legacy.is_some(),
            identity_note: self.identity.note.clone(),
            steps,
            visit: route.map_or(0, |r| r.current_visit(&self.progress)),
            log: self.log.clone(),
            not_saved: self.problems.not_saved.get(),
            quest_not_read: self.problems.quest_not_read.clone(),
        }
    }

    /// Writes `progress.json` (flushed to the disk, `write_through_temp`). A save that fails
    /// leaves the file as it was and sets `Problems::not_saved`: the panel says "Progress not
    /// saved" (a release build on Windows has no terminal to print to), until a save works. It
    /// is tried again with the next change, and with every log batch meanwhile (`save_due`:
    /// `saved_at` stays at the last save that worked). True when "not saved" changed: a caller
    /// that would not send the view anyway sends it then.
    pub fn save(&self) -> bool {
        let Some(path) = &self.save_path else { return false };
        let result = (|| -> std::io::Result<()> {
            let mut characters = self.characters.clone();
            characters.remember(&self.progress);
            let saved = crate::characters::SavedProgress { progress: self.progress.clone(), characters };
            crate::write_through_temp(path, &serde_json::to_vec_pretty(&saved)?)
        })();
        let was = self.problems.not_saved.replace(result.is_err());
        match result {
            Ok(()) => self.saved_at.set(Some(std::time::Instant::now())),
            // Said once per failure, not with every retry.
            Err(error) if !was => eprintln!("Tracker: could not save progress: {error}"),
            Err(_) => {}
        }
        was != self.problems.not_saved.get()
    }
}

pub struct Tracker(pub Mutex<Inner>);

pub fn init(app: &AppHandle) -> Tracker {
    let dir = app.path().app_data_dir().ok();
    let save_path = dir.as_ref().map(|dir| dir.join(PROGRESS_FILE));
    // A file that does not parse is kept as `.bad` (said in the terminal), not dropped.
    let read = |name: &str| {
        let path = dir.as_ref()?.join(name);
        let bytes = std::fs::read(&path).ok()?;
        crate::characters::load(&bytes).map_err(|error| crate::keep_broken(&path, &error.to_string())).ok()
    };
    let routes = load_routes();
    let saved = read(PROGRESS_FILE);
    let (mut progress, mut characters) = saved.map(|s| (s.progress, s.characters)).unwrap_or_default();
    // A character may have changed while the overlay was closed, without a new
    // login-server line. Never promote a persisted active name to live identity.
    characters.clear_binding(&mut progress);
    characters.keep_chosen(&mut progress);
    if progress.shown_zone.is_none() {
        progress.shown_zone =
            progress.current_area.clone().filter(|area| routes.iter().any(|r| &r.zone.id == area));
    }
    // Saved location is history. Live log context plus OS presence must confirm it.
    Tracker(Mutex::new(Inner {
        routes,
        progress,
        characters,
        identity: Default::default(),
        log: LogStatus { connected: false, path: None, message: "Looking for Client.txt".into() },
        save_path,
        skip_optional: false,
        quest_reading: crate::quest_screen::reading(),
        fight: None,
        in_zone: false,
        saved_at: Default::default(), session: Default::default(), problems: Default::default(),
    }))
}

// ---------- Log tailing ----------

/// Where the game's log may be: `POE2_CLIENT_LOG` alone, when it is set. Else the log in each
/// Steam folder the system may have, in every other Steam library those list (C3 of 2026-12-06:
/// a game in another library was not found), and the standalone client's.
fn candidate_logs() -> Vec<PathBuf> {
    if let Some(path) = std::env::var_os("POE2_CLIENT_LOG") {
        return vec![PathBuf::from(path)];
    }
    let mut steam = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        for root in [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/data/Steam"] {
            steam.push(home.join(root));
        }
    }
    steam.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    add_steam_folder(&mut steam, registered_steam());
    let mut paths = steam_logs(&steam);
    paths.push(PathBuf::from(r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile 2\logs\Client.txt"));
    paths
}

/// Whether `a` and `b` are the same file or folder, also by two names (a link, letter case on
/// Windows).
fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// Adds `folder` to the Steam folders unless it is one of them already, by any name (Steam
/// registers `c:/program files (x86)/steam`), so the name `find_log` takes for a file stays.
fn add_steam_folder(steam: &mut Vec<PathBuf>, folder: Option<PathBuf>) {
    if let Some(folder) = folder.filter(|folder| !steam.iter().any(|known| same_file(known, folder))) {
        steam.push(folder);
    }
}

/// Windows: the folder Steam is installed in, as it registered it (`HKCU\Software\Valve\Steam`,
/// `SteamPath`; C3b of 2026-12-06): a Steam installed elsewhere than `C:\Program Files
/// (x86)\Steam` has its `libraryfolders.vdf` there. None when the key or value is missing.
/// Type-checked from Linux, not yet run.
#[cfg(windows)]
fn registered_steam() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(r"Software\Valve\Steam"), wide("SteamPath"));
    let read = |data: *mut core::ffi::c_void, size: &mut u32| unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), data, size)
    };
    // Its size in bytes first (the ending zero included), then the text.
    let mut size = 0u32;
    if read(std::ptr::null_mut(), &mut size) != 0 || size < 4 {
        return None;
    }
    let mut text = vec![0u16; size as usize / 2];
    if read(text.as_mut_ptr().cast(), &mut size) != 0 {
        return None;
    }
    text.truncate(size as usize / 2);
    let text = String::from_utf16_lossy(&text).trim_end_matches('\0').replace('/', "\\");
    (!text.is_empty()).then(|| PathBuf::from(text))
}

#[cfg(not(windows))]
fn registered_steam() -> Option<PathBuf> {
    None
}

/// The game's log in each Steam folder of `steam`, then in each library their
/// `steamapps/libraryfolders.vdf` lists. A library's log that is one of those already (the same
/// file by another name: the vdf lists the Steam folder itself) is not listed again, so which
/// name `find_log` takes for a file stays as it was.
fn steam_logs(steam: &[PathBuf]) -> Vec<PathBuf> {
    let log = |library: &Path| library.join("steamapps").join("common").join("Path of Exile 2").join("logs").join("Client.txt");
    let mut paths: Vec<PathBuf> = steam.iter().map(|root| log(root)).collect();
    for root in steam {
        let Ok(vdf) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) else { continue };
        for library in library_paths(&vdf) {
            let path = log(Path::new(&library));
            if !paths.iter().any(|known| same_file(known, &path)) {
                paths.push(path);
            }
        }
    }
    paths
}

/// The folders a Steam `libraryfolders.vdf` lists: the value of each `"path"` key, Valve's
/// escapes undone (a Windows path is written with `\\`). Keys and values are quoted strings,
/// a block in braces is a value too, `//` starts a comment.
fn library_paths(vdf: &str) -> Vec<String> {
    let mut paths = Vec::new();
    // The key read whose value comes next; None where a key comes next.
    let mut key: Option<String> = None;
    let mut chars = vdf.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' => key = None,
            '"' => {
                let mut text = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some(escaped) => text.push(escaped),
                            None => {}
                        },
                        _ => text.push(c),
                    }
                }
                match key.take() {
                    None => key = Some(text),
                    Some(name) if name.eq_ignore_ascii_case("path") => paths.push(text),
                    Some(_) => {}
                }
            }
            '/' if chars.peek() == Some(&'/') => while chars.next().is_some_and(|c| c != '\n') {},
            _ => {}
        }
    }
    paths
}

/// The most recently written candidate log.
fn find_log() -> Option<PathBuf> {
    candidate_logs()
        .into_iter()
        .filter_map(|p| {
            let modified = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            Some((modified, p))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, p)| p)
}

/// Where to start on first run: the latest game start in the last few MB,
/// so the current play session is replayed but older ones are not.
fn first_run_offset(file: &mut File, len: u64) -> std::io::Result<u64> {
    let start = len.saturating_sub(FIRST_RUN_LOOKBACK);
    file.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    file.take(len - start).read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    let line_start = |i: usize| text[..i].rfind('\n').map_or(0, |n| n + 1);
    let offset = match text.rfind("[STARTUP] Loading") {
        Some(i) => line_start(i),
        None if start == 0 => 0,
        None => text.find('\n').map_or(text.len(), |n| n + 1),
    };
    Ok(start + offset as u64)
}

/// The zone the player is in now: the last zone generation in the last few MB.
fn current_zone(file: &mut File, len: u64) -> std::io::Result<(Option<LogEvent>, bool, Option<String>, Option<String>)> {
    let start = len.saturating_sub(FIRST_RUN_LOOKBACK);
    file.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    file.take(len - start).read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    let session = text.lines().rev().find(|line| session_boundary(line)).map(str::to_string);
    let after = session.as_ref().and_then(|s| text.rfind(s)).map_or(text.as_ref(), |at| &text[at..]);
    let zone = after
        .lines()
        .rev()
        .filter(|line| line.contains("Generating level "))
        .find_map(|line| parse_line(line).map(|(_, event)| event));
    // Who is playing: the last character this session's log named.
    let named = session.as_ref().and_then(|_| after.lines().rev().find_map(character_in_line));
    Ok((zone, zone_since_start(&text), session, named))
}

fn set_log_status(app: &AppHandle, connected: bool, path: Option<&Path>, message: &str) {
    let tracker = app.state::<Tracker>();
    let mut inner = crate::relock(&tracker.0);
    let path = path.map(|p| p.display().to_string());
    if inner.log.connected == connected && inner.log.path == path && inner.log.message == message {
        return;
    }
    inner.log = LogStatus { connected, path, message: message.into() };
    let _ = app.emit("tracker-state", inner.view());
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        // The log as it was followed before an error, its file closed: the next try goes on
        // from it (`Kept::again`).
        let mut tail = None;
        loop {
            let Some(path) = find_log() else {
                set_in_zone(&app, false);
                set_log_status(&app, false, None, "Client.txt not found. Set POE2_CLIENT_LOG to its path.");
                std::thread::sleep(Duration::from_secs(3));
                continue;
            };
            if let Err(error) = follow(&app, &path, &mut tail) {
                set_in_zone(&app, false);
                set_log_status(&app, false, Some(&path), &format!("Log read error: {error}"));
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    });
}

/// The game's log as it is followed: the open file, how far it was read and the bytes of a
/// line not complete yet. T2 (council F8): the file was opened once and only the path's length
/// looked at, so a file replaced at the same path (deleted and made again, rotated) was read
/// from 0 out of the old file, or never again, while the status said the log was connected.
struct Tail {
    path: PathBuf,
    file: File,
    /// Which file `file` is.
    id: Option<FileId>,
    pos: u64,
    pending: Vec<u8>,
    /// The bytes just before the end of the last complete line (`bytes_before`): what is
    /// compared when this file is taken up again (`Kept::again`, `Tail::start`).
    before: Vec<u8>,
    /// Since when the path has been missing.
    gone: Option<std::time::Instant>,
    /// Whether the end of this file was reached since it was opened. What it holds before that
    /// is history, not play happening now: at the app's start, and (T2b, 2026-12-05) in a file
    /// put in the path's place, which was read as live play (an old zone entry shown as the
    /// zone, old dialogue starting a fight or held for an unknown character).
    live: bool,
    /// Whether the end of this file says where the player is now: the game's own log, as the
    /// app found it at its start and read it on. Not a file that took the path's place or was
    /// cut short (T2c, 2026-12-06): what such a file holds when it is first read is history up
    /// to its end, its last zone too, which was restored as the present while the game ran.
    /// It is the game's log again once a line written after its end was read.
    own: bool,
}

/// What one look at the log gave (`Tail::poll`).
#[derive(Debug, PartialEq)]
enum Polled {
    /// Complete lines, the offset just after them, and whether they are live (`Tail::live`).
    Lines(Vec<u8>, u64, bool),
    /// Bytes of a line that is not complete yet.
    Partial,
    /// The file was cut short, or another file stands at the path: it is read from 0, as
    /// history until its end is reached.
    Restarted,
    /// The end of the file as it was found is reached, once after the open and after each
    /// `Restarted`: lines from here on are live. `restore`: the file is the game's own log
    /// (`Tail::own`), so its end says where the player is (`restore_live_context`); not so
    /// after `Restarted`, where that stays unknown until a line written after this says it.
    CaughtUp { restore: bool },
    /// Nothing new; also while the path is missing for a moment (`LOG_GONE`).
    Idle,
}

/// Which file a path holds, within one run of the app, from the file's metadata: on Unix its
/// device and inode; on Windows its creation time, which is what stable Rust gives (the file
/// index is not). None elsewhere. Across a restart only `number` is kept (`Progress::log_file`):
/// btrfs numbers a subvolume's device when it is mounted, so the same file can have another
/// device number after the machine restarts. Neither tells every two files apart (an inode
/// freed and given again, a creation time a new file inherits on Windows), so where a file is
/// taken up again after a while the bytes before the place read to are compared too
/// (`CHECKED`, `Kept::again`, `Tail::start`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileId {
    device: u64,
    number: u64,
}

impl FileId {
    fn of(metadata: &std::fs::Metadata) -> Option<FileId> {
        #[cfg(unix)]
        return {
            use std::os::unix::fs::MetadataExt;
            Some(FileId { device: metadata.dev(), number: metadata.ino() })
        };
        #[cfg(windows)]
        return Some(FileId { device: 0, number: std::os::windows::fs::MetadataExt::creation_time(metadata) });
        #[cfg(not(any(unix, windows)))]
        return {
            let _ = metadata;
            None
        };
    }
}

/// Whether the open file is not the one at the path any more (`FileId`). `open` is read after
/// `at_path`. On Windows a file made within seconds under a name just freed can inherit the old
/// one's creation time, so the length is looked at too. On every system: a file only grows while
/// it is followed, so the path's file being longer than the open one, read after it, is another
/// file. (The open file holds its inode: no other file at the path can have it meanwhile.)
fn replaced(open: &std::fs::Metadata, at_path: &std::fs::Metadata) -> bool {
    FileId::of(open) != FileId::of(at_path) || open.len() < at_path.len()
}

/// How many bytes before the place read to are compared when a file is taken up again (C4b of
/// 2026-12-06): fewer only at the file's start. A log line starts with its time and a number
/// that counts up, so another file with these bytes at this place is not to be expected.
const CHECKED: u64 = 64;

/// The bytes of `file` just before `at`: `CHECKED` of them, fewer at the file's start.
fn bytes_before(file: &mut File, at: u64) -> std::io::Result<Vec<u8>> {
    let from = at.saturating_sub(CHECKED);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = vec![0; (at - from) as usize];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// FNV-1a (64 bits): what `progress.json` keeps of the bytes before its offset (`logCheck`).
/// Written out, so it is the same with every build and Rust version.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ byte as u64).wrapping_mul(0x0100_0000_01b3))
}

/// A tail an error ended, its file closed (C4 of 2026-12-06): nothing of the log stays open until
/// the next try. On Windows a file deleted while a handle to it is open can stay "delete
/// pending", and the game may then be unable to make a new log at its path. What `again` needs:
/// which file it was, how far it was read and the bytes before that, and whether it was the
/// game's own log.
struct Kept {
    path: PathBuf,
    id: Option<FileId>,
    pos: u64,
    pending: Vec<u8>,
    /// The bytes before `pos - pending`, the end of the last complete line (`Tail::before`).
    before: Vec<u8>,
    own: bool,
}

impl Kept {
    /// After an error ended the following (a read that failed, the path gone for longer than
    /// `LOG_GONE`): the path opened again. The same file is read on from where it was read to;
    /// what was written meanwhile is history, and its end restores where the player is, as
    /// before the error. Another file at the path, or the same one cut short, is read from 0
    /// like one `poll` finds there: history, and its end restores nothing (`own`). The same file
    /// is the same `FileId`, not shorter than the place read to, and with the same bytes before
    /// the end of its last complete line (C4b: closed, the old file's number can go to another
    /// file, and a new file on Windows can inherit its creation time).
    fn again(&self) -> std::io::Result<Tail> {
        let mut file = File::open(&self.path)?;
        let at_path = file.metadata()?;
        let id = FileId::of(&at_path);
        let read_through = self.pos - self.pending.len() as u64;
        let same = at_path.len() >= self.pos && self.id == id && bytes_before(&mut file, read_through)? == self.before;
        let (pos, pending, before, own) =
            if same { (self.pos, self.pending.clone(), self.before.clone(), self.own) } else { (0, Vec::new(), Vec::new(), false) };
        Ok(Tail { path: self.path.clone(), file, id, pos, pending, before, gone: None, live: false, own })
    }
}

/// Where the log was read to when the progress was saved (`saved_log`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct SavedLog {
    offset: u64,
    /// `Progress::log_file`, when it was saved.
    file: Option<u64>,
    /// `Progress::log_check`, when it was saved.
    check: Option<u64>,
}

/// Where the log at `path` was read to when the progress was saved. None for another path, or
/// none saved.
fn saved_log(progress: &Progress, path: &str) -> Option<SavedLog> {
    let offset = progress.log_offset.filter(|_| progress.log_path.as_deref() == Some(path))?;
    Some(SavedLog { offset, file: progress.log_file, check: progress.log_check })
}

impl Tail {
    fn open(path: &Path) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let id = FileId::of(&file.metadata()?);
        Ok(Self { path: path.to_path_buf(), file, id, pos: 0, pending: Vec::new(), before: Vec::new(), gone: None, live: false, own: true })
    }

    /// The log at the app's start: read on from the saved offset (`saved_log`) when it is in the
    /// file at the path now: not past its end, the same file number when one was saved (C5), and
    /// the same bytes before the offset when they were saved (C4b). Else, another file at the
    /// path (replaced while the app was off; before C5 one grown past the offset was read from
    /// it) or no offset: from its latest game start, as a first run (`first_run_offset`). Either
    /// way, what it holds is history (`live`).
    fn start(path: &Path, saved: Option<SavedLog>) -> std::io::Result<Self> {
        let mut tail = Tail::open(path)?;
        let len = tail.file.metadata()?.len();
        let number = tail.id.map(|id| id.number);
        let saved = saved.filter(|saved| saved.offset <= len && saved.file.is_none_or(|file| Some(file) == number));
        let resumed = match saved {
            Some(saved) => {
                let before = bytes_before(&mut tail.file, saved.offset)?;
                saved.check.is_none_or(|check| check == fnv1a(&before)).then_some((saved.offset, before))
            }
            None => None,
        };
        (tail.pos, tail.before) = match resumed {
            Some(resumed) => resumed,
            None => {
                let at = first_run_offset(&mut tail.file, len)?;
                (at, bytes_before(&mut tail.file, at)?)
            }
        };
        Ok(tail)
    }

    /// Closes the file and keeps what the next try needs (`Kept::again`).
    fn close(self) -> Kept {
        Kept { path: self.path, id: self.id, pos: self.pos, pending: self.pending, before: self.before, own: self.own }
    }

    /// The offset just after the last complete line read.
    fn read_through(&self) -> u64 {
        self.pos - self.pending.len() as u64
    }

    /// One look: the next complete lines, at most `MAX_READ` bytes of them. A file cut short or
    /// replaced is opened again and read from 0, once, and is history again until its end
    /// (`live`). A missing path is no error for `LOG_GONE` (the open file is kept); after that,
    /// and for anything else, the error is returned.
    fn poll(&mut self) -> std::io::Result<Polled> {
        let at_path = match std::fs::metadata(&self.path) {
            Ok(at_path) => at_path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return self.missing(error),
            Err(error) => return Err(error),
        };
        self.gone = None;
        let len = at_path.len();
        if len < self.pos || replaced(&self.file.metadata()?, &at_path) {
            self.file = match File::open(&self.path) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return self.missing(error),
                Err(error) => return Err(error),
            };
            self.id = FileId::of(&self.file.metadata()?);
            self.pos = 0;
            self.pending.clear();
            self.before.clear();
            self.live = false;
            self.own = false;
            return Ok(Polled::Restarted);
        }
        if len == self.pos {
            if self.live {
                return Ok(Polled::Idle);
            }
            self.live = true;
            return Ok(Polled::CaughtUp { restore: self.own });
        }
        self.file.seek(SeekFrom::Start(self.pos))?;
        let mut chunk = Vec::new();
        (&mut self.file).take((len - self.pos).min(MAX_READ)).read_to_end(&mut chunk)?;
        self.pos += chunk.len() as u64;
        self.pending.extend_from_slice(&chunk);
        let Some(last_newline) = self.pending.iter().rposition(|&b| b == b'\n') else { return Ok(Polled::Partial) };
        let complete: Vec<u8> = self.pending.drain(..=last_newline).collect();
        self.before.extend_from_slice(&complete[complete.len().saturating_sub(CHECKED as usize)..]);
        self.before.drain(..self.before.len().saturating_sub(CHECKED as usize));
        // Written while it is followed: the game's log from here on.
        self.own |= self.live;
        Ok(Polled::Lines(complete, self.read_through(), self.live))
    }

    fn missing(&mut self, error: std::io::Error) -> std::io::Result<Polled> {
        let since = *self.gone.get_or_insert_with(std::time::Instant::now);
        if since.elapsed() < LOG_GONE { Ok(Polled::Idle) } else { Err(error) }
    }
}

/// Follows one log file until an I/O error. Lines read before the file's end is first reached
/// are history, not live play. At the end of the game's own log (the file found at the app's
/// start, read on) the live context is restored from it. A file cut short or replaced at its
/// path is read again from 0 as history, and its end restores nothing: where the player is
/// stays unknown until a line written after that says it (`Tail`). `kept`: the tail of the
/// try before, which an error ended; the same path is followed on from it (`Kept::again`).
/// When this try ends, its tail is kept with its file closed.
fn follow(app: &AppHandle, path: &Path, kept: &mut Option<Kept>) -> std::io::Result<()> {
    let path_text = path.display().to_string();
    let mut tail = match kept.as_ref().filter(|before| before.path == path) {
        Some(before) => before.again()?,
        None => {
            let saved = saved_log(&crate::relock(&app.state::<Tracker>().0).progress, &path_text);
            Tail::start(path, saved)?
        }
    };
    // Replay the saved cursor before publishing live context. The saved zone may
    // belong to an earlier login, even though a game process is running now.
    set_log_status(app, true, Some(path), "Reading game log (read-only)");
    let Err(error) = read_on(app, &path_text, &mut tail);
    *kept = Some(tail.close());
    Err(error)
}

/// `follow`'s loop: reads the log on until an I/O error.
fn read_on(app: &AppHandle, path_text: &str, tail: &mut Tail) -> std::io::Result<std::convert::Infallible> {
    loop {
        match tail.poll()? {
            Polled::Restarted => {
                set_in_zone(app, false);
                continue;
            }
            Polled::Lines(complete, read_through, live) => {
                // A panic in one batch loses that batch, not the reading (the lock is taken
                // back with `relock`).
                let file = tail.id.map(|id| id.number);
                let check = fnv1a(&tail.before);
                crate::guarded("Tracker: a log batch", || process(app, path_text, (file, check), &complete, read_through, live));
                continue; // more may be waiting beyond MAX_READ
            }
            Polled::Partial => {
                std::thread::sleep(POLL);
                continue;
            }
            Polled::CaughtUp { restore: true } => {
                let read_through = tail.read_through();
                restore_live_context(app, &mut tail.file, read_through)?;
            }
            Polled::CaughtUp { restore: false } | Polled::Idle => {}
        }
        crate::guarded("Tracker: between log lines", || {
            if crate::game::running() == Some(false) {
                set_in_zone(app, false);
            }
            if crate::relock(&app.state::<Tracker>().0).in_zone {
                if crate::RADAR {
                    tick_map_kills(app);
                }
            }
            settle_quiet_fight(app);
        });
        std::thread::sleep(POLL);
    }
}

/// The live context from the end of the game's own log (`Tail::own`), for the tracker and the
/// page. `Inner::restore_live` is the tracker's part.
fn restore_live_context(app: &AppHandle, file: &mut File, pos: u64) -> std::io::Result<()> {
    let (zone, in_zone, session, named) = current_zone(file, pos)?;
    let running = crate::game::running() == Some(true);
    let tracker = app.state::<Tracker>();
    let mut inner = crate::relock(&tracker.0);
    inner.restore_live(zone.as_ref(), in_zone, session, named.as_deref(), running);
    if let (true, Some(event @ LogEvent::ZoneEntered { area, .. })) = (crate::RADAR, zone.as_ref()) {
        crate::minimap::set_label_candidates(exit_names(area));
        app.state::<crate::layout::Recorder>().on_log(event, false);
    }
    inner.save();
    crate::identity::set_context(inner.in_zone, inner.characters.active.is_some());
    inner.sync_navigation(app);
    let in_zone = inner.in_zone;
    let _ = app.emit("tracker-state", inner.view());
    drop(inner);
    let _ = app.emit("in-zone", in_zone);
    Ok(())
}

/// The names of the zones `area`'s exits lead to (its layout file's
/// `connectionNames`); empty when the area has no layout file.
fn exit_names(area: &str) -> Vec<String> {
    crate::bundle::LAYOUTS
        .iter()
        .find(|(id, _)| *id == area)
        .and_then(|(_, json)| serde_json::from_str::<serde_json::Value>(json).ok())
        .and_then(|file| file.get("connectionNames")?.as_array().cloned())
        .map(|names| {
            // Two exits to the same zone share a name: listed once, or no label could lead.
            let mut unique: Vec<String> = Vec::new();
            for name in names.iter().filter_map(|n| n.as_str()) {
                if !unique.iter().any(|u| u == name) {
                    unique.push(name.to_string());
                }
            }
            unique
        })
        .unwrap_or_default()
}

/// `file`: the number of the file read (`FileId`) and `fnv1a` of the bytes before `read_through`,
/// saved with it.
fn process(app: &AppHandle, path: &str, file: (Option<u64>, u64), bytes: &[u8], read_through: u64, live: bool) {
    let recorder = app.state::<crate::layout::Recorder>();
    let tracker = app.state::<Tracker>();
    let mut inner = crate::relock(&tracker.0);
    let was_in_zone = inner.in_zone;
    let mut changed = inner.progress.log_path.as_deref() != Some(path);
    let running = crate::game::running() == Some(true);
    // Every line is handled in order; one event never hides the rest of a batch.
    for line in String::from_utf8_lossy(bytes).lines() {
        if session_boundary(line) {
            crate::identity::trace("session-boundary",serde_json::json!({"epoch":inner.identity.epoch,"seq":inner.identity.seq,"pending":inner.identity.pending,"live":live}));
            crate::identity::set_context(false, false);
        }
        let (line_changed, event) = inner.read_line(line, live, running);
        changed |= line_changed;
        if let (true, Some(event)) = (crate::RADAR, &event) {
            if let LogEvent::ZoneEntered { area, .. } = event {
                // The big map's exit labels are read against this zone's exit names.
                crate::minimap::set_label_candidates(exit_names(area));
            }
            recorder.on_log(event, live);
        }
    }
    inner.progress.log_path = Some(path.to_string());
    inner.progress.log_offset = Some(read_through);
    (inner.progress.log_file, inner.progress.log_check) = (file.0, Some(file.1));
    if inner.in_zone != was_in_zone {
        crate::identity::trace("zone-state",serde_json::json!({"inZone":inner.in_zone,"area":inner.progress.current_area,"epoch":inner.identity.epoch,"seq":inner.identity.seq,"latest":crate::identity::latest_input(),"submitted":inner.identity.submitted,"pending":inner.identity.pending}));
    }
    crate::identity::set_context(inner.in_zone, inner.characters.active.is_some());
    changed |= crate::identity::bind_pending(&mut inner);
    changed |= inner.in_zone != was_in_zone;
    if save_due(changed, inner.saved_at.get(), std::time::Instant::now()) {
        // "Progress not saved" appearing or going is a change to show.
        changed |= inner.save();
    }
    if changed {
        inner.sync_navigation(app);
        let _ = app.emit("tracker-state", inner.view());
    }
    // After the checklist is up to date: a kill ticked in this batch ends the fight. A boss
    // heard earlier and quiet since is ticked "likely" here: shown at once.
    let before = inner.progress.completed.clone();
    inner.settle_fight();
    if inner.progress.completed != before {
        inner.sync_navigation(app);
        inner.save();
        let _ = app.emit("tracker-state", inner.view());
    }
    let in_zone = inner.in_zone;
    drop(inner);
    if in_zone != was_in_zone {
        let _ = app.emit("in-zone", in_zone);
    }
}

/// Sets whether the player is in a zone and tells the compass.
fn set_in_zone(app: &AppHandle, in_zone: bool) {
    let tracker = app.state::<Tracker>();
    let mut inner = crate::relock(&tracker.0);
    let changed = inner.in_zone != in_zone;
    inner.in_zone = in_zone;
    let mut profile_changed = false;
    if !in_zone {
        crate::identity::set_context(false, false);
        inner.fight = None;
        let Inner { characters, progress, .. } = &mut *inner;
        profile_changed = characters.new_session(progress, None);
        characters.keep_chosen(progress);
        if changed || profile_changed || inner.identity.pending.is_some() {
            inner.identity.invalidate();
        }
    }
    if profile_changed { inner.save(); }
    if changed || profile_changed {
        inner.sync_navigation(app);
        let _ = app.emit("tracker-state", inner.view());
    }
    drop(inner);
    if !changed && !profile_changed { return; }
    let _ = app.emit("in-zone", in_zone);
}

/// Between log lines: ticks the kill of a boss the map shows dead (the log has no line
/// for most kills). Asked twice a second; the recorder's answer is a short list.
fn tick_map_kills(app: &AppHandle) {
    let dead = app.state::<crate::layout::Recorder>().dead_bosses();
    if dead.is_empty() {
        return;
    }
    let tracker = app.state::<Tracker>();
    let mut inner = crate::relock(&tracker.0);
    if !inner.tick_dead_bosses(&dead) {
        return;
    }
    inner.sync_navigation(app);
    inner.save();
    let _ = app.emit("tracker-state", inner.view());
    inner.settle_fight();
}

/// Between log lines: ends a fight whose boss has gone quiet.
fn settle_quiet_fight(app: &AppHandle) {
    let tracker = app.state::<Tracker>();
    let mut inner = crate::relock(&tracker.0);
    let before = inner.progress.completed.len();
    inner.settle_fight();
    if inner.progress.completed.len() != before {
        inner.sync_navigation(app);
        inner.save();
        let _ = app.emit("tracker-state", inner.view());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(tag: &str, message: &str) -> String {
        format!("2026/11/11 22:41:55 547102231 3ef23348 [{tag} Client 308] {message}")
    }

    #[test]
    fn parses_zone_generation() {
        let (ts, event) =
            parse_line(&line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1256743153"#)).unwrap();
        assert_eq!(ts, "2026/11/11 22:41:55");
        assert_eq!(event, LogEvent::ZoneEntered { area: "G1_1".into(), level: 1, seed: Some(1256743153) });
    }

    /// The tracker reads of the owner's 2026-11-13 run, as `quest_screen` confirms them.
    #[test]
    fn the_quest_tracker_ticks_the_miller_and_renlys_reward() {
        use crate::quest_screen::{read, Watcher};
        let routes = load_routes();
        let mut progress = Progress::default();
        let mut watcher = Watcher::default();
        let mut feed = |progress: &mut Progress, lines: &[&str], times: usize| {
            let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            for _ in 0..times {
                for c in watcher.frame(&read(&lines)) {
                    apply_screen(&routes, progress, &c.quest, &c.orders, &c.evidence, c.gone);
                }
            }
        };
        feed(&mut progress, &["Reaching Clearfell", "Kill the Bloated Miller and end his rage"], 2);
        assert!(progress.completed.contains_key("talk-wounded-man"));
        assert!(!progress.completed.contains_key("kill-bloated-miller"));
        // The kill: the tracker moves on at once, two minutes before Mortimer's line.
        feed(&mut progress, &["Reaching Clearfell", "Enter the logging encampment"], 2);
        let kill = &progress.completed["kill-bloated-miller"];
        assert_eq!(kill.source, "screen");
        assert!(kill.evidence.contains("Enter the logging encampment"));
        assert!(!progress.completed.contains_key("talk-renly"));
        // In town, then Renly's reward: the quest leaves the list, his next one shows.
        feed(&mut progress, &["Reaching Clearfell", "Talk to the Blacksmith"], 2);
        assert!(!progress.completed.contains_key("talk-renly"));
        // Absence is no proof (Q1): "probably done", and nothing before it implied.
        feed(&mut progress, &["Treacherous Ground", "Search Clearfell to find the Mud Burrow entrance", "Slay the Devourer in its lair"], 3);
        assert_eq!(progress.completed["talk-renly"].source, LIKELY);
        assert_eq!(progress.completed["talk-renly"].quest_gone.as_deref(), Some("TheMiller"));
        // A step unticked by hand is not ticked again.
        let mut progress = Progress::default();
        progress.dismissed.insert("kill-bloated-miller".into());
        apply_screen(&routes, &mut progress, "TheMiller", &BTreeSet::from([4]), "test", false);
        assert!(!progress.completed.contains_key("kill-bloated-miller"));
    }

    /// Q1 (council F1 of 2026-12-05): a quest missing from the tracker is absence, not a state
    /// read: loot labels over the column or a misread look the same as a finished quest. Its
    /// rows are "probably done" (the panel's "done?"), never "screen"; the quest read in the list
    /// again takes them back; a click confirms; a row unticked by hand stays unticked.
    #[test]
    fn a_quest_gone_from_the_tracker_is_only_probably_done() {
        use crate::quest_screen::{read, Watcher};
        let reward = ["Reaching Clearfell", "Take Renly's reward", "Treacherous Ground", "Kill the Devourer"];
        let without = ["Treacherous Ground", "Kill the Devourer"];
        let feed = |inner: &mut Inner, watcher: &mut Watcher, lines: &[&str], times: usize| {
            let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            for _ in 0..times {
                for c in watcher.frame(&read(&lines)) {
                    inner.apply_screen(&c.quest, &c.orders, &c.evidence, c.watched, c.gone);
                }
            }
        };
        let row = |inner: &Inner, id: &str| {
            let view = inner.view();
            let row = view.steps.iter().find(|s| s.id == id).unwrap().clone();
            (row.state, row.source)
        };
        let mut inner = playing();
        let mut watcher = Watcher::default();
        play(&mut inner, &[enter("G1_1"), enter("G1_town")]);
        feed(&mut inner, &mut watcher, &reward, 2);
        assert_eq!(inner.progress.completed["kill-bloated-miller"].source, "screen", "a state read is proof");
        assert_eq!(row(&inner, "talk-renly"), ("open".into(), None));
        // The quest's lines missing for three reads while the quest below still reads.
        let before = inner.progress.completed.clone();
        feed(&mut inner, &mut watcher, &without, 3);
        let talk = inner.progress.completed["talk-renly"].clone();
        assert_eq!((talk.source.as_str(), talk.quest_gone.as_deref()), (LIKELY, Some("TheMiller")));
        assert_eq!(row(&inner, "talk-renly"), ("done".into(), Some(LIKELY.into())), "the panel's \"done?\"");
        let new: Vec<&String> = inner.progress.completed.keys().filter(|id| !before.contains_key(*id)).collect();
        assert_eq!(new, ["talk-renly"], "nothing else ticked, nothing implied");
        assert!(inner.view().last_seen.is_none() && inner.view().changed_unseen, "no sighting of the player");
        assert!(inner.screen_watch().is_some(), "the tracker is still read for it");
        // The quest read again at its earlier state: the row is open as before, not held back.
        feed(&mut inner, &mut watcher, &reward, 2);
        assert_eq!(row(&inner, "talk-renly"), ("open".into(), None));
        assert!(inner.progress.dismissed.is_empty(), "the app's own tick: no hold");
        assert_eq!(inner.progress.completed["kill-bloated-miller"].source, "screen", "a proven row stays");
        // Gone again, then a click: confirmed, and the quest read again no longer opens it.
        feed(&mut inner, &mut watcher, &without, 3);
        assert_eq!(inner.progress.completed["talk-renly"].source, LIKELY);
        toggle(&inner.routes.clone(), &mut inner.progress, "talk-renly").unwrap();
        assert_eq!(inner.progress.completed["talk-renly"].source, "manual");
        feed(&mut inner, &mut watcher, &reward, 2);
        assert_eq!(inner.progress.completed["talk-renly"].source, "manual", "the player's tick");
        // A real completion read later proves a "probably done" row (the log's line would too).
        let mut inner = playing();
        let mut watcher = Watcher::default();
        play(&mut inner, &[enter("G1_1"), enter("G1_town")]);
        feed(&mut inner, &mut watcher, &reward, 2);
        feed(&mut inner, &mut watcher, &without, 3);
        assert_eq!(inner.progress.completed["talk-renly"].source, LIKELY);
        feed(&mut inner, &mut watcher, &["Reaching Clearfell", "Quest Complete", "Treacherous Ground", "Kill the Devourer"], 2);
        let talk = &inner.progress.completed["talk-renly"];
        assert_eq!((talk.source.as_str(), talk.quest_gone.as_deref()), ("screen", None), "the quest's completed state, read");
        // A row unticked by hand (the app's tick taken back) stays unticked.
        let mut inner = playing();
        let mut watcher = Watcher::default();
        play(&mut inner, &[enter("G1_1"), enter("G1_town")]);
        inner.progress.dismissed.insert("talk-renly".into());
        feed(&mut inner, &mut watcher, &reward, 2);
        feed(&mut inner, &mut watcher, &without, 3);
        assert_eq!(row(&inner, "talk-renly"), ("open".into(), None));
        // It survives a restart: the tick and the quest it waits for are saved.
        let saved: Completion = serde_json::from_str(&serde_json::to_string(&talk.clone()).unwrap()).unwrap();
        assert_eq!(saved, *talk);
        let likely = Completion { at: "now".into(), source: LIKELY.into(), evidence: String::new(), quest_gone: Some("TheMiller".into()) };
        assert_eq!(serde_json::from_str::<Completion>(&serde_json::to_string(&likely).unwrap()).unwrap(), likely);
        assert!(serde_json::from_str::<Completion>(r#"{"at":"a","source":"log","evidence":"e"}"#).unwrap().quest_gone.is_none(), "an older file");
    }

    /// Q1: "probably done" starts and ends a fight for a boss's own kill row only. A talk gone
    /// from the tracker during a fight leaves the fight on; a kill whose quest left the list
    /// (Krutog: no kill line, no later state) ends its fight as its proof did before, and the
    /// boss speaking again opens the row and resumes the fight.
    #[test]
    fn a_talk_probably_done_touches_no_fight() {
        let complete = BTreeSet::from([0]);
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2")]);
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Beira of the Rotten Pack", "Cold...");
        assert!(inner.apply_screen("TheMiller", &complete, "left the list", true, true));
        assert_eq!(inner.progress.completed["talk-renly"].source, LIKELY);
        assert!(!inner.settle_fight(), "Beira's fight goes on");
        assert_eq!(inner.fight.as_ref().unwrap().step, "kill-beira");
        assert!(!inner.progress.completed.contains_key("kill-beira"));
        // The talk "probably done" is no boss: a line by its NPC starts no fight and keeps the tick.
        let Inner { routes, progress, fight, .. } = &mut inner;
        *fight = None;
        progress.current_area = Some("G1_town".into());
        assert!(!hear_boss(routes, progress, fight, false, "Renly", "Welcome."));
        assert!(fight.is_none());
        assert_eq!(inner.progress.completed["talk-renly"].source, LIKELY);
        // A kill row: Krutog's quest leaves the list while he fights.
        let mut inner = playing();
        play(&mut inner, &[enter("G4_1_2")]);
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Krutog", "...");
        assert_eq!(fight.as_ref().unwrap().step, "kill-krutog");
        assert!(inner.apply_screen("Act4KillGoblinGiant", &complete, "left the list", true, true));
        assert_eq!(inner.progress.completed["kill-krutog"].source, LIKELY);
        assert!(inner.settle_fight(), "the kill row is ticked: the fight is over");
        let Inner { routes, progress, fight, .. } = &mut inner;
        assert!(hear_boss(routes, progress, fight, false, "Krutog", "..."), "he speaks: not dead");
        assert!(!inner.progress.completed.contains_key("kill-krutog"));
        assert_eq!(inner.fight.as_ref().unwrap().step, "kill-krutog");
        // Quiet for 30 s, then the quest gone again: the quiet boss's tick stays as it is.
        inner.fight.as_mut().unwrap().last_line = std::time::Instant::now() - FIGHT_QUIET - Duration::from_secs(1);
        assert!(inner.settle_fight());
        assert!(!inner.apply_screen("Act4KillGoblinGiant", &complete, "left the list", true, true), "already probably done");
        assert_eq!(inner.progress.completed["kill-krutog"].quest_gone, None);
    }

    #[test]
    fn every_screen_condition_names_real_tracker_lines() {
        // `load_routes` resolves each condition against data/quests/states.json and
        // panics on an unknown quest or line.
        let routes = load_routes();
        let count = routes.iter().flat_map(|r| &r.steps).filter(|s| !s.screen.is_empty()).count();
        assert!(count >= 100, "{count} steps read from the quest tracker");
    }

    #[test]
    fn miller_dialogue_is_not_completion_and_manual_completion_has_a_navigation_target() {
        let routes = load_routes();
        let mut progress = Progress::default();
        apply(&routes, &mut progress, "now", &LogEvent::ZoneEntered {
            area: "G1_1".into(), level: 1, seed: Some(7),
        });
        apply(&routes, &mut progress, "now", &LogEvent::Dialogue {
            speaker: "The Bloated Miller".into(), text: "Fight starts".into(),
        });
        assert!(!progress.completed.contains_key("kill-bloated-miller"));
        apply(&routes, &mut progress, "now", &LogEvent::Dialogue {
            speaker: "Mortimer".into(), text: "You there! Please, aid us!".into(),
        });
        assert!(!progress.completed.contains_key("kill-bloated-miller"));
        toggle(&routes, &mut progress, "kill-bloated-miller").unwrap();
        let step = routes[0].steps.iter().find(|s| s.id == "kill-bloated-miller").unwrap();
        let target = step.navigation_target.as_ref().unwrap();
        assert_eq!(target.area, "G1_1");
        assert_eq!(target.label, "The Bloated Miller");
        assert!(progress.completed.contains_key(&step.id));
    }

    #[test]
    fn parses_npc_dialogue_but_not_chat_or_system_lines() {
        let (_, event) = parse_line(&line("INFO", "Wounded Man: Reach... Clearfell... Find the Miller...")).unwrap();
        assert_eq!(
            event,
            LogEvent::Dialogue { speaker: "Wounded Man".into(), text: "Reach... Clearfell... Find the Miller...".into() }
        );
        assert!(parse_line(&line("INFO", "#Someone: Wounded Man: hi")).is_none());
        assert!(parse_line(&line("INFO", "&: GUILD UPDATE: hello")).is_none());
        assert!(parse_line(&line("INFO", "[SCENE] Set Source [The Riverbank]")).is_none());
        assert!(parse_line(&line("WARN", "Something: failed")).is_none());
        // The game's own "X: Y" lines, as in the owner's log: no one speaks there.
        for system in [
            "Successfully allocated passive skill id: projectiles15, name: Projectile Damage",
            "Successfully unallocated passive skill id: projectiles15, name: Projectile Damage",
            "Enumerated adapter: AMD Radeon RX 7900 XTX (RADV NAVI31)",
            "Enumerated device for adapter: AMD Radeon RX 7900 XTX (RADV NAVI31). Selected feature level: 49664.",
            "Tile hash: 1435737370",
            "Doodad hash: 1446108392",
            "Abnormal disconnect: An unexpected disconnection occurred.",
        ] {
            assert!(parse_line(&line("INFO", system)).is_none(), "{system}");
        }
        // NPCs of the owner's log, names with spaces too, still speak.
        for (speaker, said) in [("The Bloated Miller", "Saw you in half!"), ("Beira of the Rotten Pack", "Sleep in ice, wake in snow."), ("Una", "Please, take your time.")] {
            let (_, event) = parse_line(&line("INFO", &format!("{speaker}: {said}"))).unwrap();
            assert_eq!(event, LogEvent::Dialogue { speaker: speaker.into(), text: said.into() });
        }
        // No line a checklist waits for is taken for a system line.
        for step in load_routes().iter().flat_map(|r| &r.steps) {
            if let Some(Trigger::NpcLine { lines, .. }) = &step.trigger {
                assert!(lines.iter().all(|l| !is_system_line(&l.speaker, &l.text)), "{}", step.id);
            }
        }
    }

    fn feed(progress: &mut Progress, lines: &[String]) {
        let routes = load_routes();
        for l in lines {
            if let Some((ts, event)) = parse_line(l) {
                apply(&routes, progress, &ts, &event);
            }
        }
    }

    #[test]
    fn wounded_man_completes_only_on_his_last_line_in_the_riverbank() {
        let mut progress = Progress::default();
        feed(
            &mut progress,
            &[
                line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1"#),
                line("INFO", "Wounded Man: By the First Ones! You're alive!"),
            ],
        );
        assert!(!progress.completed.contains_key("talk-wounded-man"));
        feed(&mut progress, &[line("INFO", "Wounded Man: Reach... Clearfell... Find the Miller...")]);
        assert_eq!(progress.completed["talk-wounded-man"].source, "log");
    }

    #[test]
    fn mortimer_thanking_you_completes_the_miller() {
        let mut progress = Progress::default();
        feed(
            &mut progress,
            &[
                line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1"#),
                line("INFO", "Mortimer: You there! Please, aid us!"),
                line("INFO", "The Bloated Miller: Saw you in half!"),
                line("INFO", "The Bloated Miller: Die!"),
            ],
        );
        assert!(!progress.completed.contains_key("kill-bloated-miller"));
        feed(&mut progress, &[line("INFO", "Mortimer: Well done! Please come inside.")]);
        assert_eq!(progress.completed["kill-bloated-miller"].source, "log");
    }

    #[test]
    fn dialogue_outside_the_riverbank_does_not_count() {
        let mut progress = Progress::default();
        feed(
            &mut progress,
            &[
                line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1"#),
                line("DEBUG", r#"Generating level 15 area "G1_town" with seed 1"#),
                line("INFO", "Wounded Man: Reach... Clearfell... Find the Miller..."),
            ],
        );
        // Not ticked by the line (the town entry takes the step before it as done).
        assert_eq!(progress.completed["talk-wounded-man"].source, "implied");
        assert!(progress.completed.contains_key("enter-clearfell-encampment"));
    }

    #[test]
    fn the_checklist_follows_the_zone_and_zone_entries_tick() {
        let routes = load_routes();
        let ids: Vec<&str> = routes.iter().flat_map(|r| &r.steps).map(|s| s.id.as_str()).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "step ids are unique across checklists");

        let mut progress = Progress::default();
        feed(&mut progress, &[line("DEBUG", r#"Generating level 15 area "G1_town" with seed 1"#)]);
        assert_eq!(progress.shown_zone.as_deref(), Some("G1_town"));
        feed(&mut progress, &[line("DEBUG", r#"Generating level 2 area "G1_2" with seed 5"#)]);
        assert_eq!(progress.shown_zone.as_deref(), Some("G1_2"));
        assert!(progress.completed.contains_key("enter-clearfell"));
        feed(&mut progress, &[line("DEBUG", r#"Generating level 3 area "G1_3" with seed 6"#)]);
        // Mud Burrow has its own checklist.
        assert_eq!(progress.shown_zone.as_deref(), Some("G1_3"));
        assert_eq!(progress.current_area.as_deref(), Some("G1_3"));
        assert!(progress.completed.contains_key("enter-mud-burrow"));
        toggle(&routes, &mut progress, "kill-beira").unwrap();
        assert_eq!(progress.completed["kill-beira"].source, "manual");
    }

    #[test]
    fn every_act_one_zone_has_a_checklist_in_campaign_order() {
        let routes = load_routes();
        let zones: Vec<&str> = routes.iter().map(|r| r.zone.id.as_str()).collect();
        let act1 = [
            "G1_1", "G1_town", "G1_2", "G1_3", "G1_4", "G1_5", "G1_6", "G1_7", "G1_8", "G1_9", "G1_11", "G1_12",
            "G1_13_1", "G1_13_2", "G1_14", "G1_15", "G1_10",
        ];
        assert_eq!(zones[..act1.len()], act1);
        let mut progress = Progress::default();
        feed(&mut progress, &[line("DEBUG", r#"Generating level 4 area "G1_4" with seed 7"#)]);
        assert_eq!(progress.shown_zone.as_deref(), Some("G1_4"));
        feed(&mut progress, &[line("DEBUG", r#"Generating level 5 area "G1_5" with seed 8"#)]);
        // One step waits for the Red Vale's zone line (the waypoint detour there is gone).
        assert!(progress.completed.contains_key("enter-red-vale"));
        assert!(!progress.completed.contains_key("runic-seals"));
    }

    /// The Act 1 fast route (2026-11-13, R2): every pickup the fastest guide takes (GTD-video,
    /// GTD-build) is a route row, listed with "Optional content" off; what it skips is not a
    /// required row; a reward shows only where it is the reason for the row.
    #[test]
    fn act_one_is_the_fast_route() {
        let routes = load_routes();
        let step = |id: &str| routes.iter().flat_map(|r| &r.steps).find(|s| s.id == id);
        let text = |id: &str| step(id).unwrap().parts.iter().filter(|p| p.style.as_deref() != Some("reward")).map(|p| p.text.as_str()).collect::<String>();
        let reward = |id: &str| step(id).unwrap().parts.iter().find(|p| p.style.as_deref() == Some("reward")).map(|p| p.text.clone());
        let pickups = [
            ("abandoned-stash", "Skill Gem"), ("kill-areagne", "Support Gem"), ("kill-ervig", "Support Gem"),
            ("ancient-ruins", "Ring"), ("haunted-treasure", "Support Gem"), ("kill-crowbell", "2 Weapon Set Points"),
            ("small-ritual", "Support Gem"), ("kill-king-in-the-mists", "+30 Spirit"), ("finn-charm", "Charm"),
            ("crop-circle", "Skill Gem"), ("deliver-unas-lute", "2 Weapon Set Points"), ("smithing-tools", "Salvage Bench"),
            ("blacksmiths-chest", "Rune + Orb"), ("leitis-gem", "Skill Gem"), ("gallows-secret", "Support Gem"),
            ("kill-candlemass", "+20 Max Life"),
        ];
        for (id, gives) in pickups {
            let row = step(id).unwrap_or_else(|| panic!("{id}"));
            assert!(!row.optional, "{id} is a route row");
            assert_eq!(reward(id).as_deref(), Some(gives), "{id}");
        }
        // Skipped: the Mud Burrow, side content; gone: the ring's town trip and the talks.
        for id in ["enter-mud-burrow", "kill-devourer", "kill-gerung", "talk-delwyn", "forgotten-riches", "renly-support-gem"] {
            assert!(step(id).unwrap().optional, "{id} stays optional");
        }
        for id in [
            "town-talk-finn", "town-una-cemetery", "town-hooded-one", "town-talk-all", "grelwood-red-vale-wp",
            "hunting-grounds-town", "freythorn-wp", "farmlands-wp", "freythorn-to-farmlands", "ominous-altars",
        ] {
            assert!(step(id).is_none(), "{id} is dropped");
        }
        assert_eq!(text("kill-lachlann"), "Kill Lachlann, leave his ring");
        // Bosses killed on the way say what they give again (owner, 2026-12-04, after
        // Celteron's route: "it also says about skill gems, support gems"; decision 5 undone).
        for (id, gives) in [
            ("kill-beira", "+10% Cold Res"), ("kill-rust-king", "Skill Gem"), ("kill-lachlann", "Support Gem"),
            ("kill-draven", "Key Piece"), ("kill-asinia", "Key Piece"), ("kill-executioner", "Support Gem"),
        ] {
            assert_eq!(reward(id).as_deref(), Some(gives), "{id}");
        }
        // Outside Act 1: the letter pays the points, and the heart for Aggorat is a route row.
        assert_eq!(reward("deliver-lihl-lima-letter").as_deref(), Some("2 Weapon Set Points"));
        assert!(!step("deliver-lihl-lima-letter").unwrap().optional);
        assert_eq!(reward("fallen-dekhara"), None);
        assert!(!step("sacrificial-heart").unwrap().optional);
    }

    #[test]
    fn a_zone_entry_with_after_waits_for_that_step() {
        let route: Route = serde_json::from_str(
            r#"{"zone":{"id":"A","name":"A","level":1},"steps":[
                {"id":"detour","kind":"objective","parts":[],"trigger":{"type":"zoneEntered","area":"B"}},
                {"id":"move","kind":"objective","parts":[],"trigger":{"type":"zoneEntered","area":"B","after":"detour"}}
            ]}"#,
        )
        .unwrap();
        let routes = [route];
        let mut progress = Progress::default();
        let enter = |progress: &mut Progress, area: &str| {
            let (ts, event) = parse_line(&line("DEBUG", &format!(r#"Generating level 1 area "{area}" with seed 1"#))).unwrap();
            apply(&routes, progress, &ts, &event);
        };
        // The first entry ticks the detour only: `after` must be done before the entry.
        enter(&mut progress, "B");
        assert!(progress.completed.contains_key("detour"));
        assert!(!progress.completed.contains_key("move"));
        enter(&mut progress, "A");
        enter(&mut progress, "B");
        assert!(progress.completed.contains_key("move"));
    }

    #[test]
    fn events_read_unbound_are_judged_again_against_the_chosen_profile() {
        let route: Route = serde_json::from_str(
            r#"{"zone":{"id":"A","name":"A","level":1},"steps":[
                {"id":"detour","kind":"objective","parts":[],"trigger":{"type":"zoneEntered","area":"B"}},
                {"id":"move","kind":"objective","parts":[],"trigger":{"type":"zoneEntered","area":"B","after":"detour"}},
                {"id":"talk","kind":"objective","parts":[],"trigger":{"type":"npcLine","area":"B","after":"move","lines":[
                    {"speaker":"Una","text":"Hello."}]}}
            ]}"#,
        )
        .unwrap();
        let mut inner = Inner {
            routes: vec![route], progress: Progress::default(), characters: Default::default(),
            identity: Default::default(),
            log: LogStatus { connected: true, path: None, message: String::new() },
            save_path: None, skip_optional: false, quest_reading: crate::quest_screen::READS, fight: None,
            in_zone: false, saved_at: Default::default(), session: Default::default(), problems: Default::default(),
        };
        // The hero did the detour last login.
        inner.characters.select(&mut inner.progress, "Hero", false).unwrap();
        enter_zone(&inner.routes, &mut inner.progress, "B");
        enter_zone(&inner.routes, &mut inner.progress, "A");
        inner.characters.new_session(&mut inner.progress, Some("login-2".into()));
        // A new login enters B and hears Una before the character is known (as `process` does).
        let events = [
            LogEvent::ZoneEntered { area: "B".into(), level: 1, seed: None },
            LogEvent::Dialogue { speaker: "Una".into(), text: "Hello.".into() },
        ];
        for event in events {
            let area = inner.progress.current_area.clone();
            inner.characters.unbound.push(("t".into(), event.clone(), area));
            apply(&inner.routes, &mut inner.progress, "t", &event);
        }
        assert!(!inner.progress.completed.contains_key("move"), "judged against no earlier ticks");
        inner.characters.select(&mut inner.progress, "Hero", false).unwrap();
        assert!(replay_unbound(&mut inner));
        assert!(inner.progress.completed.contains_key("move"), "the hero's detour counts");
        assert!(inner.progress.completed.contains_key("talk"));
        assert_eq!(inner.progress.current_area.as_deref(), Some("B"));
        assert!(inner.characters.unbound.is_empty());
        assert!(inner.characters.profiles["Hero"].completed.contains_key("talk"), "saved in the profile");
    }

    fn one_route(steps: &str) -> [Route; 1] {
        [serde_json::from_str(&format!(r#"{{"zone":{{"id":"A","name":"A","level":1}},"steps":[{steps}]}}"#)).unwrap()]
    }

    fn say(routes: &[Route], progress: &mut Progress, speaker: &str, text: &str) {
        apply(routes, progress, "now", &LogEvent::Dialogue { speaker: speaker.into(), text: text.into() });
    }

    fn enter_zone(routes: &[Route], progress: &mut Progress, area: &str) {
        apply(routes, progress, "now", &LogEvent::ZoneEntered { area: area.into(), level: 1, seed: None });
    }

    #[test]
    fn an_npc_line_trigger_takes_any_of_several_lines() {
        let routes = one_route(
            r#"{"id":"kill","kind":"objective","parts":[],"trigger":{"type":"npcLine","area":"A","lines":[
                {"speaker":"Boss","text":"I fall..."},
                {"speaker":"Boss","text":"It ends..."},
                {"speaker":"Guard","text":"The beast is dead!"}]}}"#,
        );
        for (speaker, text) in [("Boss", "It ends..."), ("Guard", "The beast is dead!")] {
            let mut progress = Progress::default();
            enter_zone(&routes, &mut progress, "A");
            say(&routes, &mut progress, "Guard", "It ends...");
            assert!(!progress.completed.contains_key("kill"), "the text of one line with the speaker of another");
            say(&routes, &mut progress, speaker, text);
            assert_eq!(progress.completed["kill"].evidence, format!("{speaker}: {text}"));
        }
        // Bound to its zone like the one-line form.
        let mut progress = Progress::default();
        enter_zone(&routes, &mut progress, "B");
        say(&routes, &mut progress, "Boss", "It ends...");
        assert!(!progress.completed.contains_key("kill"));
    }

    #[test]
    fn an_npc_line_with_after_waits_for_that_step() {
        let routes = one_route(
            r#"{"id":"first","kind":"objective","parts":[],"trigger":{"type":"npcLine","area":"A","speaker":"Una","text":"Thank you."}},
               {"id":"second","kind":"objective","parts":[],"trigger":{"type":"npcLine","area":"A","speaker":"Una","text":"Thank you.","after":"first"}}"#,
        );
        let mut progress = Progress::default();
        enter_zone(&routes, &mut progress, "A");
        // The line that ticks `first` doesn't also tick `second`.
        say(&routes, &mut progress, "Una", "Thank you.");
        assert!(progress.completed.contains_key("first"));
        assert!(!progress.completed.contains_key("second"));
        say(&routes, &mut progress, "Una", "Thank you.");
        assert!(progress.completed.contains_key("second"));
    }

    #[test]
    fn npc_lines_compare_in_their_shown_form() {
        assert_eq!(shown_text("My home died with my <i>{akhara}. Already"), "My home died with my akhara. Already");
        assert_eq!(shown_text("Something's wrong. <continue>Something's off.\r\n\r\nGo."), "Something's wrong. Something's off. Go.");
        assert_eq!(shown_text("  All we wanted...\t"), "All we wanted...");
        assert_eq!(shown_text("\u{a0}Yep.<br/>All good."), "Yep. All good.");
        assert_eq!(shown_text("a < b"), "a < b");
        let routes = one_route(
            r#"{"id":"talk","kind":"objective","parts":[],"trigger":{"type":"npcLine","area":"A","speaker":"Jun","text":"My home died with my <i>{akhara}.\r\n<continue>Go."}}"#,
        );
        for logged in ["My home died with my akhara. Go.", "My home died with my <i>{akhara}.  Go."] {
            let mut progress = Progress::default();
            enter_zone(&routes, &mut progress, "A");
            say(&routes, &mut progress, "Jun", logged);
            assert!(progress.completed.contains_key("talk"), "{logged}");
        }
    }

    #[test]
    fn a_malformed_npc_line_trigger_does_not_load() {
        let parse = |trigger: &str| serde_json::from_str::<Trigger>(trigger).map(|_| ());
        assert!(parse(r#"{"type":"npcLine","area":"A","speaker":"S","text":"T"}"#).is_ok());
        assert!(parse(r#"{"type":"npcLine","area":"A","lines":[{"speaker":"S","text":"T"}],"after":"x"}"#).is_ok());
        assert!(parse(r#"{"type":"npcLine","area":"A"}"#).is_err(), "no line");
        assert!(parse(r#"{"type":"npcLine","area":"A","speaker":"S"}"#).is_err(), "no text");
        assert!(parse(r#"{"type":"npcLine","area":"A","lines":[]}"#).is_err(), "empty lines");
        assert!(
            parse(r#"{"type":"npcLine","area":"A","speaker":"S","text":"T","lines":[{"speaker":"S","text":"U"}]}"#).is_err(),
            "both forms"
        );
        assert!(parse(r#"{"type":"npcLine","area":"A","speaker":"S","texts":["T"]}"#).is_err(), "unknown field");
        assert!(
            parse(r#"{"type":"npcLine","area":"A","lines":[{"speaker":"S","text":"T","kind":"bark"}]}"#).is_err(),
            "unknown field in a line"
        );
        assert!(parse(r#"{"type":"npcLine","area":"A","lines":[{"speaker":"S","text":""}]}"#).is_err(), "empty text");
        assert!(parse(r#"{"type":"npcLine","area":"A","lines":[{"speaker":" ","text":"T"}]}"#).is_err(), "empty speaker");
        assert!(parse(r#"{"type":"npcLine","area":"A","speaker":"S","text":"<continue>"}"#).is_err(), "text empty when shown");
        assert!(parse(r#"{"type":"zoneEntered","area":"A","after":"x"}"#).is_ok());
    }

    #[test]
    fn game_data_triggers_tick_their_step_in_its_zone_only() {
        let routes = load_routes();
        // The first line of a shipped trigger, as the log would show it.
        let line_of = |id: &str| {
            let step = routes.iter().flat_map(|r| &r.steps).find(|s| s.id == id).unwrap();
            match &step.trigger {
                Some(Trigger::NpcLine { lines, .. }) => (lines[0].speaker.clone(), lines[0].text.clone()),
                other => panic!("{id}: {other:?}"),
            }
        };
        let run = |area: &str, id: &str| {
            let (speaker, text) = line_of(id);
            let mut progress = Progress::default();
            enter_zone(&routes, &mut progress, area);
            let before = progress.completed.clone();
            say(&routes, &mut progress, &speaker, &text);
            // What the line ticked (zone entries tick steps of their own).
            progress
                .completed
                .iter()
                .filter(|(k, c)| !before.contains_key(*k) && c.source == "log")
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(line_of("kill-lachlann"), ("Lachlann of Endless Lament".into(), "Together... at last...".into()));
        assert_eq!(run("G1_7", "kill-lachlann"), ["kill-lachlann"]);
        assert!(run("G1_8", "kill-lachlann").is_empty());
        assert_eq!(run("G1_12", "kill-king-in-the-mists"), ["kill-king-in-the-mists"]);
        assert!(run("G1_town", "kill-king-in-the-mists").is_empty());
    }

    #[test]
    fn every_after_names_another_step() {
        let routes = load_routes();
        let ids: BTreeSet<&str> = routes.iter().flat_map(|r| &r.steps).map(|s| s.id.as_str()).collect();
        for step in routes.iter().flat_map(|r| &r.steps) {
            let after = match &step.trigger {
                Some(Trigger::NpcLine { after, .. }) | Some(Trigger::ZoneEntered { after, .. }) => after,
                None => continue,
            };
            if let Some(after) = after {
                assert!(ids.contains(after.as_str()), "{}: after {after}", step.id);
                assert_ne!(after, &step.id, "{}: after itself", step.id);
            }
        }
    }

    /// The pairs of rows one log event cannot tell apart (the class check below). A zone entry
    /// ticks only rows of the list of the zone the player left, and of one list only the last
    /// row whose `after` holds (`apply`). So two zone entries into the same area clash when
    /// their lists belong to the same zone (one list, or two lists of one zone) and the later
    /// has no `after`, or the earlier's: it would always win and the earlier never tick (the
    /// Grelwood's "Red Vale WP, return" on v0.1.118). A detour that returns is no exception
    /// (R-F4 of 2026-11-13). Two NPC-line triggers of one list sharing a line, the same.
    /// Read from the route files as written.
    fn clashes(files: &[(String, serde_json::Value)]) -> Vec<String> {
        use serde_json::Value;
        let steps = |file: &Value| file["steps"].as_array().cloned().unwrap_or_default();
        let lines = |step: &Value| -> BTreeSet<(String, String)> {
            let trigger = &step["trigger"];
            let mut set: BTreeSet<(String, String)> = trigger["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| (shown_text(l["speaker"].as_str().unwrap()), shown_text(l["text"].as_str().unwrap())))
                .collect();
            if let (Some(speaker), Some(text)) = (trigger["speaker"].as_str(), trigger["text"].as_str()) {
                set.insert((shown_text(speaker), shown_text(text)));
            }
            set
        };
        // Every step with a trigger, with its file and the zone whose list holds it, in order.
        let all: Vec<(&str, &str, Value)> = files
            .iter()
            .flat_map(|(name, file)| {
                let zone = file["zone"]["id"].as_str().unwrap();
                steps(file).into_iter().map(move |s| (name.as_str(), zone, s))
            })
            .filter(|(_, _, s)| s["trigger"]["area"].is_string())
            .collect();
        let mut clashes = Vec::new();
        for (i, (file, zone, earlier)) in all.iter().enumerate() {
            let (kind, area) = (earlier["trigger"]["type"].as_str(), earlier["trigger"]["area"].as_str().unwrap());
            for (other, other_zone, later) in &all[i + 1..] {
                if other_zone != zone || later["trigger"]["type"].as_str() != kind || later["trigger"]["area"].as_str() != Some(area) {
                    continue;
                }
                // One event ticks the last row whose `after` holds: the later needs an `after`
                // of its own, or it always wins and the earlier never ticks.
                let (first, second) = (earlier["trigger"]["after"].as_str(), later["trigger"]["after"].as_str());
                let apart = second.is_some() && second != first;
                let same_event = match kind {
                    Some("zoneEntered") => !apart,
                    Some("npcLine") => !apart && file == other && !lines(earlier).is_disjoint(&lines(later)),
                    _ => false,
                };
                if same_event {
                    clashes.push(format!("{file}/{other}: {} and {} ({area})", earlier["id"], later["id"]));
                }
            }
        }
        clashes
    }

    fn route_files() -> Vec<(String, serde_json::Value)> {
        crate::bundle::ROUTES.iter().map(|(name, json)| (name.to_string(), serde_json::from_str(json).unwrap())).collect()
    }

    /// The class check of the levelling build (2026-11-13, R0): no log event may tick two
    /// steps of one zone's list. On v0.1.118 the Grelwood's "Red Vale WP, return" and "Enter
    /// The Red Vale" both ticked on the first Red Vale entry, so the visit between them could
    /// never show (Areagne with it). Planted pairs show the check catches the kind.
    #[test]
    fn no_log_event_ticks_two_steps_of_one_list() {
        let clashes_now = clashes(&route_files());
        assert!(clashes_now.is_empty(), "one event ticks both:\n{}", clashes_now.join("\n"));
        let file = |zone: &str, steps: &str| {
            serde_json::from_str::<serde_json::Value>(&format!(r#"{{"zone":{{"id":"{zone}"}},"steps":[{steps}]}}"#)).unwrap()
        };
        let entry = |id: &str, area: &str, after: Option<&str>| {
            let after = after.map_or(String::new(), |a| format!(r#","after":"{a}""#));
            format!(r#"{{"id":"{id}","trigger":{{"type":"zoneEntered","area":"{area}"{after}}}}}"#)
        };
        // One list: the Grelwood's old pair.
        let one = [("a".to_string(), file("A", &format!("{},{}", entry("wp", "B", None), entry("enter", "B", None))))];
        assert_eq!(clashes(&one).len(), 1);
        // The later waits for the earlier: fine.
        let ordered = [("a".to_string(), file("A", &format!("{},{}", entry("wp", "B", None), entry("enter", "B", Some("wp")))))];
        assert!(clashes(&ordered).is_empty());
        // Two lists of one zone, each with an entry into B that one entry from A matches.
        let two = [("a".to_string(), file("A", &entry("first", "B", None))), ("a2".to_string(), file("A", &entry("second", "B", None)))];
        assert_eq!(clashes(&two), ["a/a2: \"first\" and \"second\" (B)"]);
        // A detour that returns is no exception (R-F4): with no `after` the later always wins.
        let detour = format!(r#"{{"id":"wp","returns":true,"trigger":{{"type":"zoneEntered","area":"B"}}}},{}"#, entry("enter", "B", None));
        assert_eq!(clashes(&[("a".to_string(), file("A", &detour))]).len(), 1);
        // Two lists of different zones: an entry from one zone ticks only its own list.
        let apart = [("a".to_string(), file("A", &entry("from-a", "T", None))), ("c".to_string(), file("C", &entry("from-c", "T", None)))];
        assert!(clashes(&apart).is_empty());
    }

    /// R-F2: the Farmlands entered before Freythorn: back in the Hunting Grounds, Crowbell, the
    /// ritual and "Enter Freythorn" are still listed (nothing implies a zone entry).
    #[test]
    fn an_unfinished_visit_stays_listed_with_a_later_one() {
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_11", 0);
        shows(&mut inner, "G1_11", &HUNTING_FIRST, &HUNTING_FIRST_ALL);
        play(&mut inner, &[enter("G1_13_1")]);
        assert!(!inner.progress.completed.contains_key("hunting-grounds-to-freythorn"));
        let mut back: Vec<&str> = HUNTING_FIRST.to_vec();
        back.push("enter-ogham-farmlands");
        shows(&mut inner, "G1_11", &back, &[]);
        assert_eq!(inner.view().steps.iter().find(|s| s.id == "kill-crowbell").unwrap().state, "manual", "open");
        // Then Freythorn and back: both visits finished, the last is listed.
        play(&mut inner, &[enter("G1_12"), enter("G1_11")]);
        assert_eq!(rows(&inner, false), ["kill-crowbell", "enter-ogham-farmlands"], "Crowbell lives: rule 6");
    }

    /// R-F2: the caravan's list out of order (Keth before the Mastodon Badlands): no required
    /// row is lost; the visit for the Valley of the Titans lists the skipped one's rows too.
    #[test]
    fn the_caravan_out_of_order_loses_no_required_row() {
        let mut inner = playing();
        let caravan = inner.routes.iter().find(|r| r.zone.id == "G2_town").unwrap().clone();
        for area in ["G2_1", "G2_town", "G2_3a", "G2_town", "G2_10_1", "G2_town", "G2_2", "G2_town", "G2_4_1", "G2_town"] {
            play(&mut inner, &[enter(area)]);
        }
        assert_eq!(inner.progress.completed["travel-keth"].source, "log");
        assert!(!inner.progress.completed.contains_key("travel-mastodon-badlands"));
        let listed: BTreeSet<String> = rows(&inner, false).into_iter().collect();
        let visits = caravan.visits();
        let shown = inner.view().visit;
        for (step, visit) in caravan.steps.iter().zip(visits) {
            let required = step.kind == "objective" && !step.optional;
            if required && visit < shown && !inner.progress.completed.contains_key(&step.id) {
                assert!(listed.contains(&step.id), "{} (visit {visit}) lost; listed {listed:?}", step.id);
            }
        }
        assert!(listed.contains("travel-mastodon-badlands") && listed.contains("travel-valley-titans"), "{listed:?}");
    }

    /// R-F6: a start in the middle of an act. First seen in the Red Vale (where from is not
    /// known), then back in the Grelwood: the seals visit, not the first visit's rows. And
    /// the Red Vale reached by waypoint from town, then the Grelwood on foot: coming in from
    /// the Red Vale proves the Grelwood's way there was taken.
    #[test]
    fn coming_back_from_a_zone_proves_its_exit() {
        let seals = ["kill-areagne", "runic-seals", "grelwood-portal-town"]; // Areagne lives: rule 6
        let mut inner = playing();
        play(&mut inner, &[enter("G1_5")]);
        assert_eq!(inner.progress.completed["enter-red-vale"].source, "implied", "where from is not known");
        shows(&mut inner, "G1_4", &seals, &[]);
        let mut inner = playing();
        play(&mut inner, &[enter("G1_town"), enter("G1_5")]);
        assert!(!inner.progress.completed.contains_key("enter-red-vale"), "not from the Grelwood");
        shows(&mut inner, "G1_4", &seals, &[]);
        assert_eq!(inner.progress.completed["enter-red-vale"].evidence, "Came back from G1_5");
        // Seen leaving for the Red Vale and walking back (Areagne skipped): the first visit.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2"), enter("G1_4"), enter("G1_5")]);
        shows(&mut inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
    }

    /// P1 (fix pass 2): which rows the app ticked since the player entered this zone. A detour
    /// that returns ticks its row by the entry back: that proves nothing about this zone.
    #[test]
    fn ticked_here_is_what_the_app_ticked_since_the_entry() {
        let here = |inner: &Inner| -> Vec<String> {
            inner.view().steps.iter().filter(|s| s.ticked_here).map(|s| s.id.clone()).collect()
        };
        // The Grelwood, the Grim Tangle found first and back: its row ticked by the entry back,
        // Una implied by it; neither made here.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2"), enter("G1_4"), enter("G1_6"), enter("G1_4")]);
        assert_eq!(inner.progress.completed["grelwood-grim-tangle-wp"].source, "log");
        assert_eq!(inner.progress.completed["grelwood-talk-una"].source, "implied");
        assert!(here(&inner).is_empty(), "{:?}", here(&inner));
        // The Riverbank: the Miller's kill line is made here, and the talk it implies too.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_1"), npc("Mortimer", "Well done! Please come inside.")]);
        assert_eq!(inner.progress.completed["talk-wounded-man"].source, "implied");
        assert_eq!(here(&inner), ["talk-wounded-man", "kill-bloated-miller"]);
        // An app start in the zone (`restore_live_context`): the ticks of the lines read before
        // are not made here.
        let mut restarted = playing();
        play(&mut restarted, &[enter("G1_1"), npc("Mortimer", "Well done! Please come inside.")]);
        restarted.entered_zone("G1_1".into());
        assert!(here(&restarted).is_empty());
        // Unticked by a click: out; ticked by a click: not the app's.
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-bloated-miller").unwrap();
        assert_eq!(here(&inner), ["talk-wounded-man"]);
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-bloated-miller").unwrap();
        assert_eq!(here(&inner), ["talk-wounded-man"]);
        // Leaving and entering again: nothing.
        play(&mut inner, &[enter("G1_town"), enter("G1_1")]);
        assert!(here(&inner).is_empty(), "{:?}", here(&inner));
        // A login: nothing.
        play(&mut inner, &[npc("Mortimer", "Well done! Please come inside.")]);
        play(&mut inner, &[line("INFO", "Async connecting to mil.login.pathofexile2.com:21270")]);
        assert!(here(&inner).is_empty());
        // A boss gone "probably done" here.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2")]);
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Beira of the Rotten Pack", "Cold...");
        inner.fight.as_mut().unwrap().last_line = std::time::Instant::now() - FIGHT_QUIET - Duration::from_secs(1);
        assert!(inner.settle_fight());
        assert_eq!(inner.progress.completed["kill-beira"].source, LIKELY);
        assert_eq!(here(&inner), ["kill-beira"]);
    }

    /// X1, X5 (the way, fix passes 1 and 3): where the player was last seen in this stay
    /// (`TrackerView::last_seen`): the row last ticked by an observation at that moment (a log
    /// line, a watched change on the quest tracker) or by hand (`last_seen_by_hand`, v0.1.136),
    /// by time, not route order. Any other change of a row of this zone (an untick, a "likely"
    /// kill, a map tick, a catch-up reading, implied ticks alone) leaves it unknown
    /// (`TrackerView::changed_unseen`) until the next observation or tick by hand; an entry
    /// starts all three afresh.
    #[test]
    fn where_the_game_last_saw_the_player_and_when_that_is_lost() {
        let seen = |inner: &Inner| inner.view().last_seen;
        let unseen = |inner: &Inner| inner.view().changed_unseen;
        let hand = |inner: &Inner| inner.view().last_seen_by_hand;
        // A click as the app makes it (main.rs, toggle_step).
        let click = |inner: &mut Inner, id: &str| inner.click(id).unwrap();
        let tick = |inner: &mut Inner, id: &str, source: &str| {
            inner.progress.completed.insert(id.into(), Completion { at: "now".into(), source: source.into(), evidence: String::new(), quest_gone: None });
        };
        // The Riverbank: nothing changed at the entry; the Wounded Man's line, then the Miller's.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_1")]);
        assert_eq!((seen(&inner), unseen(&inner)), (None, false), "just entered: at the entrance");
        play(&mut inner, &[npc("Wounded Man", "Reach... Clearfell... Find the Miller...")]);
        assert_eq!(seen(&inner).as_deref(), Some("talk-wounded-man"));
        play(&mut inner, &[npc("Mortimer", "Well done! Please come inside.")]);
        assert_eq!((seen(&inner).as_deref(), unseen(&inner)), (Some("kill-bloated-miller"), false));
        // The Miller's line alone: the talk it implies comes with the observation.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_1"), npc("Mortimer", "Well done! Please come inside.")]);
        assert_eq!(inner.progress.completed["talk-wounded-man"].source, "implied");
        assert_eq!((seen(&inner).as_deref(), unseen(&inner)), (Some("kill-bloated-miller"), false));
        // The quest tracker: a watched change is an observation.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_1")]);
        assert!(inner.apply_screen("TheMiller", &BTreeSet::from([3]), "tracker", true, false));
        assert_eq!((seen(&inner).as_deref(), unseen(&inner)), (Some("kill-bloated-miller"), false), "a watched change");
        // A catch-up (the first reading after a start or a switch, or after a gap) ticks the row
        // but leaves no position, not even the place seen before.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_1"), npc("Wounded Man", "Reach... Clearfell... Find the Miller...")]);
        assert!(inner.apply_screen("TheMiller", &BTreeSet::from([3]), "tracker", false, false));
        assert_eq!(inner.progress.completed["kill-bloated-miller"].source, "screen");
        assert!(unseen(&inner), "a catch-up reading");
        play(&mut inner, &[line("INFO", "a chat line")]);
        assert!(unseen(&inner), "a log line that ticks nothing changes nothing");
        // The Cemetery: a tick by hand is where the player says they are; the gate's line is the
        // game's again; then a map tick, the kill line.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_6"), enter("G1_7")]);
        assert!(!hand(&inner));
        click(&mut inner, "ancient-ruins");
        assert_eq!((seen(&inner).as_deref(), hand(&inner), unseen(&inner)), (Some("ancient-ruins"), true, false), "a tick by hand");
        click(&mut inner, "talk-lachlann");
        assert_eq!((seen(&inner).as_deref(), hand(&inner)), (Some("talk-lachlann"), true), "the last one ticked, though earlier in the route");
        click(&mut inner, "talk-lachlann");
        assert_eq!((seen(&inner), hand(&inner), unseen(&inner)), (None, false, true), "unticked again: unknown, not back at the sarcophagus");
        play(&mut inner, &[npc("Lachlann the Lost", "At last! It's open! Praise the First Ones!")]);
        assert_eq!((seen(&inner).as_deref(), hand(&inner), unseen(&inner)), (Some("memorial-gate"), false, false), "the next log tick");
        tick(&mut inner, "ancient-ruins", "map");
        assert!(unseen(&inner), "a map tick");
        play(&mut inner, &[npc("Lachlann of Endless Lament", "Together... at last...")]);
        assert_eq!((seen(&inner).as_deref(), unseen(&inner)), (Some("kill-lachlann"), false));
        // Out of order: the Crowbell (later in the route) seen first, the ritual after: by time.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_11")]);
        tick(&mut inner, "kill-crowbell", "screen");
        inner.look(true, None);
        tick(&mut inner, "small-ritual", "log");
        inner.look(true, None);
        assert_eq!(seen(&inner).as_deref(), Some("small-ritual"), "the last by time, not by route order");
        // Implied ticks alone, a click: unknown until the next observation.
        tick(&mut inner, "talk-delwyn", "implied");
        inner.look(true, None);
        assert!(unseen(&inner), "implied ticks without an observation");
        tick(&mut inner, "hunting-grounds-waypoint", "log");
        inner.look(true, None);
        assert_eq!((seen(&inner).as_deref(), unseen(&inner)), (Some("hunting-grounds-waypoint"), false));
        click(&mut inner, "kill-crowbell");
        assert!(!inner.progress.completed.contains_key("kill-crowbell"));
        assert_eq!((seen(&inner).as_deref(), unseen(&inner)), (Some("hunting-grounds-waypoint"), true), "an untick: where the player stands is not known");
        // A tick the log made, unticked and ticked again by hand: the hand's. (The ritual, with
        // no row ticked here after it; the waypoint, walked past, would leave the position as it
        // is: T1, `a_row_ticked_by_hand_to_clear_it_is_not_where_the_player_stands`.)
        click(&mut inner, "small-ritual");
        click(&mut inner, "small-ritual");
        assert_eq!((seen(&inner).as_deref(), hand(&inner), unseen(&inner)), (Some("small-ritual"), true, false));
        click(&mut inner, "hunting-grounds-waypoint");
        click(&mut inner, "hunting-grounds-waypoint");
        assert_eq!((seen(&inner).as_deref(), hand(&inner), unseen(&inner)), (Some("small-ritual"), true, true), "walked past: unticked is unknown, ticked again moves nothing");
        // A "likely" kill: Clearfell's Beira gone quiet. The click that confirms it is a tick by
        // hand at her place.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2")]);
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Beira of the Rotten Pack", "Cold...");
        inner.fight.as_mut().unwrap().last_line = std::time::Instant::now() - FIGHT_QUIET - Duration::from_secs(1);
        assert!(inner.settle_fight());
        assert_eq!((seen(&inner), unseen(&inner)), (None, true), "a likely kill");
        click(&mut inner, "kill-beira");
        assert_eq!(inner.progress.completed["kill-beira"].source, "manual");
        assert_eq!((seen(&inner).as_deref(), hand(&inner), unseen(&inner)), (Some("kill-beira"), true, false), "confirmed by hand");
        // A tick by hand in another zone's list changes nothing here.
        click(&mut inner, "talk-lachlann");
        assert_eq!((seen(&inner).as_deref(), hand(&inner)), (Some("kill-beira"), true));
        // An entry starts afresh; so does a login.
        play(&mut inner, &[enter("G1_town"), enter("G1_2")]);
        assert_eq!((seen(&inner), unseen(&inner)), (None, false), "entered again");
        tick(&mut inner, "abandoned-stash", "manual");
        play(&mut inner, &[line("INFO", "Async connecting to mil.login.pathofexile2.com:21270")]);
        assert_eq!((seen(&inner), unseen(&inner)), (None, false), "a login: nothing known");
        // A tick made by the entry itself: the Grim Tangle's waypoint grab, back in the Grelwood.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2"), enter("G1_4"), enter("G1_6"), enter("G1_4")]);
        assert_eq!(inner.progress.completed["grelwood-grim-tangle-wp"].source, "log");
        assert_eq!((seen(&inner), unseen(&inner)), (None, false), "the entry's own tick");
    }

    /// T1: the rows walked past are decided here (`passed`) as the page decides them
    /// (`passedSteps`): both give the answers of `passed-cases.json`
    /// (`scripts/checklist.test.mjs` reads the same file).
    #[test]
    fn the_rows_walked_past_are_the_pages() {
        let cases: serde_json::Value = serde_json::from_str(include_str!("passed-cases.json")).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() >= 8);
        for case in cases {
            let rows: Vec<(&str, RowFacts)> = case["rows"].as_array().unwrap().iter().map(|row| {
                let flag = |name: &str, missing: bool| row.get(name).map_or(missing, |v| v.as_bool().unwrap());
                let facts = RowFacts::new(row["kind"].as_str().unwrap(), row["state"].as_str().unwrap(), flag("tracked", true), flag("carried", false), flag("tickedHere", false));
                (row["id"].as_str().unwrap(), facts)
            }).collect();
            let expected: Vec<&str> = case["passed"].as_array().unwrap().iter().map(|id| id.as_str().unwrap()).collect();
            assert_eq!(passed(rows.into_iter()), expected, "{}", case["name"]);
        }
    }

    /// T1 (council F7): a row ticked by hand is where the player stands (v0.1.136), but not a
    /// row ticked to clear it: one walked past (`passed`) or carried from an earlier visit.
    /// There the position stays as it was. A row still ahead moves it, as before.
    #[test]
    fn a_row_ticked_by_hand_to_clear_it_is_not_where_the_player_stands() {
        let at = |inner: &Inner| {
            let view = inner.view();
            (view.last_seen, view.last_seen_by_hand, view.changed_unseen)
        };
        // The Cemetery: the Mausoleum and the Tomb done, back in the Cemetery.
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_7", 0);
        play(&mut inner, &[enter("G1_7"), enter("G1_8"), enter("G1_7"), enter("G1_9"), enter("G1_7")]);
        assert!(inner.progress.completed.contains_key("enter-mausoleum") && inner.progress.completed.contains_key("enter-tomb"));
        assert!(!inner.progress.completed.contains_key("ancient-ruins"));
        // Just back from the Tomb nothing was ticked in this stay (the Tomb's tick was made by
        // the entry into the Tomb): no row is passed, the Sarcophagus is to do now, as the page
        // has it ("the Cemetery back from the Mausoleum: the ring is not passed and is now").
        assert_eq!(at(&inner), (None, false, false));
        assert!(inner.stands_at("ancient-ruins"));
        // The gate opens (the log): the game sees the player there, and the Sarcophagus, a
        // click-only row before it, is walked past.
        play(&mut inner, &[npc("Lachlann the Lost", "At last! It's open! Praise the First Ones!")]);
        let at_the_gate = (Some("memorial-gate".to_string()), false, false);
        assert_eq!(at(&inner), at_the_gate);
        assert!(!inner.stands_at("ancient-ruins"));
        // Ticked by hand to clear it: ticked, and the position is the gate's still, seen by the
        // game, with nothing "changed unseen"; the next log lines leave it so.
        inner.click("ancient-ruins").unwrap();
        assert_eq!(inner.progress.completed["ancient-ruins"].source, "manual");
        assert_eq!(at(&inner), at_the_gate);
        play(&mut inner, &[npc("Somebody", "Nothing of note.")]);
        assert_eq!(at(&inner), at_the_gate);
        // A row still ahead ticked by hand is where the player stands, as before.
        assert!(inner.stands_at("kill-lachlann"));
        inner.click("kill-lachlann").unwrap();
        assert_eq!(at(&inner), (Some("kill-lachlann".to_string()), true, false));

        // A position by hand stays as well: the same stay, Lachlann ticked by hand first, the
        // Sarcophagus cleared after.
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_7", 0);
        play(&mut inner, &[enter("G1_7"), npc("Lachlann the Lost", "At last! It's open! Praise the First Ones!")]);
        inner.click("kill-lachlann").unwrap();
        let at_lachlann = (Some("kill-lachlann".to_string()), true, false);
        assert_eq!(at(&inner), at_lachlann);
        inner.click("ancient-ruins").unwrap();
        assert_eq!(at(&inner), at_lachlann);

        // A row carried from an earlier visit: Crowbell, alive, back in the Hunting Grounds
        // after Freythorn. Ticked by hand, the position stays unknown as it was (the entrance).
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_11", 0);
        play(&mut inner, &[enter("G1_11"), enter("G1_13_1"), enter("G1_12"), enter("G1_11")]);
        assert_eq!(rows(&inner, false), ["kill-crowbell", "enter-ogham-farmlands"]);
        assert!(inner.view().steps.iter().any(|s| s.id == "kill-crowbell" && s.carried));
        assert!(!inner.stands_at("kill-crowbell"));
        inner.click("kill-crowbell").unwrap();
        assert!(inner.progress.completed.contains_key("kill-crowbell"));
        assert_eq!(at(&inner), (None, false, false));
        // An untick is no position, as before: where the player is is unknown.
        inner.click("kill-crowbell").unwrap();
        assert_eq!(at(&inner), (None, false, true));
    }

    /// R2 (fix pass 1): the page learns which rows are carried from another visit (rules 5 and
    /// 6), so a later tick does not grey them as walked past.
    #[test]
    fn carried_rows_are_marked() {
        let carried = |inner: &Inner| -> Vec<String> {
            inner.view().steps.iter().filter(|s| s.carried).map(|s| s.id.clone()).collect()
        };
        // Areagne alive, carried with the seals visit; the seals row is the visit's own.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_5")]);
        shows(&mut inner, "G1_4", &SEALS, &[]);
        assert_eq!(carried(&inner), ["kill-areagne"]);
        // Crowbell alive, back in the Hunting Grounds after Freythorn.
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_11", 0);
        play(&mut inner, &[enter("G1_11"), enter("G1_13_1"), enter("G1_12"), enter("G1_11")]);
        assert_eq!(rows(&inner, false), ["kill-crowbell", "enter-ogham-farmlands"]);
        assert_eq!(carried(&inner), ["kill-crowbell"]);
        // A first visit carries nothing.
        let mut inner = playing();
        shows(&mut inner, "G1_1", &["talk-wounded-man", "kill-bloated-miller", "enter-clearfell-encampment"], &[]);
        assert!(carried(&inner).is_empty());
        // Back in a first visit left unfinished (Areagne skipped): its rows are its own.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2"), enter("G1_4"), enter("G1_5")]);
        shows(&mut inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
        assert!(carried(&inner).is_empty(), "{:?}", carried(&inner));
    }

    /// R-F3: Lachlann the Lost (the man at the gate) speaking starts no fight, so 30 quiet
    /// seconds leave the kill open; Lachlann of Endless Lament (the boss) starts it.
    #[test]
    fn a_namesake_starts_no_fight() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_7")]);
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Lachlann the Lost", "At last! It's open! Praise the First Ones!");
        assert!(fight.is_none());
        assert!(!inner.settle_fight());
        assert!(!inner.progress.completed.contains_key("kill-lachlann"));
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Lachlann of Endless Lament", "You will not have her!");
        assert_eq!(fight.as_ref().unwrap().step, "kill-lachlann");
        // A boss whose kill line someone else says (Mortimer) still starts by name.
        assert_eq!(boss_step(&inner.routes, &inner.progress, "G1_1", "The Bloated Miller").map(|s| s.id.as_str()), Some("kill-bloated-miller"));
        assert!(boss_step(&inner.routes, &inner.progress, "G1_1", "Mortimer").is_none());
    }

    /// R-F7: the quest tracker's proof turns a "probably done" kill into a proven one; a kill
    /// confirmed by hand stays as it is.
    #[test]
    fn a_screen_proof_upgrades_a_likely_kill() {
        let routes = load_routes();
        let mut progress = Progress::default();
        let likely = Completion { at: "now".into(), source: LIKELY.into(), evidence: "quiet".into(), quest_gone: None };
        progress.completed.insert("kill-bloated-miller".into(), likely);
        assert!(apply_screen(&routes, &mut progress, "TheMiller", &BTreeSet::from([3]), "tracker", false));
        assert_eq!(progress.completed["kill-bloated-miller"].source, "screen");
        let mut progress = Progress::default();
        done(&mut progress, "kill-bloated-miller");
        apply_screen(&routes, &mut progress, "TheMiller", &BTreeSet::from([3]), "tracker", false);
        assert_eq!(progress.completed["kill-bloated-miller"].source, "manual");
    }

    /// R-F8: two bosses of one zone speaking in turn (Areagne, then Gerung) keep their own
    /// timers: neither's pending state is lost; quiet, both are probably done; the kill of one
    /// leaves the other's fight going. A death or a zone change clears the fight, and these.
    #[test]
    fn two_bosses_keep_their_own_timers() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_4")]);
        let hear = |inner: &mut Inner, speaker: &str| {
            let Inner { routes, progress, fight, .. } = inner;
            hear_boss(routes, progress, fight, false, speaker, "...");
        };
        let ago = |inner: &mut Inner, secs: u64| {
            let fight = inner.fight.as_mut().unwrap();
            let at = std::time::Instant::now() - Duration::from_secs(secs);
            fight.last_line = at;
            for (_, last) in &mut fight.earlier {
                *last = at;
            }
        };
        hear(&mut inner, "Areagne");
        hear(&mut inner, "Gerung, the Brambleghast");
        let fight = inner.fight.as_ref().unwrap();
        assert_eq!((fight.step.as_str(), fight.earlier.len()), ("kill-gerung", 1));
        hear(&mut inner, "Areagne");
        let fight = inner.fight.as_ref().unwrap();
        assert_eq!(fight.step, "kill-areagne");
        assert_eq!(fight.earlier.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["kill-gerung"]);
        ago(&mut inner, 5);
        assert!(!inner.settle_fight());
        ago(&mut inner, FIGHT_QUIET.as_secs() + 1);
        assert!(inner.settle_fight());
        for id in ["kill-areagne", "kill-gerung"] {
            assert_eq!(inner.progress.completed[id].source, LIKELY, "{id}");
        }
        // Gerung's kill confirmed while Areagne spoke a moment ago: her fight goes on.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_4")]);
        hear(&mut inner, "Areagne");
        hear(&mut inner, "Gerung, the Brambleghast");
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-gerung").unwrap();
        assert!(!inner.settle_fight(), "not over");
        assert_eq!(inner.fight.as_ref().unwrap().step, "kill-areagne");
        assert!(!inner.progress.completed.contains_key("kill-areagne"));
        // Leaving the zone or dying ends the fight (`process`): the earlier boss with it.
        inner.fight = None;
        assert!(!inner.settle_fight());
        assert!(!inner.progress.completed.contains_key("kill-areagne"));
    }

    /// R-F4: one event ticks at most one row of a list, the last whose `after` holds. The
    /// caravan's early Trial waypoint skipped, the Spires done: the late Trial entry ticks
    /// "Waypoint to the Trial" and leaves the waypoint grab open.
    #[test]
    fn one_entry_ticks_one_row_of_a_list() {
        let mut inner = playing();
        play(&mut inner, &[enter("G2_9_1"), enter("G2_9_2"), enter("G2_town"), enter("G2_13")]);
        assert_eq!(inner.progress.completed["enter-spires-of-deshar"].source, "log");
        assert_eq!(inner.progress.completed["caravan-to-trial"].source, "log");
        assert!(!inner.progress.completed.contains_key("travel-trial-waypoint"));
        // The early entry, before the Spires, ticks the waypoint grab only.
        let mut inner = playing();
        play(&mut inner, &[enter("G2_town"), enter("G2_13")]);
        assert!(inner.progress.completed.contains_key("travel-trial-waypoint"));
        assert!(!inner.progress.completed.contains_key("caravan-to-trial"));
    }

    /// R-F1: Freythorn left on foot (no town trip), on through the Hunting Grounds, the
    /// Farmlands and Ogham Village, then a portal to town: only the Village's portal row
    /// ticks, Freythorn's rows stay as they were.
    #[test]
    fn a_zone_entry_ticks_only_the_list_of_the_zone_left() {
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_12", 0);
        play(&mut inner, &[enter("G1_12")]);
        let freythorn = |inner: &Inner| {
            ["ritual-altars", "kill-king-in-the-mists", "freythorn-portal-town"].map(|id| inner.progress.completed.contains_key(id))
        };
        let before = freythorn(&inner);
        assert_eq!(before, [false, false, false]);
        play(&mut inner, &[enter("G1_11"), enter("G1_13_1"), enter("G1_13_2"), enter("G1_town")]);
        assert_eq!(inner.progress.completed["village-portal-town"].source, "log");
        assert_eq!(freythorn(&inner), before, "Freythorn's rows as they were");
        assert!(!inner.progress.completed.contains_key("town-to-hunting-grounds"));
        // The town lists the visit the player came for, with Finn's charm carried.
        assert_eq!(rows(&inner, false), ["finn-charm", "deliver-unas-lute", "leitis-gem", "town-to-ogham-village"]);
    }

    #[test]
    fn exit_names_are_listed_once() {
        // The Cemetery has two exits each to the Mausoleum and the Tomb.
        let names = exit_names("G1_7");
        assert!(names.contains(&"Mausoleum of the Praetor".to_string()), "{names:?}");
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "{names:?}");
        assert!(exit_names("no such area").is_empty());
    }

    #[test]
    fn unticked_steps_stay_unticked() {
        let routes = load_routes();
        let mut progress = Progress::default();
        feed(&mut progress, &[line("DEBUG", r#"Generating level 15 area "G1_town" with seed 1"#)]);
        toggle(&routes, &mut progress, "enter-clearfell-encampment").unwrap();
        feed(&mut progress, &[line("DEBUG", r#"Generating level 15 area "G1_town" with seed 2"#)]);
        assert!(!progress.completed.contains_key("enter-clearfell-encampment"));
        toggle(&routes, &mut progress, "enter-clearfell-encampment").unwrap();
        assert_eq!(progress.completed["enter-clearfell-encampment"].source, "manual");
        assert!(toggle(&routes, &mut progress, "directions-jungle-ruins").is_err(), "a note is no step to tick");
    }

    #[test]
    fn first_run_replays_from_latest_game_start() {
        let dir = std::env::temp_dir().join(format!("batonga-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Client.txt");
        let old = line("INFO", "[STARTUP] Loading in 0.01 seconds") + "\n" + &line("INFO", "Old: line") + "\n";
        let new = line("INFO", "[STARTUP] Loading in 0.02 seconds") + "\n" + &line("INFO", "New: line") + "\n";
        std::fs::write(&path, format!("{old}{new}")).unwrap();
        let mut file = File::open(&path).unwrap();
        let len = file.metadata().unwrap().len();
        assert_eq!(first_run_offset(&mut file, len).unwrap(), old.len() as u64);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn done(progress: &mut Progress, id: &str) {
        progress.completed.insert(id.into(), Completion { at: "now".into(), source: "manual".into(), evidence: String::new(), quest_gone: None });
    }

    #[test]
    fn a_logged_step_takes_the_unseen_steps_before_it_as_done() {
        let routes = one_route(
            r#"{"id":"talk","kind":"objective","parts":[{"text":"Talk to Una"}]},
               {"id":"note","kind":"note","parts":[]},
               {"id":"side","kind":"objective","optional":true,"parts":[]},
               {"id":"boss","kind":"objective","parts":[{"text":"Kill "},{"text":"Beira","style":"boss"}]},
               {"id":"gate","kind":"objective","navigationTarget":{"area":"A","label":"Gate","tag":"gate"},"parts":[]},
               {"id":"undone","kind":"objective","parts":[]},
               {"id":"leave","kind":"objective","parts":[],"trigger":{"type":"zoneEntered","area":"B"}},
               {"id":"later","kind":"objective","parts":[]}"#,
        );
        let mut progress = Progress::default();
        // Unticked by hand before: it stays unticked.
        progress.dismissed.insert("undone".into());
        enter_zone(&routes, &mut progress, "A");
        assert!(progress.completed.is_empty());
        enter_zone(&routes, &mut progress, "B");
        assert_eq!(progress.completed["leave"].source, "log");
        assert_eq!(progress.completed["talk"].source, "implied");
        assert_eq!(progress.completed["talk"].evidence, "Before leave");
        // Not a note, an optional step, a boss kill, a step the compass leads to, one
        // unticked by hand, or a step after the logged one.
        for id in ["note", "side", "boss", "gate", "undone", "later"] {
            assert!(!progress.completed.contains_key(id), "{id}");
        }
    }

    #[test]
    fn leaving_the_encampment_ticks_the_talk_with_renly() {
        let routes = load_routes();
        let mut progress = Progress::default();
        enter_zone(&routes, &mut progress, "G1_town");
        assert!(!progress.completed.contains_key("talk-renly"));
        enter_zone(&routes, &mut progress, "G1_2");
        assert_eq!(progress.completed["enter-clearfell"].source, "log");
        // Renly's gem is a town hand-in of the visit just left: taken with it.
        assert_eq!(progress.completed["talk-renly"].source, "implied");
        // A talk with nothing to collect is implied: Una's in the Grelwood by the Red Vale.
        enter_zone(&routes, &mut progress, "G1_4");
        enter_zone(&routes, &mut progress, "G1_5");
        assert_eq!(progress.completed["grelwood-talk-una"].source, "implied");
        // Later talks in the town's list stay open.
        assert!(!progress.completed.contains_key("renly-runed-spikes"));
        assert!(!progress.completed.contains_key("town-una-roots"));
    }

    #[test]
    fn a_boss_the_map_shows_dead_ticks_its_kill_step_in_its_zone() {
        let mut inner = Inner {
            routes: load_routes(),
            progress: Progress::default(),
            characters: Default::default(),
            identity: Default::default(),
            log: LogStatus { connected: false, path: None, message: String::new() },
            save_path: None,
            skip_optional: false, quest_reading: crate::quest_screen::READS,
            fight: None,
            in_zone: true,
            saved_at: Default::default(), session: Default::default(), problems: Default::default(),
        };
        let miller = ["The Bloated Miller".to_string()];
        assert!(!inner.tick_dead_bosses(&miller), "no zone yet");
        inner.progress.current_area = Some("G1_2".into());
        assert!(!inner.tick_dead_bosses(&miller), "not this zone's boss");
        inner.progress.current_area = Some("G1_1".into());
        assert!(inner.tick_dead_bosses(&miller));
        assert_eq!(inner.progress.completed["kill-bloated-miller"].source, "map");
        assert!(!inner.tick_dead_bosses(&miller), "ticked once");
        // Unticked by hand: the map does not tick it again.
        toggle(&inner.routes, &mut inner.progress, "kill-bloated-miller").unwrap();
        assert!(!inner.tick_dead_bosses(&miller));
    }

    #[test]
    fn a_list_is_split_into_visits_at_the_steps_that_leave_the_zone() {
        let routes = load_routes();
        let town = routes.iter().find(|r| r.zone.id == "G1_town").unwrap();
        let visit_of = |id: &str| town.visits()[town.steps.iter().position(|s| s.id == id).unwrap()];
        // First visit: Renly, then out to Clearfell. The spikes are for the second.
        assert_eq!((visit_of("talk-renly"), visit_of("enter-clearfell")), (0, 0));
        assert_eq!((visit_of("renly-runed-spikes"), visit_of("town-to-grelwood")), (1, 1));
        assert_eq!(visit_of("town-una-roots"), 2);
        assert_eq!((visit_of("finn-charm"), visit_of("town-to-hunting-grounds")), (3, 3));
        assert_eq!((visit_of("deliver-unas-lute"), visit_of("leitis-gem"), visit_of("town-to-ogham-village")), (4, 4, 4));
        assert_eq!(visit_of("enter-vastiri-outskirts"), 5);
        let mut progress = Progress::default();
        assert_eq!(town.current_visit(&progress), 0);
        // The visit ends when its leaving step is done, whatever else is open. The next is
        // due only once the player comes from the Red Vale: until then nothing (one past the
        // last visit); Renly's gem was a hand-in of the visit left.
        enter_zone(&routes, &mut progress, "G1_town");
        enter_zone(&routes, &mut progress, "G1_2");
        assert_eq!(town.current_visit(&progress), 6);
        for area in ["G1_4", "G1_5", "G1_town"] {
            enter_zone(&routes, &mut progress, area);
        }
        assert_eq!(town.current_visit(&progress), 1);
        // A zone left once: one visit.
        let riverbank = routes.iter().find(|r| r.zone.id == "G1_1").unwrap();
        assert!(riverbank.visits().iter().all(|&v| v == 0));
        assert_eq!(riverbank.current_visit(&progress), 0);
        // The optional trip into the Mud Burrow does not end Clearfell's visit: the way
        // on to the Grelwood stays in the list (and for the compass).
        let clearfell = routes.iter().find(|r| r.zone.id == "G1_2").unwrap();
        assert!(clearfell.visits().iter().all(|&v| v == 0), "{:?}", clearfell.visits());
    }

    #[test]
    fn taking_back_a_click_leaves_the_step_open_for_the_log() {
        let routes = load_routes();
        let mut progress = Progress::default();
        // Ticked by a click, then unticked by a click: open again, not held back.
        toggle(&routes, &mut progress, "enter-clearfell").unwrap();
        toggle(&routes, &mut progress, "enter-clearfell").unwrap();
        assert!(progress.dismissed.is_empty());
        enter_zone(&routes, &mut progress, "G1_town");
        enter_zone(&routes, &mut progress, "G1_2");
        assert_eq!(progress.completed["enter-clearfell"].source, "log");
        // Unticking what the log ticked holds it back.
        toggle(&routes, &mut progress, "enter-clearfell").unwrap();
        assert!(progress.dismissed.contains("enter-clearfell"));
        enter_zone(&routes, &mut progress, "G1_town");
        enter_zone(&routes, &mut progress, "G1_2");
        assert!(!progress.completed.contains_key("enter-clearfell"));
        // A click ticks it again and lifts the hold.
        toggle(&routes, &mut progress, "enter-clearfell").unwrap();
        assert!(progress.dismissed.is_empty());
    }

    #[test]
    fn a_zone_boss_speaking_names_its_open_kill_step() {
        let routes = load_routes();
        let mut progress = Progress::default();
        let step = |progress: &Progress, area: &str, speaker: &str| {
            boss_step(&routes, progress, area, speaker).map(|s| s.id.clone())
        };
        assert_eq!(step(&progress, "G1_1", "The Bloated Miller").as_deref(), Some("kill-bloated-miller"));
        // The game's longer name holds the checklist's.
        assert_eq!(step(&progress, "G1_2", "Beira of the Rotten Pack").as_deref(), Some("kill-beira"));
        // Not a boss, not this zone's boss, and not once the boss is dead.
        assert_eq!(step(&progress, "G1_1", "Mortimer"), None);
        assert_eq!(step(&progress, "G1_2", "The Bloated Miller"), None);
        done(&mut progress, "kill-bloated-miller");
        assert_eq!(step(&progress, "G1_1", "The Bloated Miller"), None);
    }

    #[test]
    fn the_log_offset_alone_is_saved_every_half_minute() {
        let now = std::time::Instant::now();
        assert!(save_due(false, None, now), "never written");
        assert!(!save_due(false, Some(now - Duration::from_secs(5)), now), "only chat since");
        assert!(save_due(true, Some(now - Duration::from_secs(5)), now), "a step ticked");
        assert!(save_due(false, Some(now - SAVE_OFFSET_EVERY), now));
    }

    /// T2 (council F8): a log replaced at its path (renamed away or deleted, and made again) is
    /// read from its start, once: no line of the old file again, none of the new one missed,
    /// whether the new file is shorter or longer than the place the old one was read to. The
    /// path gone for a moment is no error. (The Windows rule, creation time and length, is only
    /// type-checked from Linux.)
    #[test]
    fn a_replaced_log_is_read_from_its_start_once() {
        /// What the tail gives until it has nothing more: the lines, and how often it started over.
        fn drain(tail: &mut Tail) -> (Vec<String>, usize) {
            let (mut lines, mut restarts) = (Vec::new(), 0);
            loop {
                match tail.poll().unwrap() {
                    Polled::Lines(bytes, ..) => lines.extend(String::from_utf8(bytes).unwrap().lines().map(str::to_string)),
                    Polled::Restarted => restarts += 1,
                    Polled::CaughtUp { .. } => {}
                    Polled::Partial | Polled::Idle => return (lines, restarts),
                }
            }
        }
        let text = |lines: &[String]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let append = |path: &Path, bytes: &str| {
            use std::io::Write;
            File::options().append(true).open(path).unwrap().write_all(bytes.as_bytes()).unwrap();
        };
        let dir = std::env::temp_dir().join(format!("batonga-tail-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Client.txt");
        let old = [enter("G1_1"), npc("Wounded Man", "Reach... Clearfell... Find the Miller..."), enter("G1_town")];
        std::fs::write(&path, text(&old)).unwrap();
        let mut tail = Tail::open(&path).unwrap();
        assert_eq!(drain(&mut tail), (old.to_vec(), 0));
        // Lines added are read as they come, once.
        append(&path, &text(&[enter("G1_2")]));
        assert_eq!(drain(&mut tail), (vec![enter("G1_2")], 0));
        assert_eq!(drain(&mut tail), (vec![], 0));
        assert_eq!(tail.read_through(), std::fs::metadata(&path).unwrap().len());

        // Renamed away: the path gone for a moment is no error, and nothing is read.
        let away = dir.join("Client.old.txt");
        std::fs::rename(&path, &away).unwrap();
        assert_eq!(tail.poll().unwrap(), Polled::Idle);
        // A new file at the path, shorter than the place read to: its line once, no old one.
        std::fs::write(&path, text(&[enter("G1_4")])).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() < tail.pos);
        assert_eq!(drain(&mut tail), (vec![enter("G1_4")], 1));
        assert_eq!(drain(&mut tail), (vec![], 0));
        // What is written to the old file from now on is not the log.
        append(&away, &text(&[enter("G1_5")]));
        assert_eq!(drain(&mut tail), (vec![], 0));

        // Replaced by a file longer than the place read to: all of it once, from its start.
        let longer = [enter("G1_7"), npc("Una", "Hello."), enter("G1_8")];
        std::fs::rename(&path, dir.join("Client.older.txt")).unwrap();
        std::fs::write(&path, text(&longer)).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > tail.pos);
        assert_eq!(drain(&mut tail), (longer.to_vec(), 1));
        // Deleted and made again with exactly as many bytes: another file all the same.
        let same_length = [enter("G1_9"), npc("Una", "Adieu."), enter("G1_6")];
        assert_eq!(text(&same_length).len(), text(&longer).len());
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, text(&same_length)).unwrap();
        assert_eq!(drain(&mut tail), (same_length.to_vec(), 1));
        // Cut short in place (the same file): from 0, as before.
        std::fs::write(&path, text(&[enter("G1_11")])).unwrap();
        assert_eq!(drain(&mut tail), (vec![enter("G1_11")], 1));
        // A line not complete yet waits for its end.
        let line = enter("G1_12");
        append(&path, &line[..20]);
        assert_eq!(tail.poll().unwrap(), Polled::Partial);
        append(&path, &format!("{}\n", &line[20..]));
        assert_eq!(drain(&mut tail), (vec![line], 0));

        // Gone for longer than a moment: the error the panel shows, and the log is looked for again.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(tail.poll().unwrap(), Polled::Idle);
        tail.gone = Some(std::time::Instant::now().checked_sub(LOG_GONE).unwrap());
        assert_eq!(tail.poll().unwrap_err().kind(), std::io::ErrorKind::NotFound);
        // Back within the moment: read from its start, and the wait forgotten.
        tail.gone = Some(std::time::Instant::now());
        std::fs::write(&path, text(&[enter("G1_13_1")])).unwrap();
        assert_eq!(drain(&mut tail), (vec![enter("G1_13_1")], 1));
        assert_eq!(tail.gone, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T2b (follow-up of 2026-12-05): what a file holds when it is first read is history, at the
    /// app's start and in a file put in the log's place: its ticks apply as the backlog's do,
    /// but an old zone entry is not where the player is, old dialogue starts no fight, and no
    /// old event is held for a character not known yet. Lines written after its end was reached
    /// are live; an empty replacement is live from its first line. The lines go through
    /// `Inner::read_line` with the tail's word on whether they are live, as `follow` passes it
    /// (`restore_live_context`, which `follow` runs at `CaughtUp`, needs the app and is not run).
    #[test]
    fn a_replaced_log_is_history_until_its_end() {
        /// Follows the log until nothing more is there. Returns how often its end was reached
        /// for the first time (`Polled::CaughtUp`).
        fn follow_to_end(tail: &mut Tail, inner: &mut Inner) -> usize {
            let mut caught_up = 0;
            loop {
                match tail.poll().unwrap() {
                    Polled::Lines(bytes, _, live) => {
                        for l in String::from_utf8(bytes).unwrap().lines() {
                            inner.read_line(l, live, true);
                        }
                    }
                    // `set_in_zone(app, false)`.
                    Polled::Restarted => {
                        inner.in_zone = false;
                        inner.fight = None;
                        let Inner { characters, progress, .. } = inner;
                        characters.new_session(progress, None);
                        characters.keep_chosen(progress);
                    }
                    Polled::CaughtUp { .. } => caught_up += 1,
                    Polled::Partial | Polled::Idle => return caught_up,
                }
            }
        }
        let text = |lines: &[String]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let append = |path: &Path, lines: &[String]| {
            use std::io::Write;
            File::options().append(true).open(path).unwrap().write_all(text(lines).as_bytes()).unwrap();
        };
        let dir = std::env::temp_dir().join(format!("batonga-tail-history-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Client.txt");

        // The app's start: "Old" is kept; the log holds its last session, in Clearfell.
        let mut inner = old_kept();
        inner.in_zone = false;
        std::fs::write(&path, text(&[login(), enter("G1_town"), enter("G1_2")])).unwrap();
        let mut tail = Tail::open(&path).unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), 1);
        assert!(!inner.in_zone, "the lines read on start are not where the player is");
        // What is written after that is live.
        append(&path, &[enter("G1_4")]);
        assert_eq!(follow_to_end(&mut tail, &mut inner), 0);
        assert!(inner.in_zone);
        assert!(inner.progress.completed.contains_key("enter-grelwood"));

        // Another file in its place that already holds an earlier session: a login, a new
        // character in the Riverbank (T4), the Miller speaking, the encampment.
        let wounded_man = npc("Wounded Man", "Reach... Clearfell... Find the Miller...");
        let miller = npc("The Bloated Miller", "Saw you in half!");
        std::fs::rename(&path, dir.join("Client.old.txt")).unwrap();
        std::fs::write(&path, text(&[login(), enter("G1_1"), wounded_man, miller.clone(), enter("G1_town")])).unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), 1, "started over, and its end reached once");
        assert!(!inner.in_zone, "an old entry is not where the player is");
        assert!(inner.fight.is_none(), "old dialogue starts no fight");
        assert_eq!(inner.characters.active, None, "the new character of that session");
        assert!(inner.characters.unbound.is_empty(), "no old event is held");
        assert!(inner.progress.completed.contains_key("talk-wounded-man"), "its ticks apply as the backlog's do");
        assert_eq!(inner.progress.current_area.as_deref(), Some("G1_town"));
        // A line written after its end is live: in a zone, held for the character named next,
        // and a boss speaking starts a fight.
        append(&path, &[enter("G1_2")]);
        assert_eq!(follow_to_end(&mut tail, &mut inner), 0);
        assert!(inner.in_zone);
        assert_eq!(inner.characters.unbound.len(), 1);
        append(&path, &[npc("Beira of the Rotten Pack", "Sleep in ice, wake in snow.")]);
        follow_to_end(&mut tail, &mut inner);
        assert_eq!(inner.fight.as_ref().map(|f| f.step.as_str()), Some("kill-beira"));

        // An empty file in its place: nothing to read as history, live from its first line.
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), 1);
        assert!(tail.live && !inner.in_zone && inner.fight.is_none());
        append(&path, &[login(), enter("G1_1")]);
        assert_eq!(follow_to_end(&mut tail, &mut inner), 0);
        assert!(inner.in_zone, "its first entry is where the player is");
        assert_eq!(inner.characters.unbound.len(), 1, "and is held for the character named next");
        append(&path, &[miller]);
        follow_to_end(&mut tail, &mut inner);
        assert_eq!(inner.fight.as_ref().map(|f| f.step.as_str()), Some("kill-bloated-miller"));

        // Cut short in place with lines already in it: history too.
        std::fs::write(&path, text(&[enter("G1_town")])).unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), 1);
        assert!(!inner.in_zone);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T2c (follow-up of 2026-12-06): only the end of the game's own log says where the player
    /// is. The app's start restores the zone from it; the end of a file put in the log's place,
    /// or of one cut short, restores nothing, also while the game runs: the player is in no
    /// zone until a line written after that says so. After an error the same file restores as
    /// before, another one does not. Runs `follow`'s loop with the game running: the tail's
    /// decision (`Polled::CaughtUp`), the lines through `Inner::read_line`, the restore through
    /// `current_zone` and `Inner::restore_live` (`restore_live_context` without the page).
    #[test]
    fn only_the_games_own_log_says_where_the_player_is() {
        /// `set_in_zone(app, false)`: at `Polled::Restarted`, and when an error ends the following.
        fn out_of_zone(inner: &mut Inner) {
            inner.in_zone = false;
            inner.fight = None;
            let Inner { characters, progress, .. } = inner;
            characters.new_session(progress, None);
            characters.keep_chosen(progress);
        }
        /// Until nothing more is there. Returns, for each time the file's end was first
        /// reached, whether the live context was restored from it.
        fn follow_to_end(tail: &mut Tail, inner: &mut Inner) -> Vec<bool> {
            let mut caught_up = Vec::new();
            loop {
                match tail.poll().unwrap() {
                    Polled::Lines(bytes, _, live) => {
                        for l in String::from_utf8(bytes).unwrap().lines() {
                            inner.read_line(l, live, true);
                        }
                    }
                    Polled::Restarted => out_of_zone(inner),
                    Polled::CaughtUp { restore } => {
                        if restore {
                            let read_through = tail.read_through();
                            let (zone, in_zone, session, named) = current_zone(&mut tail.file, read_through).unwrap();
                            inner.restore_live(zone.as_ref(), in_zone, session, named.as_deref(), true);
                        }
                        caught_up.push(restore);
                    }
                    Polled::Partial | Polled::Idle => return caught_up,
                }
            }
        }
        let text = |lines: &[String]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let append = |path: &Path, lines: &[String]| {
            use std::io::Write;
            File::options().append(true).open(path).unwrap().write_all(text(lines).as_bytes()).unwrap();
        };
        let area = |inner: &Inner| inner.progress.current_area.clone().unwrap();
        let dir = std::env::temp_dir().join(format!("batonga-tail-own-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Client.txt");

        // The app's start, the game running: the end of the game's log is where the player is.
        let mut inner = old_kept();
        inner.in_zone = false;
        std::fs::write(&path, text(&[login(), enter("G1_town"), enter("G1_2")])).unwrap();
        let mut tail = Tail::open(&path).unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), [true]);
        assert!(inner.in_zone);
        assert_eq!(inner.view().zone.unwrap().id, "G1_2");

        // Another file in its place that holds an earlier session, the game still running: at
        // its end the player is in no zone. Its last zone is history.
        std::fs::rename(&path, dir.join("Client.old.txt")).unwrap();
        std::fs::write(&path, text(&[login(), enter("G1_town"), enter("G1_4"), npc("Una", "Hello.")])).unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), [false], "its end restores nothing");
        assert!(!inner.in_zone && !inner.view().in_zone);
        assert_eq!(area(&inner), "G1_4", "its lines were read, as history");
        // A zone entry written after its end: in that zone.
        append(&path, &[enter("G1_5")]);
        assert_eq!(follow_to_end(&mut tail, &mut inner), [] as [bool; 0]);
        assert!(inner.in_zone);
        assert_eq!(area(&inner), "G1_5");

        // Cut short in place with lines in it: the same.
        std::fs::write(&path, text(&[enter("G1_town")])).unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), [false]);
        assert!(!inner.in_zone);
        // An error ends the following before anything was written to it (a read that failed):
        // the same file again, and its end still restores nothing.
        out_of_zone(&mut inner);
        let mut tail = tail.close().again().unwrap();
        assert_eq!(follow_to_end(&mut tail, &mut inner), [false]);
        assert!(!inner.in_zone);

        // Written to while followed, it is the game's log: after an error the same file is
        // read on (what was written meanwhile as history) and its end is where the player is.
        append(&path, &[enter("G1_2")]);
        follow_to_end(&mut tail, &mut inner);
        assert!(inner.in_zone);
        out_of_zone(&mut inner);
        append(&path, &[enter("G1_4")]);
        let read_to = tail.pos;
        let mut tail = tail.close().again().unwrap();
        assert_eq!(tail.pos, read_to, "read on from where it was read to");
        assert_eq!(follow_to_end(&mut tail, &mut inner), [true]);
        assert!(inner.in_zone);
        assert_eq!(area(&inner), "G1_4");

        // The path gone for longer than a moment, then another file there (an earlier
        // session): read from its start, and its end restores nothing.
        // (Renamed away, not deleted: a deleted file's inode may be given to the next file.)
        let kept = tail.close();
        std::fs::rename(&path, dir.join("Client.gone.txt")).unwrap();
        assert_eq!(kept.again().err().map(|e| e.kind()), Some(std::io::ErrorKind::NotFound));
        out_of_zone(&mut inner);
        std::fs::write(&path, text(&[login(), enter("G1_town"), enter("G1_7")])).unwrap();
        let mut tail = kept.again().unwrap();
        assert_eq!(tail.pos, 0);
        assert_eq!(follow_to_end(&mut tail, &mut inner), [false]);
        assert!(!inner.in_zone);
        assert_eq!(area(&inner), "G1_7");
        append(&path, &[enter("G1_8")]);
        follow_to_end(&mut tail, &mut inner);
        assert!(inner.in_zone);
        assert_eq!(area(&inner), "G1_8");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// C4 (2026-12-06): after an error nothing of the log stays open: the tail is kept as its
    /// file's identity, how far it was read and whether it is the game's own (`Kept`). `again`
    /// decides as it did with the old file open (the rule before C4, written out here): the same
    /// file, unchanged or grown, is read on, a line half written included; one cut short, or
    /// another at the path (shorter, longer, as long), is read from 0. A file that took the
    /// path's place and was not written to since stays history (`own`).
    #[test]
    fn again_decides_the_same_with_the_file_closed() {
        /// The rule before C4, with the old file still open.
        fn with_open_file(open: &File, path: &Path, pos: u64) -> bool {
            let at_path = std::fs::metadata(path).unwrap();
            let open = open.metadata().unwrap();
            #[cfg(unix)]
            let same = {
                use std::os::unix::fs::MetadataExt;
                open.dev() == at_path.dev() && open.ino() == at_path.ino()
            };
            #[cfg(windows)]
            let same = {
                use std::os::windows::fs::MetadataExt;
                open.creation_time() == at_path.creation_time()
            };
            at_path.len() >= pos && same && open.len() >= at_path.len()
        }
        fn append(path: &Path, text: &str) {
            use std::io::Write;
            File::options().append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
        }
        fn drain(tail: &mut Tail) {
            while !matches!(tail.poll().unwrap(), Polled::Partial | Polled::Idle) {}
        }
        /// How many of this process's open files are the one at `path` (Linux).
        #[cfg(target_os = "linux")]
        fn open_handles(path: &Path) -> usize {
            let file = std::fs::canonicalize(path).unwrap();
            std::fs::read_dir("/proc/self/fd").unwrap().flatten().filter(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to == file)).count()
        }
        let text = |lines: &[String]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let first = text(&[login(), enter("G1_1"), enter("G1_town")]);
        let dir = std::env::temp_dir().join(format!("batonga-tail-kept-test-{}", std::process::id()));
        let path = dir.join("Client.txt");
        type Change = fn(&Path, &Path);
        // What happens at the path between the error and the next try, and whether the file
        // there is the same one.
        let cases: [(&str, Change, bool); 8] = [
            ("nothing written", |_, _| {}, true),
            ("grown", |_, path| append(path, &format!("{}\n", enter("G1_2"))), true),
            ("a half-written line finished", |_, path| append(path, "line\n"), true),
            ("cut short in place", |_, path| std::fs::write(path, format!("{}\n", enter("G1_4"))).unwrap(), false),
            ("renamed away, a shorter file there", |dir, path| {
                std::fs::rename(path, dir.join("Client.old.txt")).unwrap();
                std::fs::write(path, format!("{}\n", enter("G1_4"))).unwrap();
            }, false),
            ("renamed away, a longer file there", |dir, path| {
                std::fs::rename(path, dir.join("Client.old.txt")).unwrap();
                std::fs::write(path, [login(), enter("G1_7"), enter("G1_8"), enter("G1_9"), enter("G1_11")].map(|l| l + "\n").concat()).unwrap();
            }, false),
            ("deleted, a file as long there", |_, path| {
                let length = std::fs::metadata(path).unwrap().len() as usize;
                std::fs::remove_file(path).unwrap();
                std::fs::write(path, "x".repeat(length - 1) + "\n").unwrap();
            }, false),
            ("a replacement not written to since, nothing written", |_, _| {}, true),
        ];
        for (case, change, same) in cases {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &first).unwrap();
            let mut tail = Tail::open(&path).unwrap();
            if case.starts_with("a half-written") {
                append(&path, "half a ");
            }
            drain(&mut tail);
            if case.starts_with("a replacement") {
                std::fs::rename(&path, dir.join("Client.old.txt")).unwrap();
                std::fs::write(&path, text(&[enter("G1_2")])).unwrap();
                drain(&mut tail);
                assert!(!tail.own);
            }
            assert!(tail.pos > 0);
            // The rule before C4 keeps the old file open.
            let open = tail.file.try_clone().unwrap();
            #[cfg(target_os = "linux")]
            assert_eq!(open_handles(&path), 2, "{case}");
            let kept = tail.close();
            #[cfg(target_os = "linux")]
            assert_eq!(open_handles(&path), 1, "{case}: only the old rule's handle is left");
            change(&dir, &path);
            let again = kept.again().unwrap();
            let read_on = again.pos == kept.pos;
            assert_eq!(read_on, with_open_file(&open, &path, kept.pos), "{case}: as with the file open");
            assert_eq!(read_on, same, "{case}");
            if read_on {
                assert_eq!((&again.pending, again.own), (&kept.pending, kept.own), "{case}");
            } else {
                assert_eq!((again.pos, again.pending.len(), again.own), (0, 0, false), "{case}: from 0, as history");
            }
            assert_eq!(!kept.pending.is_empty(), case.starts_with("a half-written"), "{case}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// C5 and C4b (2026-12-06): which file the log offset is in, and what comes just before it,
    /// are saved beside it. At the next start the same file is read on from the offset; another
    /// one at the path (replaced while the app was off, longer than the offset) is read from its
    /// latest game start, as a first run reads the log, also when it has the old one's number
    /// (an inode given again, a creation time inherited on Windows; made equal here). A progress
    /// file saved before has no `logCheck` (the number alone decides) or neither (v0.1.137: the
    /// offset is used as before). Read as `init` reads it (`characters::load`, `clear_binding`,
    /// `keep_chosen`).
    #[test]
    fn a_log_replaced_while_the_app_was_off_is_read_as_a_first_run() {
        let text = |lines: &[String]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let game_start = || line("INFO", "[STARTUP] Loading Start");
        let dir = std::env::temp_dir().join(format!("batonga-tail-start-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Client.txt");
        let path_text = path.display().to_string();
        std::fs::write(&path, text(&[game_start(), login(), enter("G1_1"), enter("G1_town")])).unwrap();

        // The first run reads the log; `process` keeps where it was read to, in which file and
        // what comes before it, and `Inner::save` writes it.
        let mut tail = Tail::start(&path, None).unwrap();
        assert_eq!(tail.pos, 0);
        while !matches!(tail.poll().unwrap(), Polled::Partial | Polled::Idle) {}
        let offset = tail.read_through();
        assert_eq!(tail.before, std::fs::read(&path).unwrap()[offset as usize - 64..offset as usize]);
        let progress = Progress {
            log_path: Some(path_text.clone()),
            log_offset: Some(offset),
            log_file: tail.id.map(|id| id.number),
            log_check: Some(fnv1a(&tail.before)),
            ..Default::default()
        };
        let saved = serde_json::to_value(crate::characters::SavedProgress { progress, characters: Default::default() }).unwrap();
        assert!(saved["logFile"].is_u64() && saved["logCheck"].is_u64(), "{saved}");
        drop(tail); // the app is closed
        // The next start, as `init` and `follow` make it: where reading starts.
        let start = |saved: &serde_json::Value| {
            let loaded = crate::characters::load(&serde_json::to_vec(saved).unwrap()).unwrap();
            let (mut progress, mut characters) = (loaded.progress, loaded.characters);
            characters.clear_binding(&mut progress);
            characters.keep_chosen(&mut progress);
            let tail = Tail::start(&path, saved_log(&progress, &path_text)).unwrap();
            // What the next save keeps of it is of the place it starts at.
            assert_eq!(tail.before, std::fs::read(&path).unwrap()[tail.pos.saturating_sub(64) as usize..tail.pos as usize]);
            tail.pos
        };
        let number = || serde_json::json!(FileId::of(&std::fs::metadata(&path).unwrap()).unwrap().number);

        // The same file, grown while the app was off: read on from the offset.
        std::fs::write(&path, text(&[game_start(), login(), enter("G1_1"), enter("G1_town"), enter("G1_2")])).unwrap();
        assert_eq!(start(&saved), offset);
        // Replaced by a longer file: from its latest game start, not from the old offset.
        std::fs::rename(&path, dir.join("Client.old.txt")).unwrap();
        let before = text(&[game_start(), login(), enter("G1_7"), enter("G1_8")]);
        std::fs::write(&path, before.clone() + &text(&[game_start(), login(), enter("G1_9"), enter("G1_11")])).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > offset);
        assert_eq!(start(&saved), before.len() as u64);
        assert_ne!(before.len() as u64, offset);
        // With the old file's number (C4b): the bytes before the offset differ, so the same.
        let mut same_number = saved.clone();
        same_number["logFile"] = number();
        assert_eq!(start(&same_number), before.len() as u64, "not read on from the old offset");
        // Saved by C5 alone (a number, no `logCheck`): the number decides.
        let mut no_check = same_number.clone();
        no_check.as_object_mut().unwrap().remove("logCheck");
        assert_eq!(start(&no_check), offset);
        no_check["logFile"] = saved["logFile"].clone();
        assert_eq!(start(&no_check), before.len() as u64);
        // A v0.1.137 progress file has neither: the offset, as before.
        let mut older = no_check.clone();
        older.as_object_mut().unwrap().remove("logFile");
        assert_eq!(start(&older), offset);
        // Another path, or an offset past the file's end: a first run, as before.
        let mut elsewhere = saved.clone();
        elsewhere["logPath"] = serde_json::json!("/elsewhere/Client.txt");
        assert_eq!(start(&elsewhere), before.len() as u64);
        std::fs::write(&path, text(&[game_start()])).unwrap();
        assert_eq!(start(&older), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// C4b (2026-12-06): with the old file closed, its identity can go to another file (an inode
    /// given again, a creation time inherited on Windows). A file at the path with the same
    /// identity, longer than the place read to but with other bytes before it, is another file:
    /// read from 0, as history. The same file grown is read on. Fewer than `CHECKED` bytes at a
    /// file's start are compared as they are. The identity is made equal in the test: a real
    /// collision cannot be made at will.
    #[test]
    fn the_same_identity_with_other_bytes_before_is_another_file() {
        let text = |lines: &[String]| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let append = |path: &Path, lines: &[String]| {
            use std::io::Write;
            File::options().append(true).open(path).unwrap().write_all(text(lines).as_bytes()).unwrap();
        };
        let dir = std::env::temp_dir().join(format!("batonga-tail-collision-test-{}", std::process::id()));
        let path = dir.join("Client.txt");
        let away = dir.join("Client.old.txt");
        let id_at_path = || FileId::of(&std::fs::metadata(&path).unwrap());
        for first in [text(&[login(), enter("G1_1"), enter("G1_town")]), "short\n".to_string()] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &first).unwrap();
            let mut tail = Tail::open(&path).unwrap();
            while !matches!(tail.poll().unwrap(), Polled::Partial | Polled::Idle) {}
            let mut kept = tail.close();
            assert_eq!(kept.before, first.as_bytes()[first.len().saturating_sub(64)..], "the bytes before the place read to");
            let own_id = kept.id;

            // Replaced by a longer file with other bytes, which has the old identity.
            std::fs::rename(&path, &away).unwrap();
            std::fs::write(&path, text(&[login(), enter("G1_7"), enter("G1_8"), enter("G1_9"), enter("G1_11")])).unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() > kept.pos);
            kept.id = id_at_path();
            let again = kept.again().unwrap();
            assert_eq!((again.pos, again.own, again.before.len()), (0, false, 0), "another file: from 0, as history");
            // The bytes are not enough either: the same bytes, another identity.
            kept.id = own_id;
            std::fs::remove_file(&path).unwrap();
            std::fs::write(&path, first.clone() + &text(&[enter("G1_2")])).unwrap();
            assert_eq!(kept.again().unwrap().pos, 0);

            // The old file back at the path, grown: the same file, read on.
            std::fs::rename(&away, &path).unwrap();
            append(&path, &[enter("G1_2")]);
            assert_eq!(id_at_path(), own_id);
            let mut again = kept.again().unwrap();
            assert_eq!((again.pos, again.own, &again.before), (kept.pos, kept.own, &kept.before));
            assert!(matches!(again.poll().unwrap(), Polled::Lines(bytes, ..) if bytes == text(&[enter("G1_2")]).into_bytes()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The fingerprint `progress.json` keeps (`logCheck`) is FNV-1a: the same with every build.
    #[test]
    fn the_log_check_is_fnv1a() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    /// C3 (2026-12-06): the log is looked for in every Steam library `libraryfolders.vdf` lists.
    /// The parser on a Windows file with two libraries (backslashes escaped); a "path" that is
    /// a value, a comment and the apps block are no library.
    #[test]
    fn every_steam_library_is_looked_in() {
        let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		"path"
		"contentid"		"4399920228650554735"
		"apps"
		{
			"228980"		"1170219"
		}
	}
	// "path" "C:\\Not\\A\\Library"
	"1"
	{
		"path"		"D:\\Games\\SteamLibrary"
		"label"		"Games \"two\""
		"apps"
		{
			"2694490"		"154619927926"
		}
	}
}
"#;
        assert_eq!(library_paths(vdf), [r"C:\Program Files (x86)\Steam", r"D:\Games\SteamLibrary"]);
        assert!(library_paths("").is_empty());

        // The Steam folder lists itself and a second library: that library's log is added
        // after the folder's own, and the folder's own (by either name) is not listed again.
        let dir = std::env::temp_dir().join(format!("batonga-steam-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (steam, library) = (dir.join("Steam"), dir.join("SteamLibrary"));
        let log = |at: &Path| at.join("steamapps").join("common").join("Path of Exile 2").join("logs").join("Client.txt");
        for at in [&steam, &library] {
            std::fs::create_dir_all(log(at).parent().unwrap()).unwrap();
            std::fs::write(log(at), "").unwrap();
        }
        let escaped = |at: &Path| at.display().to_string().replace('\\', r"\\");
        let listed = format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", escaped(&steam), escaped(&library));
        std::fs::write(steam.join("steamapps").join("libraryfolders.vdf"), listed).unwrap();
        assert_eq!(steam_logs(&[steam.clone()]), [log(&steam), log(&library)]);
        // A Steam folder known by two names (`~/.steam/steam` is a link to `~/.local/share/Steam`).
        #[cfg(unix)]
        {
            let link = dir.join("steam-link");
            std::os::unix::fs::symlink(&steam, &link).unwrap();
            assert_eq!(steam_logs(&[steam.clone(), link.clone()]), [log(&steam), log(&link), log(&library)]);
            // C3b: a folder found besides (on Windows the one Steam registered) is not added
            // when it is one of them by another name.
            let mut folders = vec![steam.clone()];
            add_steam_folder(&mut folders, Some(link.clone()));
            assert_eq!(folders, [steam.clone()]);
        }
        // C3b: a Steam folder found besides is added after the others, unless it is one already;
        // none found (no registry key), the list as it was.
        let mut folders = vec![steam.clone()];
        add_steam_folder(&mut folders, None);
        add_steam_folder(&mut folders, Some(steam.clone()));
        assert_eq!(folders, [steam.clone()]);
        add_steam_folder(&mut folders, Some(library.clone()));
        assert_eq!(folders, [steam.clone(), library.clone()]);
        // No libraryfolders.vdf: the folders' own logs, as before.
        assert_eq!(steam_logs(&[library.clone()]), [log(&library)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T3 (council F9): a save that fails is said on the panel ("Progress not saved",
    /// `TrackerView::not_saved`), leaves the old file whole, is tried again with the next due
    /// save and clears with the first one that works.
    #[test]
    fn a_failed_save_is_shown_until_one_works() {
        let dir = std::env::temp_dir().join(format!("batonga-save-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(PROGRESS_FILE);
        let mut inner = playing();
        inner.save_path = Some(path.clone());
        play(&mut inner, &[enter("G1_1")]);
        assert!(!inner.save(), "a first save that works changes nothing to show");
        assert!(!inner.view().not_saved);
        let saved_at = inner.saved_at.get().expect("saved");
        let old = std::fs::read(&path).unwrap();
        let ticks = |bytes: &[u8]| crate::characters::load(bytes).unwrap().characters.profiles["Hero"].completed.len();
        assert_eq!(ticks(&old), 0);
        // The write fails (the temporary file's name is taken by a folder: on every system, as
        // any user). A tick made now is not on disk, and the panel says so.
        let blocker = dir.join(format!("{PROGRESS_FILE}.tmp"));
        std::fs::create_dir(&blocker).unwrap();
        play(&mut inner, &[npc("Wounded Man", "Reach... Clearfell... Find the Miller...")]);
        assert!(inner.save(), "the problem appeared");
        assert!(inner.view().not_saved);
        assert_eq!(std::fs::read(&path).unwrap(), old, "the old file is whole");
        assert!(!inner.save(), "still failing: nothing new to show");
        assert!(inner.view().not_saved);
        // The next due save tries again: the time of the last save that worked stands.
        assert_eq!(inner.saved_at.get(), Some(saved_at));
        assert!(save_due(false, inner.saved_at.get(), saved_at + SAVE_OFFSET_EVERY));
        // It works again: the line goes, and the tick is on disk.
        std::fs::remove_dir(&blocker).unwrap();
        assert!(inner.save(), "the problem went");
        assert!(!inner.view().not_saved);
        assert_eq!(ticks(&std::fs::read(&path).unwrap()), 1);
        // An unwritable folder (Unix; a user the permissions do not hold for is not tested).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |mode: u32| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            mode(0o555);
            if std::fs::write(dir.join("probe"), b"").is_err() {
                let before = std::fs::read(&path).unwrap();
                play(&mut inner, &[npc("Mortimer", "Well done! Please come inside.")]);
                assert!(inner.save() && inner.view().not_saved, "an unwritable folder");
                assert_eq!(std::fs::read(&path).unwrap(), before);
                mode(0o755);
                assert!(inner.save() && !inner.view().not_saved);
                assert_eq!(ticks(&std::fs::read(&path).unwrap()), 2);
            }
            mode(0o755);
        }
        // No file to write (a test's tracker): never a problem.
        inner.save_path = None;
        assert!(!inner.save() && !inner.view().not_saved);
        // Q2: the quest reader's state is the view's too (`quest_screen::Health` sets it).
        assert_eq!(inner.view().quest_not_read, None);
        inner.problems.quest_not_read = Some("English OCR not installed".into());
        assert_eq!(serde_json::to_value(inner.view()).unwrap()["questNotRead"], "English OCR not installed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fight_ends_with_the_kill_or_a_quiet_boss() {
        let mut inner = Inner {
            routes: load_routes(),
            progress: Progress::default(),
            characters: Default::default(),
            identity: Default::default(),
            log: LogStatus { connected: false, path: None, message: String::new() },
            save_path: None,
            skip_optional: false, quest_reading: crate::quest_screen::READS,
            fight: None,
            in_zone: true,
            saved_at: Default::default(), session: Default::default(), problems: Default::default(),
        };
        let fight = |ago: Duration| Some(Fight { step: "kill-bloated-miller".into(), last_line: std::time::Instant::now() - ago, earlier: Vec::new() });
        assert!(!inner.settle_fight(), "no fight");
        inner.fight = fight(Duration::from_secs(5));
        assert!(!inner.settle_fight(), "the boss spoke five seconds ago");
        assert!(inner.fight.is_some());
        inner.fight = fight(FIGHT_QUIET + Duration::from_secs(1));
        assert!(inner.settle_fight(), "quiet for too long");
        assert!(inner.fight.is_none());
        assert_eq!(inner.progress.completed["kill-bloated-miller"].source, LIKELY, "a quiet boss is probably killed");
        inner.progress.completed.remove("kill-bloated-miller");
        inner.fight = fight(Duration::from_secs(1));
        done(&mut inner.progress, "kill-bloated-miller");
        assert!(inner.settle_fight(), "the kill is ticked");
    }

    #[test]
    fn the_log_names_the_character_on_a_level_up_or_a_death() {
        let at = |message: &str| format!("2026/11/13 17:20:01 1 2 [INFO Client 308] {message}");
        assert_eq!(character_in_line(&at(": ajhbdfjkahuecibnauebfkl (Ranger) is now level 6")).as_deref(), Some("ajhbdfjkahuecibnauebfkl"));
        assert_eq!(character_in_line(&at(": Hollow_Sue has been slain.")).as_deref(), Some("Hollow_Sue"));
        for not in [": AFK mode is now ON. Autoreply \"This player is AFK.\"", "#Someone: I am now level 3",
            "@From Someone: Hollow has been slain.", ": You have entered Clearfell.", "Ghostly Voice: This is our land. We stand united!",
            ": Two Words (Ranger) is now level 2"] {
            assert_eq!(character_in_line(&at(not)), None, "{not}");
        }
    }

    #[test]
    fn the_rust_kings_emerge_line_ticks_the_obelisks_and_starts_his_fight() {
        let routes = load_routes();
        let mut progress = Progress::default();
        feed(&mut progress, &[line("DEBUG", r#"Generating level 5 area "G1_5" with seed 2001406961"#)]);
        // As the owner's log has it (2026-11-13): spoken by "Ghostly Voice".
        let emerge = line("INFO", "Ghostly Voice: This is our land. We stand united!");
        feed(&mut progress, &[emerge]);
        assert!(progress.completed.contains_key("obelisks-of-rust"), "by its text, whoever the log names");
        let kill = boss_after_line(&routes, &progress, "G1_5", "This is our land. We stand united!").map(|s| s.id.as_str());
        assert_eq!(kill, Some("kill-rust-king"));
        assert!(boss_after_line(&routes, &progress, "G1_5", "Something else").is_none());
    }

    #[test]
    fn a_line_before_a_boss_starts_no_fight_unless_he_emerges_on_it() {
        // Live v0.1.115: the Wounded Man's last line ticks his talk, the step before the
        // Miller; taken as the Miller's emerge line it hid the overlay and, 30 s later,
        // ticked the kill while the player stood by the Wounded Man.
        let routes = load_routes();
        let mut progress = Progress::default();
        feed(&mut progress, &[line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1"#)]);
        feed(&mut progress, &[line("INFO", "Wounded Man: Reach... Clearfell... Find the Miller...")]);
        assert!(progress.completed.contains_key("talk-wounded-man"));
        assert!(boss_after_line(&routes, &progress, "G1_1", "Reach... Clearfell... Find the Miller...").is_none());
        assert!(boss_step(&routes, &progress, "G1_1", "Wounded Man").is_none());
    }

    #[test]
    fn the_player_is_in_a_zone_once_the_last_game_start_led_into_one() {
        let start = line("INFO", "[STARTUP] Game Start");
        let zone = line("DEBUG", r#"Generating level 2 area "G1_2" with seed 5"#);
        assert!(zone_since_start(""), "nothing known: as before");
        assert!(zone_since_start(&zone));
        assert!(zone_since_start(&format!("{start}\n{zone}")));
        assert!(!zone_since_start(&start), "at the login screen");
        assert!(!zone_since_start(&format!("{zone}\n{start}")), "started again: the last zone is not where the player is");
        let login = line("INFO", "Async connecting to mil.login.pathofexile2.com:21270");
        assert!(!zone_since_start(&format!("{zone}\n{login}")), "returning to login discards the old zone");
        assert!(zone_since_start(&format!("{login}\n{zone}")));
        assert!(!session_boundary(&line("INFO", "#Player: [STARTUP] Game Start")), "chat is not a login");
    }

    #[test]
    fn idle_and_unknown_zones_never_fall_back_to_the_saved_checklist() {
        let mut inner = Inner {
            routes: load_routes(), progress: Progress::default(), characters: Default::default(),
            identity: Default::default(),
            log: LogStatus { connected: true, path: None, message: String::new() },
            save_path: None, skip_optional: false, quest_reading: crate::quest_screen::READS, fight: None,
            in_zone: false, saved_at: Default::default(), session: Default::default(), problems: Default::default(),
        };
        inner.progress.current_area = Some("G1_1".into());
        inner.progress.shown_zone = Some("G1_1".into());
        assert!(inner.view().zone.is_none());
        assert!(inner.view().steps.is_empty());
        inner.in_zone = true;
        assert_eq!(inner.view().zone.unwrap().id, "G1_1");
        inner.progress.current_area = Some("UnknownArea".into());
        assert!(inner.view().zone.is_none());
        assert!(inner.view().steps.is_empty());
    }

    /// F7: the page gets the area's level in every zone, one without a route too (Acts 5-6 on
    /// league day), and never the level of the zone before.
    #[test]
    fn the_area_level_is_sent_for_an_area_without_a_route() {
        let mut inner = playing();
        play(&mut inner, &[line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1"#)]);
        assert_eq!(inner.view().area_level, Some(1));
        play(&mut inner, &[line("DEBUG", r#"Generating level 55 area "NoRoute_1" with seed 2"#)]);
        let view = inner.view();
        assert!(view.zone.is_none(), "no route: no zone");
        assert_eq!(view.area_level, Some(55), "the new area's level, not the Riverbank's");
        inner.in_zone = false;
        assert_eq!(inner.view().area_level, None, "outside a zone");
    }

    /// F10: where the player came from, from this session's zone entries: the schematic draws
    /// the entrance the player used, also after a detour that returns.
    #[test]
    fn came_from_is_the_area_entered_just_before() {
        let came_from = |inner: &Inner| inner.view().came_from;
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2")]);
        assert_eq!(came_from(&inner), None, "the first zone after the app starts");
        play(&mut inner, &[enter("G1_4")]);
        assert_eq!(came_from(&inner).as_deref(), Some("G1_2"), "Clearfell, then the Grelwood");
        play(&mut inner, &[enter("G1_6"), enter("G1_4")]);
        assert_eq!(came_from(&inner).as_deref(), Some("G1_6"), "back from the Grim Tangle");
        play(&mut inner, &[enter("G1_4")]);
        assert_eq!(came_from(&inner).as_deref(), Some("G1_6"), "a new instance of the same area");
        // A death: back in the same area at a checkpoint, not at the door last used.
        read(&mut inner, &[line("INFO", ": Hero has been slain."), enter("G1_4")]);
        assert_eq!(came_from(&inner), None, "respawned after a death");
        read(&mut inner, &[enter("G1_6"), enter("G1_4")]);
        assert_eq!(came_from(&inner).as_deref(), Some("G1_6"), "the next door is known again");
        // A login: the first zone after it is entered from the menus.
        play(&mut inner, &[line("INFO", "Async connecting to mil.login.pathofexile2.com:21270"), enter("G1_4")]);
        assert_eq!(came_from(&inner), None, "after a login");
        play(&mut inner, &[line("INFO", "[STARTUP] Game Start"), enter("G1_5")]);
        assert_eq!(came_from(&inner), None, "after a game start");
        play(&mut inner, &[enter("G1_4")]);
        assert_eq!(came_from(&inner).as_deref(), Some("G1_5"));
        inner.in_zone = false;
        assert_eq!(came_from(&inner), None, "outside a zone");
    }

    /// F9: with "Optional content" off an optional boss (Kedge Bay's Doran) starts no fight, so
    /// it is not ticked "probably done"; on, it is as before. Its kill
    /// line still ticks its row.
    #[test]
    fn an_optional_boss_starts_no_fight_while_optional_rows_are_off() {
        for skip_optional in [true, false] {
            let mut inner = playing();
            play(&mut inner, &[enter("G4_2_1")]);
            let Inner { routes, progress, fight, .. } = &mut inner;
            hear_boss(routes, progress, fight, skip_optional, "Doran", "...");
            let step = fight.as_ref().map(|f| f.step.clone());
            if skip_optional {
                assert_eq!(step, None, "no fight for a row that is not listed");
                assert!(!inner.settle_fight());
                assert!(!inner.progress.completed.contains_key("kill-doran"), "not probably done");
            } else {
                assert_eq!(step.as_deref(), Some("kill-doran"));
            }
        }
        let routes = one_route(
            r#"{"id":"kill","kind":"objective","optional":true,"parts":[{"text":"Kill "},{"text":"Boss","style":"boss"}],
                "trigger":{"type":"npcLine","area":"A","speaker":"Boss","text":"I fall..."}}"#,
        );
        let (mut progress, mut fight) = (Progress::default(), None);
        enter_zone(&routes, &mut progress, "A");
        hear_boss(&routes, &mut progress, &mut fight, true, "Boss", "Die!");
        assert!(fight.is_none());
        say(&routes, &mut progress, "Boss", "I fall...");
        assert_eq!(progress.completed["kill"].source, "log", "the kill line ticks it as before");
    }

    #[test]
    fn startup_context_uses_only_the_latest_login() {
        let path = std::env::temp_dir().join(format!("batonga-session-test-{}-{}.txt", std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        let old_zone = line("DEBUG", r#"Generating level 1 area "G1_1" with seed 1"#);
        let login = line("INFO", "Async connecting to mil.login.pathofexile2.com:21270");
        let text = format!("{old_zone}\n{login}\n");
        std::fs::write(&path, &text).unwrap();
        let mut file = File::open(&path).unwrap();
        let (zone, active, session, _) = current_zone(&mut file, text.len() as u64).unwrap();
        assert!(zone.is_none(), "the prior character's zone is history");
        assert!(!active);
        assert_eq!(session.as_deref(), Some(login.as_str()));
        drop(file);
        let zone_line = line("DEBUG", r#"Generating level 2 area "G1_2" with seed 2"#);
        let text = format!("{text}{zone_line}\n");
        std::fs::write(&path, &text).unwrap();
        let mut file = File::open(&path).unwrap();
        let (zone, active, session, _) = current_zone(&mut file, text.len() as u64).unwrap();
        assert!(matches!(zone, Some(LogEvent::ZoneEntered { area, .. }) if area == "G1_2"));
        assert!(active);
        assert_eq!(session.as_deref(), Some(login.as_str()));
        drop(file);
        std::fs::remove_file(path).unwrap();
    }

    // ---------- Replays of Act 1 (R1 of 2026-11-13: the visit follows the player) ----------

    /// The tracker as the app has it while the player is in a zone, with a chosen character.
    fn playing() -> Inner {
        let mut inner = Inner {
            routes: load_routes(), progress: Progress::default(), characters: Default::default(),
            identity: Default::default(),
            log: LogStatus { connected: true, path: None, message: String::new() },
            save_path: None, skip_optional: false, quest_reading: crate::quest_screen::READS, fight: None,
            in_zone: true, saved_at: Default::default(), session: Default::default(), problems: Default::default(),
        };
        inner.characters.select(&mut inner.progress, "Hero", false).unwrap();
        inner
    }

    fn enter(area: &str) -> String {
        line("DEBUG", &format!(r#"Generating level 5 area "{area}" with seed 1"#))
    }

    fn npc(speaker: &str, text: &str) -> String {
        line("INFO", &format!("{speaker}: {text}"))
    }

    /// Log lines as `process` applies them.
    fn play(inner: &mut Inner, lines: &[String]) {
        for l in lines {
            if let Some((ts, event)) = parse_line(l) {
                apply(&inner.routes, &mut inner.progress, &ts, &event);
            }
            inner.follow_session(l);
        }
    }

    /// The rows the panel lists: the steps of the visit on show; optional ones only with
    /// "Optional content" on.
    fn rows(inner: &Inner, optional: bool) -> Vec<String> {
        let view = inner.view();
        view.steps.iter().filter(|s| s.visit == view.visit && (optional || !s.optional)).map(|s| s.id.clone()).collect()
    }

    /// Enters `area` and checks the rows listed with "Optional content" off and on.
    fn shows(inner: &mut Inner, area: &str, off: &[&str], on: &[&str]) {
        play(inner, &[enter(area)]);
        assert_eq!(rows(inner, false), off, "{area}, optional content off");
        assert_eq!(rows(inner, true), if on.is_empty() { off } else { on }, "{area}, optional content on");
    }

    /// A restart of the app: the progress file written and read back, the profile kept.
    fn restart(inner: &Inner) -> Inner {
        let mut characters = inner.characters.clone();
        characters.remember(&inner.progress);
        let saved = crate::characters::SavedProgress { progress: inner.progress.clone(), characters };
        let saved = crate::characters::load(&serde_json::to_vec(&saved).unwrap()).unwrap();
        let (mut progress, mut characters) = (saved.progress, saved.characters);
        characters.clear_binding(&mut progress);
        characters.keep_chosen(&mut progress);
        let mut next = playing();
        next.progress = progress;
        next.characters = characters;
        next
    }

    const CEMETERY: [&str; 7] =
        ["talk-lachlann", "ancient-ruins", "enter-mausoleum", "enter-tomb", "memorial-gate", "kill-lachlann", "enter-hunting-grounds"];
    const GRELWOOD_FIRST: [&str; 5] = ["grelwood-talk-una", "grelwood-waypoint", "kill-areagne", "grelwood-grim-tangle-wp", "enter-red-vale"];
    const GRELWOOD_FIRST_ALL: [&str; 6] =
        ["grelwood-talk-una", "grelwood-waypoint", "kill-areagne", "grelwood-grim-tangle-wp", "kill-gerung", "enter-red-vale"];
    /// The Grelwood's seals visit in a replay that never kills Areagne: she comes along (rule 6).
    const SEALS: [&str; 3] = ["kill-areagne", "runic-seals", "grelwood-portal-town"];
    const HUNTING_FIRST: [&str; 4] = ["hunting-grounds-waypoint", "small-ritual", "kill-crowbell", "hunting-grounds-to-freythorn"];
    const HUNTING_FIRST_ALL: [&str; 5] =
        ["hunting-grounds-waypoint", "talk-delwyn", "small-ritual", "kill-crowbell", "hunting-grounds-to-freythorn"];

    /// The zone entries of Act 1 in the planned order (contract 3).
    const PLANNED: [&str; 27] = [
        "G1_1", "G1_town", "G1_2", "G1_4", "G1_6", "G1_4", "G1_5", "G1_town", "G1_4", "G1_town", "G1_6", "G1_7", "G1_8",
        "G1_7", "G1_9", "G1_7", "G1_11", "G1_12", "G1_town", "G1_11", "G1_13_1", "G1_13_2", "G1_town", "G1_13_2", "G1_14",
        "G1_15", "G1_town",
    ];

    /// The planned entries before the first entry of `area` from `from` on.
    fn planned_up_to(inner: &mut Inner, area: &str, from: usize) {
        let stop = from + PLANNED[from..].iter().position(|a| *a == area).unwrap();
        play(inner, &PLANNED[..stop].iter().map(|a| enter(a)).collect::<Vec<_>>());
    }

    /// The start of Act 1, as planned, up to the first Grelwood entry.
    fn to_the_grelwood(inner: &mut Inner) {
        shows(inner, "G1_1", &["talk-wounded-man", "kill-bloated-miller", "enter-clearfell-encampment"], &[]);
        play(inner, &[npc("Wounded Man", "Reach... Clearfell... Find the Miller..."), npc("Mortimer", "Well done! Please come inside.")]);
        shows(inner, "G1_town", &["talk-renly", "enter-clearfell"], &[]);
        shows(inner, "G1_2", &["abandoned-stash", "kill-beira", "enter-grelwood"], &["abandoned-stash", "kill-beira", "enter-mud-burrow", "enter-grelwood"]);
        shows(inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
    }

    /// S1: Act 1 in the planned order (contract 3): each zone entry lists its visit's rows.
    /// S3: the Grim Tangle's waypoint is grabbed before Areagne: she is still listed, open.
    /// S5: the Grim Tangle's first entry lists the waypoint grab only, the later one Ervig.
    #[test]
    fn act_one_in_the_planned_order_lists_each_visit() {
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        shows(&mut inner, "G1_6", &["grim-tangle-waypoint"], &[]);
        shows(&mut inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
        assert!(!inner.progress.completed.contains_key("kill-areagne"), "S3: Areagne is still to do");
        assert!(inner.progress.completed.contains_key("grelwood-grim-tangle-wp"));
        shows(&mut inner, "G1_5", &["obelisks-of-rust", "kill-rust-king", "red-vale-portal-town"], &[]);
        play(&mut inner, &[npc("Ghostly Voice", "This is our land. We stand united!")]);
        shows(&mut inner, "G1_town", &["renly-runed-spikes", "town-to-grelwood"], &["renly-support-gem", "renly-runed-spikes", "town-to-grelwood"]);
        shows(&mut inner, "G1_4", &SEALS, &[]);
        shows(&mut inner, "G1_town", &["town-una-roots", "town-to-grim-tangle"], &[]);
        shows(&mut inner, "G1_6", &["kill-ervig", "enter-cemetery"], &[]);
        shows(&mut inner, "G1_7", &CEMETERY, &[]);
        shows(&mut inner, "G1_8", &["kill-draven", "mausoleum-back"], &["kill-draven", "forgotten-riches", "mausoleum-back"]);
        shows(&mut inner, "G1_7", &CEMETERY, &[]);
        shows(&mut inner, "G1_9", &["haunted-treasure", "kill-asinia", "tomb-back"], &[]);
        shows(&mut inner, "G1_7", &CEMETERY, &[]);
        play(&mut inner, &[
            npc("Lachlann the Lost", "At last! It's open! Praise the First Ones!"),
            npc("Lachlann of Endless Lament", "Together... at last..."),
        ]);
        shows(&mut inner, "G1_11", &HUNTING_FIRST, &HUNTING_FIRST_ALL);
        shows(&mut inner, "G1_12", &["ritual-altars", "kill-king-in-the-mists", "freythorn-portal-town"], &[]);
        play(&mut inner, &[npc("The King in the Mists", "This is not the end...")]);
        shows(&mut inner, "G1_town", &["finn-charm", "town-to-hunting-grounds"], &[]);
        shows(&mut inner, "G1_11", &["kill-crowbell", "enter-ogham-farmlands"], &[]);
        shows(&mut inner, "G1_13_1", &["unas-lute", "crop-circle", "enter-ogham-village"], &[]);
        shows(&mut inner, "G1_13_2", &["smithing-tools", "blacksmiths-chest", "kill-executioner", "lever-leitis", "village-portal-town"], &[]);
        // Killed on the way, ticked as a click would: a reward boss left alive is listed on return.
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-executioner").unwrap();
        shows(&mut inner, "G1_town", &["deliver-unas-lute", "leitis-gem", "town-to-ogham-village"], &[]);
        shows(&mut inner, "G1_13_2", &["enter-manor-ramparts"], &[]);
        shows(&mut inner, "G1_14", &["gallows-secret", "enter-ogham-manor"], &[]);
        shows(&mut inner, "G1_15", &["kill-candlemass", "kill-geonor", "manor-portal-town"], &[]);
        play(&mut inner, &[npc("The Hooded One", "We must make haste. Let us return to Clearfell to make our preparations.")]);
        shows(&mut inner, "G1_town", &["town-beasts-trail", "enter-vastiri-outskirts"], &[]);
        play(&mut inner, &[enter("G2_1")]);
        assert_eq!(inner.progress.completed["enter-vastiri-outskirts"].source, "log");
        // Every leaving step of Act 1 was logged on the way.
        for id in ["town-to-grelwood", "grelwood-portal-town", "town-to-grim-tangle", "grim-tangle-waypoint", "freythorn-portal-town",
            "town-to-hunting-grounds", "village-portal-town", "town-to-ogham-village", "manor-portal-town"] {
            assert_eq!(inner.progress.completed[id].source, "log", "{id}");
        }
    }

    /// S2: the Red Vale before the Grim Tangle's waypoint. Back from the Red Vale the Grelwood
    /// lists the seals; the waypoint grab is listed while the roots still block the way (until
    /// the town trip after the seals), and a first entry after that trip is the real visit.
    #[test]
    fn the_red_vale_before_the_grim_tangle_waypoint() {
        for grab_with_the_seals in [false, true] {
            let mut inner = playing();
            to_the_grelwood(&mut inner);
            shows(&mut inner, "G1_5", &["obelisks-of-rust", "kill-rust-king", "red-vale-portal-town"], &[]);
            shows(&mut inner, "G1_town", &["renly-runed-spikes", "town-to-grelwood"], &["renly-support-gem", "renly-runed-spikes", "town-to-grelwood"]);
            shows(&mut inner, "G1_4", &SEALS, &[]);
            if grab_with_the_seals {
                shows(&mut inner, "G1_6", &["grim-tangle-waypoint"], &[]);
                assert!(!inner.progress.completed.contains_key("town-to-grim-tangle"), "a waypoint grab is not the town's step");
                shows(&mut inner, "G1_4", &SEALS, &[]);
            }
            shows(&mut inner, "G1_town", &["town-una-roots", "town-to-grim-tangle"], &[]);
            if !grab_with_the_seals {
                // No waypoint there yet: by the Grelwood, on foot (its visits are all done).
                shows(&mut inner, "G1_4", &SEALS, &[]);
            }
            shows(&mut inner, "G1_6", &["kill-ervig", "enter-cemetery"], &[]);
            assert!(inner.view().steps.iter().all(|s| s.id != "grim-tangle-waypoint"), "not listed at all");
            // Taken from town by waypoint, or on foot through the Grelwood.
            let from = if grab_with_the_seals { "(level 5)" } else { "from G1_4" };
            assert!(inner.progress.completed["town-to-grim-tangle"].evidence.contains(from));
            assert!(!inner.progress.completed.contains_key("grim-tangle-waypoint") || grab_with_the_seals, "never implied");
            shows(&mut inner, "G1_7", &CEMETERY, &[]);
        }
    }

    /// S4: a town trip from Clearfell or the Grelwood before the Red Vale lists no rows of a
    /// later town visit: nothing (the route plans no visit then; Renly's gem was a hand-in
    /// of the visit left); the zones left for it list their own visit again on return.
    #[test]
    fn an_early_town_trip_lists_nothing_stale() {
        let mut inner = playing();
        shows(&mut inner, "G1_town", &["talk-renly", "enter-clearfell"], &[]);
        shows(&mut inner, "G1_2", &["abandoned-stash", "kill-beira", "enter-grelwood"], &["abandoned-stash", "kill-beira", "enter-mud-burrow", "enter-grelwood"]);
        shows(&mut inner, "G1_town", &[], &[]);
        assert_eq!(inner.progress.completed["talk-renly"].source, "implied", "a hand-in of the visit left");
        assert!(!inner.view().steps.is_empty(), "the zone's later visits are still sent (errands key on them)");
        shows(&mut inner, "G1_2", &["abandoned-stash", "kill-beira", "enter-grelwood"], &["abandoned-stash", "kill-beira", "enter-mud-burrow", "enter-grelwood"]);
        shows(&mut inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
        shows(&mut inner, "G1_town", &[], &[]);
        shows(&mut inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
        assert!(!inner.progress.completed.contains_key("town-to-grelwood"));
        shows(&mut inner, "G1_5", &["obelisks-of-rust", "kill-rust-king", "red-vale-portal-town"], &[]);
        shows(&mut inner, "G1_town", &["renly-runed-spikes", "town-to-grelwood"], &["renly-support-gem", "renly-runed-spikes", "town-to-grelwood"]);
    }

    /// S6: the Mausoleum and the Tomb in either order: the Cemetery is one visit, the same rows
    /// each time, and each side zone lists its own.
    #[test]
    fn the_mausoleum_and_the_tomb_in_either_order() {
        for (first, second) in [("G1_9", "G1_8"), ("G1_8", "G1_9")] {
            let mut inner = playing();
            planned_up_to(&mut inner, "G1_7", 0);
            shows(&mut inner, "G1_7", &CEMETERY, &[]);
            for side in [first, second] {
                if side == "G1_8" {
                    shows(&mut inner, side, &["kill-draven", "mausoleum-back"], &["kill-draven", "forgotten-riches", "mausoleum-back"]);
                } else {
                    shows(&mut inner, side, &["haunted-treasure", "kill-asinia", "tomb-back"], &[]);
                }
                shows(&mut inner, "G1_7", &CEMETERY, &[]);
                assert_eq!(inner.view().visit, 0);
            }
            assert!(!inner.progress.completed.contains_key("memorial-gate"));
        }
    }

    /// S7: Lachlann's ring left on the ground: the Hunting Grounds list Crowbell, and a town
    /// trip before Freythorn lists no town rows.
    #[test]
    fn the_ring_left_lists_no_town_trip() {
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_8", 0);
        play(&mut inner, &[enter("G1_8"), enter("G1_7"), enter("G1_9")]);
        shows(&mut inner, "G1_7", &CEMETERY, &[]);
        play(&mut inner, &[npc("Lachlann of Endless Lament", "Together... at last...")]);
        shows(&mut inner, "G1_11", &HUNTING_FIRST, &HUNTING_FIRST_ALL);
        shows(&mut inner, "G1_town", &[], &[]);
        shows(&mut inner, "G1_11", &HUNTING_FIRST, &HUNTING_FIRST_ALL);
        shows(&mut inner, "G1_12", &["ritual-altars", "kill-king-in-the-mists", "freythorn-portal-town"], &[]);
    }

    /// Skipped town trips: Freythorn left on foot, the town first reached from Ogham Village.
    /// The town lists the visit the player came for (the lute, Leitis), with Finn's charm
    /// from the skipped visit; its waypoint back to the Hunting Grounds is not carried.
    #[test]
    fn a_skipped_town_visit_carries_its_open_rows() {
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_12", 0);
        play(&mut inner, &[enter("G1_12")]);
        shows(&mut inner, "G1_11", &["kill-crowbell", "enter-ogham-farmlands"], &[]);
        play(&mut inner, &[enter("G1_13_1"), enter("G1_13_2")]);
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-executioner").unwrap();
        shows(&mut inner, "G1_town", &["finn-charm", "deliver-unas-lute", "leitis-gem", "town-to-ogham-village"], &[]);
        assert_eq!(inner.view().visit, 4);
        shows(&mut inner, "G1_13_2", &["enter-manor-ramparts"], &[]);
        // Back in a zone whose visit is over, with a required row still open: Areagne.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_4"), enter("G1_5")]);
        shows(&mut inner, "G1_4", &GRELWOOD_FIRST, &GRELWOOD_FIRST_ALL);
        for id in ["kill-areagne", "grelwood-waypoint"] {
            toggle(&inner.routes.clone(), &mut inner.progress, id).unwrap();
        }
        assert_eq!(rows(&inner, false), Vec::<String>::new(), "nothing left to do there now");
    }

    /// S8: a restart mid-zone lists the same rows (the saved progress decides, not the order
    /// the events were read in).
    #[test]
    fn a_restart_mid_zone_lists_the_same_rows() {
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        let mut states = Vec::new();
        for area in ["G1_6", "G1_4", "G1_town", "G1_4", "G1_5", "G1_town", "G1_7", "G1_9", "G1_7", "G1_11"] {
            play(&mut inner, &[enter(area)]);
            let again = restart(&inner);
            assert_eq!(again.progress.current_area.as_deref(), Some(area));
            for optional in [false, true] {
                assert_eq!(rows(&again, optional), rows(&inner, optional), "{area}");
            }
            assert_eq!(again.view().visit, inner.view().visit, "{area}");
            states.push(rows(&inner, false));
        }
        assert!(states.contains(&Vec::new()), "an early town trip, with nothing listed, is among them");
    }

    /// R3: the character's level from its level-up lines, kept in its own profile; the zone's
    /// level from the zone line.
    #[test]
    fn the_level_comes_from_the_log_per_character() {
        let at = |message: &str| format!("2026/11/13 17:20:01 1 2 [INFO Client 308] {message}");
        assert_eq!(level_up_in_line(&at(": Hollow_Sue (Ranger) is now level 6")), Some(("Hollow_Sue".into(), 6)));
        assert_eq!(level_up_in_line(&at(": Hollow_Sue has been slain.")), None);
        assert_eq!(level_up_in_line(&at("#Hollow_Sue: (Ranger) is now level 6")), None, "chat");
        let mut inner = playing();
        play(&mut inner, &[enter("G1_4")]);
        assert_eq!(inner.view().level, None, "no level-up seen yet");
        inner.identity.invalidate();
        assert!(note_character(&mut inner, &at(": Hollow_Sue (Ranger) is now level 6")));
        assert_eq!(inner.characters.active.as_deref(), Some("Hollow_Sue"), "the log names who plays");
        // Settings no longer says it waits for the character screens (a controller never starts a read).
        assert_eq!(inner.view().identity_note, "Tracking: Hollow_Sue");
        assert_eq!(inner.view().level, Some(6));
        assert!(!note_character(&mut inner, &at(": Hollow_Sue has been slain.")), "a death says no level");
        assert_eq!(inner.view().level, Some(6));
        // It survives a restart.
        let mut again = restart(&inner);
        assert_eq!(again.characters.active.as_deref(), Some("Hollow_Sue"));
        assert_eq!(again.view().level, Some(6));
        // Another character's level-up is its own; the first keeps its level.
        assert!(note_character(&mut again, &at(": Other_One (Witch) is now level 2")));
        assert_eq!(again.view().level, Some(2));
        assert!(note_character(&mut again, &at(": Hollow_Sue (Ranger) is now level 7")));
        assert_eq!(again.view().level, Some(7));
        assert_eq!(again.characters.profiles["Other_One"].level, Some(2));
        // The zone's level: the log's zone line, else the route file's.
        assert_eq!(again.view().zone.unwrap().level, 5, "the test's zone line says 5, the file 4");
        play(&mut again, &[line("DEBUG", r#"Generating level 7 area "G1_4" with seed 9"#)]);
        assert_eq!(again.view().zone.unwrap().level, 7);
        again.progress.area_level = None;
        assert_eq!(again.view().zone.unwrap().level, 4);
    }

    /// A login's line; each is another one, as in the log (its time).
    fn login() -> String {
        static LOGINS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = LOGINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("2026/12/11 20:00:00 {n} 3ef23348 [INFO Client 308] Async connecting to fra.login.pathofexile2.com:21267")
    }

    fn level_up(name: &str, level: u32) -> String {
        line("INFO", &format!(": {name} (Ranger) is now level {level}"))
    }

    /// Live log lines, read as `process` reads them. True when something changed.
    fn read(inner: &mut Inner, lines: &[String]) -> bool {
        lines.iter().fold(false, |changed, l| inner.read_line(l, true, true).0 | changed)
    }

    /// "Old" played past the Riverbank into Clearfell; the app was closed and started again.
    fn old_kept() -> Inner {
        let mut inner = playing();
        inner.characters.select(&mut inner.progress, "Old", false).unwrap();
        let wounded_man = npc("Wounded Man", "Reach... Clearfell... Find the Miller...");
        play(&mut inner, &[enter("G1_1"), wounded_man, enter("G1_town"), enter("G1_2")]);
        let inner = restart(&inner);
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("Old"), Some("kept")));
        assert!(inner.progress.completed.contains_key("enter-clearfell-encampment"));
        inner
    }

    fn profile(inner: &Inner, name: &str) -> serde_json::Value {
        serde_json::to_value(&inner.characters.profiles[name]).unwrap()
    }

    /// T4 (council F5): where the last character is kept, a login that leads straight into the
    /// Riverbank is a new character (here the kept one is past it; one still in the Riverbank:
    /// `a_login_into_the_riverbank_is_a_new_character_wherever_the_kept_one_is`). It does not
    /// play on the old profile: the binding is dropped, the ticks are held and go to the
    /// character the log names next, and the old profile stays as it was.
    #[test]
    fn a_login_into_the_riverbank_past_it_is_a_new_character() {
        let wounded_man = || npc("Wounded Man", "Reach... Clearfell... Find the Miller...");
        let mut inner = old_kept();
        // Progress kept from before any name was known (the owner's file has such a profile).
        let before_names = inner.characters.profiles["Old"].clone();
        inner.characters.profiles.insert(crate::characters::DEFAULT_PROFILE.into(), before_names);
        let old = profile(&inner, "Old");
        // The league start: a login, a character made, the Riverbank.
        assert!(read(&mut inner, &[login(), enter("G1_1")]));
        assert_eq!(inner.characters.active, None, "the kept character is not the one playing");
        let view = inner.view();
        assert_eq!((view.character, view.in_zone), (None, true), "the panel: Character not known yet");
        assert_eq!(view.zone.unwrap().id, "G1_1");
        assert!(view.steps.iter().all(|s| s.state != "done"), "the Riverbank's rows are open, not the old character's");
        assert_eq!(profile(&inner, "Old"), old);
        // Its ticks show at once and are held.
        assert!(read(&mut inner, &[wounded_man()]));
        assert!(inner.progress.completed.contains_key("talk-wounded-man"));
        assert_eq!(inner.characters.unbound.len(), 2, "the entry and the line, for the character named next");
        // A restart of the app in that first minute does not bring the old character back.
        assert_eq!(restart(&inner).characters.active, None);
        // The first level-up names it: its own profile, with what was held and nothing else.
        assert!(read(&mut inner, &[level_up("New", 2)]));
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("New"), Some("log")));
        assert_eq!(inner.progress.completed.keys().collect::<Vec<_>>(), ["talk-wounded-man"]);
        assert_eq!(inner.characters.profiles["New"].completed.keys().collect::<Vec<_>>(), ["talk-wounded-man"]);
        assert_eq!(inner.view().level, Some(2));
        assert_eq!(profile(&inner, "Old"), old, "the old profile is unchanged");
        assert!(inner.characters.profiles.contains_key(crate::characters::DEFAULT_PROFILE), "progress from before names is not a new character's");
        // From here on it is an ordinary character: the one kept at the next login.
        read(&mut inner, &[login()]);
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("New"), Some("kept")));

        // The app started after the character was made: the same from the lines read on start.
        let mut late = old_kept();
        for l in [login(), enter("G1_1"), wounded_man()] {
            late.read_line(&l, false, true);
        }
        assert_eq!(late.characters.active, None);
        assert!(late.characters.unbound.is_empty(), "the backlog is not held as events");
        read(&mut late, &[level_up("New", 2)]);
        assert_eq!(late.characters.profiles["New"].completed.keys().collect::<Vec<_>>(), ["talk-wounded-man"]);
        assert_eq!(profile(&late, "Old"), profile(&old_kept(), "Old"));

        // A new login before anything named it (a disconnect): the old one is kept again, until
        // the Riverbank is entered.
        let mut cut = old_kept();
        read(&mut cut, &[login(), enter("G1_1"), login()]);
        assert_eq!(cut.characters.active.as_deref(), Some("Old"));
        read(&mut cut, &[enter("G1_1")]);
        assert_eq!(cut.characters.active, None);
    }

    /// T4: the character kept stays, and its ticks are made at once, wherever the sign is not
    /// there: a restart of the app or of the game mid-run, a walk back into the Riverbank, an
    /// entry into it with no login before.
    #[test]
    fn the_kept_character_ticks_at_once_where_no_new_one_shows() {
        let kept = |inner: &Inner, name: &str| {
            assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some(name), Some("kept")));
        };
        // The app restarted mid-run, the character in Clearfell: the next entry ticks at once.
        let mut inner = old_kept();
        assert!(!inner.progress.completed.contains_key("enter-grelwood"));
        assert!(read(&mut inner, &[enter("G1_4")]));
        kept(&inner, "Old");
        assert!(inner.progress.completed.contains_key("enter-grelwood"));
        // The game restarted: it puts the character back where it left.
        read(&mut inner, &[login(), enter("G1_4"), enter("G1_5")]);
        kept(&inner, "Old");
        // A walk back from the encampment into the Riverbank is no login.
        read(&mut inner, &[login(), enter("G1_town"), enter("G1_1")]);
        kept(&inner, "Old");
        assert!(inner.progress.completed.contains_key("enter-grelwood"), "its ticks are there");
        // The first entry the app reads after its own start is not known to follow a login.
        let mut started = old_kept();
        read(&mut started, &[enter("G1_1")]);
        kept(&started, "Old");
        // A character still in the Riverbank, the app restarted there: the next entry (after
        // a death) follows no login.
        let mut young = old_in_the_riverbank();
        read(&mut young, &[enter("G1_1")]);
        kept(&young, "Old");
        assert!(young.progress.completed.contains_key("talk-wounded-man"));
        // A character the log named in this login is not dropped by a later one's first entry
        // alone: only a kept binding is.
        let mut named = old_kept();
        read(&mut named, &[login(), enter("G1_2"), level_up("Old", 9), enter("G1_town"), enter("G1_1")]);
        assert_eq!((named.characters.active.as_deref(), named.characters.active_source.as_deref()), (Some("Old"), Some("log")));
    }

    /// "Old" talked to the Wounded Man and has not left the Riverbank; the app was closed and
    /// started again.
    fn old_in_the_riverbank() -> Inner {
        let mut inner = playing();
        inner.characters.select(&mut inner.progress, "Old", false).unwrap();
        play(&mut inner, &[enter("G1_1"), npc("Wounded Man", "Reach... Clearfell... Find the Miller...")]);
        let inner = restart(&inner);
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("Old"), Some("kept")));
        assert_eq!(inner.progress.completed.keys().collect::<Vec<_>>(), ["talk-wounded-man"]);
        inner
    }

    /// T4b (follow-up of 2026-12-05): the kept character was itself left in the Riverbank (a
    /// test character, an abandoned one). A login into the Riverbank is a new character all the
    /// same: its ticks do not go into that profile. The same character coming back there is
    /// "not known yet" until the log names it, and loses no tick.
    #[test]
    fn a_login_into_the_riverbank_is_a_new_character_wherever_the_kept_one_is() {
        let wounded_man = npc("Wounded Man", "Reach... Clearfell... Find the Miller...");
        let miller_dead = npc("Mortimer", "Well done! Please come inside.");
        // Two characters that both start there: "Old" is kept, a new one is made.
        let mut inner = old_in_the_riverbank();
        let old = profile(&inner, "Old");
        assert!(read(&mut inner, &[login(), enter("G1_1")]));
        assert_eq!(inner.characters.active, None, "the kept character is not the one playing");
        let view = inner.view();
        assert_eq!((view.character, view.in_zone), (None, true), "the panel: Character not known yet");
        assert!(view.steps.iter().all(|s| s.state != "done"), "the Riverbank's rows are open, not the old character's");
        assert!(read(&mut inner, &[wounded_man.clone(), miller_dead.clone()]));
        assert_eq!(profile(&inner, "Old"), old, "nothing went into the old profile");
        assert!(read(&mut inner, &[level_up("New", 2)]));
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("New"), Some("log")));
        assert_eq!(inner.characters.profiles["New"].completed.keys().collect::<Vec<_>>(), ["kill-bloated-miller", "talk-wounded-man"]);
        assert_eq!(profile(&inner, "Old"), old, "the old profile is unchanged");
        assert_eq!(inner.characters.profiles["Old"].completed.keys().collect::<Vec<_>>(), ["talk-wounded-man"]);

        // The same "Old" logs in again there: not known yet, its tick held, and both its own
        // once the log names it.
        let mut inner = old_in_the_riverbank();
        read(&mut inner, &[login(), enter("G1_1")]);
        assert_eq!(inner.characters.active, None);
        assert!(read(&mut inner, &[miller_dead]));
        assert_eq!(inner.progress.completed["kill-bloated-miller"].source, "log", "held");
        assert_eq!(inner.progress.completed["talk-wounded-man"].source, "implied", "the kill implies the row before it");
        assert!(read(&mut inner, &[level_up("Old", 2)]));
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("Old"), Some("log")));
        assert_eq!(inner.progress.completed.keys().collect::<Vec<_>>(), ["kill-bloated-miller", "talk-wounded-man"]);
        assert_eq!(inner.characters.profiles["Old"].completed.keys().collect::<Vec<_>>(), ["kill-bloated-miller", "talk-wounded-man"]);
        assert_eq!(inner.progress.completed["talk-wounded-man"].source, "log", "its own tick stays as it was");
        assert_eq!(inner.characters.profiles.keys().collect::<Vec<_>>(), ["Hero", "Old"], "no profile more (\"Hero\" is the test's first)");
        // Named at once by a death instead: the same.
        let mut inner = old_in_the_riverbank();
        read(&mut inner, &[login(), enter("G1_1"), line("INFO", ": Old has been slain.")]);
        assert_eq!(inner.characters.active.as_deref(), Some("Old"));
        assert!(inner.progress.completed.contains_key("talk-wounded-man"));

        // A restart of the app mid-run past the Riverbank still ticks at once.
        let mut inner = old_kept();
        assert!(read(&mut inner, &[enter("G1_4")]));
        assert_eq!((inner.characters.active.as_deref(), inner.characters.active_source.as_deref()), (Some("Old"), Some("kept")));
        assert!(inner.progress.completed.contains_key("enter-grelwood"));
    }

    /// R4: which rows the app can tick by itself, and the waypoint row implied by a later entry.
    #[test]
    fn tracked_rows_and_the_implied_waypoint() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_town"), enter("G1_2"), enter("G1_4")]);
        let view = inner.view();
        let tracked = |id: &str| view.steps.iter().find(|s| s.id == id).unwrap().tracked;
        assert!(tracked("enter-red-vale"), "a log trigger");
        assert!(!tracked("kill-areagne"), "a boss that never speaks: no fight is seen");
        let clearfell = inner.routes.iter().find(|r| r.zone.id == "G1_2").unwrap();
        assert!(super::tracked(clearfell.steps.iter().find(|s| s.id == "kill-beira").unwrap(), false), "a boss: her fight starts when she speaks");
        assert!(!tracked("grelwood-waypoint"), "a hand row");
        assert_eq!(tracked("grelwood-talk-una"), crate::quest_screen::READS, "a quest-tracker rule, where the tracker is read");
        play(&mut inner, &[enter("G1_6")]);
        assert!(!inner.progress.completed.contains_key("kill-areagne"), "boss rows stay out");
        // R-F5: the Grim Tangle entered without the Grelwood's waypoint: it stays open (the
        // seals trip needs it).
        assert!(!inner.progress.completed.contains_key("grelwood-waypoint"));
    }

    /// W1b (follow-up of 2026-12-06): while the quest tracker is not read in this run (the
    /// switch `BATONGA_SCREEN_RECOGNITION=0`; `Inner::quest_reading`, passed in here), a row
    /// only it can tick is a click-only row in the view: not tracked, state "manual". The
    /// page's marker, heading and walked-past rules take both from the view. Rows the log or
    /// a boss fight ticks are tracked either way.
    #[test]
    fn rows_only_the_quest_tracker_ticks_are_click_only_while_it_is_not_read() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_town"), enter("G1_2"), enter("G1_4")]);
        let row = |inner: &Inner, id: &str| {
            let view = inner.view();
            let step = view.steps.iter().find(|s| s.id == id).unwrap();
            (step.tracked, step.state.clone())
        };
        for reading in [true, false] {
            inner.quest_reading = reading;
            let only_the_tracker = if reading { (true, "open".to_string()) } else { (false, "manual".to_string()) };
            assert_eq!(row(&inner, "grelwood-talk-una"), only_the_tracker, "a quest-tracker rule, reading {reading}");
            assert_eq!(row(&inner, "enter-red-vale"), (true, "open".to_string()), "a log trigger, reading {reading}");
            assert_eq!(row(&inner, "grelwood-waypoint"), (false, "manual".to_string()), "a hand row, reading {reading}");
            assert!(!row(&inner, "kill-areagne").0, "a boss that never speaks, reading {reading}");
        }
        // Over every route: the rows only the quest tracker ticks, and the others.
        let mut only_tracker = 0;
        for step in inner.routes.iter().flat_map(|r| &r.steps).filter(|s| s.kind == "objective") {
            let otherwise = step.trigger.is_some() || (is_boss(step) && !step.silent);
            assert_eq!(tracked(step, false), otherwise, "{}: not read", step.id);
            assert_eq!(tracked(step, true), otherwise || !step.screen.is_empty(), "{}: read", step.id);
            only_tracker += usize::from(!otherwise && !step.screen.is_empty());
        }
        assert!(only_tracker > 10, "{only_tracker} rows only the quest tracker ticks");
    }

    /// R-F5: implied ticks are what a later step proves. Pickups and rows the compass leads to
    /// stay open when the player leaves without them: the campsite stash, the small ritual.
    #[test]
    fn skipped_pickups_stay_open() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_town"), enter("G1_2"), enter("G1_4")]);
        assert!(!inner.progress.completed.contains_key("abandoned-stash"));
        assert_eq!(inner.progress.completed["enter-grelwood"].source, "log");
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_11", 0);
        play(&mut inner, &[enter("G1_11"), enter("G1_12")]);
        for id in ["hunting-grounds-waypoint", "small-ritual", "kill-crowbell"] {
            assert!(!inner.progress.completed.contains_key(id), "{id}");
        }
        assert_eq!(inner.progress.completed["hunting-grounds-to-freythorn"].source, "log");
    }

    /// Rule 6 (council round 2): a boss with a reward left alive in a finished visit stays
    /// listed on a return; a pickup the app cannot see does not, nor a talk.
    #[test]
    fn a_reward_boss_left_alive_stays_listed_on_a_return() {
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_11", 0);
        // Into Freythorn without Crowbell or the ritual, to town, back by the waypoint.
        play(&mut inner, &[enter("G1_11"), enter("G1_12"), enter("G1_town"), enter("G1_11")]);
        assert_eq!(rows(&inner, false), ["kill-crowbell", "enter-ogham-farmlands"]);
        // Ticked by hand (or killed): it is gone from the return visit.
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-crowbell").unwrap();
        assert_eq!(rows(&inner, false), ["enter-ogham-farmlands"]);
        // The Grelwood's seals visit brings Areagne along while she lives.
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        play(&mut inner, &[enter("G1_5"), enter("G1_town"), enter("G1_4")]);
        assert_eq!(rows(&inner, false), ["kill-areagne", "runic-seals", "grelwood-portal-town"]);
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-areagne").unwrap();
        assert_eq!(rows(&inner, false), ["runic-seals", "grelwood-portal-town"]);
    }

    /// The owner's Red Vale of 2026-12-06: to town 20 s after entering and back. That trip is not
    /// the way on: "Portal to town" opens again, and the town entry once the zone's work is done
    /// ticks it, so the finished zone lists it instead of "quests completed". The same in every
    /// zone with a row into town (Freythorn); not where the town plans the way back (Journey's
    /// End), not once the work is done, not for a row ticked by hand.
    #[test]
    fn a_trip_to_town_and_back_opens_the_zones_portal_row_again() {
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        play(&mut inner, &[enter("G1_5"), enter("G1_town")]);
        assert_eq!(inner.progress.completed["red-vale-portal-town"].source, "log");
        play(&mut inner, &[enter("G1_5")]);
        assert!(!inner.progress.completed.contains_key("red-vale-portal-town"));
        assert_eq!(rows(&inner, false), ["obelisks-of-rust", "kill-rust-king", "red-vale-portal-town"]);
        play(&mut inner, &[npc("Ghostly Voice", "This is our land. We stand united!")]);
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-rust-king").unwrap();
        let open: Vec<String> = inner.view().steps.iter().filter(|s| s.visit == inner.view().visit && s.state != "done").map(|s| s.id.clone()).collect();
        assert_eq!(open, ["red-vale-portal-town"], "the finished zone still says where to go");
        play(&mut inner, &[enter("G1_town")]);
        assert_eq!(inner.progress.completed["red-vale-portal-town"].source, "log");
        // Its work done, a trip back leaves the row ticked.
        play(&mut inner, &[enter("G1_5")]);
        assert!(inner.progress.completed.contains_key("red-vale-portal-town"));
        // Freythorn: the same.
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_12", 0);
        play(&mut inner, &[enter("G1_12"), enter("G1_town"), enter("G1_12")]);
        assert!(!inner.progress.completed.contains_key("freythorn-portal-town"));
        // Ticked by hand: the player's word stands.
        toggle(&inner.routes.clone(), &mut inner.progress, "freythorn-portal-town").unwrap();
        play(&mut inner, &[enter("G1_town"), enter("G1_12")]);
        assert_eq!(inner.progress.completed["freythorn-portal-town"].source, "manual");
        // Left on foot instead (back into the Grelwood): the trip's tick comes back, and the
        // town's rows after it follow.
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        play(&mut inner, &[enter("G1_5"), enter("G1_town"), enter("G1_5"), enter("G1_4")]);
        assert!(inner.progress.completed.contains_key("red-vale-portal-town") && inner.progress.reopened.is_empty());
        // Journey's End: the town sends the player back for the spikes; nothing opens again.
        let mut inner = playing();
        play(&mut inner, &[enter("G4_town"), enter("G4_2_1"), enter("G4_2_2"), enter("G4_town"), enter("G4_2_2")]);
        assert!(inner.progress.completed.contains_key("journeys-end-to-town"));
        assert_eq!(inner.progress.completed["kingsmarch-to-journeys-end"].source, "log");
        // A trip from its second visit opens that visit's row, not the first's (its Tujen and
        // Hartlin still open).
        play(&mut inner, &[enter("G4_town"), enter("G4_2_2")]);
        assert!(inner.progress.completed.contains_key("journeys-end-to-town"));
        assert!(!inner.progress.completed.contains_key("journeys-end-portal-town"));
        assert_eq!(inner.progress.reopened.keys().collect::<Vec<_>>(), ["journeys-end-portal-town"]);
    }

    /// Council round 2 (Opus's replays). Act 4: Kingsmarch reached from Journey's End is the
    /// planned trip for the spikes: the town's later "Waypoint to Journey's End" is not taken
    /// as done by coming from there, nor Journey's End's "Portal to town" by coming from town.
    #[test]
    fn a_town_entry_proves_no_row_of_the_town() {
        let mut inner = playing();
        play(&mut inner, &[enter("G4_town"), enter("G4_2_1"), enter("G4_2_2"), enter("G4_town")]);
        assert!(!inner.progress.completed.contains_key("kingsmarch-to-journeys-end"));
        assert!(rows(&inner, false).contains(&"verisium-spikes".to_string()), "{:?}", rows(&inner, false));
        play(&mut inner, &[enter("G4_2_2")]);
        assert_eq!(inner.progress.completed["kingsmarch-to-journeys-end"].source, "log");
        assert!(!inner.progress.completed.contains_key("journeys-end-portal-town"));
    }

    /// The Red Vale done, the walk back into the Grelwood (for Areagne) and its waypoint to
    /// town: the town still lists the spikes, the Grelwood then the seals, the Grim Tangle
    /// Ervig (`alsoFrom` on the Red Vale's portal row).
    #[test]
    fn the_red_vale_left_on_foot_still_leads_to_the_spikes() {
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        play(&mut inner, &[enter("G1_5"), npc("Ghostly Voice", "This is our land. We stand united!"), enter("G1_4"), enter("G1_town")]);
        assert_eq!(inner.progress.completed["red-vale-portal-town"].source, "log");
        assert_eq!(rows(&inner, false), ["renly-runed-spikes", "town-to-grelwood"]);
        shows(&mut inner, "G1_4", &SEALS, &[]);
        shows(&mut inner, "G1_town", &["town-una-roots", "town-to-grim-tangle"], &[]);
        shows(&mut inner, "G1_6", &["kill-ervig", "enter-cemetery"], &[]);
        // Freythorn left on foot, town by the Hunting Grounds' waypoint: Finn's visit.
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_11", 0);
        play(&mut inner, &[enter("G1_11"), enter("G1_12"), npc("The King in the Mists", "This is not the end..."), enter("G1_11"), enter("G1_town")]);
        assert_eq!(rows(&inner, false), ["finn-charm", "town-to-hunting-grounds"]);
    }

    /// A trip to town in the middle of a visit strikes none of its work: the seals, the
    /// altars and the lever stay open.
    #[test]
    fn a_town_trip_mid_visit_strikes_nothing() {
        let mut inner = playing();
        to_the_grelwood(&mut inner);
        play(&mut inner, &[enter("G1_5"), enter("G1_town"), enter("G1_4"), enter("G1_town")]);
        for id in ["runic-seals"] {
            assert!(!inner.progress.completed.contains_key(id), "{id}");
        }
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_12", 0);
        play(&mut inner, &[enter("G1_12"), enter("G1_town"), enter("G1_12")]);
        assert!(!inner.progress.completed.contains_key("ritual-altars"));
        assert!(rows(&inner, false).contains(&"ritual-altars".to_string()));
        let mut inner = playing();
        planned_up_to(&mut inner, "G1_13_2", 0);
        play(&mut inner, &[enter("G1_13_2"), enter("G1_town")]);
        assert!(!inner.progress.completed.contains_key("lever-leitis"));
    }

    /// A character first seen in the middle of an act (or after a reset): a list nothing was
    /// done in brings no rows of its earlier visits along.
    #[test]
    fn a_list_never_seen_brings_nothing_along() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_13_2"), enter("G1_town")]);
        assert_eq!(rows(&inner, false), ["deliver-unas-lute", "leitis-gem", "town-to-ogham-village"]);
    }

    /// The quest tracker keeps being read while a kill is only "likely": its proof
    /// can still confirm it (council round 2).
    #[test]
    fn the_quest_tracker_is_still_read_for_a_likely_kill() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_5")]);
        let with_screen: Vec<String> = inner.routes.iter().flat_map(|r| &r.steps).filter(|s| !s.screen.is_empty()).map(|s| s.id.clone()).collect();
        assert!(with_screen.contains(&"kill-rust-king".to_string()));
        for id in &with_screen {
            let source = if id == "kill-rust-king" { LIKELY } else { "screen" };
            inner.progress.completed.insert(id.clone(), Completion { at: "now".into(), source: source.into(), evidence: String::new(), quest_gone: None });
        }
        assert!(inner.screen_watch().is_some(), "a likely kill is still open to the tracker");
        inner.progress.completed.get_mut("kill-rust-king").unwrap().source = "manual".into();
        assert!(inner.screen_watch().is_none());
    }

    /// R5 (decision 4 of 2026-11-13): a boss quiet for 30 s is "likely" killed; it speaking
    /// again reopens the row and the fight; a click confirms; a click on a confirmed row
    /// reopens it.
    #[test]
    fn a_quiet_boss_is_probably_done() {
        let mut inner = playing();
        play(&mut inner, &[enter("G1_2")]);
        let quiet = |inner: &mut Inner| {
            inner.fight.as_mut().unwrap().last_line = std::time::Instant::now() - FIGHT_QUIET - Duration::from_secs(1);
            assert!(inner.settle_fight());
        };
        let state = |inner: &Inner| {
            let view = inner.view();
            let row = view.steps.iter().find(|s| s.id == "kill-beira").unwrap().clone();
            (row.state, row.source)
        };
        // 1. Quiet for 30 s: ticked, but only as likely.
        let Inner { routes, progress, fight, .. } = &mut inner;
        assert!(!hear_boss(routes, progress, fight, false, "Beira of the Rotten Pack", "Sleep in ice, wake in snow."));
        assert_eq!(fight.as_ref().unwrap().step, "kill-beira");
        quiet(&mut inner);
        assert_eq!(state(&inner), ("done".into(), Some(LIKELY.into())));
        assert!(inner.fight.is_none());
        // 2. The same boss speaks again: the row opens, the fight resumes.
        let Inner { routes, progress, fight, .. } = &mut inner;
        assert!(hear_boss(routes, progress, fight, false, "Beira of the Rotten Pack", "Cold..."));
        assert_eq!(fight.as_ref().unwrap().step, "kill-beira");
        assert_eq!(state(&inner), ("manual".into(), None), "open (no kill line known for her)");
        quiet(&mut inner);
        // 3. A click confirms it: done, by hand.
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-beira").unwrap();
        assert_eq!(state(&inner), ("done".into(), Some("manual".into())));
        assert!(!inner.progress.dismissed.contains("kill-beira"));
        let Inner { routes, progress, fight, .. } = &mut inner;
        assert!(!hear_boss(routes, progress, fight, false, "Beira of the Rotten Pack", "Cold..."), "a confirmed kill stays");
        assert!(fight.is_none());
        // 4. A click on the confirmed row opens it again, as before.
        toggle(&inner.routes.clone(), &mut inner.progress, "kill-beira").unwrap();
        assert!(!inner.progress.completed.contains_key("kill-beira"));
        assert!(inner.progress.dismissed.is_empty());
        // A kill line that comes after the quiet tick makes it a logged kill.
        let mut inner = playing();
        play(&mut inner, &[enter("G1_7")]);
        let Inner { routes, progress, fight, .. } = &mut inner;
        hear_boss(routes, progress, fight, false, "Lachlann of Endless Lament", "You will not have her!");
        quiet(&mut inner);
        assert_eq!(inner.progress.completed["kill-lachlann"].source, LIKELY);
        play(&mut inner, &[npc("Lachlann of Endless Lament", "Together... at last...")]);
        assert_eq!(inner.progress.completed["kill-lachlann"].source, "log");
    }

    #[test]
    fn the_players_death_line_is_told_from_chat() {
        assert!(is_death(&line("INFO", ": Somebody has been slain.")));
        assert!(!is_death(&line("INFO", "#Somebody: the boss has been slain.")));
        assert!(!is_death(&line("INFO", "Somebody: he has been slain.")));
        assert!(!is_death(&line("INFO", ": Somebody (Ranger) is now level 2")));
    }

    /// Writes what the panel is sent at each step of Act 1 in the planned order, one JSON
    /// object per line (`{"name", "view"}`), to the file `BATONGA_VIEWS_OUT` names, for
    /// rendering the panel in a browser from a real run (`previewTracker`, the browser
    /// preview in `src/main.ts`). The character is one level under each zone, so the level
    /// targets show where they bite. Run:
    /// `BATONGA_VIEWS_OUT=<file> cargo test dump_act_one_views -- --ignored`.
    #[test]
    #[ignore = "writes a file for a render check: set BATONGA_VIEWS_OUT"]
    fn dump_act_one_views() {
        let Ok(out) = std::env::var("BATONGA_VIEWS_OUT") else { return };
        let mut inner = playing();
        let mut lines = Vec::new();
        let mut dump = |inner: &Inner, name: String| {
            lines.push(serde_json::json!({ "name": name, "view": inner.view() }).to_string());
        };
        // (zone to enter, lines spoken there afterwards)
        let said: &[(&str, &[(&str, &str)])] = &[
            ("G1_1", &[("Wounded Man", "Reach... Clearfell... Find the Miller..."), ("Mortimer", "Well done! Please come inside.")]),
            ("G1_town", &[]), ("G1_2", &[]), ("G1_4", &[]), ("G1_6", &[]), ("G1_4", &[]),
            ("G1_5", &[("Ghostly Voice", "This is our land. We stand united!")]),
            ("G1_town", &[]), ("G1_4", &[]), ("G1_town", &[]), ("G1_6", &[]), ("G1_7", &[]), ("G1_8", &[]), ("G1_7", &[]),
            ("G1_9", &[]),
            ("G1_7", &[("Lachlann the Lost", "At last! It's open! Praise the First Ones!"), ("Lachlann of Endless Lament", "Together... at last...")]),
            ("G1_11", &[]),
            ("G1_12", &[("The King in the Mists", "This is not the end...")]),
            ("G1_town", &[]), ("G1_11", &[]), ("G1_13_1", &[]), ("G1_13_2", &[]), ("G1_town", &[]), ("G1_13_2", &[]), ("G1_14", &[]),
            ("G1_15", &[("The Hooded One", "We must make haste. Let us return to Clearfell to make our preparations.")]),
            ("G1_town", &[]),
        ];
        // The reward bosses the log does not name are killed on the way: ticked as a click would.
        let kills: &[(usize, &str)] = &[(4, "kill-areagne"), (17, "kill-crowbell"), (22, "kill-executioner")];
        for (n, (area, spoken)) in said.iter().enumerate() {
            let zone = inner.routes.iter().find(|r| r.zone.id == *area).map_or(1, |r| r.zone.level);
            let own = if *area == "G1_town" { inner.progress.level.unwrap_or(1) } else { zone.saturating_sub(1).max(1) };
            note_character(&mut inner, &line("INFO", &format!(": Hero (Ranger) is now level {own}")));
            play(&mut inner, &[line("DEBUG", &format!(r#"Generating level {zone} area "{area}" with seed 1"#))]);
            dump(&inner, format!("{:02}-{area}", n + 1));
            for (k, (speaker, text)) in spoken.iter().enumerate() {
                play(&mut inner, &[npc(speaker, text)]);
                dump(&inner, format!("{:02}-{area}-said{}", n + 1, k + 1));
            }
            for (_, id) in kills.iter().filter(|(at, _)| *at == n + 1) {
                inner.click(id).unwrap();
                dump(&inner, format!("{:02}-{area}-killed", n + 1));
            }
        }
        std::fs::write(&out, lines.join("\n") + "\n").unwrap();
    }
}
