//! The assistant: puts together the log of the game, your character, the guide and what is on the screen, and decides what to tell you.
//!
//! It only reads: the text log of the game, the items you copy and your character (with the importer of Path of Building).
//! When you press a shortcut, and only then, it takes one picture of the game to mark where. It presses no keys and does not read the memory of the game.
use crate::advice::{self, BAD, Card, DOUBT, Done, GOOD, INFO, Line, Sheet};
use crate::cutting::{self, Gems, Seen};
use crate::data::{self, Get, Json, as_int, chars, now, save_setting, setting, setting_num, setting_text, show};
use crate::engine::Engine;
use crate::gamelog::{self, Event, GameLog};
use crate::items::{self, Dictionary, Item};
use crate::lang::{self, plural};
use crate::marks::{self, Mark, Marks, Shape, Touch};
use crate::names::{self, Nodes};
use crate::ocr::Reader;
use crate::picture::{self, Area, Shot};
use crate::tree::{self, Open, Tree};
use crate::voice::{Voice, volume};
use crate::{T, guide, guides, prices, ui, win};
use regex::Regex;
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::io::BufRead;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{PROCESS_PER_MONITOR_DPI_AWARE, SetProcessDpiAwareness};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW};
use windows::core::w;

/// A card for the player, nothing, or what went wrong.
pub type Outcome = Result<Option<Card>, String>;
type Task = Box<dyn FnOnce(&Arc<App>) -> Outcome + Send>;

/// What the player asks for. The ones that use the screen carry the picture taken when the key was pressed.
pub enum Ask {
    Item(String),
    Points(Option<Shot>),
    Skills(Option<Shot>),
    Summary,
    Now,
    Help,
}

/// How a reading of your account ended.
enum Reading {
    Fresh,
    /// Your account asked to wait, or it was read a moment ago.
    Held,
    Failed(String),
}

/// The engine has no session of your account, or it is over (they last 7 days).
const NO_SESSION: &str = "sin_sesion";

/// Kinds of notice that the player can turn off.
const NOTICES: [&str; 8] = ["nivel", "puntos", "recordar", "gemas", "zonas", "objetos", "inicio", "premios"];

/// todo = voice and card, tarjeta = without voice, nada = off.
fn mode(kind: &str) -> String {
    if !NOTICES.contains(&kind) {
        return "todo".into();
    }
    setting_text(&format!("aviso_{kind}"), if kind == "premios" { "tarjeta" } else { "todo" }) // the rewards, without voice
}

