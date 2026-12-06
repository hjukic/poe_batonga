//! The controller's "Tick next": buttons set in Settings, held together, tick the list's first
//! open row as the keyboard's "Tick next" does (`crate::tick_next`). The controller is only
//! read, beside the game (Linux: its input device, readable by the seated user; Windows:
//! XInput, which answers while another window has the focus); the app sends input nowhere.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use gilrs::{Button, EventType, Gilrs};
use tauri::{AppHandle, Manager};

/// The buttons as Settings stores them (gilrs's names) and as the page shows them (an Xbox
/// pad's; the 8BitDo Ultimate 2 is one). A button gilrs does not name is stored by its code.
const BUTTONS: [(Button, &str, &str); 17] = [
    (Button::South, "South", "A"),
    (Button::East, "East", "B"),
    (Button::West, "West", "X"),
    (Button::North, "North", "Y"),
    (Button::LeftTrigger, "LeftTrigger", "LB"),
    (Button::RightTrigger, "RightTrigger", "RB"),
    (Button::LeftTrigger2, "LeftTrigger2", "LT"),
    (Button::RightTrigger2, "RightTrigger2", "RT"),
    (Button::Select, "Select", "View"),
    (Button::Start, "Start", "Menu"),
    (Button::Mode, "Mode", "Guide"),
    (Button::LeftThumb, "LeftThumb", "LS"),
    (Button::RightThumb, "RightThumb", "RS"),
    (Button::DPadUp, "DPadUp", "Up"),
    (Button::DPadDown, "DPadDown", "Down"),
    (Button::DPadLeft, "DPadLeft", "Left"),
    (Button::DPadRight, "DPadRight", "Right"),
];

fn stored_name(button: Button, code: u32) -> String {
    BUTTONS.iter().find(|(b, ..)| *b == button).map_or_else(|| format!("#{code}"), |(_, name, _)| name.to_string())
}

/// How the page shows stored buttons: "View + Up"; none: None.
pub fn label(buttons: &[String]) -> Option<String> {
    let shown: Vec<String> = buttons
        .iter()
        .map(|name| match BUTTONS.iter().find(|(_, stored, _)| stored == name) {
            Some((.., shown)) => shown.to_string(),
            None => format!("Button {}", name.trim_start_matches('#')),
        })
        .collect();
    (!shown.is_empty()).then(|| shown.join(" + "))
}

/// What a press or a release made of the buttons held.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    /// The set buttons are all held now, and were not just before: tick.
    Fire,
    /// Buttons were being set and the controller let go of all of them: these, in press order.
    Set(Vec<String>),
}

/// The buttons held on each controller, and whether the set buttons are held on any. A pad seen
/// twice (the device and Steam's virtual copy of it) holds them twice: one tick, as `held_on`
/// only changes once.
#[derive(Default)]
pub struct Chords {
    held: HashMap<usize, Vec<String>>,
    held_on: bool,
    /// Setting the buttons: the controller pressed first, and what it pressed.
    setting: Option<(Option<usize>, Vec<String>)>,
}

impl Chords {
    /// Starts or stops setting the buttons.
    pub fn set_mode(&mut self, on: bool) {
        self.setting = on.then(|| (None, Vec::new()));
    }

    pub fn press(&mut self, pad: usize, button: String, chord: &[String]) -> Outcome {
        let held = self.held.entry(pad).or_default();
        if !held.contains(&button) {
            held.push(button.clone());
        }
        if let Some((first, pressed)) = &mut self.setting {
            if first.is_none_or(|p| p == pad) {
                *first = Some(pad);
                if !pressed.contains(&button) {
                    pressed.push(button);
                }
            }
            return Outcome::Nothing;
        }
        self.changed(chord)
    }

    pub fn release(&mut self, pad: usize, button: &str, chord: &[String]) -> Outcome {
        if let Some(held) = self.held.get_mut(&pad) {
            held.retain(|b| b != button);
        }
        if let Some((Some(first), pressed)) = &self.setting {
            if *first == pad && self.held.get(&pad).is_none_or(Vec::is_empty) {
                let set = pressed.clone();
                self.setting = None;
                return Outcome::Set(set);
            }
            return Outcome::Nothing;
        }
        self.changed(chord)
    }

    /// A controller went away: what it held is let go.
    pub fn gone(&mut self, pad: usize, chord: &[String]) {
        self.held.remove(&pad);
        let _ = self.changed(chord);
    }

