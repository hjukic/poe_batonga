//! Screenshots of the game window for the quest tracker's reader (`quest_screen`) and the
//! character screens' (`identity`).
//!
//! Reads only pixels already on screen, through the OS screenshot tool. It never reads
//! game files or memory, and never sends input to the game.

#[cfg(target_os = "linux")]
use std::time::Duration;

#[cfg(target_os = "windows")]
#[path = "capture_windows.rs"]
mod windows_capture;
#[cfg(target_os = "windows")]
use windows_capture::{capture_window, locate};

/// Why the quest tracker's column gave no picture (`capture_quest_tracker`).
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[derive(Debug, PartialEq)]
pub enum NoColumn {
    /// Ordinary play: the game is not the window in front, or another window lies over the
    /// column.
    Away,
    /// The game is in front and the capture failed: why.
    Failed(String),
}

/// The quest tracker's column at the window's right edge (`quest_screen::TRACKER_*`), read
/// only while the game is the window in front.
#[cfg(target_os = "windows")]
pub fn capture_quest_tracker() -> Result<Image, NoColumn> {
    use crate::quest_screen::{TRACKER_HEIGHT, TRACKER_TOP, TRACKER_WIDTH};
    if !windows_capture::game_in_front() {
        return Err(NoColumn::Away);
    }
    let region = locate().map_err(NoColumn::Failed)?;
    windows_capture::capture_right_column(&region, TRACKER_TOP, TRACKER_HEIGHT, TRACKER_WIDTH)
        .map_err(|error| if error == windows_capture::COVERED { NoColumn::Away } else { NoColumn::Failed(error) })
}

/// The quest tracker's column at the window's right edge (`quest_screen::TRACKER_*`), read
/// only while the game is the focused window: a screenshot shows whatever is on screen. This
/// app's panel (`panel`: its rectangle in global logical pixels) is painted out where it lies
/// over the column, so its own rows never read as the tracker's.
#[cfg(target_os = "linux")]
pub fn capture_quest_tracker(panel: Option<[f64; 4]>) -> Result<Image, NoColumn> {
    let window = crate::layer_shell::hyprland_request("j/activewindow")
        .ok_or_else(|| NoColumn::Failed("Hyprland not reachable; only Hyprland is supported on Linux so far".into()))?;
    let focused = serde_json::from_str::<serde_json::Value>(&window).ok().is_some_and(|window| is_game(&window));
    if !focused {
        return Err(NoColumn::Away);
    }
    let region = locate().map_err(NoColumn::Failed)?;
    let mut image = grim(&region.tracker).map_err(NoColumn::Failed)?;
    if let Some(rect) = panel {
        paint_out(&mut image, region.in_tracker(rect));
    }
    Ok(image)
}

/// Paints `[x0, y0, x1, y1]` (pixels) of `image` black.
#[cfg(target_os = "linux")]
fn paint_out(image: &mut Image, [x0, y0, x1, y1]: [usize; 4]) {
    let (x1, y1) = (x1.min(image.width), y1.min(image.height));
    for y in y0..y1 {
        if x0 < x1 {
            image.pixels[(y * image.width + x0) * 3..(y * image.width + x1) * 3].fill(0);
        }
    }
}

/// The whole game window, for reading the character screens.
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub fn capture_identity_frame() -> Result<Image, String> {
    capture_window(&locate()?)
}

/// Room left around this app's panel, in logical pixels (its shadow, rounding).
#[cfg(target_os = "linux")]
const PANEL_MARGIN: f64 = 8.0;
#[cfg(target_os = "linux")]
const GRIM_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// RGB, row by row.
    pub pixels: Vec<u8>,
}

/// Parses binary PPM (P6, 8-bit), which is what `grim -t ppm` writes.
pub fn parse_ppm(bytes: &[u8]) -> Result<Image, String> {
    let mut fields = Vec::with_capacity(4);
    let mut pos = 0;
    while fields.len() < 4 {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if bytes.get(pos) == Some(&b'#') {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }
        let start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if start == pos {
            return Err("Screenshot header is incomplete".into());
        }
        fields.push(std::str::from_utf8(&bytes[start..pos]).map_err(|e| e.to_string())?);
    }
    pos += 1; // the single whitespace byte before the pixels
    let number = |s: &str| s.parse::<usize>().map_err(|_| format!("Bad screenshot header field {s}"));
    if fields[0] != "P6" || number(fields[3])? != 255 {
        return Err("Screenshot is not an 8-bit P6 PPM".into());
    }
    let (width, height) = (number(fields[1])?, number(fields[2])?);
    let pixels = bytes.get(pos..pos + width * height * 3).ok_or("Screenshot is truncated")?.to_vec();
    Ok(Image { width, height, pixels })
}

