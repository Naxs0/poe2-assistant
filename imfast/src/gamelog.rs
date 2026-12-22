//! Follows Client.txt to know live who you are playing with and how it goes. There is one log for everybody: here each character has its own sheet.
use crate::advice::Sheet;
use crate::data::{self, Json};
use regex::Regex;
use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

static LEVEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\] : (.+?) \((.+?)\) (?:es ahora nivel|is now level) (\d+)").unwrap());
static DEATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\] : (\S+) (?:ha muerto|has been slain)\.").unwrap());
static POINTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\] : (?:Has recibido|You have received) (\d+) (?:puntos? de habilidad(?:es)? pasivas?|Passive Skill Points?)\.").unwrap());
static PASSIVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Successfully (allocated|unallocated|deallocated|refunded) passive skill id: (\S+?), name: (.+)").unwrap());
static ZONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"Generating level (\d+) area "([^"]+)""#).unwrap());
static LOGIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Connected to \S*login\.pathofexile2\.com").unwrap());

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Level(i64),
    Points(i64),
    Passive(String, bool),
    /// It looks like another character: the assistant checks in your account whether it is yours.
    Other(String),
    /// You entered a new act; the previous one.
    Act(i64),
}

#[derive(Default)]
pub struct Log {
    /// (name in lower case, sheet), in the order they appeared.
    pub sheets: Vec<(String, Sheet)>,
    pub who: Option<String>,
    entering: bool,
    /// What happens before knowing whose it is.
    pub loose: Sheet,
    pub events: VecDeque<Event>,
    pub live: bool,
    /// The names of your account, in lower case: the others in the log are from your party.
    pub mine: Option<HashSet<String>>,
}

fn blank() -> Sheet {
    Sheet { act: 1, ..Default::default() }
}

fn playing() -> String {
    data::setting_text("personaje", "").to_lowercase()
}

impl Log {
    pub fn new() -> Self {
        let mine = data::read_json(&names_file()).map(|j| data::texts(j.as_array().map(Vec::as_slice).unwrap_or(&[])).iter().map(|n| n.to_lowercase()).collect());
        Log { loose: blank(), mine, ..Default::default() }
    }

    pub fn sheet(&self, k: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.0 == k).map(|s| &s.1)
    }

    fn index(&self) -> Option<usize> {
        let k = self.who.as_ref()?;
        self.sheets.iter().position(|s| s.0 == *k)
    }

    /// The sheet of who you play with now; until it is known, a loose one.
    pub fn d(&self) -> &Sheet {
        self.index().map(|i| &self.sheets[i].1).unwrap_or(&self.loose)
    }

    pub fn d_mut(&mut self) -> &mut Sheet {
        match self.index() {
            Some(i) => &mut self.sheets[i].1,
            None => &mut self.loose,
        }
    }

    /// It is yours and you play with it: what happened without knowing whose it was, was its own.
    pub fn follow(&mut self, name: &str) {
        let k = name.to_lowercase();
        let i = self.sheets.iter().position(|s| s.0 == k);
        if self.who.is_none() {
            let mut s = std::mem::replace(&mut self.loose, blank());
            if let Some(f) = i.map(|i| self.sheets[i].1.clone()) {
                // already known: the new part is added to it
                let new: Vec<String> = s.visited.iter().filter(|z| !f.visited.contains(z)).cloned().collect();
                s.visited = [f.visited, new].concat();
                s.books = [f.books, s.books].concat();
                s.act = f.act.max(s.act);
                s.free += f.free;
                s.level = f.level.filter(|n| *n != 0).or(s.level);
                s.class = f.class;
            }
            match i {
                Some(i) => self.sheets[i].1 = s,
                None => self.sheets.push((k.clone(), s)),
            }
        } else if i.is_none() {
            self.sheets.push((k.clone(), blank()));
        }
        self.who = Some(k);
        self.d_mut().name = Some(name.into());
    }

    /// Not from your account: somebody from your party.
    pub fn stranger(&mut self, name: &str) {
        let k = name.to_lowercase();
        self.sheets.retain(|s| s.0 != k);
        if self.who.as_ref() == Some(&k) {
            self.who = None;
        }
    }

    fn event(&mut self, e: Event) {
        if self.live {
            self.events.push_back(e); // what was already in the log when opening is not news
        }
    }

    /// The log names somebody. -> true if it is who you play with.
    fn named(&mut self, name: &str) -> bool {
        let k = name.to_lowercase();
        let of_mine = |l: &Self| l.mine.as_ref().is_some_and(|m| m.contains(&k));
        if self.who.as_ref() != Some(&k) && (self.who.is_none() || self.mine.is_none() || of_mine(self)) {
            self.follow(name);
        }
        let is = self.who.as_ref() == Some(&k);
        if k != playing() && (is || !of_mine(self)) {
            self.event(Event::Other(name.into()));
        }
        is
    }

    /// When logging in, the game leaves you in the zone where you left that character: that tells who it is before it is named.
    fn on_entering(&mut self, z: &str) {
        self.entering = false;
        let current = self.who.clone().filter(|k| self.sheet(k).is_some());
        let pick = |l: &Self, fits: &dyn Fn(&Sheet) -> bool| -> Vec<String> {
            match current.as_ref().filter(|k| l.sheet(k).is_some_and(fits)) {
                Some(k) => vec![k.clone()],
                None => l.sheets.iter().filter(|s| fits(&s.1)).map(|s| s.0.clone()).collect(),
            }
        };
        let mut c = pick(self, &|s| s.zone.as_deref() == Some(z));
        if c.is_empty() && z != "G1_1" {
            c = pick(self, &|s| s.visited.iter().any(|v| v == z)); // nobody left from there (a new league, for example): somebody who has been there
        }
        self.who = if c.len() == 1 { c.pop() } else { None };
        match &self.who {
            None => {
                self.loose = blank();
                if z == "G1_1" {
                    self.loose.level = Some(1); // new character: its name will be known at level 2
                }
            }
            Some(k) if *k != playing() => {
                let n = self.d().name.clone().unwrap_or_default();
                self.event(Event::Other(n));
            }
            _ => {}
        }
    }

    pub fn line(&mut self, t: &str) {
        // almost every line is about something else: discard it before looking at it closely
        if !["] : ", "passive skill id", "Generating level", "Connected to"].iter().any(|x| t.contains(x)) {
            return;
        }
        if LOGIN.is_match(t) {
            self.entering = true;
            return;
        }
        if let Some(m) = POINTS.captures(t).filter(|_| !t.contains("set de armas")) {
            let n: i64 = m[1].parse().unwrap_or(0);
            let d = self.d_mut();
            d.free += n;
            d.books.push((d.zone.clone(), d.visited.len()));
            return self.event(Event::Points(n));
        }
        if let Some(m) = PASSIVE.captures(t) {
            let (put, which) = (&m[1] == "allocated", m[2].to_string());
            let d = self.d_mut();
            d.allocated.retain(|x| x.1 != which);
            let extra = d.allocated.len().saturating_sub(40);
            d.allocated.drain(..extra);
            if put {
                d.allocated.push((time_of(t).unwrap_or_else(data::now), which.clone()));
            }
            if !which.starts_with("Ascendancy") {
                d.free = (d.free + if put { -1 } else { 1 }).max(0);
            }
            return self.event(Event::Passive(which, put));
        }
        if let Some(m) = LEVEL.captures(t) {
            if self.named(m[1].trim()) {
                let n: i64 = m[3].parse().unwrap_or(0);
                let news = self.who.as_deref() == Some(playing().as_str());
                let d = self.d_mut();
                if let Some(before) = d.level.filter(|b| *b != 0 && n > *b) {
                    d.free += n - before;
                    if news {
                        self.event(Event::Level(n));
                    }
                }
                let d = self.d_mut();
                (d.level, d.class) = (Some(n), Some(m[2].into()));
            }
            return;
        }
        if let Some(m) = DEATH.captures(t) {
            self.named(&m[1]);
            return;
        }
        if let Some(m) = ZONE.captures(t) {
            let z = m[2].to_string();
            if self.entering {
                self.on_entering(&z);
            }
            let d = self.d_mut();
            d.zone_level = m[1].parse().ok();
            d.new = !d.visited.contains(&z);
            d.entries += 1;
            if d.new {
                d.visited.push(z.clone());
            }
            let act = z.strip_prefix('G').and_then(|r| r[..r.find('_')?].parse::<i64>().ok());
            d.zone = Some(z);
            if let Some(a) = act.filter(|a| *a > d.act) {
                let before = std::mem::replace(&mut d.act, a);
                self.event(Event::Act(before));
            }
        }
    }
}

