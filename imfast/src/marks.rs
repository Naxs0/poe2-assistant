//! The marks drawn over the game, and how long they stay there.
use crate::advice::{self, Done};
use crate::data::{Get, Json, upper_first};
use crate::names::{self, Nodes};
use crate::ocr::Reader;
use crate::picture::{Area, Gray, Picture, lanczos};
use crate::tree::{Open, ROW, Tree, Where, visible};
use crate::{T, cutting::plain};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Frame,
    Circle,
    /// Points to something out of sight.
    Arrow(f64, f64),
}

/// In pixels of the game window.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub shape: Shape,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub strong: bool,
    pub text: String,
    /// Passive of the tree it points to.
    pub node: Option<i64>,
    pub name: String,
    /// What you get by clicking on it.
    pub done: Option<Done>,
}

impl Mark {
    pub fn frame(x: f64, y: f64, w: f64, h: f64, strong: bool) -> Self {
        Mark { shape: Shape::Frame, x: x as i32, y: y as i32, w: w as i32, h: h as i32, strong, text: String::new(), node: None, name: String::new(), done: None }
    }

    pub fn arrow(x: f64, y: f64, dx: f64, dy: f64, text: String) -> Self {
        Mark { shape: Shape::Arrow(dx, dy), text, ..Self::frame(x, y, 0.0, 0.0, true) }
    }
}

