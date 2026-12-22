//! The voice: Piper (a natural voice that runs on this PC, without internet) or, if it is missing, the one that comes with Windows.
//! Each sentence is played while the next one is being made, so it starts to talk as soon as the first one is ready.
use crate::data::{self, Get};
use crate::engine::NO_WINDOW;
use crate::lang;
use crate::win::{self, REST, pcwstr, wide};
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::io::{BufRead, BufReader, Error, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset,
    waveOutUnprepareHeader, waveOutWrite,
};
use windows::Win32::Media::Speech::{ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SPCAT_VOICES, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK, SpObjectTokenCategory, SpVoice};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::core::{PCWSTR, PSTR, w};

/// A more even pace than the one it comes with.
const PACE: [&str; 8] = ["--noise_scale", "0.5", "--noise_w", "0.55", "--length_scale", "1.04", "--sentence_silence", "0.28"];

enum Order {
    Say(String),
    Renew,
    Quit,
}

pub struct Voice(Sender<Order>, Mutex<Option<JoinHandle<()>>>);

impl Voice {
    pub fn start() -> Self {
        let (tx, rx) = channel();
        let t = std::thread::spawn(move || talk(rx));
        Voice(tx, Mutex::new(Some(t)))
    }

    pub fn say(&self, text: String) {
        let _ = self.0.send(Order::Say(text));
    }

    /// The player chose another voice or language.
    pub fn renew(&self) {
        let _ = self.0.send(Order::Renew);
    }

    /// Stops talking and closes the program of the voice.
    pub fn quit(&self) {
        let _ = self.0.send(Order::Quit);
        if let Some(t) = self.1.lock().ok().and_then(|mut t| t.take()) {
            let _ = t.join();
        }
    }
}

pub fn volume() -> f64 {
    data::setting_num("volumen", 0.4).clamp(0.0, 1.0)
}

enum Speaker {
    Natural(Natural),
    Windows(Option<ISpVoice>),
}

impl Speaker {
    fn new() -> Self {
        let lang = lang::lang();
        let of_lang = data::setting("voces").opt(&lang).and_then(|v| v.as_str().map(String::from)).filter(|v| !v.is_empty());
        let chosen = of_lang.or_else(|| lang::spanish().then(|| data::setting_text("voz", "claude")));
        if chosen.as_deref() != Some("windows") {
            if let Some(m) = model(chosen.as_deref(), &lang) {
                match Natural::new(m) {
                    Ok(n) => return Speaker::Natural(n),
                    Err(e) => println!("  Voz natural no disponible: {e}"),
                }
            }
        }
        Speaker::Windows(of_windows(&lang).ok())
    }
}

/// The file of that voice, if it speaks the language of the application; if not, another one that does. They are called es_MX-claude-high.onnx.
fn model(name: Option<&str>, lang: &str) -> Option<PathBuf> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(data::path("voz/voces")).ok()?.filter_map(|f| Some(f.ok()?.path())).collect();
    let file = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    l.retain(|p| file(p).ends_with(".onnx") && file(p).starts_with(&format!("{lang}_")));
    l.sort();
    let of_name = name.and_then(|n| l.iter().find(|p| file(p).contains(&format!("-{n}-"))).cloned());
    of_name.or_else(|| l.into_iter().next())
}

fn talk(rx: Receiver<Order>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut speaker = Speaker::new();
    let (mut player, mut next): (Option<Player>, Option<Order>) = (None, None);
    loop {
        let order = match next.take() {
            Some(o) => o,
            None if player.is_some() => match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(o) => o,
                Err(RecvTimeoutError::Timeout) => {
                    player = player.filter(|p| !p.finished()); // when it finishes, it lets go of the sound card
                    continue;
                }
                Err(_) => return,
            },
            None => match rx.recv_timeout(REST) {
                Ok(o) => o,
                Err(RecvTimeoutError::Timeout) => {
                    if let Speaker::Natural(n) = &speaker {
                        win::rest(Some(&n.child));
                    }
                    match rx.recv() {
                        Ok(o) => o,
                        Err(_) => return,
                    }
                }
                Err(_) => return,
            },
        };
        let mut text = match order {
            Order::Quit => return,
            Order::Renew => {
                player = None;
                speaker = Speaker::new();
                continue;
            }
            Order::Say(t) => t,
        };
        while next.is_none() {
            // if several notices pile up, only the last one
            match rx.try_recv() {
                Ok(Order::Say(t)) => text = t,
                Ok(o) => next = Some(o),
                Err(_) => break,
            }
        }
        if let Speaker::Natural(n) = &mut speaker {
            drop(player.take()); // the previous notice stops
            match n.speak(&text, &mut player, || match rx.try_recv() {
                Ok(o) => {
                    next = Some(o);
                    true
                }
                Err(_) => false,
            }) {
                Ok(()) => continue,
                Err(e) => println!("  Voz natural no disponible: {e}"),
            }
            speaker = Speaker::Windows(of_windows(&lang::lang()).ok());
        }
        if let Speaker::Windows(Some(v)) = &speaker {
            unsafe {
                let _ = v.SetVolume((volume() * 100.0) as u16);
                let _ = v.Speak(pcwstr(&wide(&text)), (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32, None);
            }
        }
    }
}

// ---------------------------------------------------------------- Piper

struct Natural {
    child: Child,
    orders: ChildStdin,
    answers: BufReader<ChildStdout>,
    hz: u32,
    file: PathBuf,
}

impl Drop for Natural {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.file);
    }
}

