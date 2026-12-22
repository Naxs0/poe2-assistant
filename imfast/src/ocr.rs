//! The text reader that comes with Windows. It works without internet.
use crate::picture::Gray;
use std::sync::Mutex;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub type Lines = Vec<Vec<Word>>;

pub struct Reader(Mutex<OcrEngine>);

impl Reader {
    pub fn new() -> Result<Self, String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?));
        engine.map(|e| Reader(Mutex::new(e))).map_err(|_| "Windows no tiene un lector de texto instalado".into())
    }

    /// One list of words for each line.
    pub fn read(&self, g: &Gray) -> Lines {
        self.try_read(g).unwrap_or_default()
    }

    fn try_read(&self, g: &Gray) -> windows::core::Result<Lines> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(&g.px)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Gray8, g.w as i32, g.h as i32)?;
        let found = self.0.lock().unwrap_or_else(|e| e.into_inner()).RecognizeAsync(&bitmap)?.join()?;
        let mut r = vec![];
        for line in found.Lines()? {
            let mut words = vec![];
            for w in line.Words()? {
                let b = w.BoundingRect()?;
                let whole = |v: f32| (v as f64).round_ties_even();
                words.push(Word { text: w.Text()?.to_string_lossy(), x: whole(b.X), y: whole(b.Y), w: whole(b.Width), h: whole(b.Height) });
            }
            r.push(words);
        }
        Ok(r)
    }
}