/// "2026/12/21 07:33:10" in local time -> seconds
fn time_of(line: &str) -> Option<f64> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};
    let t = line.get(..19)?;
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<u16>().ok();
    let local = SYSTEMTIME { wYear: n(0, 4)?, wMonth: n(5, 7)?, wDay: n(8, 10)?, wHour: n(11, 13)?, wMinute: n(14, 16)?, wSecond: n(17, 19)?, ..Default::default() };
    let (mut utc, mut f) = (SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        TzSpecificLocalTimeToSystemTime(None, &local, &mut utc).ok()?;
        SystemTimeToFileTime(&utc, &mut f).ok()?;
    }
    let ticks = (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    Some(ticks as f64 / 1e7 - 11_644_473_600.0)
}

pub fn names_file() -> std::path::PathBuf {
    data::path("datos/personajes.json")
}

/// Your account's names, so as not to confuse them with those of your party.
pub fn save_names(names: &[String]) {
    let _ = std::fs::write(names_file(), Json::from(names.to_vec()).to_string());
}

/// The log, shared between the thread that reads it and those that ask.
#[derive(Default)]
pub struct GameLog(Mutex<Log>);

impl GameLog {
    pub fn new() -> Self {
        GameLog(Mutex::new(Log::new()))
    }

    pub fn get(&self) -> MutexGuard<'_, Log> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn sheet(&self) -> Sheet {
        self.get().d().clone()
    }

    /// Reads what the game adds, forever.
    pub fn read(&self) {
        let mut pos = 0u64;
        loop {
            if let Ok(p) = self.read_from(pos) {
                pos = p;
                self.get().live = true;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn read_from(&self, mut pos: u64) -> std::io::Result<u64> {
        let file = data::setting_text("registro", "");
        let size = std::fs::metadata(&file)?.len();
        if size < pos {
            pos = 0;
        }
        if size == pos {
            return Ok(pos);
        }
        let mut f = BufReader::with_capacity(64 * 1024, std::fs::File::open(&file)?);
        f.seek(SeekFrom::Start(pos))?;
        let mut line = vec![];
        loop {
            line.clear();
            if f.read_until(b'\n', &mut line)? == 0 || line.last() != Some(&b'\n') {
                return Ok(pos); // half a line: next time
            }
            pos += line.len() as u64;
            self.get().line(String::from_utf8_lossy(&line).trim_end());
        }
    }
}