    fn changed(&mut self, chord: &[String]) -> Outcome {
        let on = !chord.is_empty() && self.held.values().any(|held| chord.iter().all(|b| held.contains(b)));
        let fire = on && !self.held_on;
        self.held_on = on;
        if fire { Outcome::Fire } else { Outcome::Nothing }
    }
}

/// The reader's state the commands reach: the buttons set, whether a controller is there.
pub struct Pad {
    pub chords: Mutex<Chords>,
    /// The buttons that tick, as stored (Settings' `tickButtons`).
    pub buttons: Mutex<Vec<String>>,
    /// A controller is connected (or the reader could not start: false).
    pub connected: AtomicBool,
}

impl Pad {
    pub fn new(buttons: Vec<String>) -> Pad {
        Pad { chords: Mutex::new(Chords::default()), buttons: Mutex::new(buttons), connected: AtomicBool::new(false) }
    }
}

/// Reads the controllers until the app quits. Without a controller library on the system
/// (no udev), it says so in the terminal and stops: "Tick next" then has its key only.
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut gilrs = match Gilrs::new() {
            Ok(gilrs) => gilrs,
            Err(error) => {
                eprintln!("Controller: not read: {error}");
                return;
            }
        };
        let pad = app.state::<Pad>();
        loop {
            pad.connected.store(gilrs.gamepads().next().is_some(), Ordering::SeqCst);
            let Some(event) = gilrs.next_event_blocking(Some(Duration::from_millis(500))) else { continue };
            let id: usize = event.id.into();
            let chord = crate::relock(&pad.buttons).clone();
            let outcome = {
                let mut chords = crate::relock(&pad.chords);
                match event.event {
                    EventType::ButtonPressed(button, code) => chords.press(id, stored_name(button, code.into_u32()), &chord),
                    EventType::ButtonReleased(button, code) => chords.release(id, &stored_name(button, code.into_u32()), &chord),
                    EventType::Disconnected => {
                        chords.gone(id, &chord);
                        Outcome::Nothing
                    }
                    _ => Outcome::Nothing,
                }
            };
            match outcome {
                Outcome::Fire => crate::tick_next(&app),
                Outcome::Set(buttons) => crate::set_tick_buttons(&app, buttons),
                Outcome::Nothing => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_set_buttons_held_together_tick_once_per_press() {
        let chord = names(&["Select", "DPadUp"]);
        let mut chords = Chords::default();
        assert_eq!(chords.press(0, "Select".into(), &chord), Outcome::Nothing);
        assert_eq!(chords.press(0, "DPadUp".into(), &chord), Outcome::Fire);
        // Up again with View still held: the next row.
        assert_eq!(chords.release(0, "DPadUp", &chord), Outcome::Nothing);
        assert_eq!(chords.press(0, "DPadUp".into(), &chord), Outcome::Fire);
        // Steam's virtual copy of the same pad holds them too: no second tick.
        assert_eq!(chords.press(1, "Select".into(), &chord), Outcome::Nothing);
        assert_eq!(chords.press(1, "DPadUp".into(), &chord), Outcome::Nothing);
        // Up alone does nothing; nothing set, nothing fires.
        let mut chords = Chords::default();
        assert_eq!(chords.press(0, "DPadUp".into(), &chord), Outcome::Nothing);
        assert_eq!(chords.press(0, "South".into(), &[]), Outcome::Nothing);
    }

    #[test]
    fn setting_takes_what_one_pad_pressed_until_it_lets_go() {
        let mut chords = Chords::default();
        chords.set_mode(true);
        assert_eq!(chords.press(0, "Select".into(), &[]), Outcome::Nothing);
        assert_eq!(chords.press(1, "Start".into(), &[]), Outcome::Nothing, "another pad's button is not taken");
        assert_eq!(chords.press(0, "DPadUp".into(), &[]), Outcome::Nothing);
        assert_eq!(chords.release(0, "DPadUp", &[]), Outcome::Nothing);
        assert_eq!(chords.release(0, "Select", &[]), Outcome::Set(names(&["Select", "DPadUp"])));
        assert!(chords.setting.is_none());
        assert_eq!(label(&names(&["Select", "DPadUp", "#304"])).as_deref(), Some("View + Up + Button 304"));
        assert_eq!(label(&[]), None);
    }
}

