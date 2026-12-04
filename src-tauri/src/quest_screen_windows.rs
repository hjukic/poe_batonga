//! Windows: the tracker column captured with GDI (`minimap::capture_quest_tracker`, the
//! game in front and not covered) and read by Windows.Media.Ocr, about once a second,
//! only while a step that the tracker can tick is open.
use super::Column;
use crate::minimap::Image;
use tauri::AppHandle;
use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
};

fn engine() -> windows::core::Result<OcrEngine> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from("en-US"))?)
}

/// The OCR lines, top to bottom. A line the OCR runs across a wide gap (a ground label
/// beside the tracker) is split there.
fn ocr(engine: &OcrEngine, image: &Image) -> windows::core::Result<Vec<String>> {
    let max = OcrEngine::MaxImageDimension()? as usize;
    if image.width > max || image.height > max || image.width == 0 || image.height == 0 {
        return Ok(Vec::new());
    }
    let mut bgra = Vec::with_capacity(image.width * image.height * 4);
    for p in image.pixels.chunks_exact(3) {
        bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        image.width as i32,
        image.height as i32,
    )?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut pieces: Vec<(f32, String)> = Vec::new();
    for line in result.Lines()? {
        let mut words: Vec<(f32, f32, f32, f32, String)> = Vec::new();
        for word in line.Words()? {
            let b = word.BoundingRect()?;
            words.push((b.X, b.Y, b.Width, b.Height, word.Text()?.to_string()));
        }
        let mut piece: Vec<&(f32, f32, f32, f32, String)> = Vec::new();
        for word in &words {
            if let Some(last) = piece.last() {
                let gap = word.0 - (last.0 + last.2);
                if gap > 2.5 * last.3.max(word.3) {
                    pieces.push((piece[0].1, piece.iter().map(|w| w.4.as_str()).collect::<Vec<_>>().join(" ")));
                    piece.clear();
                }
            }
            piece.push(word);
        }
        if !piece.is_empty() {
            pieces.push((piece[0].1, piece.iter().map(|w| w.4.as_str()).collect::<Vec<_>>().join(" ")));
        }
    }
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(pieces.into_iter().map(|(_, text)| text).collect())
}

/// The column read by Windows' own OCR.
struct Ocr(OcrEngine);

impl Column for Ocr {
    fn lines(&mut self, _app: &AppHandle) -> Option<Vec<String>> {
        // Not in front, covered or moved: no read this time.
        let image = crate::minimap::capture_quest_tracker().ok()?;
        match ocr(&self.0, &image) {
            Ok(lines) => Some(lines),
            Err(error) => {
                eprintln!("Quest tracker: OCR failed: {error}");
                None
            }
        }
    }
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || match engine() {
        Ok(engine) => super::watch(app, Ocr(engine)),
        Err(error) => eprintln!("Quest tracker: no OCR engine: {error}"),
    });
}

#[cfg(test)]
mod tests {
    /// `BATONGA_QUEST_REFERENCE=<column.ppm> cargo test -- --ignored quest_reference --nocapture`:
    /// the OCR lines of a captured tracker column and what they read as.
    #[test]
    #[ignore]
    fn quest_reference() {
        let path = std::env::var_os("BATONGA_QUEST_REFERENCE").expect("BATONGA_QUEST_REFERENCE");
        let image = crate::minimap::parse_ppm(&std::fs::read(path).unwrap()).unwrap();
        let lines = super::ocr(&super::engine().unwrap(), &image).unwrap();
        println!("{lines:#?}");
        println!("{:#?}", super::super::read(&lines));
    }
}