/// The counters of the tree, at the top right: (skill points, ascendancy points), or None if they cannot be read.
/// How many there are depends on the character (without ascendancy, only the first one): they are all read and told apart by their text.
pub fn count(p: &Picture, reader: &Reader, rows: Option<usize>) -> Option<(i64, i64)> {
    let (k, w) = (p.h as f64 / 1080.0, p.w as i64);
    let at = |v: f64| (v * k) as i64;
    let strips: Vec<Gray> = (0..rows.unwrap_or(2))
        .map(|i| {
            let y = 31.0 + i as f64 * ROW;
            let (x0, y0, x1, y1) = (w - at(220.0), at(y - 12.0), w - at(20.0), at(y + 12.0));
            let g = Gray { w: (x1 - x0) as usize, h: (y1 - y0) as usize, px: Picture { w: (x1 - x0) as usize, h: (y1 - y0) as usize, px: p.crop(x0, y0, x1, y1).flatten().collect() }.gray().px }.stretch();
            let (w, h) = ((g.w as f64 * 3.0 / k) as usize, (g.h as f64 * 3.0 / k) as usize);
            g.resize(w, h, lanczos, 3.0)
        })
        .collect();
    let high = strips[0].h + 60;
    let mut sheet = Gray::new(strips[0].w + 80, high * strips.len() + 60);
    for (i, s) in strips.iter().enumerate() {
        sheet.paste(s, 40, 30 + i * high);
    }
    let (mut skill, mut ascendancy) = (None, None);
    for l in reader.read(&sheet) {
        let text = plain(&l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
        // a zero can be read as the letter
        let fixed: Vec<&str> = text.split(' ').enumerate().map(|(i, w)| if i > 0 && w == "O" { "0" } else { w }).collect();
        let Some(n) = numbers(&fixed.join(" ")).last().copied() else { continue };
        if text.contains("ASCEND") {
            ascendancy = Some(n);
        } else if ["HABIL", "SKILL", "PASSIVE"].iter().any(|x| text.contains(x)) {
            skill = Some(n);
        }
    }
    skill.map(|s| (s, ascendancy.unwrap_or(0)))
}

pub fn numbers(t: &str) -> Vec<i64> {
    t.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// [(passive, what to put)] for the tree: with normal points, the way of the guide; if there are only ascendancy ones, those.
pub fn targets(e: &Json, nodes: &Nodes, skill: i64, ascendancy: i64) -> Vec<(i64, String)> {
    if skill != 0 {
        advice::next_nodes(e, skill.min(3) as usize).into_iter().map(|(i, _)| (i, advice::what_to_put(i, e, nodes))).collect()
    } else if ascendancy != 0 {
        let l = e["guia"].list("ascendencia");
        l.iter().take(ascendancy.min(2) as usize).map(|x| (x.int("id"), names::node(x.text("nombre"), Some(x.int("id"))))).collect()
    } else {
        vec![]
    }
}

/// Marks of the next points. If the first one is out of sight, an arrow towards it.
/// `covered`: what covers the screen (the card of the assistant): the arrow does not go under it.
pub fn on_tree(at: Where, tree: &Tree, targets: &[(i64, String)], w: usize, h: usize, covered: &[Area]) -> Vec<Mark> {
    let (k, wide, mut marks) = (h as f64 / 1080.0, w as f64, vec![]);
    for (n, (i, name)) in targets.iter().enumerate() {
        let Some(p) = tree.place.get(i) else { continue };
        let (x, y) = (p.0 * at.scale + at.dx, p.1 * at.scale + at.dy);
        let name = upper_first(name);
        if x >= 0.0 && y >= 0.0 && visible(x as i64, y as i64, w as i64, h as i64) {
            let r = (17.0 * k).max(85.0 * at.scale).trunc();
            let text = if n > 0 { (n + 1).to_string() } else if targets.len() > 1 { format!("1. {name}") } else { name.clone() };
            marks.push(Mark { shape: Shape::Circle, text, node: Some(*i), name, ..Mark::frame(x - r, y - r, 2.0 * r, 2.0 * r, n == 0) });
        } else if n == 0 {
            let (cx, cy) = (wide / 2.0, 520.0 * k);
            let d = (x - cx, y - cy);
            let f = ((wide / 2.0 - 130.0 * k) / d.0.abs().max(1.0)).min(250.0 * k / d.1.abs().max(1.0));
            let long = d.0.hypot(d.1).max(1.0);
            let (mut fx, fy) = (cx + d.0 * f, cy + d.1 * f);
            for c in covered {
                let (x0, y0, w0, h0, gap) = (c.x as f64, c.y as f64, c.w as f64, c.h as f64, 40.0 * k);
                if x0 - gap <= fx && fx <= x0 + w0 + gap && y0 - gap <= fy && fy <= y0 + h0 + gap {
                    fx = if x0 + w0 / 2.0 < wide / 2.0 { x0 + w0 + 50.0 * k } else { x0 - 50.0 * k };
                }
            }
            return vec![Mark::arrow(fx, fy, d.0 / long, d.1 / long, T!("{}: por aquí", name))];
        }
    }
    marks
}

/// What the player did while there was a mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Click,
    /// Dragged, turned the wheel, pressed a key...: the view can have changed.
    Other,
}

/// The marks that are on the screen now.
pub struct Marks {
    pub list: Vec<Mark>,
    pub area: Area,
    window: Option<Open>,
    until: Instant,
    /// Changes every time the marks are put or taken away.
    pub turn: u64,
    /// Whether the application tells when you touch something (only while there is a mark).
    pub tells: bool,
    asked: bool,
}

impl Marks {
    pub fn new(tells: bool) -> Self {
        Marks { list: vec![], area: Area::default(), window: None, until: Instant::now(), turn: 0, tells, asked: false }
    }

    pub fn put(&mut self, list: Vec<Mark>, area: Area, window: Open) {
        let stay = if self.tells { 45 } else { 10 };
        (self.list, self.area, self.window, self.until) = (list, area, Some(window), Instant::now() + Duration::from_secs(stay));
        self.turn += 1;
        self.ask();
    }

    /// Asks the application to tell if you touch something, or to stop doing it.
    fn ask(&mut self) {
        if self.tells && self.asked == self.list.is_empty() {
            self.asked = !self.list.is_empty();
            println!("@@toques {}", self.asked as u8);
        }
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.turn += 1;
        self.ask();
    }

    /// What there is to draw now. `in_front`: whether the game is.
    pub fn current(&mut self, in_front: bool) -> &[Mark] {
        if !self.list.is_empty() && (Instant::now() > self.until || !in_front) {
            self.clear();
        }
        &self.list
    }

    /// You touched something at that place of the screen. A click on a passive of the tree does not move anything: the others stay.
    /// -> what you got with it, if it was a marked gem
    pub fn touched(&mut self, what: Touch, x: i32, y: i32) -> Option<Done> {
        let (x, y) = (x - self.area.x, y - self.area.y);
        let inside = |m: &Mark| !matches!(m.shape, Shape::Arrow(..)) && (m.x..=m.x + m.w).contains(&x) && (m.y..=m.y + m.h).contains(&y);
        let hit = if what == Touch::Click { self.list.iter().position(inside) } else { None };
        let done = hit.and_then(|i| self.list[i].done.clone());
        match hit {
            Some(i) if self.window == Some(Open::Tree) => self.without(i),
            _ => self.clear(),
        }
        done
    }

    /// A point already put: its mark goes away and the next one stands out.
    fn without(&mut self, i: usize) {
        let gone = self.list.remove(i);
        if let Some(next) = self.list.first_mut().filter(|_| gone.strong) {
            (next.strong, next.text) = (true, next.name.clone());
        }
        self.ask();
    }

    /// The log of the game says that you put that point.
    pub fn allocated(&mut self, node: i64) {
        if let Some(i) = self.list.iter().position(|m| m.node == Some(node)) {
            self.without(i);
        }
    }
}