/// Where the game window is read on screen: grim geometry in logical compositor coordinates
/// ("x,y wxh").
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, PartialEq)]
struct CaptureRegion {
    /// The visible part of the whole game window.
    window: String,
    /// Pixels per logical pixel.
    scale: f64,
    /// The quest tracker's column (`quest_screen::TRACKER_*`): grim geometry and its
    /// top-left corner in logical pixels.
    tracker: String,
    tracker_origin: [f64; 2],
}

#[cfg(target_os = "linux")]
impl CaptureRegion {
    /// A rectangle in global logical pixels (x, y, width, height), with `PANEL_MARGIN` around
    /// it, in the tracker column's pixels (x0, y0, x1, y1).
    fn in_tracker(&self, [x, y, w, h]: [f64; 4]) -> [usize; 4] {
        let px = |v: f64, i: usize| ((v - self.tracker_origin[i]) * self.scale).max(0.0) as usize;
        let m = PANEL_MARGIN;
        [px(x - m, 0), px(y - m, 1), px(x + w + m, 0), px(y + h + m, 1)]
    }
}

/// The capture areas for a game window at `game` (x, y, width, height) on a monitor at
/// `monitor`, both in logical coordinates, `scale` pixels per logical unit: placed relative
/// to the game window and clipped to it and the monitor.
#[cfg(target_os = "linux")]
fn regions(game: [f64; 4], monitor: [f64; 4], scale: f64) -> Result<CaptureRegion, String> {
    use crate::quest_screen::{TRACKER_HEIGHT, TRACKER_TOP, TRACKER_WIDTH};
    let [gx, gy, gw, gh] = game;
    let left = gx.max(monitor[0]);
    let top = gy.max(monitor[1]);
    let right = (gx + gw).min(monitor[0] + monitor[2]);
    let bottom = (gy + gh).min(monitor[1] + monitor[3]);
    if right - left < 100.0 || bottom - top < 100.0 {
        return Err("Game window is not on its monitor".into());
    }
    // Whole logical units, kept inside the visible part of the window.
    let area = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let (x0, y0) = (x0.max(left.ceil()), y0.max(top.ceil()));
        let (x1, y1) = (x1.min(right.floor()), y1.min(bottom.floor()));
        (x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0))
    };
    let geometry = |(x, y, w, h): (f64, f64, f64, f64)| format!("{x},{y} {w}x{h}");
    let window = area(left.ceil(), top.ceil(), right.floor(), bottom.floor());
    let tracker = area(
        (gx + gw).round() - (gh * TRACKER_WIDTH).round(),
        gy.round() + (gh * TRACKER_TOP).round(),
        (gx + gw).round(),
        gy.round() + (gh * (TRACKER_TOP + TRACKER_HEIGHT)).round(),
    );
    Ok(CaptureRegion { window: geometry(window), scale, tracker: geometry(tracker), tracker_origin: [tracker.0, tracker.1] })
}

/// Whether a Hyprland window is the game's.
#[cfg(target_os = "linux")]
fn is_game(window: &serde_json::Value) -> bool {
    window["class"].as_str() == Some("steam_app_2694490") || window["title"].as_str() == Some("Path of Exile 2")
}

