//! The game's quest tracker, read off the screen: kills and talks the log never shows.
//!
//! The log has no line when a boss dies or an NPC is talked to (measured 2026-11-13:
//! nothing between the Bloated Miller's last bark and Mortimer's line at the gate two
//! minutes later; nothing during Renly's reward talk). The tracker under the minimap
//! changes at once: "Kill the Bloated Miller and end his rage" becomes "Enter the
//! logging encampment". Its lines are the `MapPinsText` of the quest's state in the
//! game's tables (`data/quests/states.json`, from `scripts/import-quest-states.mjs`).
//!
//! A route step names, in `screen`, the tracker states that prove it done (see
//! `Condition`). While the player is in a zone with such a step open, the right column
//! under the minimap is captured about once a second and read by OCR (Windows.Media.Ocr on
//! Windows, the character screens' models on Linux; no game memory, no input). A quest's
//! state counts when two reads in a row agree.
//! A quest that leaves the list after its last state (its reward was taken) counts as
//! gone when three reads in a row show other quests but not it. That is absence, not a
//! state read: loot labels or a tooltip over the column and a misread look the same. So its
//! rows are only "probably done" (`Confirmed::gone`, `tracker::apply_screen`): the panel asks
//! "done?", and the quest read in the list again takes the tick back. Not with a controller:
//! there the tracker shows one quest at a time ("Cycle Quest 1/3"), so a quest not shown
//! is not gone.
//! See docs/quest-tracker.md.
#![cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// The tracker's column, in client heights, anchored to the right edge: from below
/// the minimap down past the longest list seen. The Miller's tracker (2488x1336,
/// 2026-11-13) has its name at 0.28 and its line at 0.31, ending 0.28 heights left
/// of the edge; longer lines and more quests need more room.
pub const TRACKER_TOP: f64 = 0.22;
pub const TRACKER_HEIGHT: f64 = 0.63;
pub const TRACKER_WIDTH: f64 = 0.75;

/// Whether this platform reads the tracker (Windows; Linux on Hyprland).
pub const READS: bool = cfg!(any(target_os = "windows", target_os = "linux"));

/// Whether the tracker is read in this run of the app: the system reads it and the reading is
/// not switched off (`identity::switched_off`). Asked once, when the tracker's state is made
/// (`tracker::Inner::quest_reading`): the rows only this reading can tick are click-only rows
/// without it (W1b, 2026-12-06).
pub fn reading() -> bool {
    READS && !crate::identity::switched_off()
}

#[derive(Debug, Clone, Deserialize)]
pub struct Quest {
    pub name: String,
    #[allow(dead_code)]
    pub act: u32,
    pub states: Vec<State>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct State {
    pub order: u32,
    pub lines: Vec<String>,
    #[serde(default)]
    pub complete: bool,
}

#[derive(Deserialize)]
struct StatesFile {
    quests: BTreeMap<String, Quest>,
}

/// Every campaign quest by id (`TheMiller`), from `data/quests/states.json`.
pub fn quests() -> &'static BTreeMap<String, Quest> {
    static QUESTS: OnceLock<BTreeMap<String, Quest>> = OnceLock::new();
    QUESTS.get_or_init(|| {
        serde_json::from_str::<StatesFile>(include_str!("../../data/quests/states.json"))
            .unwrap_or_else(|e| panic!("data/quests/states.json: {e}"))
            .quests
    })
}

/// A step's `screen` entry: which states of `quest` prove the step done.
/// - `past`: every state further on than the first state showing this line (a lower
///   `order`), the quest's completion included. For quests that go one way only.
/// - `from`: the first state showing this line (the highest `order`) and every state
///   further on. For a step whose line before it is said again elsewhere in the quest
///   ("Speak to Alva"), or the n-th of several like steps (Act 4's islands).
/// - `lines`: the states showing any of these lines ("Quest Complete": the quest left
///   the list after its last state). For quests with branches (two bosses in either order).
/// - none of them: any state of the quest (it was given).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub quest: String,
    #[serde(default)]
    pub past: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub lines: Vec<String>,
    /// Filled by `resolve`.
    #[serde(skip)]
    proof: BTreeSet<u32>,
}

impl PartialEq for Condition {
    fn eq(&self, other: &Self) -> bool {
        self.quest == other.quest && self.past == other.past && self.from == other.from && self.lines == other.lines
    }
}

impl Condition {
    /// Works out the proving states; an unknown quest or line is an error.
    pub fn resolve(&mut self, quests: &BTreeMap<String, Quest>) -> Result<(), String> {
        let quest = quests.get(&self.quest).ok_or_else(|| format!("screen: unknown quest {}", self.quest))?;
        let shows = |state: &State, text: &str| state.lines.iter().any(|l| normalize(l) == normalize(text));
        let orders_of = |text: &str| -> Result<Vec<u32>, String> {
            let found: Vec<u32> = quest.states.iter().filter(|s| shows(s, text)).map(|s| s.order).collect();
            if found.is_empty() {
                return Err(format!("screen ({}): no state shows {text:?}", self.quest));
            }
            Ok(found)
        };
        let forms = usize::from(self.past.is_some()) + usize::from(self.from.is_some()) + usize::from(!self.lines.is_empty());
        if forms > 1 {
            return Err(format!("screen ({}): one of past, from or lines", self.quest));
        }
        self.proof = match (&self.past, &self.from, self.lines.is_empty()) {
            (Some(past), _, _) => {
                let first = *orders_of(past)?.iter().min().unwrap();
                quest.states.iter().map(|s| s.order).filter(|&o| o < first).collect()
            }
            (_, Some(from), _) => {
                let earliest = *orders_of(from)?.iter().max().unwrap();
                quest.states.iter().map(|s| s.order).filter(|&o| o <= earliest).collect()
            }
            (None, None, false) => {
                let mut proof = BTreeSet::new();
                for line in &self.lines {
                    proof.extend(orders_of(line)?);
                }
                proof
            }
            (None, None, true) => quest.states.iter().map(|s| s.order).collect(),
        };
        if self.proof.is_empty() {
            return Err(format!("screen ({}): no state proves it", self.quest));
        }
        Ok(())
    }

