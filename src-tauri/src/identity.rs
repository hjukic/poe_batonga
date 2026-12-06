//! Session-safe character binding. Screen extraction runs separately from log tracking.
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use std::{path::PathBuf, sync::{Mutex, OnceLock}};

static TRACE: OnceLock<Option<(PathBuf, Mutex<()>)>> = OnceLock::new();

/// Opt-in, bounded local diagnostics. Never called from the input hook.
pub fn trace(stage: &str, details: serde_json::Value) {
    let Some(Some((path, lock))) = TRACE.get() else { return };
    let _guard = crate::relock(lock);
    let result = (|| -> std::io::Result<()> {
        use std::io::Write;
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        if std::fs::metadata(path).is_ok_and(|m| m.len() > 2_000_000) {
            let previous = path.with_extension("previous.log");
            if previous.exists() { std::fs::remove_file(&previous)?; }
            std::fs::rename(path, previous)?;
        }
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        writeln!(std::fs::OpenOptions::new().create(true).append(true).open(path)?, "{}",
            serde_json::json!({"timeMs":time,"pid":std::process::id(),"stage":stage,"details":details}))
    })();
    if let Err(error) = result { eprintln!("Identity diagnostics: {error}"); }
}

// The character screens are read on Windows (Windows OCR) and on Linux under Hyprland
// (PaddleOCR's models, `identity_ocr.rs`; v0.1.120). Linux read them with tesseract from
// v0.1.112 to v0.1.116, which was removed for its misread names (owner, 2026-11-13: "log as
// main source, remove that linux tesseract"). The game's log names the character too, on
// every level-up and death (`tracker::character_in_line`, `Characters::bind_from_log`), on
// every platform; the screen names it at Play, before any such line.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[path = "identity_native.rs"]
mod shared;
#[cfg(target_os = "windows")]
#[path = "identity_windows.rs"]
mod native;
#[cfg(target_os = "linux")]
#[path = "identity_linux.rs"]
mod native;
#[cfg(target_os = "linux")]
#[path = "identity_ocr.rs"]
mod ocr;
/// The quest tracker's column is read by the same models (`quest_screen_linux.rs`).
#[cfg(target_os = "linux")]
pub(crate) use ocr::{scale_for, LineReader};

/// On quit: Linux removes its Hyprland input binds (`identity_linux.rs`).
pub fn stop() {
    #[cfg(target_os = "linux")]
    native::stop();
}

/// The switch that turns every reading of the game's screen off, on Windows and on Linux:
/// `BATONGA_SCREEN_RECOGNITION=0` in the app's environment. No capture, no OCR, no input
/// hooks or binds: the character screens (`spawn`) and the quest tracker
/// (`quest_screen::spawn`) are not read, and the panel has no "Quest tracker not read" line.
/// The log and the character chosen in Settings still tell who plays; the rows the quest
/// tracker would tick are ticked by hand. It is the way out for a session where the reading
/// misbehaves or costs frames, with no rebuild (W1, 2026-12-05: only Linux looked at it, and
/// the Windows reader had never run on the co-owner's machine).
pub fn switched_off() -> bool {
    is_off(std::env::var(SWITCH).ok().as_deref())
}

const SWITCH: &str = "BATONGA_SCREEN_RECOGNITION";

/// Only "0" switches it off. Spaces around it are dropped: `set NAME=0 && app.exe` in a
/// Windows `cmd` sets "0 ".
fn is_off(value: Option<&str>) -> bool {
    value.map(str::trim) == Some("0")
}