/// Golden marks when you press the shortcut: "gemas" (what to cut) and "arbol" (next point). When they are off, the screen is not looked at.
fn marks_on(what: &str) -> bool {
    setting(&format!("marca_{what}")).as_bool().unwrap_or(true)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn line(t: String, good: Option<bool>) -> Line {
    (t, good)
}

#[derive(Default)]
struct State {
    /// Your character as the engine sees it. Each change raises the version, to know whether what was worked out still holds.
    e: Arc<Json>,
    version: u64,
    nodes: Arc<Nodes>,
    /// Passives by the name the log gives them.
    by_name: HashMap<String, i64>,
    /// Your account: when it was read, when it was last tried, until when it asked to wait and whether a reading was left for later.
    read: f64,
    tried: f64,
    held: f64,
    pending: bool,
    /// Your account is not connected: the date of the file that keeps the session, to notice when you connect it. 0: connected.
    unlinked: u64,
    /// What you just cut, which your account may not show yet.
    done: Vec<(f64, Done)>,
    /// Slot -> what I told you to wear, which your account may not show yet; and which of it is already counted.
    worn: Vec<(String, f64, Arc<Item>)>,
    counted: Option<(f64, Vec<(String, f64)>)>,
    /// Last time you asked about an uncut gem: meanwhile, your account is read more often.
    cutting: f64,
    /// Your gems against the guide, for a version and a level.
    gems: Option<((u64, Option<i64>), Arc<Json>)>,
    /// An item you looked at while the account could not be read.
    review: Option<(Arc<Item>, Card)>,
    strangers: HashSet<String>,
    /// Zones where you were already reminded of the reward you left behind, for each character.
    revisited: HashSet<(Option<String>, String)>,
    /// Which part of your gems comes next, and since when.
    page: (u8, f64),
    /// Highest tier of supports that the cutting window showed, and when.
    tier: (i64, f64),
    /// The next change of guide is mine: it was already told.
    quiet_change: bool,
}

impl State {
    fn set(&mut self, e: Json) {
        self.e = Arc::new(e);
        self.version += 1;
    }
}

struct Outbox {
    /// What you asked for: goes first.
    answers: VecDeque<(Card, Option<Instant>)>,
    notices: VecDeque<Card>,
    /// Until then the previous notice is still talking.
    free: Instant,
    last: Option<Card>,
}

pub struct App {
    /// The window of the cards, to wake it up.
    pub window: AtomicIsize,
    pub marks: Mutex<Marks>,
    pub log: GameLog,
    pub engine: Engine,
    voice: Voice,
    dictionary: Dictionary,
    state: Mutex<State>,
    out: Mutex<Outbox>,
    tasks: Sender<Task>,
    asks: (Mutex<VecDeque<(Ask, Instant)>>, Condvar),
    sight: Mutex<Option<(Arc<Gems>, Arc<Reader>)>>,
    tree: Mutex<Option<Tree>>,
    card_area: Mutex<Option<Area>>,
    /// It already read what was saved: it can answer.
    loaded: AtomicBool,
    /// Last time it worked on something, until it goes to rest.
    used: Mutex<Option<Instant>>,
    /// Leaves a text in the clipboard; the tests have their own.
    pub copy: fn(&str) -> bool,
}

struct SeenTree {
    skill: Option<i64>,
    ascendancy: i64,
    /// Some(true): marked; Some(false): out of sight, there is an arrow; None: the tree could not be located.
    marked: Option<bool>,
    how_many: usize,
}

fn held_file() -> PathBuf {
    data::path("datos/frenado.txt")
}

/// Path of Building keeps there the session of your account.
fn session_date() -> u64 {
    let date = std::fs::metadata(data::path("pob/Settings.xml")).and_then(|m| m.modified()).ok();
    date.and_then(|d| d.duration_since(std::time::UNIX_EPOCH).ok()).map_or(1, |d| d.as_millis() as u64)
}

/// Whether the engine answered with an error, and which one.
fn error_of(r: &Json) -> Option<String> {
    r.get("error").map(show)
}

/// The characters of your account.
fn characters(r: &Json) -> BTreeSet<String> {
    r.list("personajes").iter().map(|p| show(&p["nombre"])).collect()
}

impl App {
    /// The assistant and the queue of tasks that somebody has to run (see `run_task`).
    pub fn new(tells: bool, engine: Engine) -> (Self, Receiver<Task>) {
        let mut state = State::default();
        // the last reading still counts even if the assistant restarts (when it is updated): another one is not spent
        if let Some(j) = data::read_json(&data::path("datos/personaje.json")) {
            state.read = j.num("importado").min(now());
            state.tried = state.read;
        }
        if let Some(h) = data::read_text(&held_file()).and_then(|t| t.trim().parse().ok()) {
            state.held = h;
            state.pending = h > now();
        }
        let (tasks, rx) = channel();
        let out = Outbox { answers: VecDeque::new(), notices: VecDeque::new(), free: Instant::now(), last: None };
        let app = App {
            window: AtomicIsize::new(0),
            marks: Mutex::new(Marks::new(tells)),
            log: GameLog::new(),
            engine,
            voice: Voice::start(),
            dictionary: Dictionary::load(),
            state: Mutex::new(state),
            out: Mutex::new(out),
            tasks,
            asks: Default::default(),
            sight: Mutex::default(),
            tree: Mutex::default(),
            card_area: Mutex::default(),
            loaded: AtomicBool::new(false),
            used: Mutex::default(),
            copy: win::copy,
        };
        (app, rx)
    }

    // ---------------------------------------------------------------- queues

    pub fn task(&self, f: impl FnOnce(&Arc<App>) -> Outcome + Send + 'static) {
        let _ = self.tasks.send(Box::new(f));
    }

    pub fn ask(&self, a: Ask) {
        lock(&self.asks.0).push_back((a, Instant::now()));
        self.asks.1.notify_one();
    }

    fn answer(&self, c: Card, since: Option<Instant>) {
        lock(&self.out).answers.push_back((c, since));
        self.wake();
    }

    fn notice(&self, c: Card) {
        lock(&self.out).notices.push_back(c);
        self.wake();
    }

    /// What comes next does not wait for the previous notice to finish.
    fn hurry(&self) {
        lock(&self.out).free = Instant::now();
    }

    fn wake(&self) {
        self.post(ui::WAKE);
    }

    fn post(&self, message: u32) {
        let w = self.window.load(Ordering::Acquire);
        if w != 0 {
            let _ = unsafe { PostMessageW(Some(HWND(w as _)), message, WPARAM(0), LPARAM(0)) };
        }
    }

    /// The next card to show and for how many seconds, or how long to wait for it.
    pub fn next(&self) -> Result<Option<(Card, u64)>, Duration> {
        let mut o = lock(&self.out);
        loop {
            let (mut c, since) = match o.answers.pop_front() {
                Some(x) => x,
                None if o.notices.is_empty() => return Ok(None),
                None => match ui::until(o.free) {
                    Some(wait) => return Err(wait), // lets the previous notice finish
                    None => (o.notices.pop_front().unwrap(), None),
                },
            };
            match mode(c.kind).as_str() {
                "nada" => continue,
                "tarjeta" => c.voice.clear(),
                _ => {}
            }
            println!("  > {} | {} {}", c.title, c.voice, since.map(|s| format!("| {:.2} s", s.elapsed().as_secs_f64())).unwrap_or_default());
            let long = chars(&c.voice) as u64;
            let mut last = c.clone();
            last.kind = "";
            if c.voice.is_empty() {
                last.voice = last.title.clone();
            } else if volume() > 0.0 {
                self.voice.say(advice::pronounce(&c.voice));
            }
            o.last = Some(last);
            o.free = Instant::now() + Duration::from_millis(1000 + long * 1000 / 13);
            let seconds = c.seconds.unwrap_or(8.max(3 + long / 13));
            return Ok(Some((c, seconds)));
        }
    }

    pub fn run_task(self: &Arc<Self>, f: Task) {
        if let Some(c) = self.careful(|| f(self)) {
            self.notice(c);
        }
    }

    /// The tasks, one after the other.
    fn work(self: &Arc<Self>, tasks: Receiver<Task>) {
        while let Ok(f) = tasks.recv() {
            self.run_task(f);
        }
    }

    /// For the tests: what was about to be shown. (whether it answers something you asked for, card)
    pub fn drain(&self) -> Vec<(bool, Card)> {
        let mut o = lock(&self.out);
        let answers: Vec<_> = o.answers.drain(..).map(|a| (true, a.0)).collect();
        answers.into_iter().chain(o.notices.drain(..).map(|c| (false, c))).collect()
    }

    /// For the tests: as if that many seconds had passed.
    pub fn age(&self, seconds: f64) {
        let s = &mut *lock(&self.state);
        for t in [&mut s.read, &mut s.tried, &mut s.held, &mut s.page.1, &mut s.tier.1, &mut s.cutting] {
            *t -= seconds;
        }
        s.done.iter_mut().for_each(|d| d.0 -= seconds);
        s.worn.iter_mut().for_each(|w| w.1 -= seconds);
    }

    /// The shortcuts: they are answered in their own thread, without waiting behind other tasks.
    fn attend(self: &Arc<Self>) {
        loop {
            let (a, since) = {
                let mut q = self.asks.1.wait_while(lock(&self.asks.0), |q| q.is_empty()).unwrap_or_else(|e| e.into_inner());
                let mut a = q.pop_front().unwrap();
                while !matches!(a.0, Ask::Item(_)) && q.front().is_some_and(|b| std::mem::discriminant(&b.0) == std::mem::discriminant(&a.0)) {
                    a = q.pop_front().unwrap(); // you pressed it several times in a row: only the last one counts
                }
                a
            };
            // just turned on: it answers as soon as it finishes reading what was saved
            let since_start = Instant::now();
            while !matches!(a, Ask::Help) && !self.loaded.load(Ordering::Acquire) && since_start.elapsed().as_secs() < 30 {
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Some(c) = self.careful(|| self.reply(a)) {
                self.answer(c, Some(since));
            }
        }
    }

    pub fn reply(self: &Arc<Self>, a: Ask) -> Outcome {
        match a {
            Ask::Item(t) => self.item(&t),
            Ask::Points(shot) => self.where_to_put(shot),
            Ask::Skills(shot) => self.skills(shot),
            Ask::Summary => {
                if let Some(c) = self.never_read() {
                    return Ok(Some(c));
                }
                let (mut e, d) = (self.character().as_ref().clone(), self.log.sheet());
                e["nivel"] = e.int("nivel").max(d.level.unwrap_or(0)).into();
                Ok(Some(advice::summary(&e, d.free, Some(&d))))
            }
            Ask::Now => {
                let d = self.log.sheet();
                let sheet = if self.never_read().is_some() { None } else { Some(&d) };
                Ok(advice::what_now(d.zone.as_deref().unwrap_or(""), &d.visited, &self.character(), sheet))
            }
            Ask::Help => Ok(Some(advice::help())),
        }
    }

    /// If something fails, it is told and the rest goes on.
    fn careful(&self, f: impl FnOnce() -> Outcome) -> Option<Card> {
        *lock(&self.used) = Some(Instant::now());
        let r = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|e| {
            let text = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|t| t.to_string()));
            Err(text.unwrap_or_default())
        });
        r.unwrap_or_else(|e| {
            println!("  Error: {e}");
            Some(Card::new(T!("Algo falló"), BAD, vec![line(e.chars().take(120).collect(), None)]).say(T!("Algo falló. Intenta de nuevo.")))
        })
    }

    // ---------------------------------------------------------------- your character

    pub fn character(&self) -> Arc<Json> {
        lock(&self.state).e.clone()
    }

    /// The name that the log gives to a passive.
    pub fn internal_name(&self, id: i64) -> Option<String> {
        lock(&self.state).by_name.iter().find(|x| *x.1 == id).map(|x| x.0.clone())
    }

    fn known(&self) -> (Arc<Json>, Arc<Nodes>) {
        let s = lock(&self.state);
        (s.e.clone(), s.nodes.clone())
    }

    /// What to answer while your account has never been read. Until then the engine has a sample character: nothing in it is yours.
    fn never_read(&self) -> Option<Card> {
        let s = lock(&self.state);
        (s.e.text("origen") == "ejemplo").then(|| if s.unlinked != 0 { advice::unlinked(0.0) } else { advice::unread() })
    }

    fn read_account(self: &Arc<Self>, hurry: bool) -> Result<Reading, String> {
        let (name, act) = (setting_text("personaje", ""), self.log.get().d().act);
        {
            // your account asked to wait, or it was read a moment ago: insisting holds it back. In a hurry (you look at an item or cut a gem) 20 seconds are enough
            let (mut s, t) = (lock(&self.state), now());
            if t < s.held || t - s.tried < if hurry { 20.0 } else { 60.0 } {
                s.pending = true;
                return Ok(Reading::Held);
            }
            s.tried = t;
        }
        let r = self.engine.ask("importar", json!({"nombre": name, "acto": act}))?;
        if let Some(e) = error_of(&r) {
            static WAIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"try again in (\d+) seconds").unwrap());
            if let Some(m) = WAIT.captures(&e) {
                let mut s = lock(&self.state);
                (s.held, s.pending) = (now() + m[1].parse::<f64>().unwrap_or(60.0) + 5.0, true);
                let _ = std::fs::write(held_file(), s.held.to_string());
            }
            println!("  Importar: {e}");
            if e == NO_SESSION {
                let (known, read) = {
                    let mut s = lock(&self.state);
                    s.tried = 0.0; // nothing was asked to your account: as soon as you connect it, it is read
                    (std::mem::replace(&mut s.unlinked, session_date()) != 0, s.read)
                };
                if !known {
                    self.notice(advice::unlinked(read)); // it is said once
                }
            }
            return Ok(Reading::Failed(e));
        }
        let yours = characters(&r);
        let (review, linked) = {
            let (mut s, t) = (lock(&self.state), now());
            s.set(r);
            (s.pending, s.read) = (false, t); // it only counts if it was really read
            s.done.retain(|h| t - h.0 < 1800.0); // the data of the account can arrive late: what you cut is remembered for half an hour
            (s.review.take(), std::mem::take(&mut s.unlinked) != 0)
        };
        if linked {
            self.notice(advice::linked());
        }
        // what you put a moment ago may not be in the data of your account yet
        let lately: Vec<Json> = self.log.get().d().allocated.iter().filter(|x| now() - x.0 < 3600.0).map(|x| json!([x.1, true])).collect();
        if !lately.is_empty() {
            self.allocate(lately)?;
        }
        self.task(|a| a.my_gems().map(|_| None)); // worked out in advance: the shortcut answers at once
        self.note_names(yours);
        if let Some((o, before)) = review {
            self.task(move |a| a.look_again(o, before, false)); // already read: no need to do it again
        }
        Ok(Reading::Fresh)
    }

    fn read_later(&self) {
        self.task(|a| a.read_account(false).map(|_| None));
    }

    /// What the watcher asks for. If it was read while this waited for its turn, there is no need any more.
    fn read_again(self: &Arc<Self>) -> Outcome {
        let due = {
            let s = lock(&self.state);
            now() > s.held.max(s.tried + 20.0)
        };
        if due {
            self.read_account(true)?;
        }
        Ok(None)
    }

    /// The names of your account, so as not to confuse them with those of your party that appear in the log.
    fn note_names(&self, names: BTreeSet<String>) {
        let lower: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
        let mut log = self.log.get();
        if !lower.is_empty() && log.mine.as_ref() != Some(&lower) {
            log.mine = Some(lower);
            gamelog::save_names(&names.into_iter().collect::<Vec<_>>());
        }
    }

    fn allocate(&self, list: Vec<Json>) -> Result<(), String> {
        let r = self.engine.ask("asignar", json!({"lista": list}))?;
        if error_of(&r).is_none() {
            lock(&self.state).set(r);
        }
        Ok(())
    }

    /// The log says that you put or took away a passive.
    fn passive(&self, which: &str, put: bool) -> Outcome {
        let id = lock(&self.state).by_name.get(which).copied();
        if let (Some(id), true) = (id, put) {
            lock(&self.marks).allocated(id); // that one is already there: its mark goes away
            self.wake();
        }
        self.allocate(vec![json!([which, put])]).map(|_| None)
    }

    /// The tree as your class sees it: the name of each passive (some change with the class) and where it is, to mark it.
    fn read_tree(&self) -> Result<(), String> {
        let t = self.engine.ask("arbol", json!({}))?;
        let (mut nodes, mut by_name) = (Nodes::new(), HashMap::new());
        for n in t.list("nodos") {
            nodes.insert(as_int(&n[0]), show(&n[4]));
            if data::truthy(&n[7]) {
                by_name.insert(show(&n[7]), as_int(&n[0]));
            }
        }
        *lock(&self.tree) = Some(Tree::new(&t));
        let mut s = lock(&self.state);
        (s.nodes, s.by_name) = (Arc::new(nodes), by_name);
        Ok(())
    }

    fn read_names(&self) -> Result<(), String> {
        self.read_tree()?;
        let (e, nodes) = self.known();
        let of_guide = e.list("guiaIds").iter().map(as_int).chain(e["guia"].list("ascendencia").iter().map(|x| x.int("id")));
        guides::learn_names(of_guide.filter_map(|i| nodes.get(&i).cloned()).collect());
        Ok(())
    }

    /// Your gems against the guide, with what was already seen. What is worked out is kept while nothing changes: the shortcut does not wait for the engine.
    fn my_gems(&self) -> Result<Json, String> {
        let level = self.log.get().d().level;
        let (key, known) = {
            let s = lock(&self.state);
            let key = (s.version, level);
            (key, s.gems.as_ref().filter(|g| g.0 == key).map(|g| g.1.clone()))
        };
        let d = match known {
            Some(d) => d,
            None => {
                let d = Arc::new(self.engine.ask("gemas", json!({"nivel": level.filter(|n| *n != 0).unwrap_or(1)}))?);
                lock(&self.state).gems = Some((key, d.clone()));
                d
            }
        };
        let done = lock(&self.state).done.clone();
        Ok(advice::with_done(&d, &done))
    }

    // ---------------------------------------------------------------- what the screen shows

    /// The slow part, before it is needed: that way the first time answers as fast as the others.
    fn sight(&self) -> Result<(Arc<Gems>, Arc<Reader>), String> {
        let mut s = lock(&self.sight);
        if let Some(x) = s.as_ref() {
            return Ok(x.clone());
        }
        let reader = Reader::new()?;
        reader.read(&picture::Gray::new(80, 40));
        let x = (Arc::new(Gems::new(cutting::catalog(&self.engine.ask("catalogo", json!({}))?))), Arc::new(reader));
        *s = Some(x.clone());
        Ok(x)
    }

    pub fn set_card_area(&self, a: Option<Area>) {
        *lock(&self.card_area) = a;
    }

    /// Where the card of the assistant covers the game.
    fn covered(&self, game: Area) -> Vec<Area> {
        lock(&self.card_area).iter().map(|c| Area { x: c.x - game.x, y: c.y - game.y, ..*c }).collect()
    }

    fn put_marks(&self, list: Vec<Mark>, game: Area, window: Open) {
        lock(&self.marks).put(list, game, window);
        self.wake();
    }

    /// The previous marks do not hold any more: you just asked for something else.
    fn clear_marks(&self) {
        lock(&self.marks).clear();
        self.wake();
    }

    /// You touched something, at that place of the screen, while there was a mark.
    pub fn touched(&self, what: Touch, x: i32, y: i32) {
        if let Some(d) = lock(&self.marks).touched(what, x, y) {
            // you clicked the marked gem: it counts as cut, until the window or your account say otherwise
            let mut s = lock(&self.state);
            s.done.retain(|h| h.1 != d);
            s.done.push((now(), d));
        }
        self.wake();
    }

    /// None if the tree is not open.
    fn look_at_tree(&self, shot: Option<Shot>) -> Option<SeenTree> {
        self.clear_marks();
        let shot = shot.filter(|s| tree::which(&s.picture) == Some(Open::Tree))?;
        let mut tree = lock(&self.tree);
        let tree = tree.as_mut()?;
        let gray = shot.picture.gray();
        let rows = tree::rows(&gray);
        let counters = || match self.sight() {
            Ok((_, reader)) => marks::count(&shot.picture, &reader, rows),
            Err(e) => {
                println!("  Contadores: {e}");
                None
            }
        };
        // reading the numbers and locating the tree, at the same time
        let (at, count) = std::thread::scope(|t| {
            let count = t.spawn(counters);
            (tree.locate(&gray), count.join().unwrap_or(None))
        });
        let (skill, ascendancy) = (count.map(|c| c.0), count.map(|c| c.1).unwrap_or(0));
        let free = skill.unwrap_or_else(|| self.log.get().d().free);
        let (e, nodes) = self.known();
        let mut list = vec![];
        if let Some(at) = at {
            let mut targets = marks::targets(&e, &nodes, free, ascendancy);
            if targets.is_empty() {
                targets = marks::targets(&e, &nodes, 1, 0); // without points: the one that comes next
            }
            list = marks::on_tree(at, tree, &targets, shot.picture.w, shot.picture.h, &self.covered(shot.area));
        }
        let seen = SeenTree { skill, ascendancy, marked: list.first().map(|m| !matches!(m.shape, Shape::Arrow(..))), how_many: list.len() };
        self.put_marks(list, shot.area, Open::Tree);
        Some(seen)
    }

    /// In the cutting window, marks which gem to choose. None if it is not open. -> the advice, and what it was based on
    fn look_at_cutting(&self, shot: Option<Shot>) -> Result<Option<(Card, Seen, Area)>, String> {
        self.clear_marks();
        let Some(shot) = shot.filter(|s| tree::which(&s.picture) == Some(Open::Cutting)) else { return Ok(None) };
        let (gems, reader) = self.sight()?;
        let v = gems.read(&shot.picture, &self.covered(shot.area), &reader);
        {
            let (mut s, t) = (lock(&self.state), now());
            cutting::update_done(&v, &gems.cat, &mut s.done, t);
            if v.gems.is_empty() || !v.of_supports(&gems.cat) {
                s.tier = (0, 0.0);
            } else if v.recommended {
                // here every tier is seen: it is known how far this gem goes
                s.tier = (v.gems.iter().filter(|g| g.1.active).filter_map(|g| gems.cat.get(&g.0)).map(|c| c.0).max().unwrap_or(0), t);
            }
        }
        let (list, card) = self.decide_cut(&v)?;
        self.put_marks(list, shot.area, Open::Cutting);
        Ok(Some((card, v, shot.area)))
    }

    /// What to cut, with what was seen in the window and what is known now of your gems.
    fn decide_cut(&self, v: &Seen) -> Result<(Vec<Mark>, Card), String> {
        let (tier, since) = lock(&self.state).tier;
        Ok(cutting::what_to_cut(v, &self.my_gems()?, &self.sight()?.0.cat, if now() - since < 180.0 { tier } else { 0 }))
    }

    // ---------------------------------------------------------------- what you ask for

    /// The next point. It leaves copied what to search for in the tree and, if it is open, marks it.
    fn where_to_put(&self, shot: Option<Shot>) -> Outcome {
        if let Some(c) = self.never_read() {
            return Ok(Some(c));
        }
        let seen = self.look_at_tree(shot);
        if let Some(n) = seen.as_ref().and_then(|s| s.skill) {
            self.log.get().d_mut().free = n; // what the game says rules over what was counted in the log
        }
        let (n, key, (e, nodes)) = (self.log.get().d().free, advice::key_of("puntos"), self.known());
        let asc = seen.as_ref().map(|s| s.ascendancy).unwrap_or(0);
        let only_asc = asc != 0 && n == 0;
        let mut c = if only_asc {
            advice::of_ascendancy(asc, &e)
        } else if n != 0 {
            advice::of_points(n, &e, &nodes, &T!("Tienes {} sin usar", advice::points(n)), &(T!("Tienes {}", advice::points(n)) + "."))
        } else {
            advice::of_points(1, &e, &nodes, &T!("Tu próximo punto"), "")
        };
        if asc != 0 && !only_asc {
            c.lines.push(line(plural(asc, "También tienes 1 punto de ascendencia", "También tienes {} puntos de ascendencia"), Some(true)));
        }
        let search = if only_asc { None } else { advice::to_search(&e, &nodes) };
        let copied = search.filter(|b| !b.is_empty() && (self.copy)(b)).map(|b| T!("Copiado: {}. Pégalo con Ctrl+V en el buscador del árbol", b));
        let (foot, voice) = match (&seen, copied.clone()) {
            (Some(s), _) if s.marked == Some(true) => (T!("Marcado en dorado"), if s.how_many > 1 { T!("Te los marqué.") } else { T!("Te lo marqué.") }),
            (Some(s), _) if s.marked.is_some() => (T!("No se ve desde aquí: sigue la flecha y aprieta {} otra vez", key), T!("Sigue la flecha.")),
            (Some(_), _) => (T!("No pude ubicar el árbol. Aléjalo un poco y aprieta {} otra vez", key), T!("Pero no pude ubicar el árbol. Aléjalo un poco y aprieta otra vez.")),
            (None, Some(b)) => (b, T!("Ya lo copié: pégalo en el buscador del árbol.")),
            _ => return Ok(Some(c)),
        };
        if seen.is_some() {
            c.lines.extend(copied.map(|b| line(b, None)));
        }
        c.foot = foot;
        c.voice += &format!(" {voice}");
        Ok(Some(c))
    }

    /// In the cutting window, marks which gem to choose. Out of it: first the skills; if you repeat before 90 seconds, their levels and then the supports.
    fn skills(self: &Arc<Self>, shot: Option<Shot>) -> Outcome {
        if let Some(c) = self.never_read() {
            return Ok(Some(c));
        }
        if let Some((c, seen, area)) = self.look_at_cutting(shot)? {
            let (since, read) = {
                let mut s = lock(&self.state);
                s.cutting = now();
                (s.cutting, s.read)
            };
            if since - read > 20.0 {
                // answers now; if your account has something new, corrects it: what you change by hand is only known by reading it
                let (before, turn) = (c.clone(), lock(&self.marks).turn);
                self.task(move |a| {
                    let fresh = matches!(a.read_account(true)?, Reading::Fresh);
                    if fresh && lock(&a.marks).turn == turn && now() - since < 10.0 {
                        let (list, c) = a.decide_cut(&seen)?;
                        // unless it is the same, or you already touched something
                        if (&c.title, &c.lines) != (&before.title, &before.lines) && lock(&a.marks).turn == turn {
                            a.put_marks(list, area, Open::Cutting);
                            a.answer(c, None);
                        }
                    }
                    Ok(None)
                });
            }
            return Ok(Some(c));
        }
        let (page, since) = lock(&self.state).page;
        if page != 0 && now() - since < 90.0 {
            lock(&self.state).page = ((page + 1) % 3, now());
            let d = self.my_gems()?;
            return Ok(Some(if page == 1 { advice::my_levels(&d) } else { advice::my_supports(&d) }));
        }
        let page = (1, now());
        lock(&self.state).page = page;
        let c = advice::my_skills(&self.my_gems()?, None);
        if now() - lock(&self.state).read > 20.0 {
            // answers now; then it reads your character and, if something changed, corrects it
            let before = c.lines.clone();
            self.task(move |a| {
                let fresh = matches!(a.read_account(true)?, Reading::Fresh);
                if fresh && lock(&a.state).page == page && now() - page.1 < 20.0 {
                    let c = advice::my_skills(&a.my_gems()?, Some(T!("Al día con lo que llevas ahora")));
                    if c.lines != before {
                        a.answer(c, None);
                    }
                }
                Ok(None)
            });
        }
        Ok(Some(c))
    }

    fn item(self: &Arc<Self>, text: &str) -> Outcome {
        let (o, d) = (Arc::new(items::read(text, &self.dictionary)), self.log.sheet());
        if let Some(c) = advice::of_quest(&o, d.zone.as_deref().unwrap_or(""), &d.visited) {
            return Ok(Some(c.kind("objetos")));
        }
        let mut c = self.judge(&o)?;
        if let Some(c) = c.as_mut().filter(|_| o.base.is_some()) {
            let (left, read, unlinked) = {
                let s = lock(&self.state);
                (s.held - now(), s.read, s.unlinked != 0)
            };
            if left > 0.0 {
                c.lines.push(line(T!("Tu cuenta pide esperar {} s: si te cambiaste algo, quizá aún no lo veo", left as i64), None)); // the account cannot be read: let it be known
            } else if unlinked {
                c.lines.push(advice::without_account(read));
            }
            // what you wear is only known by reading your account: if it was a while ago, it is read now and, if it changes, it is corrected
            if o.raw.is_some() && now() - read > 20.0 {
                let before = c.clone();
                self.task(move |a| a.look_again(o, before, true));
            }
        }
        Ok(c)
    }

    /// Reads your gear again and looks at the item again: if you changed something, the answer can be another one.
    fn look_again(self: &Arc<Self>, o: Arc<Item>, before: Card, read: bool) -> Outcome {
        match if read { self.read_account(true)? } else { Reading::Fresh } {
            Reading::Fresh => {}
            Reading::Held => {
                lock(&self.state).review = Some((o, before));
                return Ok(None);
            }
            Reading::Failed(_) => return Ok(None),
        }
        // another verdict or another slot; the notes do not count
        if let Some(c) = self.judge(&o)?.filter(|c| (&c.title, &c.slot) != (&before.title, &before.slot)) {
            self.answer(c.foot(T!("Corregido con el equipo que llevas ahora")), None);
        }
        Ok(None)
    }

    fn judge(&self, o: &Arc<Item>) -> Outcome {
        const KIND: &str = "objetos";
        let (uncut, unknown) = (advice::uncut(o.thing.as_ref().unwrap_or(&o.name)), self.never_read());
        if let Some(c) = unknown.clone().filter(|_| uncut.is_some() || o.gem.is_some()) {
            return Ok(Some(c.kind(KIND)));
        }
        if let Some((kind, level)) = uncut {
            lock(&self.state).cutting = now(); // you are about to cut it: when the window opens, what you carry is already known
            let gems = self.my_gems()?;
            return Ok(advice::of_uncut(kind, level, &gems, &self.sight()?.0.cat).map(|c| c.kind(KIND)));
        }
        let assumed = self.assume()?;
        let mine = self.log.get().d().level.unwrap_or(0); // your level now, as the game says (the account can be late)
        let essence = o.thing.as_ref().filter(|t| t.contains("Essence of") && unknown.is_none());
        if let Some(name) = essence {
            let r = self.engine.ask("esencia", json!({"nombre": name}))?;
            if error_of(&r).is_none() {
                return Ok(Some(advice::of_essence(o, &r, r.int("nivel").max(mine)).kind(KIND)));
            }
        }
        let with_level = |mut r: Json| {
            if !r.yes("error") {
                r["nivel"] = r.int("nivel").max(mine).into();
            }
            r
        };
        let wearable = o.identified && guide::active().uses(&o.category) && unknown.is_none();
        let r = match &o.raw {
            Some(raw) if wearable => Some(with_level(self.engine.ask("objeto", json!({"crudo": raw}))?)),
            _ => None,
        };
        let flask = match &o.raw {
            Some(raw) if o.category == "Flask" && unknown.is_none() => Some(with_level(self.engine.ask("frasco", json!({"crudo": raw}))?)),
            _ => None,
        };
        let mut e = self.character();
        if unknown.is_some() {
            Arc::make_mut(&mut e)["equipo"] = json!([]);
        }
        let Some(mut c) = advice::of_item(o, r.as_ref(), &e, flask.as_ref()) else { return Ok(None) };
        if ["ponte", "poco"].contains(&c.case) {
            // if you put it on, I will know even if your account takes a while to show it
            let mut s = lock(&self.state);
            let new = (c.slot.clone(), now(), o.clone());
            match s.worn.iter_mut().find(|w| w.0 == c.slot) {
                Some(w) => *w = new,
                None => s.worn.push(new),
            }
        }
        if !assumed.is_empty() {
            c.lines.push(line(T!("Cuento con que ya te pusiste {}", advice::join(&assumed)), None));
        }
        Ok(Some(c.kind(KIND)))
    }

    /// What I told you to wear after the last reading of your account counts as worn. -> its names
    fn assume(&self) -> Result<Vec<String>, String> {
        let (worn, key) = {
            let mut s = lock(&self.state);
            let (read, t) = (s.read, now());
            s.worn.retain(|w| w.1 > read && t - w.1 < 1800.0);
            let mut slots: Vec<(String, f64)> = s.worn.iter().map(|w| (w.0.clone(), w.1)).collect();
            slots.sort_by(|a, b| a.0.cmp(&b.0));
            let key = Some((read, slots));
            if s.worn.is_empty() || s.counted == key {
                return Ok(s.worn.iter().map(|w| names::item(&w.2)).collect());
            }
            (s.worn.clone(), key)
        };
        for (slot, _, o) in &worn {
            let r = self.engine.ask("equipar", json!({"crudo": o.raw, "hueco": slot}))?;
            if error_of(&r).is_none() {
                lock(&self.state).set(r);
            }
        }
        lock(&self.state).counted = key;
        Ok(worn.iter().map(|w| names::item(&w.2)).collect())
    }

    // ---------------------------------------------------------------- what the log tells

    fn level(self: &Arc<Self>, n: i64) -> Outcome {
        let step = |a: &App| a.character()["objetivoGemas"]["paso"].clone();
        let before = step(self);
        std::thread::sleep(Duration::from_secs(3));
        self.read_account(false)?;
        if self.never_read().is_some() {
            return Ok(None);
        }
        {
            let mut s = lock(&self.state);
            let e = Arc::make_mut(&mut s.e);
            e["nivel"] = e.int("nivel").max(n).into();
        }
        let (free, (e, nodes)) = (self.log.get().d().free.max(1), self.known());
        let p = advice::points(free);
        let mut c = advice::of_points(free, &e, &nodes, &T!("Nivel {}: tienes {}", n, p), &T!("Nivel {}. Tienes {}.", n, p));
        let d = self.engine.ask("gemas", json!({"nivel": n}))?;
        if d.yes("recien") {
            // this level opens a level of gem
            c.lines.push(line(T!("Ya puedes usar gemas nivel {}", show(&d["gema"])), Some(true)));
            c.voice += &format!(" {}", T!("Y ya puedes usar gemas nivel {}.", show(&d["gema"])));
        }
        self.notice(c.kind("nivel"));
        Ok(if step(self) != before { advice::of_gems(&d).map(|c| c.kind("gemas")) } else { None })
    }

    fn earned(&self, n: i64) -> Outcome {
        if self.never_read().is_some() {
            return Ok(None);
        }
        let (free, (e, nodes)) = (n.max(self.log.get().d().free), self.known());
        let t = if free > n { T!("Ganaste {}, tienes {}", advice::points(n), free) } else { T!("Ganaste {}", advice::points(n)) };
        Ok(Some(advice::of_points(free, &e, &nodes, &t, &format!("{t}.")).kind("puntos")))
    }

    pub fn remind(&self) -> Outcome {
        let (n, (e, nodes)) = (self.log.get().d().free, self.known());
        let t = T!("Tienes {} sin usar", advice::points(n));
        Ok((n != 0 && self.never_read().is_none()).then(|| advice::of_points(n, &e, &nodes, &t, &format!("{t}.")).kind("recordar")))
    }

    /// You entered another act: if you left permanent rewards behind, it is the best moment to go back.
    fn new_act(self: &Arc<Self>) -> Outcome {
        if matches!(self.read_account(true)?, Reading::Failed(_)) || self.never_read().is_some() {
            return Ok(None); // without fresh data nothing is claimed
        }
        let d = self.log.sheet();
        let l: Vec<_> = advice::missing_rewards(&d, &self.character()).into_iter().filter(|x| x.1).collect();
        Ok((!l.is_empty()).then(|| advice::of_rewards(&l, d.zone.as_deref().unwrap_or("")).kind("premios")))
    }

    /// You came back to a zone you had already left behind: if its reward is missing, it is shown once.
    fn back_to(self: &Arc<Self>, zone: &str) -> Outcome {
        let d = self.log.sheet();
        let key = (d.name.clone(), zone.to_string());
        let lacks = || advice::lacks_reward(zone, &d, &self.character()) == Some(true);
        if lock(&self.state).revisited.contains(&key) || self.never_read().is_some() || !advice::passed(zone, &d.visited) || !lacks() {
            return Ok(None);
        }
        if matches!(self.read_account(true)?, Reading::Failed(_)) || !lacks() {
            return Ok(None); // without fresh data nothing is claimed
        }
        lock(&self.state).revisited.insert(key);
        Ok(advice::of_zone(zone, &d.visited, Some(true), false).map(|c| c.kind("premios")))
    }

    /// It looks like you play with another character: if it is yours, now I follow that one, with its guide.
    fn other(self: &Arc<Self>, name: &str, tell: bool) -> Outcome {
        let (k, before) = (name.to_lowercase(), setting_text("personaje", ""));
        if k == before.to_lowercase() || lock(&self.state).strangers.contains(&k) {
            return Ok(None);
        }
        let act = self.log.get().sheet(&k).map(|s| s.act).unwrap_or(1);
        let r = self.engine.ask("importar", json!({"nombre": name, "acto": act}))?;
        let yours = characters(&r);
        if !yours.is_empty() && !yours.iter().any(|n| n.to_lowercase() == k) {
            // not from your account (somebody from your party)
            lock(&self.state).strangers.insert(k);
            let act = {
                let mut log = self.log.get();
                log.stranger(name);
                log.d().act
            };
            self.engine.ask("importar", json!({"nombre": before, "acto": act}))?;
            return Ok(None);
        }
        if yours.is_empty() && self.log.get().mine.as_ref().is_some_and(|m| !m.is_empty() && !m.contains(&k)) {
            return Ok(None); // without reading your account, it could be somebody from your party: it will be seen the next time it levels up
        }
        self.log.get().follow(name);
        save_setting("personaje", name.into());
        self.note_names(yours);
        let failed = error_of(&r).is_some();
        if !failed {
            let mut s = lock(&self.state);
            s.set(r);
            s.read = now();
        }
        self.read_names()?;
        let guide = self.its_guide(name)?;
        println!("  Personaje: {before} -> {name}");
        if !tell || before.is_empty() {
            return Ok(None); // the first one I see is not a change
        }
        let (e, d, g) = (self.character(), self.log.sheet(), guide::active());
        let level = d.level.filter(|n| *n != 0).or_else(|| e.opt("nivel").map(as_int));
        let first = match level {
            Some(n) if n != 0 => T!("Antes seguía a {}. Ahora sigo a {}, nivel {}", before, name, n),
            _ => T!("Antes seguía a {}. Ahora sigo a {}", before, name),
        };
        let mut lines = vec![line(first, Some(true))];
        let (of_guide, class) = (g.d.text("clase"), e.text("clase"));
        if let Some(n) = &guide {
            lines.push(line(T!("Con su guía: {}", n), Some(true)));
        } else if !of_guide.is_empty() && !class.is_empty() && of_guide != class {
            let of = names::class(if g.d.yes("ascendencia") { g.d.text("ascendencia") } else { of_guide });
            lines.push(line(T!("No tengo una guía guardada para {}, y la de ahora es de {}: ponle una en «Mi guía y filtro»", name, of), Some(false)));
        }
        if failed {
            lines.push(line(T!("No pude leerlo de tu cuenta todavía: lo intento en el pueblo"), Some(false)));
        } else {
            let l = advice::missing_rewards(&d, &e);
            lines.extend(l.iter().filter(|x| x.1).take(2).map(|(k, _)| line(T!("Te falta en {}", advice::reward(k, d.zone.as_deref().unwrap_or(""))), None)));
        }
        let voice = if guide.is_some() { T!("Cambiaste de personaje. Ahora sigo a {}, con su guía.", name) } else { T!("Cambiaste de personaje. Ahora sigo a {}.", name) };
        Ok(Some(Card::new(T!("Cambiaste de personaje"), INFO, lines).say(voice).kind("inicio")))
    }

    // ---------------------------------------------------------------- the guide

    /// You changed the guide in the application.
    pub fn guide_changed(&self) {
        self.hurry();
        self.task(|a| a.change_guide());
    }

    fn change_guide(&self) -> Outcome {
        guide::load();
        names::reload();
        let r = self.engine.ask("cambiar_guia", json!({}))?;
        if error_of(&r).is_none() {
            lock(&self.state).set(r);
        }
        self.read_tree()?;
        self.remember_guide();
        if std::mem::take(&mut lock(&self.state).quiet_change) {
            return Ok(None);
        }
        let (e, g, yours) = (self.character(), guide::active(), self.never_read().is_none());
        let mut c = Card::new(T!("Guía cambiada"), GOOD, vec![line(show(&g.d["nombre"]), None)]).say(T!("Guía cambiada. Ya sigo la nueva."));
        if yours {
            c.lines.push(line(T!("Llevas {} de {} puntos", show(&e["guia"]["hechos"]), show(&e["guia"]["total"])), None));
        }
        if yours && g.d.yes("ascendencia") && e.get("clase") != g.d.get("clase") {
            c.lines.push(line(T!("Ojo: es para {} y tu personaje es {}", names::class(g.d.text("clase")), names::class(e.text("clase"))), Some(false)));
            c.voice = T!("Guía cambiada. Ojo: es para otra clase de personaje.");
        }
        if g.d.yes("aviso") {
            c.lines.push(line(g.d.text("aviso").into(), Some(false)));
        }
        Ok(Some(c))
    }

    fn save_guide_of(name: &str, id: &Json) {
        let mut d = setting("guias").as_object().cloned().unwrap_or_default();
        d.insert(name.to_lowercase(), id.clone());
        save_setting("guias", d.into());
    }

    /// The active guide is the one of this character, if it is for its class (you may be looking at it for another one you have not made yet).
    fn remember_guide(&self) {
        let (g, name, e) = (guide::active(), setting_text("personaje", ""), self.character());
        if g.d.yes("id") && g.d.get("clase") == e.get("clase") && setting("guias").get(name.to_lowercase()) != g.d.get("id") {
            Self::save_guide_of(&name, &g.d["id"]);
        }
    }

    /// Puts the guide of that character: the one it used last time or, if there is none, a saved one for its class. -> its name
    fn its_guide(&self, name: &str) -> Result<Option<String>, String> {
        let (e, active, last) = (self.character(), guide::active(), setting("guias").get(name.to_lowercase()).cloned());
        let of_class: Vec<Json> = guides::saved().into_iter().filter(|g| g.get("clase") == e.get("clase")).collect();
        let find = |f: &dyn Fn(&&Json) -> bool| of_class.iter().find(f);
        let Some(g) = find(&|g| last.is_some() && g.get("id") == last.as_ref()).or_else(|| find(&|g| g.get("ascendencia") == e.get("ascendencia"))).or(of_class.first()) else { return Ok(None) };
        if g.get("id") != active.d.get("id") {
            lock(&self.state).quiet_change = true; // when the file changes it is loaded by itself; it is already told in the notice of the character
            guides::activate(g.text("id"))?;
        }
        Self::save_guide_of(name, &g["id"]);
        Ok(Some(show(&g["nombre"])))
    }

    /// Your guide only has the final build: looks (once) for another one that tells how to level up to it.
    fn complete_guide(&self) -> Outcome {
        let card = |t: String, color: u32, lines: Vec<Line>, voice: String| Ok(Some(Card::new(t, color, lines).say(voice).kind("inicio")));
        let r = guides::complement(None);
        if let Ok(Some(_)) = r {
            lock(&self.state).quiet_change = true; // the guide is loaded by itself: its notice is not needed, this one is enough
        }
        match r {
            Err(e) => {
                println!("  Completar guia: {e}"); // without internet, or the page changed: it goes on with what there is
                Ok(None)
            }
            Ok(None) => Ok(None),
            Ok(Some(None)) => card(
                T!("Tu guía no trae la campaña"),
                DOUBT,
                vec![line(T!("No encontré otra guía que sirva para completarla"), None), line(T!("Te ayudo igual: gemas con tu arma y el árbol en orden"), None)],
                T!("Tu guía no trae la campaña. Te ayudo igual con gemas y el árbol."),
            ),
            Ok(Some(Some(guides::Complement { name, until, same: false, weapon }))) => {
                let weapon = advice::with_weapon(&weapon);
                let mut lines = vec![line(T!("Hasta nivel {}: gemas para subir, de «{}» (Maxroll)", until, name), Some(true))];
                if !weapon.is_empty() {
                    lines.push(line(T!("Para usarlas, lleva {}", weapon), None));
                }
                lines.push(line(T!("Desde nivel {}: tu guía, tal cual", until), Some(true)));
                lines.push(line(T!("El árbol es siempre el de tu build: no tendrás que reasignar puntos"), Some(true)));
                let voice = T!("Tu guía no decía cómo subir de nivel, así que la completé con gemas de otra de tu misma clase. Desde el nivel {} sigue la tuya.", until);
                card(T!("Completé tu guía"), GOOD, lines, voice)
            }
            Ok(Some(Some(guides::Complement { name, until, .. }))) => {
                let lines = vec![
                    line(T!("Hasta nivel {}: la campaña de «{}» (Maxroll), misma build", until, name), Some(true)),
                    line(T!("Desde nivel {}: tu guía, tal cual", until), Some(true)),
                    line(T!("Al pasar a tu guía, quizá tengas que reasignar algunos puntos"), None),
                ];
                card(T!("Completé tu guía"), GOOD, lines, T!("Completé tu guía con la campaña de otra de tu misma build. Desde el nivel {} sigue la tuya.", until))
            }
        }
    }

    // ---------------------------------------------------------------- beginning and watching

    fn read_saved(self: &Arc<Self>) -> Result<(), String> {
        for _ in 0..200 {
            // let it finish reading the log: it tells who you play with
            if self.log.get().live {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let d = self.log.sheet();
        let e = self.engine.ask("restaurar", json!({"acto": d.act, "nivel": d.level.filter(|n| *n != 0).unwrap_or(1)}))?;
        lock(&self.state).set(e);
        if let Some(n) = d.name.filter(|n| !n.is_empty() && n.to_lowercase() != setting_text("personaje", "").to_lowercase()) {
            self.other(&n, false)?;
        }
        self.read_names()
    }

    pub fn start(self: &Arc<Self>) -> Outcome {
        let saved = self.read_saved();
        self.loaded.store(true, Ordering::Release);
        saved?;
        let reading = self.read_account(false)?;
        self.read_names()?;
        self.remember_guide();
        let mut c = advice::of_start(&self.character());
        // a guide for high levels, without a stage to level up: says that I complete it
        match self.first_skill() {
            Ok(Some(g)) => c.lines.push(line(T!("Tu guía no trae cómo empezar: te sugiero habilidades con tu arma, como {}", names::gem(&g)), None)),
            Ok(None) => {}
            Err(e) => println!("  Guia incompleta: {e}"),
        }
        self.task(|a| a.sight().map(|_| None)); // so that the first shortcut already answers fast
        self.task(|a| a.complete_guide());
        if matches!(&reading, Reading::Failed(e) if e == NO_SESSION) {
            return Ok(None); // its own notice already says it
        }
        if let Some(c) = self.never_read() {
            return Ok(Some(c.kind("inicio")));
        }
        if let Reading::Failed(_) = reading {
            // if it was only held back, it was read a moment ago: the saved data is up to date
            c.lines.push(line(T!("No pude leer tu personaje ahora: uso los últimos datos guardados."), Some(false)));
        }
        Ok(Some(c.kind("inicio")))
    }

    fn first_skill(&self) -> Result<Option<String>, String> {
        let cat = cutting::catalog(&self.engine.ask("catalogo", json!({}))?).into_iter().collect();
        let level = self.log.get().d().level.filter(|n| *n != 0).unwrap_or(1);
        let d = self.engine.ask("gemas", json!({"nivel": level}))?;
        Ok(advice::to_begin(&d, &cat, |_| true).into_iter().next().map(|x| x.0))
    }

    /// Something new in the log.
    pub fn happened(&self, e: Event) {
        self.task(move |a| match e {
            Event::Level(n) => a.level(n),
            Event::Points(n) => a.earned(n),
            Event::Passive(which, put) => a.passive(&which, put),
            Event::Other(name) => a.other(&name, true),
            Event::Act(_) => a.new_act(),
        });
    }

    /// Level and zone, read from the log of the game.
    pub fn watch(&self) {
        while self.log.get().d().level.is_none() && lock(&self.state).version == 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        let Sheet { mut zone, mut free, .. } = self.log.sheet();
        let mut reminded = 0.0f64; // 0 = when opening, it reminds what is pending
        loop {
            std::thread::sleep(Duration::from_millis(250));
            loop {
                let Some(e) = self.log.get().events.pop_front() else { break };
                if matches!(e, Event::Level(_) | Event::Points(_)) {
                    reminded = now(); // that notice already says where to put them
                }
                self.happened(e);
            }
            if lock(&self.used).take_if(|t| t.elapsed() > win::REST).is_some() {
                self.engine.rest();
                win::rest(None);
            }
            let (t, loaded, read) = {
                let mut s = lock(&self.state);
                let t = now();
                // the wait is over: now it can be read. And while you cut gems, often: what you change in that window is only known by your account
                let cutting = t - s.cutting < 120.0 && s.unlinked == 0;
                if (s.pending || cutting) && t > s.held.max(s.tried + if cutting { 20.0 } else { 60.0 }) {
                    s.pending = false;
                    self.task(|a| a.read_again());
                }
                if s.unlinked != 0 && s.unlinked != session_date() {
                    s.unlinked = session_date();
                    self.read_later(); // you connected your account in Path of Building
                }
                (t, s.version > 0, s.read)
            };
            let (now_free, now_zone, new) = {
                let log = self.log.get();
                let d = log.d();
                (d.free, if d.zone != zone { Some((d.zone.clone(), d.visited.clone())) } else { None }, d.new)
            };
            // unused points: every 5 minutes. If they just changed, there is already a notice of level or of a book on its way
            if now_free != free {
                (free, reminded) = (now_free, t);
            } else if free != 0 && loaded && t - reminded > 300.0 {
                reminded = t;
                self.task(|a| a.remind());
            }
            let Some((z, visited)) = now_zone else { continue };
            zone = z.clone();
            let z = z.unwrap_or_default();
            let town = z.ends_with("_town");
            if new {
                self.task(move |_| Ok(advice::of_zone(&z, &visited, None, false).map(|c| c.kind("zonas")))); // only the first time this character steps on it
            } else {
                self.task(move |a| a.back_to(&z));
            }
            if reminded != 0.0 && t - reminded > 60.0 {
                reminded = reminded.min(t - 301.0); // changing zones brings the reminder forward
            }
            if town && t - read > 300.0 {
                self.read_later(); // back in town, refreshes your gear
            }
        }
    }

    /// You copied something in the game.
    pub fn copied(&self, text: String) {
        if items::is_item(&text) {
            self.hurry(); // what you ask for goes first
            self.ask(Ask::Item(text));
        }
    }

    /// One order of the application (the menu next to the clock and the shortcuts). -> false to finish
    pub fn order(self: &Arc<Self>, text: &str) -> bool {
        let p: Vec<&str> = text.split_whitespace().collect();
        // one picture for each key, at the moment you press it; and no more
        let shot = |what: &str| if marks_on(what) { picture::take() } else { None };
        let ready = |a: Card| {
            self.hurry();
            self.notice(a);
        };
        match p[..] {
            ["salir"] => return false,
            ["prueba"] => {
                let lines = vec![
                    line(format!("+25% {}", T!("aguante")), Some(true)),
                    line(T!("+45% resistencia a {}", T!("fuego")), Some(true)),
                    line(format!("−5% {}", T!("daño")), Some(false)),
                ];
                self.notice(Card::new(T!("Póntelo"), GOOD, lines).say(T!("Así se ven y se oyen los avisos.")).foot(T!("Aviso de prueba")));
            }
            [k @ ("puntos" | "gemas" | "resumen" | "ahora" | "ayuda")] => {
                self.hurry();
                self.ask(match k {
                    "puntos" => Ask::Points(shot("arbol")),
                    "gemas" => Ask::Skills(shot("gemas")),
                    "resumen" => Ask::Summary,
                    "ahora" => Ask::Now,
                    _ => Ask::Help,
                });
            }
            ["toque", what] => {
                let mut p = POINT::default();
                let _ = unsafe { GetCursorPos(&mut p) };
                self.touched(if what == "clic" { Touch::Click } else { Touch::Other }, p.x, p.y);
            }
            ["repetir"] => {
                self.hurry();
                let last = lock(&self.out).last.clone();
                if let Some(c) = last {
                    self.notice(c);
                }
            }
            ["silencio"] if volume() > 0.0 => {
                save_setting("volumen_antes", volume().into());
                let foot = T!("{} para volver a oírme.", advice::shortcut("silencio").unwrap_or_else(|| T!("El menú")));
                ready(Card::new(T!("Voz apagada"), DOUBT, vec![line(foot, None)]).say(T!("Me callo.")));
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(1500));
                    save_setting("volumen", 0.0.into());
                });
            }
            ["silencio"] => {
                save_setting("volumen", Some(setting_num("volumen_antes", 0.0)).filter(|v| *v != 0.0).unwrap_or(0.4).into());
                ready(Card::new(T!("Voz activada"), GOOD, vec![]).say(T!("Ya me oyes de nuevo.")));
            }
            ["aviso", kind, how @ ("todo" | "tarjeta" | "nada")] if NOTICES.contains(&kind) => save_setting(&format!("aviso_{kind}"), how.into()),
            ["marca", what @ ("gemas" | "arbol"), on @ ("0" | "1")] => save_setting(&format!("marca_{what}"), (on == "1").into()),
            [k @ ("posicion" | "opacidad" | "voz" | "volumen" | "idioma"), v] => {
                match (k, v.parse::<f64>()) {
                    ("voz", _) => {
                        // each language remembers its own
                        let mut d = setting("voces").as_object().cloned().unwrap_or_default();
                        d.insert(lang::lang(), v.into());
                        save_setting("voces", d.into());
                    }
                    ("opacidad" | "volumen", Ok(n)) => save_setting(k, n.into()),
                    ("opacidad" | "volumen", _) => return true,
                    _ => save_setting(k, v.into()),
                }
                if k == "idioma" {
                    lang::start();
                    lock(&self.out).last = None; // it was in the other language
                }
                if k == "voz" || k == "idioma" {
                    self.voice.renew();
                }
                let t = if k == "volumen" { T!("Volumen al {}%", format!("{:.0}", volume() * 100.0)) } else { T!("Así se ven los avisos ahora.") };
                self.notice(Card::new(T!("Listo, cambiado"), INFO, vec![line(t, None)]).say(T!("Listo. Así me escucho ahora.")));
            }
            _ => {}
        }
        true
    }
}