/// Finds the game window and where to read it.
#[cfg(target_os = "linux")]
fn locate() -> Result<CaptureRegion, String> {
    use serde_json::Value;
    let hyprctl = |what: &str| -> Result<Value, String> {
        let reply = crate::layer_shell::hyprland_request(&format!("j/{what}"))
            .ok_or("Hyprland not reachable; only Hyprland is supported on Linux so far")?;
        serde_json::from_str(&reply).map_err(|_| format!("Unexpected reply from Hyprland: {}", reply.trim()))
    };
    let clients = hyprctl("clients")?;
    let game = clients.as_array().into_iter().flatten().find(|c| is_game(c)).ok_or("Game window not found")?;
    let monitors = hyprctl("monitors")?;
    let monitor = monitors
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["id"] == game["monitor"])
        .ok_or("Game monitor not found")?;
    // The screenshot shows whatever is on screen, so the game must be what is shown.
    if monitor["activeWorkspace"]["id"] != game["workspace"]["id"] {
        return Err("Game is not on screen".into());
    }
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let scale = num(&monitor["scale"]).max(0.1);
    let (x, y) = (num(&monitor["x"]), num(&monitor["y"]));
    let (w, h) = (num(&monitor["width"]) / scale, num(&monitor["height"]) / scale);
    let game = [num(&game["at"][0]), num(&game["at"][1]), num(&game["size"][0]), num(&game["size"][1])];
    // Without a usable window size, read the whole monitor as the game.
    let game = if game[2] >= 100.0 && game[3] >= 100.0 { game } else { [x, y, w, h] };
    regions(game, [x, y, w, h], scale)
}

#[cfg(target_os = "linux")]
fn grim(geometry: &str) -> Result<Image, String> {
    let mut command = std::process::Command::new("grim");
    command.args(["-t", "ppm", "-g", geometry, "-"]);
    parse_ppm(&run(command, GRIM_TIMEOUT).map_err(|e| format!("grim {e}"))?)
}

/// Runs `command` and returns what it wrote, or an error when it fails or takes longer
/// than `timeout` (then it is killed): a hung screenshot tool must not stall the reader.
#[cfg(target_os = "linux")]
fn run(mut command: std::process::Command, timeout: Duration) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("unavailable: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("has no output")?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = send.send(stdout.read_to_end(&mut bytes).map(|_| bytes));
    });
    let Ok(read) = receive.recv_timeout(timeout) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("did not answer within {timeout:?}"));
    };
    let status = child.wait().map_err(|e| e.to_string())?;
    let bytes = read.map_err(|e| e.to_string())?;
    if !status.success() {
        let mut error = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut error);
        }
        return Err(format!("failed: {}", error.trim()));
    }
    Ok(bytes)
}

#[cfg(target_os = "linux")]
fn capture_window(region: &CaptureRegion) -> Result<Image, String> {
    grim(&region.window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn a_hung_command_is_stopped() {
        let mut sleep = std::process::Command::new("sleep");
        sleep.arg("5");
        let started = std::time::Instant::now();
        let error = run(sleep, Duration::from_millis(200)).err().unwrap();
        assert!(error.starts_with("did not answer") && started.elapsed() < Duration::from_secs(2), "{error}");
        let mut echo = std::process::Command::new("printf");
        echo.arg("P6");
        assert_eq!(run(echo, Duration::from_secs(2)).unwrap(), b"P6");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn regions_follow_the_game_window() {
        // The owner's setup: DP-1 at 1920,0 (3840x2160 px, scale 2), the game window
        // floating 10 logical px left of it and 1 down.
        let r = regions([1910.0, 1.0, 1920.0, 1080.0], [1920.0, 0.0, 1920.0, 1080.0], 2.0).unwrap();
        // The quest tracker's column: 0.75 heights wide from the window's right edge, from
        // 0.22 to 0.85 of its height.
        assert_eq!(r.tracker, "3020,239 810x680");
        // This app's panel over the column, with its margin, in the column's pixels; painted
        // out as far as the capture reaches.
        assert_eq!(r.in_tracker([3000.0, 300.0, 320.0, 200.0]), [0, 106, 616, 538]);
        let mut image = Image { width: 4, height: 3, pixels: vec![9; 36] };
        paint_out(&mut image, [1, 1, 10, 10]);
        assert_eq!(image.pixels, [[9; 12], [9, 9, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0], [9, 9, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0]].concat());
        // The whole window's visible part.
        assert_eq!(r.window, "1920,1 1910x1079");
        // A window off its monitor is not read.
        assert!(regions([0.0, 0.0, 1920.0, 1080.0], [1920.0, 0.0, 1920.0, 1080.0], 2.0).is_err());
    }

    #[test]
    fn parses_grim_ppm() {
        let mut bytes = b"P6\n# grim\n2 1\n255\n".to_vec();
        bytes.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let img = parse_ppm(&bytes).unwrap();
        assert_eq!((img.width, img.height, img.pixels), (2, 1, vec![1, 2, 3, 4, 5, 6]));
        assert!(parse_ppm(b"P6\n2 1\n255\n\x01").is_err());
    }
}