/// Whether the last chosen character stays chosen while nothing names another: everywhere
/// but on Windows (`Characters::keep_chosen`; the owner's Linux, 2026-11-13). There a screen
/// read or a log line replaces it; on Windows a login leaves the character unknown until one
/// of them names it.
pub fn keeps_last() -> bool {
    !cfg!(target_os = "windows")
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct KnownCharacter {
    pub name: String,
    pub league: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Candidate {
    pub name: String,
    pub league: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct ScreenResult {
    pub screen: String,
    pub status: String,
    pub candidate: Option<Candidate>,
    #[serde(default)]
    pub resolution: Option<String>,
    pub reason: Option<String>,
}

#[derive(Default)]
pub struct Recognition {
    pub epoch: u64,
    pub seq: u64,
    pub captured_in_zone: bool,
    pub submitted: bool,
    pub activation_parent: Option<u64>,
    pub pending: Option<Candidate>,
    pub pending_from_history: bool,
    pub note: String,
    /// The newest look whose name was taken (`newest_look`).
    pub looked: u64,
}

impl Recognition {
    pub fn invalidate(&mut self) {
        self.epoch += 1;
        self.seq = 0;
        self.submitted = false;
        self.activation_parent = None;
        self.pending = None;
        self.pending_from_history = false;
        self.note = "Waiting for the character creation or selection screen".into();
    }

    #[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
    pub fn begin(&mut self, seq: u64, in_zone: bool, activation: bool) -> u64 {
        // Continue/Play may already have faded by the time the capture worker runs.
        // Only retain the read of the immediately preceding input, never a name
        // from before an unprocessed edit or selection change.
        let consecutive = self.seq.checked_add(1) == Some(seq);
        self.activation_parent = (activation && consecutive).then_some(self.seq);
        if !activation || !consecutive {
            self.pending = None;
            self.pending_from_history = false;
        }
        self.seq = seq;
        self.captured_in_zone = in_zone;
        self.submitted = activation;
        self.note = "Reading character screen…".into();
        self.epoch
    }

    /// A look at the screen with no input (once a second in the menus, `native::looks`): for
    /// the newest input. Where that input was not read (none yet, or a session began since),
    /// what waits for zone entry starts empty. The note stays: a look changes nothing yet.
    #[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
    pub fn look(&mut self, seq: u64) -> u64 {
        if self.seq != seq {
            self.seq = seq;
            self.activation_parent = None;
            self.submitted = false;
            self.pending = None;
            self.pending_from_history = false;
        }
        self.epoch
    }

    /// Whether look `number` is newer than every look read before: the page hands reads back
    /// in no promised order. Taken as the newest when it is.
    pub fn newest_look(&mut self, number: u64) -> bool {
        if number <= self.looked { return false; }
        self.looked = number;
        true
    }

    /// Takes a menu frame's read as the name waiting for zone entry. The
    /// activation's own frame may show a fading highlight or a hover tooltip:
    /// without a name of its own it keeps the read of the input directly
    /// before it (`begin` cleared anything older). False when it kept it.
    /// A look's name enters with the next zone entry, as after Play: a controller starts the
    /// game with no input seen (a look without a name is not observed: `identity_observed`).
    pub fn observe(&mut self, read: Option<Candidate>, from_history: bool, preceding_frame: bool, look: bool) -> bool {
        if read.is_none() && !preceding_frame && self.submitted && self.pending.is_some() { return false; }
        self.submitted |= look && read.is_some();
        self.pending = read;
        self.pending_from_history = from_history;
        true
    }

    /// A frame is current for the newest input, or for the selection click
    /// directly before a just-requested activation that has not begun yet.
    pub fn current(&self, epoch: u64, seq: u64) -> bool {
        self.accepts(epoch, seq, latest_input()) || self.accepts(epoch, seq, superseding_input())
    }

    pub fn accepts(&self, epoch: u64, seq: u64, latest: u64) -> bool {
        self.epoch == epoch && self.seq == latest &&
            (self.seq == seq || self.activation_parent == Some(seq))
    }
}

pub fn set_context(in_zone: bool, bound: bool) {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    native::set_context(in_zone, bound);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = (in_zone, bound);
}

pub fn latest_input() -> u64 {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    { native::latest_input() }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    { 0 }
}

/// Like `latest_input`, except that a just-requested activation does not
/// supersede the selection frame preceding it (see `native::superseding_input`).
fn superseding_input() -> u64 {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    { native::superseding_input() }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    { 0 }
}

pub fn spawn(app: AppHandle) {
    let _ = TRACE.set(std::env::var_os("BATONGA_IDENTITY_DIAGNOSTICS").map(|p| (PathBuf::from(p), Mutex::new(()))));
    trace("startup", serde_json::json!({"version":app.package_info().version.to_string()}));
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        if switched_off() {
            let why = format!("Screen recognition is switched off ({SWITCH}=0)");
            trace("ocr-unavailable", serde_json::json!({"reason":why}));
            shared::report(&app, &format!("{why}; your character is taken from the game log, or chosen in settings"));
            return;
        }
        native::spawn(app);
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let tracker = app.state::<crate::tracker::Tracker>();
        crate::relock(&tracker.0).identity.note = "Your character is read from the game log: it is known from your first level-up or death after you log in".into();
    }
}

/// Called after a real zone entry, or after OCR for the pre-entry frame finishes.
pub fn bind_pending(inner: &mut crate::tracker::Inner) -> bool {
    bind_at(inner, latest_input())
}

fn bind_at(inner: &mut crate::tracker::Inner, latest: u64) -> bool {
    if !inner.in_zone || !inner.identity.submitted || inner.identity.seq != latest { return false; }
    let Some(candidate) = inner.identity.pending.take() else { return false };
    match inner.characters.select(&mut inner.progress, &candidate.name, false) {
        Ok(()) => {
            let from_history = inner.identity.pending_from_history;
            inner.characters.active_source = Some(if from_history { "screen-history-prefix" } else { "screen-complete" }.into());
            if !from_history {
                // An unread league is remembered empty: the name is what identifies.
                let league = candidate.league.clone().unwrap_or_default();
                let known = KnownCharacter { name: candidate.name.clone(), league, source: "complete-screen-read".into() };
                remember_complete(&mut inner.characters, known);
            }
            crate::tracker::replay_unbound(inner);
            inner.identity.note = format!("Tracking: {}{}", inner.characters.active.as_deref().unwrap_or(&candidate.name),
                if from_history { " (name completed from history)" } else { "" });
            set_context(true, true);
            trace("bound", serde_json::json!({"name":inner.characters.active,"source":inner.characters.active_source,"seq":inner.identity.seq}));
            true
        }
        Err(error) => { inner.identity.note = error; false }
    }
}

/// False when it was known already. A name remembered without its league gets it.
fn remember_complete(characters: &mut crate::characters::Characters, known: KnownCharacter) -> bool {
    let same = |k: &KnownCharacter| k.name.to_lowercase() == known.name.to_lowercase();
    if characters.known.iter().any(|k| same(k) && k.league.to_lowercase() == known.league.to_lowercase()) { return false; }
    if !known.league.trim().is_empty() {
        if let Some(blank) = characters.known.iter_mut().find(|k| same(k) && k.league.trim().is_empty()) {
            blank.league = known.league;
            return true;
        }
    } else if characters.known.iter().any(|k| same(k)) {
        return false;
    }
    characters.known.push(known);
    true
}

/// Whether the read of look `number` (`named`: it read a name) is taken. A look without a name
/// says nothing (the login, the loading after Play, a name a tooltip or the fade hides): what
/// was read before it stands, also when its read comes back first. An older look's name never
/// replaces a newer one's. And the log, which names who plays for certain, is not overruled by
/// a look read before the zone was entered.
fn takes_look(identity: &mut Recognition, characters: &crate::characters::Characters, number: u64, named: bool) -> bool {
    named && characters.active_source.as_deref() != Some("log") && identity.newest_look(number)
}

/// `look`: a look's number, for the frame of a look, not of an input (`native::looks`).
#[tauri::command]
pub fn identity_observed(app: AppHandle, epoch: u64, seq: u64, result: ScreenResult, learned: Vec<KnownCharacter>, dry_run: bool, look: Option<u64>) -> Result<(), String> {
    trace(if dry_run {"reference-result"} else {"screen-result"}, serde_json::json!({"epoch":epoch,"seq":seq,"result":result}));
    if dry_run { return Ok(()); } // Diagnostic references never select/save profiles.
    let tracker = app.state::<crate::tracker::Tracker>();
    let mut inner = crate::relock(&tracker.0);
    if !inner.identity.current(epoch, seq) {
        trace("result-rejected", serde_json::json!({"epoch":epoch,"seq":seq,"currentEpoch":inner.identity.epoch,"currentSeq":inner.identity.seq,"latest":latest_input()}));
        return Ok(());
    }
    let menu = matches!(result.screen.as_str(), "creation" | "selection");
    let read = if menu && result.status == "candidate" {
        // The league is no condition: it changes every few months and the game
        // cuts long ones short. The screen code checks that this is a character row.
        result.candidate.filter(|c| valid_name(&c.name)).map(|mut c| {
            c.league = c.league.filter(|l| !l.trim().is_empty());
            c
        })
    } else { None };
    if let Some(number) = look {
        let crate::tracker::Inner { identity, characters, .. } = &mut *inner;
        if !takes_look(identity, characters, number, read.is_some()) {
            trace("look-dropped", serde_json::json!({"look":number,"looked":inner.identity.looked,"named":read.is_some()}));
            return Ok(());
        }
    }
    let look = look.is_some();
    let preceding_frame = seq != inner.identity.seq;
    // A look is taken in the menus only: it never returns from a zone.
    let returned_to_menu = !look && menu && inner.identity.captured_in_zone && inner.in_zone;
    let shown = (inner.identity.note.clone(), inner.characters.active.clone());
    if returned_to_menu {
        let submitted = inner.identity.submitted;
        inner.identity.invalidate();
        let boundary = Some(format!("screen-menu:{}", inner.identity.epoch));
        let crate::tracker::Inner { characters, progress, .. } = &mut *inner;
        characters.clear_binding(progress);
        characters.session = boundary;
        // Back at the menu: whoever enters next is not the new character waited for.
        characters.new_character = false;
        characters.keep_chosen(progress);
        inner.identity.seq = seq;
        inner.identity.submitted = submitted;
        inner.in_zone = false;
        inner.fight = None;
    }
    if menu {
        // A readable activation frame supersedes its predecessor. An unreadable
        // loading frame may still receive the immediately preceding name read.
        if !preceding_frame { inner.identity.activation_parent = None; }
        set_context(inner.in_zone, false);
        // Saved only when something changed, not on every menu read (review item 10).
        let mut changed = returned_to_menu;
        for known in learned.into_iter().filter(|k| valid_name(&k.name) && k.source == "complete-screen-read") {
            changed |= remember_complete(&mut inner.characters, known);
        }
        let from_history = result.resolution.as_deref().is_some_and(|r| r.starts_with("history-prefix"));
        if !inner.identity.observe(read, from_history, preceding_frame, look) {
            trace("activation-kept-preceding", serde_json::json!({"seq":seq,"status":result.status,"reason":result.reason}));
        }
        inner.identity.note = match &inner.identity.pending {
            Some(c) => format!("Recognized {}{}; waiting for zone entry", c.name,
                if inner.identity.pending_from_history { " (from history)" } else { "" }),
            None => "Character name is not clear yet; uncover it or choose a profile in settings".into(),
        };
        changed |= bind_pending(&mut inner);
        if changed { inner.save(); }
        inner.sync_navigation(&app);
    } else {
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        native::finish_unknown();
        if inner.characters.active.is_none() {
            inner.identity.note = "Waiting for the character creation or selection screen".into();
        }
    }
    // A look that changed nothing shown leaves the panel be: it comes every second.
    if !look || (inner.identity.note.clone(), inner.characters.active.clone()) != shown {
        let _ = app.emit("tracker-state", inner.view());
    }
    trace("binding-state", serde_json::json!({"epoch":inner.identity.epoch,"seq":inner.identity.seq,"inZone":inner.in_zone,"submitted":inner.identity.submitted,"pending":inner.identity.pending,"active":inner.characters.active}));
    drop(inner);
    if returned_to_menu {
        let _ = app.emit("in-zone", false);
        crate::set_fight(&app, false);
    }
    Ok(())
}

#[tauri::command]
pub fn identity_ready(app: AppHandle) {
    trace("frontend-ready", serde_json::json!({}));
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    native::reference_probe(app);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = app;
}

fn valid_name(name: &str) -> bool {
    (2..=80).contains(&name.chars().count()) && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    /// W1: one rule for the switch on every system (`switched_off`).
    #[test]
    fn only_zero_switches_the_screen_reading_off() {
        assert!(is_off(Some("0")));
        assert!(is_off(Some("0 ")), "cmd: set NAME=0 && app.exe");
        for on in [None, Some(""), Some("1"), Some("00"), Some("off"), Some("false")] {
            assert!(!is_off(on), "{on:?}");
        }
    }

    #[test]
    fn logout_and_newer_input_reject_older_ocr_results() {
        let mut state = Recognition::default();
        let epoch = state.begin(1, false, false);
        assert!(state.accepts(epoch, 1, 1));
        assert!(!state.accepts(epoch, 1, 2));
        state.invalidate();
        assert!(!state.accepts(epoch, 1, 1));
        let next = state.begin(2, true, false);
        assert!(state.accepts(next, 2, 2));
        assert!(state.captured_in_zone);
    }
    #[test]
    fn editing_clears_the_prior_name_before_a_new_read() {
        let mut state = Recognition::default();
        state.pending = Some(Candidate { name: "Earlier_Name".into(), league: Some("League".into()) });
        state.begin(4, false, false);
        assert!(state.pending.is_none());
    }
    #[test]
    fn activation_can_keep_only_the_immediately_preceding_read() {
        let mut state = Recognition::default();
        state.begin(1, false, false);
        state.pending = Some(Candidate { name: "Final_Name".into(), league: Some("League".into()) });
        state.begin(2, false, true);
        assert!(state.pending.is_some());
        assert!(state.submitted);
        assert!(state.accepts(state.epoch, 1, 2), "pre-transition OCR may finish after Continue");
        state.begin(4, false, true); // An unprocessed edit happened at input 3.
        assert!(state.pending.is_none());
        assert!(!state.accepts(state.epoch, 1, 4));
    }

    #[test]
    fn an_unreadable_activation_frame_keeps_the_selection_read_before_it() {
        let hero = || Some(Candidate { name: "Hero".into(), league: Some("League".into()) });
        let mut state = Recognition::default();
        state.begin(1, false, false);
        assert!(state.observe(hero(), true, false, false));
        state.begin(2, false, true); // Play, or the row's second click
        assert!(!state.observe(None, false, false, false), "ambiguous frame: no selected row");
        assert_eq!(state.pending.as_ref().map(|c| c.name.as_str()), Some("Hero"));
        assert!(state.pending_from_history);
        let other = Candidate { name: "Other".into(), league: Some("League".into()) };
        assert!(state.observe(Some(other), false, false, false), "a readable activation frame wins");
        assert_eq!(state.pending.as_ref().map(|c| c.name.as_str()), Some("Other"));
        state.begin(3, false, false);
        state.pending = hero();
        assert!(state.observe(None, false, false, false), "a selection click without a name clears it");
        assert!(state.pending.is_none());
    }

    #[test]
    fn a_name_is_remembered_without_its_league_and_gets_it_later() {
        let mut chars = crate::characters::Characters::default();
        let known = |name: &str, league: &str| KnownCharacter { name: name.into(), league: league.into(), source: "complete-screen-read".into() };
        assert!(remember_complete(&mut chars, known("Hero", "")));
        assert!(!remember_complete(&mut chars, known("HERO", "")));
        assert!(remember_complete(&mut chars, known("Hero", "Fate of the Vaal")), "the league fills the blank");
        assert_eq!(chars.known.len(), 1);
        assert_eq!(chars.known[0].league, "Fate of the Vaal");
        assert!(!remember_complete(&mut chars, known("Hero", "")), "known with its league already");
        assert!(remember_complete(&mut chars, known("Hero", "Standard")), "moved to Standard when its league ended");
        assert_eq!(chars.known.len(), 2);
    }

    #[test]
    fn a_candidate_without_a_league_still_binds() {
        let mut inner = tracker();
        inner.identity.begin(1, false, true);
        inner.identity.pending = Some(Candidate { name: "OGLEDALOGOTOVOOOOO".into(), league: None });
        inner.in_zone = true;
        assert!(bind_at(&mut inner, 1));
        assert_eq!(inner.characters.active.as_deref(), Some("OGLEDALOGOTOVOOOOO"));
        assert_eq!(inner.characters.known.len(), 1);
    }

    fn tracker() -> crate::tracker::Inner {
        crate::tracker::Inner {
            routes: vec![], progress: Default::default(), characters: Default::default(),
            identity: Default::default(), log: crate::tracker::LogStatus {
                connected: false, path: None, message: String::new(),
            }, save_path: None, skip_optional: false, quest_reading: crate::quest_screen::READS,
            fight: None, in_zone: false, saved_at: Default::default(), session: Default::default(), problems: Default::default(),
        }
    }

    #[test]
    fn a_name_without_activation_and_zone_entry_never_creates_a_profile() {
        let mut inner = tracker();
        inner.identity.begin(1, false, false);
        inner.identity.pending = Some(Candidate { name: "New_Hero".into(), league: Some("League".into()) });
        assert!(!bind_at(&mut inner, 1));
        inner.in_zone = true;
        assert!(!bind_at(&mut inner, 1), "a typed but unsubmitted name is not active identity");
        inner.identity.begin(2, false, true);
        inner.in_zone = false;
        assert!(!bind_at(&mut inner, 2));
        inner.in_zone = true;
        assert!(!bind_at(&mut inner, 3), "a newer edit invalidates the submitted frame");
        assert!(bind_at(&mut inner, 2));
        assert_eq!(inner.characters.active.as_deref(), Some("New_Hero"));
        assert_eq!(inner.characters.known.len(), 1, "a creation name is remembered only after entry");
        assert!(!bind_at(&mut inner, 2), "the candidate is consumed once");
    }

    #[test]
    fn a_look_reads_what_a_controller_highlights_and_it_enters_with_the_next_zone() {
        let hero = |name: &str| Some(Candidate { name: name.into(), league: None });
        let mut inner = tracker();
        // Inputs 1 to 5 were read in an earlier session; the game started anew (the log).
        inner.identity.begin(5, false, false);
        inner.identity.pending = hero("Old_Hero");
        inner.identity.invalidate();
        let epoch = inner.identity.look(5);
        assert!(inner.identity.accepts(epoch, 5, 5), "its frame counts while no newer input came");
        assert!(inner.identity.pending.is_none() && !inner.identity.submitted, "a new session starts empty");
        assert!(inner.identity.observe(hero("Pad_Hero"), false, false, true));
        assert!(inner.identity.submitted, "no Play is seen with a controller: the next zone entry takes it");
        inner.identity.look(5);
        assert!(inner.identity.observe(hero("Other_Hero"), false, false, true), "the highlight moved");
        inner.identity.look(5);
        assert_eq!(inner.identity.pending.as_ref().map(|c| c.name.as_str()), Some("Other_Hero"), "a look for the same input keeps the read");
        inner.in_zone = true;
        assert!(bind_at(&mut inner, 5));
        assert_eq!(inner.characters.active.as_deref(), Some("Other_Hero"));
        // Reads come back in no promised order: an older look's name never replaces a newer
        // one's, and a look without a name (the loading after Play, a tooltip) drops none.
        let chars = crate::characters::Characters::default();
        let mut state = Recognition::default();
        assert!(!takes_look(&mut state, &chars, 2, false), "look 2, the loading screen, back first");
        assert!(takes_look(&mut state, &chars, 1, true), "look 1's name still counts");
        assert!(!takes_look(&mut state, &chars, 3, false), "a tooltip over the name");
        assert!(takes_look(&mut state, &chars, 5, true));
        assert!(!takes_look(&mut state, &chars, 4, true), "look 4's name back after look 5's");
        assert!(!takes_look(&mut state, &chars, 5, true), "each look once");
        state.invalidate();
        assert!(!takes_look(&mut state, &chars, 5, true), "the numbers run on across sessions");
        let named = crate::characters::Characters { active: Some("Log_Hero".into()), active_source: Some("log".into()), ..Default::default() };
        assert!(!takes_look(&mut state, &named, 6, true), "the log named who plays: a late look does not overrule it");
        // With a mouse, a click is newer than any look and starts over.
        inner.identity.look(6);
        inner.identity.observe(hero("Pad_Hero"), false, false, true);
        inner.identity.begin(7, false, false);
        assert!(inner.identity.pending.is_none() && !inner.identity.submitted, "a click starts over");
    }

    #[test]
    fn entry_restores_only_the_identified_profiles_ticks_and_records_provenance() {
        let mut inner = tracker();
        inner.characters.select(&mut inner.progress, "Saved_Hero", false).unwrap();
        inner.progress.completed.insert("boss".into(), crate::tracker::Completion {
            at: "before".into(), source: "manual".into(), evidence: String::new(), quest_gone: None,
        });
        inner.characters.clear_binding(&mut inner.progress);
        inner.identity.begin(8, false, true);
        inner.identity.pending = Some(Candidate { name: "SAVED_HERO".into(), league: Some("League".into()) });
        inner.identity.pending_from_history = true;
        inner.in_zone = true;
        assert!(bind_at(&mut inner, 8));
        assert!(inner.progress.completed.contains_key("boss"));
        assert_eq!(inner.characters.active.as_deref(), Some("Saved_Hero"));
        assert_eq!(inner.characters.active_source.as_deref(), Some("screen-history-prefix"));
        assert!(inner.characters.known.is_empty(), "inferred names never become complete observations");
        inner.characters.new_session(&mut inner.progress, Some("next-login".into()));
        inner.identity.invalidate();
        inner.identity.pending = Some(Candidate { name: "Other_Hero".into(), league: Some("League".into()) });
        inner.identity.submitted = true;
        assert!(bind_at(&mut inner, 0));
        assert!(inner.progress.completed.is_empty());
    }
}