impl Natural {
    fn new(model: PathBuf) -> std::io::Result<Self> {
        let folder = data::path("voz/piper");
        let mut settings = model.clone().into_os_string();
        settings.push(".json");
        let hz = data::read_json(settings.as_ref()).map(|j| j["audio"].int("sample_rate")).filter(|h| *h > 0).unwrap_or(22050) as u32;
        // Piper can't open folders with accents or other letters (C:\Users\José): everything is given to it counted from its own
        let mut child = Command::new(folder.join("piper.exe"))
            .args(["-q", "--espeak_data", "espeak-ng-data", "-m"])
            .arg(Path::new("../voces").join(model.file_name().unwrap_or_default()))
            .arg("--json-input")
            .args(PACE)
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()?;
        let (orders, answers) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Ok(Natural { child, orders, answers, hz, file: data::path("voz/dicho.wav") })
    }

    /// `newer`: whether there is something newer to say; then the rest of this is not said.
    fn speak(&mut self, text: &str, player: &mut Option<Player>, mut newer: impl FnMut() -> bool) -> std::io::Result<()> {
        let v = volume().powf(1.5); // the ear is not linear
        *player = Player::new(self.hz);
        if let Some(p) = player {
            p.play(chime(self.hz, v));
        }
        for (i, sentence) in sentences(text).into_iter().enumerate() {
            if i > 0 && newer() {
                break;
            }
            let mut wave = self.make(sentence)?;
            let enters = if i == 0 { self.hz as usize * 12 / 100 } else { 1 }; // it comes in little by little, so as not to startle
            for (n, x) in wave.iter_mut().enumerate() {
                *x = (*x as f64 * v * ((n + 1) as f64 / enters as f64).min(1.0)) as i16;
            }
            if let Some(p) = player {
                p.play(wave);
            }
        }
        Ok(())
    }

    fn make(&mut self, text: &str) -> std::io::Result<Vec<i16>> {
        writeln!(self.orders, "{}", serde_json::json!({"text": text, "output_file": "../dicho.wav"}))?;
        self.orders.flush()?;
        if self.answers.read_until(b'\n', &mut vec![])? == 0 {
            return Err(Error::other("Piper se cerro"));
        }
        let b = std::fs::read(&self.file)?;
        // the samples come after the word "data" and their size
        let i = b.windows(4).position(|w| w == b"data").ok_or_else(|| Error::other("sin sonido"))? + 8;
        Ok(b[i.min(b.len())..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect())
    }
}

pub fn sentences(t: &str) -> Vec<&str> {
    let (mut r, mut from) = (vec![], 0);
    for (i, _) in t.match_indices([' ']).filter(|(i, _)| t[..*i].ends_with(['.', '?', '!'])) {
        r.push(t[from..i].trim());
        from = i;
    }
    r.push(t[from..].trim());
    r.retain(|s| !s.is_empty());
    r
}

/// Two soft notes: something is about to be said.
fn chime(hz: u32, v: f64) -> Vec<i16> {
    let (rest, n) = (hz as usize / 20, (hz as f64 * 0.28) as usize);
    let note = |i: usize| {
        let t = i as f64 / hz as f64;
        let rise = (PI * (i as f64 / (n as f64 * 0.3)).min(1.0) / 2.0).sin();
        (5500.0 * v * rise * (-t * 11.0).exp() * ((2.0 * PI * 523.0 * t).sin() + 0.5 * (2.0 * PI * 784.0 * t).sin())) as i16
    };
    std::iter::repeat_n(0, rest).chain((0..n).map(note)).collect()
}

/// The sound card: what is put in it is played in order.
struct Player {
    out: HWAVEOUT,
    playing: VecDeque<(Box<WAVEHDR>, Vec<i16>)>,
}

const HEADER: u32 = size_of::<WAVEHDR>() as u32;

impl Player {
    fn new(hz: u32) -> Option<Self> {
        let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: hz, nAvgBytesPerSec: hz * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut out = HWAVEOUT::default();
        let r = unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &f, None, None, CALLBACK_NULL) };
        (r == 0).then_some(Player { out, playing: VecDeque::new() })
    }

    fn play(&mut self, mut wave: Vec<i16>) {
        let mut h = Box::new(WAVEHDR { lpData: PSTR(wave.as_mut_ptr() as *mut u8), dwBufferLength: wave.len() as u32 * 2, ..Default::default() });
        unsafe {
            if waveOutPrepareHeader(self.out, &mut *h, HEADER) == 0 {
                waveOutWrite(self.out, &mut *h, HEADER);
                self.playing.push_back((h, wave));
            }
        }
    }

    fn finished(&self) -> bool {
        self.playing.iter().all(|p| unsafe { (&raw const p.0.dwFlags).read_volatile() } & WHDR_DONE != 0)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.out);
            for (h, _) in &mut self.playing {
                waveOutUnprepareHeader(self.out, &mut **h, HEADER);
            }
            waveOutClose(self.out);
        }
    }
}

// ---------------------------------------------------------------- the voice of Windows

fn of_windows(lang: &str) -> windows::core::Result<ISpVoice> {
    let wanted = if lang == "es" { 0x0A } else { 0x09 };
    unsafe {
        let v: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
        let list: ISpObjectTokenCategory = CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
        list.SetId(SPCAT_VOICES, false)?;
        let all = list.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
        loop {
            let mut token: Option<ISpObjectToken> = None;
            let _ = all.Next(1, &mut token, None);
            let Some(t) = token else { break };
            let speaks = t.OpenKey(w!("Attributes")).and_then(|k| k.GetStringValue(w!("Language"))).is_ok_and(|p| {
                let codes = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                codes.split(';').any(|c| u32::from_str_radix(c.trim(), 16).is_ok_and(|c| c & 0x3FF == wanted))
            });
            if speaks {
                v.SetVoice(&t)?;
                break;
            }
        }
        v.SetRate(1)?;
        Ok(v)
    }
}