/// Runs the assistant until the application closes it. `listen`: whether it takes orders; `tells`: whether it is told when you touch something.
pub fn run(listen: bool, tells: bool) -> i32 {
    unsafe {
        let _ = SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE);
        let _one = CreateMutexW(None, false, w!("AsistentePoE2"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            println!("  El asistente ya está abierto.");
            return 1;
        }
    }
    println!("\n  ASISTENTE POE2 (I'mFast)\n");
    lang::start();
    guide::load();
    prices::load();
    let (app, tasks) = App::new(tells, Engine::default());
    let app = Arc::new(app);
    prices::watch();
    app.task(|a| a.start());
    let a = app.clone();
    std::thread::spawn(move || a.log.read());
    let a = app.clone();
    std::thread::spawn(move || a.work(tasks));
    let a = app.clone();
    std::thread::spawn(move || a.attend());
    let a = app.clone();
    std::thread::spawn(move || a.watch());
    if listen {
        let a = app.clone();
        std::thread::spawn(move || {
            for l in std::io::stdin().lock().lines() {
                if !l.is_ok_and(|l| a.order(&l)) {
                    break;
                }
            }
            a.post(ui::QUIT);
        });
    }
    ui::run(app.clone());
    app.engine.stop();
    app.voice.quit();
    0
}
