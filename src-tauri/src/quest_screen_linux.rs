//! Linux (Hyprland): the tracker column captured with `grim` (`minimap::capture_quest_tracker`:
//! the game focused, this app's panel painted out) and read in process by the models that
//! read the character screens (`identity_ocr.rs`), about once a second, only while a step
//! that the tracker can tick is open. No game memory, no input.
use super::{Column, Look, TRACKER_HEIGHT};
use crate::identity::{scale_for, LineReader};
use crate::minimap::{Image, NoColumn};
use tauri::AppHandle;

/// The loaded models: held while a step is open to the tracker, given back in between (a
/// town, the menus, a zone with nothing for the tracker to tick).
#[derive(Default)]
struct Models {
    reader: Option<LineReader>,
    /// The models did not load at the last try: the next try comes before any screenshot.
    failed: bool,
}

impl Models {
    /// Loads the models. They come with the app: one that does not load names no fix. The
    /// loop tries again every `TRY_AGAIN` (`Health::waits`; before Q2 never again, and said in
    /// the terminal only).
    fn load(&mut self) -> Result<(), Look> {
        match LineReader::load() {
            Ok(reader) => {
                self.reader = Some(reader);
                self.failed = false;
                Ok(())
            }
            Err(error) => {
                self.failed = true;
                Err(Look::Broken { reason: "", error: format!("no text reading: {error}") })
            }
        }
    }
}

/// The lines of text in the column, top to bottom. Tracker text is read as high as in a
/// 2160 px window, where the models read the character screens right (`scale_for`).
fn lines(reader: &mut LineReader, image: &Image) -> Result<Vec<String>, String> {
    let window_height = (image.height as f64 / TRACKER_HEIGHT) as usize;
    reader.read(image, scale_for(window_height))
}

impl Column for Models {
    fn look(&mut self, app: &AppHandle) -> Look {
        // While the models do not load, no screenshot is taken (Q2b: each turn took one and
        // then failed to load). Otherwise the screenshot comes first, so the models are not
        // loaded while the game is not the focused window.
        if self.failed {
            if let Err(broken) = self.load() {
                return broken;
            }
        }
        let image = match crate::minimap::capture_quest_tracker(crate::panel_rect(app)) {
            Ok(image) => image,
            // The game is not the focused window: no read this time.
            Err(NoColumn::Away) => return Look::Away,
            Err(NoColumn::Failed(error)) => return Look::Failed(error),
        };
        if self.reader.is_none() {
            if let Err(broken) = self.load() {
                return broken;
            }
        }
        let Some(reader) = self.reader.as_mut() else { return Look::Away };
        // Reading stays out of the game's way: one thread (`identity_ocr.rs`), at the lowest
        // CPU priority. A thread of its own for it: the priority cannot be raised again, and
        // the screenshot taken from this one must stay prompt.
        let read = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    // SAFETY: a plain system call; on Linux it changes the calling thread
                    // alone. A refusal is ignored: normal priority then.
                    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
                    lines(reader, &image)
                })
                .join()
        });
        match read {
            Ok(Ok(lines)) => Look::Lines(lines),
            Ok(Err(error)) => Look::Failed(format!("reading failed: {error}")),
            Err(_) => Look::Failed("reading panicked".into()),
        }
    }

    fn rest(&mut self) {
        if self.reader.take().is_some() {
            // SAFETY: a plain C library call; it hands the freed memory back to the system.
            unsafe { libc::malloc_trim(0) };
        }
    }
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || super::watch(app, Models::default()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn fixture(name: &str) -> Image {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
        crate::minimap::parse_ppm(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The owner's tracker of 2026-12-04 (3840x2160, a controller: one quest and "Cycle
    /// Quest 1/3"), as captured: the models read the quest, its state and the prompt.
    #[test]
    fn the_models_read_a_controllers_tracker() {
        let image = fixture("quest-tracker-controller.ppm");
        let mut reader = LineReader::load().unwrap();
        let read = lines(&mut reader, &image).unwrap();
        let reading = super::super::read(&read);
        assert!(reading.single, "{read:?}");
        assert_eq!(reading.headers, 1, "{read:?}");
        assert_eq!(reading.quests["MudBurrower"].orders, BTreeSet::from([4]), "{read:?}");
    }

    /// `BATONGA_QUEST_REFERENCE=<column.ppm> cargo test -- --ignored quest_reference --nocapture`:
    /// the lines read in a captured tracker column, what they read as, and how long a read takes.
    #[test]
    #[ignore]
    fn quest_reference() {
        let path = std::env::var_os("BATONGA_QUEST_REFERENCE").expect("BATONGA_QUEST_REFERENCE");
        let image = crate::minimap::parse_ppm(&std::fs::read(path).unwrap()).unwrap();
        let resident = || std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmRSS")).unwrap().to_string();
        println!("before the models: {}", resident());
        let mut reader = LineReader::load().unwrap();
        println!("models loaded: {}", resident());
        let mut read = Vec::new();
        for _ in 0..3 {
            let started = std::time::Instant::now();
            read = lines(&mut reader, &image).unwrap();
            println!("{}x{} read in {:?}; {}", image.width, image.height, started.elapsed(), resident());
        }
        println!("{read:#?}");
        println!("{:#?}", super::super::read(&read));
    }
}