    /// Whether the quest's state, read as one of `orders`, proves the step done: every
    /// state the read could be is a proving one.
    pub fn proves(&self, quest: &str, orders: &BTreeSet<u32>) -> bool {
        quest == self.quest && !orders.is_empty() && orders.is_subset(&self.proof)
    }
}

/// Text as compared: lower case ASCII letters and digits, apostrophes dropped
/// ("Renly's" and an OCR "Renlys" agree), anything else one space.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = true;
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2019}' | '`') {
            continue;
        }
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, &ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1).min(row[j] + 1).min(diagonal + usize::from(ca != cb));
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// The one entry `text` reads as: within `per` (one edit per that many letters; none
/// below eight letters). Two different entries equally close are no reading.
fn closest<'a, T>(entries: &'a [(String, T)], text: &str, per: usize) -> Option<&'a T> {
    let tolerance = if text.len() < 8 { 0 } else { text.len() / per };
    let mut best: Option<(usize, &(String, T))> = None;
    let mut tie = false;
    for entry in entries {
        if entry.0.len().abs_diff(text.len()) > tolerance {
            continue;
        }
        let d = distance(&entry.0, text);
        if d > tolerance {
            continue;
        }
        match best {
            Some((b, _)) if d > b => {}
            Some((b, _)) if d == b => tie = true,
            _ => {
                best = Some((d, entry));
                tie = false;
            }
        }
    }
    best.filter(|_| !tie).map(|(_, entry)| &entry.1)
}

struct Index {
    /// Normalized quest name, the quests of that name.
    names: Vec<(String, Vec<String>)>,
    /// Normalized tracker line, the (quest, state order) pairs showing it.
    lines: Vec<(String, Vec<(String, u32)>)>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut lines: BTreeMap<String, Vec<(String, u32)>> = BTreeMap::new();
        for (id, quest) in quests() {
            names.entry(normalize(&quest.name)).or_default().push(id.clone());
            for state in &quest.states {
                for line in &state.lines {
                    lines.entry(normalize(line)).or_default().push((id.clone(), state.order));
                }
            }
        }
        Index { names: names.into_iter().collect(), lines: lines.into_iter().collect() }
    })
}

/// A quest read in the tracker: the states its lines fit, and the lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub orders: BTreeSet<u32>,
    pub lines: Vec<String>,
}

/// One read of the tracker column: OCR lines, top to bottom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub quests: BTreeMap<String, Seen>,
    /// Quest names recognized: a read with none shows no tracker (a panel covers it).
    pub headers: usize,
    /// The quests read, top to bottom.
    pub listed: Vec<String>,
    /// "Cycle Quest 1/3" was read: the tracker shows one quest of several at a time (a
    /// controller's view), not the list.
    pub single: bool,
}

/// The prompt under the one quest a controller's tracker shows, as `normalize` gives it
/// ("Cycle Quest 1/3", then the buttons' glyphs).
fn is_cycle_prompt(text: &str) -> bool {
    let mut words = text.split(' ');
    let (first, second) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    (distance(first, "cycle") <= 1 && distance(second, "quest") <= 1) || distance(first, "cyclequest") <= 1
}

/// Reads the tracker's lines. A quest name starts its block; a line is taken for the
/// quest of its block, or, with no name read above it, only when one quest has it.
/// A line wrapped onto two OCR lines is read joined. A stray mark the OCR makes of the
/// line's bullet is dropped.
pub fn read(ocr: &[String]) -> Reading {
    let index = index();
    let texts: Vec<String> = ocr.iter().map(|l| normalize(l)).collect();
    let variants = |text: &str| -> Vec<String> {
        let mut out = vec![text.to_string()];
        if let Some((first, rest)) = text.split_once(' ') {
            if first.len() == 1 {
                out.push(rest.to_string());
            }
        }
        out
    };
    let line_of = |text: &str| variants(text).iter().find_map(|v| closest(&index.lines, v, 10));
    let mut reading = Reading::default();
    let mut block: Option<&Vec<String>> = None;
    let mut i = 0;
    while i < texts.len() {
        let text = &texts[i];
        if text.len() < 4 {
            i += 1;
            continue;
        }
        if is_cycle_prompt(text) {
            reading.single = true;
            i += 1;
            continue;
        }
        if let Some(ids) = variants(text).iter().find_map(|v| closest(&index.names, v, 8)) {
            block = Some(ids);
            reading.headers += 1;
            i += 1;
            continue;
        }
        let (found, used) = match line_of(text) {
            Some(found) => (Some(found), 1),
            None => match texts.get(i + 1) {
                Some(next) => (line_of(&format!("{text} {next}")), 2),
                None => (None, 1),
            },
        };
        let Some(found) = found else {
            i += 1;
            continue;
        };
        let mut pairs: Vec<&(String, u32)> = found.iter().filter(|(q, _)| block.is_some_and(|ids| ids.contains(q))).collect();
        if pairs.is_empty() {
            pairs = found.iter().collect();
        }
        let quest = &pairs[0].0;
        if pairs.iter().any(|(q, _)| q != quest) {
            i += used;
            continue;
        }
        let orders: BTreeSet<u32> = pairs.iter().map(|(_, o)| *o).collect();
        let shown = ocr[i..i + used].join(" ");
        if !reading.listed.contains(quest) {
            reading.listed.push(quest.clone());
        }
        let seen = reading.quests.entry(quest.clone()).or_insert_with(|| Seen { orders: orders.clone(), lines: vec![] });
        // A state with two lines: both read narrow it down.
        let both: BTreeSet<u32> = seen.orders.intersection(&orders).copied().collect();
        seen.orders = if both.is_empty() { orders } else { both };
        seen.lines.push(shown);
        i += used;
    }
    reading
}

/// A quest state confirmed by the reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirmed {
    pub quest: String,
    pub orders: BTreeSet<u32>,
    pub evidence: String,
    /// The change was watched: read without a break (`CONFIRM_READS`), so the player did it just
    /// now. False for a catch-up: the first confirmation since a reset (an app start, a character
    /// switch), the same state again, or a change with a break in its reading (the tracker
    /// covered, the game not in front, a read failing, the quest missing or misread in between);
    /// it ticks the rows all the same, but says nothing about where the player is
    /// (`Inner::apply_screen`).
    pub watched: bool,
    /// The state was not read: the quest was missing from the list after its last step
    /// (`GONE_READS`), and `orders` are its completed states. Absence proves less than a state
    /// read, so the rows it would prove are ticked "probably done" only, and taken back when the
    /// quest is read in the list again (`tracker::apply_screen`).
    pub gone: bool,
}

/// Reads that confirm a quest's new state: the same state twice in a row. Its change is watched
/// (`Confirmed::watched`) only when it was read without a break: the earlier state confirmed on
/// the turn of the reading loop just before the new state was first read, then the new state on
/// each of these turns; a quest that left the list, its last state confirmed just before
/// `GONE_READS` reads in a row that show it gone. A turn without a read (`Watcher::idle`), a read
/// without the quest or a misread in between makes it a catch-up. That is the safe side: a
/// misread on the turn of a change costs only the triangle (the position stays unknown until the
/// next observation), never the tick.
const CONFIRM_READS: u64 = 2;

/// Reads in a row that must show a quest gone before it counts as gone (`Confirmed::gone`).
const GONE_READS: u32 = 3;
/// A read with at most this many quests shows the whole list: the column has room for
/// more, so a quest missing from it was not cut off at the bottom.
const SHORT_LIST: usize = 3;

/// Reads after the last "Cycle Quest" prompt before the tracker counts as a list again: the
/// prompt can be missed or covered for a few reads while the one quest shown is read.
const SINGLE_HOLD: u32 = 60;

/// Turns reads into confirmed states: the same state twice in a row. A quest that leaves
/// the list counts as gone (probably complete: `Confirmed::gone`) when it was at one of its
/// last two states, `GONE_READS` reads in a row show other quests but not it, and the list
/// cannot have cut it off: a quest that was below it still shows, or the list is short. With
/// one quest shown at a time (`Reading::single`) no quest counts as gone: cycling to the next
/// one would finish the one before.
#[derive(Debug, Default)]
pub struct Watcher {
    last: BTreeMap<String, BTreeSet<u32>>,
    confirmed: BTreeMap<String, BTreeSet<u32>>,
    missing: BTreeMap<String, u32>,
    /// The quests listed below each quest when it was last read.
    below: BTreeMap<String, Vec<String>>,
    /// Reads of the tracker since the "Cycle Quest" prompt was last read; None: never.
    since_single: Option<u32>,
    /// Turns of the reading loop since the reset (`frame`, `idle`), and the turn each quest was
    /// last confirmed at (`Watcher::unbroken`).
    turn: u64,
    confirmed_at: BTreeMap<String, u64>,
}

impl Watcher {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A turn of the reading loop without a read: the game not in front, a capture or read that
    /// failed, nothing open to the tracker. A change read across one is a catch-up.
    pub fn idle(&mut self) {
        self.turn += 1;
    }

    /// Whether `quest` was last confirmed exactly `reads` turns ago: the change confirmed now was
    /// read on every turn since, without a break (`CONFIRM_READS`). A turn without a read or a
    /// read without the quest's new state puts the earlier confirmation further back.
    fn unbroken(&self, quest: &str, reads: u64) -> bool {
        self.turn.checked_sub(reads).is_some_and(|at| self.confirmed_at.get(quest) == Some(&at))
    }

    pub fn frame(&mut self, reading: &Reading) -> Vec<Confirmed> {
        self.turn += 1;
        let quests = quests();
        let mut out = Vec::new();
        for (quest, seen) in &reading.quests {
            if self.last.get(quest) == Some(&seen.orders) {
                let name = quests.get(quest).map_or(quest.as_str(), |q| q.name.as_str());
                // The same state again is no change; another one is watched if the last was
                // confirmed just before.
                let changed = self.confirmed.get(quest).is_some_and(|before| *before != seen.orders);
                out.push(Confirmed {
                    quest: quest.clone(),
                    orders: seen.orders.clone(),
                    evidence: format!("Quest tracker: {name}: {}", seen.lines.join(" / ")),
                    watched: changed && self.unbroken(quest, CONFIRM_READS),
                    gone: false,
                });
                self.confirmed.insert(quest.clone(), seen.orders.clone());
                self.confirmed_at.insert(quest.clone(), self.turn);
            }
            self.missing.remove(quest);
        }
        for (at, quest) in reading.listed.iter().enumerate() {
            self.below.insert(quest.clone(), reading.listed[at + 1..].to_vec());
        }
        if reading.single {
            self.since_single = Some(0);
        } else if reading.headers > 0 {
            self.since_single = self.since_single.map(|reads| reads.saturating_add(1));
        }
        let single = self.since_single.is_some_and(|reads| reads <= SINGLE_HOLD);
        if single {
            self.missing.clear();
        }
        // Only a read that shows the tracker (a name, another quest) can show a quest gone,
        // and only a read of the list.
        if !single && reading.headers > 0 && !reading.quests.is_empty() {
            let gone: Vec<String> = self.confirmed.keys().filter(|q| !reading.quests.contains_key(*q)).cloned().collect();
            for quest in gone {
                let Some(data) = quests.get(&quest) else { continue };
                // Its last two states (a reward talk, the step before it): a quest further
                // back that seems gone was misread, not finished.
                let mut open: Vec<u32> = data.states.iter().filter(|s| !s.complete).map(|s| s.order).collect();
                open.sort_unstable();
                let near_end = open.get(1).or(open.first()).is_some_and(|&end| self.confirmed[&quest].iter().all(|&o| o <= end));
                let below_shows = self.below.get(&quest).is_some_and(|b| b.iter().any(|q| reading.quests.contains_key(q)));
                if !(near_end && (below_shows || reading.quests.len() <= SHORT_LIST)) {
                    self.missing.remove(&quest);
                    continue;
                }
                let count = self.missing.entry(quest.clone()).or_default();
                *count += 1;
                if *count >= GONE_READS {
                    let orders: BTreeSet<u32> = data.states.iter().filter(|s| s.complete).map(|s| s.order).collect();
                    out.push(Confirmed {
                        quest: quest.clone(),
                        orders,
                        evidence: format!("Quest tracker: {} left the list after its last step", data.name),
                        watched: self.unbroken(&quest, u64::from(GONE_READS)),
                        gone: true,
                    });
                    self.confirmed.remove(&quest);
                    self.confirmed_at.remove(&quest);
                    self.missing.remove(&quest);
                    self.below.remove(&quest);
                }
            }
        }
        self.last = reading.quests.iter().map(|(q, s)| (q.clone(), s.orders.clone())).collect();
        out
    }
}

/// What one try at the tracker column gave.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[derive(Debug, PartialEq)]
enum Look {
    /// The column's lines of text, top to bottom; none when it shows no text.
    Lines(Vec<String>),
    /// No read this time, in ordinary play: the game not in front, the column covered.
    Away,
    /// The capture or the reading failed: why, for the terminal.
    Failed(String),
    /// The reader cannot work until something is fixed: the reason for the panel where it
    /// names the fix (else empty), and why, for the terminal.
    Broken { reason: &'static str, error: String },
}

/// The tracker column as a platform reads it.
#[cfg(any(target_os = "windows", target_os = "linux"))]
trait Column {
    fn look(&mut self, app: &tauri::AppHandle) -> Look;
    /// No step is open to the tracker: what the reader holds for reading can go.
    fn rest(&mut self) {}
}

/// Turns in a row that end in an error before the panel says the tracker is not read: ten
/// seconds, longer than a window being moved or a screenshot that came late.
#[cfg(any(target_os = "windows", target_os = "linux"))]
const FAILED_READS: u32 = 10;

/// How long a reader that could not start waits before its start is tried again (Q2b,
/// 2026-12-05). Since Q2 it was tried with every turn, which on Linux was a screenshot of the
/// column and a load of the models every second for as long as the models did not load.
#[cfg(any(target_os = "windows", target_os = "linux"))]
const TRY_AGAIN: std::time::Duration = std::time::Duration::from_secs(30);

/// Whether the reader works, for the panel (Q2, council finding F4 of 2026-12-05: a reader
/// that could not start or whose every read failed said so in the terminal only, and the
/// player waited for ticks that never came). Failing: the reader cannot start (`Look::Broken`),
/// or its last `FAILED_READS` turns in a row ended in an error while a step was open to the
/// tracker. The first good read clears it. Ordinary play is never failing: the game not in
/// front or the column covered (`Look::Away`: neither counted nor a good read), a column with
/// no quest in it (a good read), no step open to the tracker (`rest`). A reader that could not
/// start is said at once and tried again every `TRY_AGAIN`; in between its turns are skipped
/// (`waits`): no capture, no reading.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[derive(Default)]
struct Health {
    /// Turns in a row that ended in a capture or reading error.
    errors: u32,
    /// The reader cannot start: the reason where it names the fix, else empty.
    broken: Option<String>,
    /// When its start was last tried and failed; none once a turn got past the start.
    tried: Option<std::time::Instant>,
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
impl Health {
    /// Whether this turn is skipped: the reader could not start less than `TRY_AGAIN` ago.
    fn waits(&self, now: std::time::Instant) -> bool {
        self.tried.is_some_and(|at| now.saturating_duration_since(at) < TRY_AGAIN)
    }

    /// One turn's outcome, at `now`. True when what the panel says changed.
    fn turn(&mut self, look: &Look, now: std::time::Instant) -> bool {
        let before = self.problem();
        self.tried = None;
        match look {
            Look::Lines(_) => *self = Self::default(),
            Look::Away => {}
            Look::Failed(_) => self.errors = self.errors.saturating_add(1),
            Look::Broken { reason, .. } => {
                self.broken = Some(reason.to_string());
                self.tried = Some(now);
            }
        }
        before != self.problem()
    }

    /// No step is open to the tracker: nothing is read, so no read fails. A reader that cannot
    /// start stays said. True when what the panel says changed.
    fn rest(&mut self) -> bool {
        let before = self.problem();
        self.errors = 0;
        before != self.problem()
    }

    /// None while the reader is fine (`TrackerView::quest_not_read`); else the reason where it
    /// names the fix, empty where none does.
    fn problem(&self) -> Option<String> {
        self.broken.clone().or_else(|| (self.errors >= FAILED_READS).then(String::new))
    }
}

/// Tells the panel how the reader fares, where that changed.
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn report(app: &tauri::AppHandle, problem: Option<String>) {
    use tauri::{Emitter, Manager};
    let tracker = app.state::<crate::tracker::Tracker>();
    let mut inner = crate::relock(&tracker.0);
    if inner.problems.quest_not_read != problem {
        inner.problems.quest_not_read = problem;
        let _ = app.emit("tracker-state", inner.view());
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
const EVERY: std::time::Duration = std::time::Duration::from_millis(1000);

/// `BATONGA_QUEST_DIAGNOSTICS=<file>`: each new read (OCR lines, what they fit, what
/// was confirmed) as a JSON line, for a live test.
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn trace(lines: &[String], reading: &Reading, confirmed: &[Confirmed], last: &mut Vec<String>) {
    let Some(path) = std::env::var_os("BATONGA_QUEST_DIAGNOSTICS") else { return };
    if lines == last.as_slice() && confirmed.is_empty() {
        return;
    }
    *last = lines.to_vec();
    let quests: serde_json::Map<String, serde_json::Value> = reading
        .quests
        .iter()
        .map(|(q, s)| (q.clone(), serde_json::json!({ "orders": s.orders, "lines": s.lines })))
        .collect();
    let confirmed: Vec<_> = confirmed.iter().map(|c| serde_json::json!({ "quest": c.quest, "orders": c.orders, "watched": c.watched, "gone": c.gone })).collect();
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let entry = serde_json::json!({ "at": secs, "ocr": lines, "headers": reading.headers, "single": reading.single, "quests": quests, "confirmed": confirmed });
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut file| {
        use std::io::Write;
        writeln!(file, "{entry}")
    });
}

/// Reads `column` about once a second, only while a step that the tracker can tick is open,
/// and ticks what the reads confirm. Never returns.
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn watch(app: tauri::AppHandle, mut column: impl Column) {
    use tauri::{Emitter, Manager};
    let mut watcher = Watcher::default();
    let mut character: Option<String> = None;
    let mut traced = Vec::new();
    let mut health = Health::default();
    // The error said last in the terminal: once, not with every turn it lasts.
    let mut said = String::new();
    loop {
        std::thread::sleep(EVERY);
        crate::guarded("Quest tracker: a read", || {
            let watching = crate::relock(&app.state::<crate::tracker::Tracker>().0).screen_watch();
            if watching != character {
                watcher.reset();
                character = watching.clone();
            }
            if watching.is_none() {
                column.rest();
                watcher.idle();
                if health.rest() {
                    report(&app, health.problem());
                }
                return;
            }
            // A reader that could not start: nothing is captured or read until the next try.
            if health.waits(std::time::Instant::now()) {
                watcher.idle();
                return;
            }
            let look = column.look(&app);
            match &look {
                Look::Failed(error) | Look::Broken { error, .. } if *error != said => {
                    eprintln!("Quest tracker: {error}");
                    said.clone_from(error);
                }
                Look::Lines(_) => said.clear(),
                _ => {}
            }
            if health.turn(&look, std::time::Instant::now()) {
                report(&app, health.problem());
            }
            let Look::Lines(lines) = look else {
                watcher.idle();
                return;
            };
            let reading = read(&lines);
            let confirmed = watcher.frame(&reading);
            trace(&lines, &reading, &confirmed, &mut traced);
            if confirmed.is_empty() {
                return;
            }
            let tracker = app.state::<crate::tracker::Tracker>();
            let mut inner = crate::relock(&tracker.0);
            // The character may have changed while the frame was read.
            if inner.screen_watch() != character {
                return;
            }
            let fighting = inner.fight.is_some();
            let mut changed = false;
            for c in &confirmed {
                changed |= inner.apply_screen(&c.quest, &c.orders, &c.evidence, c.watched, c.gone);
            }
            if !changed {
                return;
            }
            inner.save();
            inner.sync_navigation(&app);
            let _ = app.emit("tracker-state", inner.view());
            inner.settle_fight();
            let now = inner.fight.is_some();
            drop(inner);
            if now != fighting {
                crate::set_fight(&app, now);
            }
        });
    }
}

/// Starts reading the tracker (Windows, Linux; elsewhere nothing). Not with
/// `BATONGA_SCREEN_RECOGNITION=0` (`identity::switched_off`), on either system: no capture,
/// no OCR, and no "Quest tracker not read" line, since nothing reports.
pub fn spawn(app: tauri::AppHandle) {
    if crate::identity::switched_off() {
        return;
    }
    #[cfg(target_os = "windows")]
    windows::spawn(app);
    #[cfg(target_os = "linux")]
    linux::spawn(app);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = app;
}

#[cfg(target_os = "windows")]
#[path = "quest_screen_windows.rs"]
mod windows;

#[cfg(target_os = "linux")]
#[path = "quest_screen_linux.rs"]
mod linux;

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|t| t.to_string()).collect()
    }

    fn condition(quest: &str, past: Option<&str>, lines: &[&str]) -> Condition {
        let mut c = Condition {
            quest: quest.into(),
            past: past.map(Into::into),
            from: None,
            lines: lines.iter().map(|l| l.to_string()).collect(),
            proof: BTreeSet::new(),
        };
        c.resolve(quests()).unwrap();
        c
    }

    #[test]
    fn the_millers_tracker_after_the_kill() {
        // OCR of the owner's screenshot (2026-11-13, Windows.Media.Ocr on the column).
        let reading = read(&lines(&["Reaching Clearfell", "Enter the logging encampment"]));
        assert_eq!(reading.headers, 1);
        assert_eq!(reading.quests["TheMiller"].orders, BTreeSet::from([4]));
        let kill = condition("TheMiller", Some("Kill the Bloated Miller and end his rage"), &[]);
        assert!(kill.proves("TheMiller", &reading.quests["TheMiller"].orders));
        let reward = condition("TheMiller", Some("Take Renly's reward"), &[]);
        assert!(!reward.proves("TheMiller", &reading.quests["TheMiller"].orders));
        // Before the kill the step stays open.
        let before = read(&lines(&["Reaching Clearfell", "Kill the Bloated Miller and end his rage"]));
        assert!(!kill.proves("TheMiller", &before.quests["TheMiller"].orders));
    }

    #[test]
    fn misreads_bullets_and_wrapped_lines() {
        let reading = read(&lines(&["Reachinq Clearfell", "• Enter the loqging encampment"]));
        assert_eq!(reading.quests["TheMiller"].orders, BTreeSet::from([4]));
        let wrapped = read(&lines(&["Secrets in the Dark", "Find the entrance to the Red Vale in the", "Grelwood"]));
        assert!(wrapped.quests["TreeOfSouls"].orders.contains(&28));
        // Short words and labels in the column match nothing.
        assert!(read(&lines(&["Renly", "Rusted Cuirass", "Una", "Checkpoint"])).quests.is_empty());
    }

    #[test]
    fn a_shared_line_needs_its_quest_name() {
        // "Pick up Draven's Memorial Key Piece" is in one quest only; "Speak to Una" in several.
        let shared: Vec<&String> = index().lines.iter().filter(|(_, p)| {
            let first = &p[0].0;
            p.iter().any(|(q, _)| q != first)
        }).map(|(l, _)| l).collect();
        assert!(!shared.is_empty());
        let line = shared[0].clone();
        assert!(read(&[line.clone()]).quests.is_empty());
    }

    /// X5, X6 (the way, fix passes 3 and 4): a change is an observation of the player only when
    /// it was read without a break: the earlier state confirmed on the turn just before the new
    /// one was first read. The first confirmation since a reset, the same state again, and a
    /// change across a turn without a read, a covered tracker, or a read without the quest are
    /// catch-ups. Leaving the list follows the same rule.
    #[test]
    fn a_change_is_watched_only_when_read_without_a_break() {
        let miller = |confirmed: &[Confirmed]| confirmed.iter().find(|c| c.quest == "TheMiller").map(|c| c.watched);
        let kill = read(&lines(&["Reaching Clearfell", "Kill the Bloated Miller and end his rage"]));
        let after = read(&lines(&["Reaching Clearfell", "Enter the logging encampment"]));
        let other = read(&lines(&["Treacherous Ground", "Kill the Devourer"]));
        let covered = Reading::default();
        let mut watcher = Watcher::default();
        watcher.frame(&kill);
        assert_eq!(miller(&watcher.frame(&kill)), Some(false), "the first confirmation since a reset");
        assert_eq!(miller(&watcher.frame(&kill)), Some(false), "the same state again: no change");
        watcher.frame(&after);
        assert_eq!(miller(&watcher.frame(&after)), Some(true), "read without a break");
        // A break before the new state, or between its two reads: a catch-up.
        enum Turn<'a> { Read(&'a Reading), Idle }
        let breaks: [(&str, Vec<Turn>); 6] = [
            ("one turn without a read before the change", vec![Turn::Idle, Turn::Read(&after), Turn::Read(&after)]),
            ("two turns without a read", vec![Turn::Idle, Turn::Idle, Turn::Read(&after), Turn::Read(&after)]),
            ("a turn without a read between the new state's reads", vec![Turn::Read(&after), Turn::Idle, Turn::Read(&after)]),
            ("two covered reads (the reviewer's turns 2, 5, 6)", vec![Turn::Read(&covered), Turn::Read(&covered), Turn::Read(&after), Turn::Read(&after)]),
            ("the quest missing from one readable read", vec![Turn::Read(&other), Turn::Read(&after), Turn::Read(&after)]),
            ("the quest misread once", vec![Turn::Read(&kill), Turn::Read(&after), Turn::Read(&kill), Turn::Read(&after), Turn::Read(&after)]),
        ];
        for (what, turns) in breaks {
            let mut watcher = Watcher::default();
            watcher.frame(&kill);
            watcher.frame(&kill);
            // Each ends with the new state's second read: what it confirms.
            let mut last = None;
            for turn in turns {
                match turn {
                    Turn::Read(reading) => last = miller(&watcher.frame(reading)),
                    Turn::Idle => watcher.idle(),
                }
            }
            assert_eq!(last, Some(false), "{what}: a catch-up");
        }
        // Left the list: watched straight after its last state; a catch-up with one turn without
        // a read before or among the gone reads, or one covered read among them.
        let reward = read(&lines(&["Reaching Clearfell", "Take Renly's reward", "Treacherous Ground", "Kill the Devourer"]));
        for (what, idle_at, covered_at, watched) in [
            ("unbroken", None, None, true),
            ("a turn without a read before", Some(0), None, false),
            ("a turn without a read among", Some(1), None, false),
            ("a covered read among", None, Some(1), false),
        ] {
            let mut watcher = Watcher::default();
            watcher.frame(&reward);
            watcher.frame(&reward);
            let mut gone = Vec::new();
            for at in 0..GONE_READS {
                if idle_at == Some(at) {
                    watcher.idle();
                }
                if covered_at == Some(at) {
                    gone.extend(watcher.frame(&covered));
                }
                gone.extend(watcher.frame(&other));
            }
            assert_eq!(miller(&gone), Some(watched), "left the list, {what}");
        }
    }

    /// Q2 (council F4): the reader failing is a state the panel shows: it cannot start, or its
    /// last `FAILED_READS` turns in a row failed. A good read clears it. Ordinary play (the
    /// game not in front, a column with no quest, no step open to the tracker) is never failing.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    #[test]
    fn the_reader_failing_is_said_and_a_good_read_clears_it() {
        let failed = || Look::Failed("grim did not answer within 2s".into());
        let good = || Look::Lines(vec!["The Mysterious Shade".into(), "Enter the Hunting Grounds".into()]);
        let now = std::time::Instant::now();
        let mut health = Health::default();
        assert_eq!(health.problem(), None);
        // Ordinary play: no line. The game not in front, no quest in the column, reads that work.
        for look in [Look::Away, Look::Lines(Vec::new()), good(), Look::Away] {
            assert!(!health.turn(&look, now));
        }
        assert!(!health.rest());
        assert_eq!(health.problem(), None);
        // A few failed turns are not a failing reader (a window moved, a screenshot came late)…
        for _ in 1..FAILED_READS {
            assert!(!health.turn(&failed(), now));
        }
        assert_eq!(health.problem(), None);
        // …and the game not in front neither counts nor ends the row of them.
        assert!(!health.turn(&Look::Away, now));
        assert!(health.turn(&failed(), now), "the tenth in a row: said");
        assert_eq!(health.problem().as_deref(), Some(""), "no reason: nothing names a fix");
        assert!(!health.turn(&failed(), now) && !health.turn(&Look::Away, now), "said once, and kept");
        assert!(health.problem().is_some());
        // The first good read clears it; a column with no quest in it is a good read.
        assert!(health.turn(&Look::Lines(Vec::new()), now));
        assert_eq!(health.problem(), None);
        // Failures with a good read between them are not in a row.
        for _ in 1..FAILED_READS {
            health.turn(&failed(), now);
        }
        health.turn(&good(), now);
        for _ in 1..FAILED_READS {
            assert!(!health.turn(&failed(), now));
        }
        assert_eq!(health.problem(), None);
        // No step open to the tracker: nothing is read, so nothing fails.
        assert!(health.turn(&failed(), now));
        assert!(health.rest());
        assert_eq!(health.problem(), None);
        // A reader that cannot start is said at once, with the reason where it names the fix,
        // and stays said while nothing is read; the first good read clears it.
        let broken = Look::Broken { reason: "English OCR not installed", error: "no OCR engine".into() };
        assert!(health.turn(&broken, now));
        assert_eq!(health.problem().as_deref(), Some("English OCR not installed"));
        assert!(!health.turn(&broken, now) && !health.rest() && !health.turn(&Look::Away, now));
        assert_eq!(health.problem().as_deref(), Some("English OCR not installed"));
        assert!(health.turn(&good(), now));
        assert_eq!(health.problem(), None);
        // The models that do not load name no fix.
        assert!(health.turn(&Look::Broken { reason: "", error: "text reading model: bad".into() }, now));
        assert_eq!(health.problem().as_deref(), Some(""));
    }

    /// Q2b (follow-up of 2026-12-05): a reader that cannot start is said at once and tried
    /// again every `TRY_AGAIN`; the turns in between are skipped, so nothing is captured or
    /// loaded every second for as long as it lasts. Once it starts, every turn reads again,
    /// and the first good read clears the line.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    #[test]
    fn a_reader_that_cannot_start_is_tried_again_every_half_minute() {
        let secs = std::time::Duration::from_secs;
        let start = std::time::Instant::now();
        let broken = Look::Broken { reason: "", error: "text reading model: bad".into() };
        let mut health = Health::default();
        assert!(!health.waits(start), "the first turn tries");
        assert!(health.turn(&broken, start), "said at once");
        // The turns of the next half minute are skipped: no try, the line stays.
        for after in [0, 1, 15, 29] {
            assert!(health.waits(start + secs(after)), "{after} s");
        }
        assert_eq!(health.problem().as_deref(), Some(""));
        // Then one try; failing again, it waits from that try on.
        let second = start + TRY_AGAIN;
        assert!(!health.waits(second));
        assert!(!health.turn(&broken, second), "nothing new to say");
        assert!(health.waits(second + secs(29)) && !health.waits(second + TRY_AGAIN));
        // No step open to the tracker in between: the wait and the line stay.
        assert!(!health.rest());
        assert!(health.waits(second + secs(1)));
        // The try that starts it (the game not in front just then): every turn reads again,
        // and the line stays until the first good read.
        let third = second + TRY_AGAIN;
        assert!(!health.turn(&Look::Away, third));
        assert!(!health.waits(third + secs(1)));
        assert_eq!(health.problem().as_deref(), Some(""));
        assert!(health.turn(&Look::Lines(Vec::new()), third + secs(1)), "cleared by the first good read");
        assert_eq!(health.problem(), None);
        assert!(!health.waits(third + secs(2)));
        // Reads that fail are not a reader that cannot start: tried with every turn.
        for n in 0..=FAILED_READS as u64 {
            health.turn(&Look::Failed("grim did not answer within 2s".into()), third + secs(3 + n));
            assert!(!health.waits(third + secs(3 + n)));
        }
        assert_eq!(health.problem().as_deref(), Some(""));
        // A start that failed and a good read at the next try: no wait left behind.
        health.turn(&broken, start);
        health.turn(&Look::Lines(Vec::new()), start + TRY_AGAIN);
        assert!(!health.waits(start + TRY_AGAIN) && health.problem().is_none());
    }

    #[test]
    fn two_reads_confirm_and_a_finished_quest_leaves() {
        let mut watcher = Watcher::default();
        let reward = read(&lines(&["Reaching Clearfell", "Take Renly's reward", "Treacherous Ground", "Kill the Devourer"]));
        assert!(watcher.frame(&reward).is_empty());
        let confirmed = watcher.frame(&reward);
        assert_eq!(confirmed.len(), 2);
        // Renly's talk: the Miller's quest is gone, the other one still shows.
        let after = read(&lines(&["Treacherous Ground", "Kill the Devourer"]));
        assert!(watcher.frame(&after).iter().all(|c| c.quest != "TheMiller"));
        assert!(watcher.frame(&after).iter().all(|c| c.quest != "TheMiller"));
        let done = watcher.frame(&after);
        let miller = done.iter().find(|c| c.quest == "TheMiller").expect("quest left the list");
        let talk = condition("TheMiller", Some("Take Renly's reward"), &[]);
        assert!(talk.proves("TheMiller", &miller.orders));
        // Absence, not a state read (Q1): said so, and only for the quest that left.
        assert!(miller.gone && done.iter().all(|c| c.gone == (c.quest == "TheMiller")), "{done:?}");
        assert!(confirmed.iter().all(|c| !c.gone), "a state read is not absence");
        // Read in the list again: confirmed as any state, so the tick can be taken back.
        assert!(watcher.frame(&reward).iter().all(|c| c.quest != "TheMiller"));
        let back = watcher.frame(&reward);
        let miller = back.iter().find(|c| c.quest == "TheMiller").expect("read again");
        assert!(!miller.gone && !miller.watched && !talk.proves("TheMiller", &miller.orders));
        // A covered tracker (nothing read) shows nothing gone.
        let mut watcher = Watcher::default();
        watcher.frame(&reward);
        watcher.frame(&reward);
        for _ in 0..5 {
            assert!(watcher.frame(&Reading::default()).is_empty());
        }
    }

    #[test]
    fn a_controllers_tracker_shows_one_quest_and_none_is_gone() {
        // The owner's tracker of 2026-12-04, played with a controller.
        let burrow = lines(&["Treacherous Ground", "Search Clearfell to find the Mud Burrow entrance", "Slay the Devourer in its lair", "Cycle Quest 1/3 L1 +"]);
        let reading = read(&burrow);
        assert!(reading.single);
        assert_eq!(reading.quests["MudBurrower"].orders, BTreeSet::from([4]));
        assert!(read(&lines(&["Treacherous Ground", "Kill the Devourer", "Cycle Ouest 2/3"])).single, "one letter misread");
        assert!(read(&lines(&["Treacherous Ground", "Kill the Devourer", "CycleQuest 2/3"])).single, "read as one word");
        assert!(!read(&lines(&["Treacherous Ground", "Kill the Devourer"])).single);
        // The Miller's quest at its reward talk, then cycled to the next quest: not finished,
        // also while the prompt is not read for some reads.
        let mut watcher = Watcher::default();
        let reward = read(&lines(&["Reaching Clearfell", "Take Renly's reward", "Cycle Quest 1/2"]));
        watcher.frame(&reward);
        assert_eq!(watcher.frame(&reward).len(), 1);
        let cycled = read(&burrow);
        let unprompted = read(&burrow[..3]);
        for reading in [&cycled, &cycled, &cycled, &unprompted, &unprompted, &unprompted, &unprompted] {
            assert!(watcher.frame(reading).iter().all(|c| c.quest != "TheMiller"));
        }
        // Its states still count: the next one shown ticks what it proves.
        let confirmed = watcher.frame(&cycled);
        assert!(confirmed.iter().any(|c| c.quest == "MudBurrower" && c.orders == BTreeSet::from([4])));
    }

    #[test]
    fn a_quest_gone_before_its_last_state_is_not_complete() {
        let mut watcher = Watcher::default();
        let kill = read(&lines(&["Reaching Clearfell", "Kill the Bloated Miller and end his rage", "Treacherous Ground", "Kill the Devourer"]));
        watcher.frame(&kill);
        watcher.frame(&kill);
        let other = read(&lines(&["Treacherous Ground", "Kill the Devourer"]));
        for _ in 0..5 {
            assert!(watcher.frame(&other).iter().all(|c| c.quest != "TheMiller"));
        }
    }

    #[test]
    fn a_reward_taken_at_once_still_finishes_the_quest() {
        // "Take Renly's reward" may show for less than two reads: the Miller's quest is
        // gone straight from "Talk to the Blacksmith", and Renly's next quest shows.
        let mut watcher = Watcher::default();
        let town = read(&lines(&["Reaching Clearfell", "Talk to the Blacksmith"]));
        watcher.frame(&town);
        watcher.frame(&town);
        let after = read(&lines(&["Treacherous Ground", "Search Clearfell to find the Mud Burrow entrance", "Slay the Devourer in its lair"]));
        let mut done = Vec::new();
        for _ in 0..3 {
            done.extend(watcher.frame(&after));
        }
        assert!(done.iter().any(|c| c.quest == "TheMiller" && c.orders == BTreeSet::from([0])));
    }

    #[test]
    fn a_long_list_may_have_cut_a_quest_off() {
        let mut watcher = Watcher::default();
        let long = read(&lines(&[
            "Secrets in the Dark", "Travel through Clearfell to the Grelwood",
            "Treacherous Ground", "Kill the Devourer",
            "The Lost Lute", "Retrieve Una's Lute",
            "Ominous Altars", "Defeat the King in the Mists",
            "Reaching Clearfell", "Talk to the Blacksmith",
        ]));
        watcher.frame(&long);
        watcher.frame(&long);
        let cut = read(&lines(&[
            "Secrets in the Dark", "Travel through Clearfell to the Grelwood",
            "Treacherous Ground", "Kill the Devourer",
            "The Lost Lute", "Retrieve Una's Lute",
            "Ominous Altars", "Defeat the King in the Mists",
        ]));
        for _ in 0..5 {
            assert!(watcher.frame(&cut).iter().all(|c| c.quest != "TheMiller"));
        }
    }

    #[test]
    fn branches_by_lines() {
        // Asinia first: her key piece picked up, then Draven: "Pick up Draven's Memorial
        // Key Piece" with Asinia's key held (order 14) proves Draven dead.
        let draven = condition("GraveyardFight", None, &["Pick up Draven's Memorial Key Piece"]);
        assert!(draven.proves("GraveyardFight", &BTreeSet::from([9, 14])));
        assert!(!draven.proves("GraveyardFight", &BTreeSet::from([15])));
    }

    #[test]
    fn bad_conditions_fail() {
        let mut c = Condition { quest: "Nope".into(), past: None, from: None, lines: vec![], proof: BTreeSet::new() };
        assert!(c.resolve(quests()).is_err());
        let mut c = Condition { quest: "TheMiller".into(), past: Some("Not a line".into()), from: None, lines: vec![], proof: BTreeSet::new() };
        assert!(c.resolve(quests()).is_err());
    }
}
