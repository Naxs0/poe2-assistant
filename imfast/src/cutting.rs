//! The window where gems are cut: reading what it shows and saying which one to choose.
use crate::T;
use crate::advice::{self, Card, Catalog, DOUBT, Done, GOOD, INFO, join, join_with};
use crate::data::{self, Get, Json, show};
use crate::lang::GAME;
use crate::marks::{Mark, numbers};
use crate::names::{gem, spanish_gem};
use crate::ocr::Reader;
use crate::picture::{Area, Picture, bicubic, percentile};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Without accents nor signs, and with even Roman numerals: that is how two texts that were read are compared.
pub fn plain(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for c in t.to_uppercase().chars() {
        let c = match c {
            'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'A',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'Í' | 'Ì' | 'Î' | 'Ï' | 'İ' => 'I',
            'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'O',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'Ñ' => 'N',
            'Ç' => 'C',
            'Ý' | 'Ÿ' => 'Y',
            c => c,
        };
        if c.is_ascii_uppercase() || c.is_ascii_digit() || c == '|' || c == ' ' {
            s.push(c);
        }
    }
    let mut words: Vec<String> = s.split_whitespace().map(String::from).collect();
    if words.len() > 1 {
        let last = words.last_mut().unwrap();
        if last.len() <= 3 && last.chars().all(|c| "IL1|".contains(c)) {
            *last = "I".repeat(last.len());
        }
    }
    words.join(" ").replace('|', "I")
}

/// The Roman numeral at the end: I and II are not the same gem.
fn tier(t: &str) -> &str {
    t.rsplit_once(' ').map(|x| x.1).filter(|r| r.bytes().all(|b| b == b'I')).unwrap_or("")
}

/// How alike two texts are, from 0 to 1: twice what they share over what they have.
fn alike(a: &[u8], b: &[u8]) -> f64 {
    fn shared(a: &[u8], b: &[u8]) -> usize {
        // the longest piece in common, and then what there is on each side of it
        let (mut best, mut row) = ((0, 0, 0), vec![0usize; b.len() + 1]);
        for (i, x) in a.iter().enumerate() {
            for j in (0..b.len()).rev() {
                row[j + 1] = if *x == b[j] { row[j] + 1 } else { 0 };
            }
            for (j, n) in row.iter().enumerate().skip(1) {
                if *n > best.2 {
                    best = (i + 1 - n, j - n, *n);
                }
            }
        }
        let (i, j, n) = best;
        if n == 0 { 0 } else { n + shared(&a[..i], &b[..j]) + shared(&a[i + n..], &b[j + n..]) }
    }
    2.0 * shared(a, b) as f64 / (a.len() + b.len()).max(1) as f64
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Socket {
    Full,
    Free,
    Closed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeenGem {
    pub x: i64,
    pub y: i64,
    pub h: i64,
    /// Its name is lit: you can choose it.
    pub active: bool,
    /// The level it would have.
    pub level: Option<i64>,
    /// The level of the one you already have.
    pub have: Option<i64>,
    /// The chosen skill already carries it.
    pub placed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub name: Option<String>,
    pub x: f64,
    pub y: f64,
}

/// What the cutting window shows, in pixels of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub gems: Vec<(String, SeenGem)>,
    pub list: Vec<Listed>,
    pub chosen: Option<usize>,
    pub last: Option<usize>,
    pub k: f64,
    pub w: f64,
    pub recommended: bool,
    /// The description of a gem is open and covers part of the list.
    pub covered: bool,
    pub sockets: Vec<Socket>,
}

impl Seen {
    pub fn gem(&self, n: &str) -> Option<&SeenGem> {
        self.gems.iter().find(|g| g.0 == n).map(|g| &g.1)
    }
    fn skill(&self) -> Option<&str> {
        self.list.get(self.chosen?)?.name.as_deref()
    }
    pub fn of_supports(&self, cat: &Catalog) -> bool {
        self.gems.iter().filter(|g| cat[&g.0].1).count() * 2 > self.gems.len()
    }
}

#[derive(Clone)]
struct Line {
    text: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

pub struct Gems {
    pub cat: Catalog,
    names: HashMap<String, String>,
}

pub fn catalog(d: &Json) -> Vec<(String, (i64, bool, bool))> {
    d.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), (data::as_int(&v[0]), data::truthy(&v[1]), data::truthy(&v[2])))).collect()
}

impl Gems {
    pub fn new(cat: Vec<(String, (i64, bool, bool))>) -> Self {
        let mut names = HashMap::new();
        for (n, _) in &cat {
            for t in [n.clone(), spanish_gem(n)] {
                names.entry(plain(&t)).or_insert_with(|| n.clone());
            }
        }
        Gems { cat: cat.into_iter().collect(), names }
    }

    /// Which gem that text is, even if a letter was misread.
    pub fn which(&self, text: &str) -> Option<&str> {
        let t = plain(text);
        if let Some(n) = self.names.get(&t) {
            return Some(n);
        }
        if t.len() < 4 {
            return None;
        }
        let mut near: Vec<(f64, &String)> = self
            .names
            .keys()
            .filter(|k| 2.0 * k.len().min(t.len()) as f64 / (k.len() + t.len()) as f64 >= 0.86)
            .map(|k| (alike(k.as_bytes(), t.as_bytes()), k))
            .filter(|x| x.0 >= 0.86)
            .collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(a.1)));
        near.iter().take(3).find(|x| tier(x.1) == tier(&t)).map(|x| self.names[x.1].as_str())
    }

    /// `covered`: what is not part of the game (the card of the assistant).
    pub fn read(&self, p: &Picture, covered: &[Area], reader: &Reader) -> Seen {
        let (k, w) = (p.h as f64 / 1080.0, p.w as f64);
        let at = |v: f64| (v * k) as i64;
        let (x0, y0, x1, y1) = ((w / 2.0 - 600.0 * k) as i64, at(44.0), (w / 2.0 + 352.0 * k) as i64, at(925.0));
        let mut g = p.gray();
        for c in covered {
            for y in c.y.clamp(0, g.h as i32)..(c.y + c.h).clamp(0, g.h as i32) {
                let (a, b) = (c.x.clamp(0, g.w as i32) as usize, (c.x + c.w).clamp(0, g.w as i32) as usize);
                let row = y as usize * g.w;
                g.px[row + a..row + b.max(a)].fill(0);
            }
        }
        let f = (1.6 / k).clamp(1.0, 2.0); // letters of a size that suits the reader
        let g = g.crop(x0, y0, x1, y1);
        let g = g.resize((g.w as f64 * f) as usize, (g.h as f64 * f) as usize, bicubic, 2.0);
        let lines: Vec<Line> = reader
            .read(&g)
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let least = |v: fn(&crate::ocr::Word) -> f64| l.iter().map(v).fold(f64::MAX, f64::min);
                let most = |v: fn(&crate::ocr::Word) -> f64| l.iter().map(v).fold(f64::MIN, f64::max);
                let (a, b) = (least(|w| w.x) / f + x0 as f64, least(|w| w.y) / f + y0 as f64);
                let text = l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                Line { text, x: a, y: b, w: most(|w| w.x + w.w) / f + x0 as f64 - a, h: most(|w| w.y + w.h) / f + y0 as f64 - b }
            })
            .collect();
        let edge = w / 2.0 - 365.0 * k;
        let mut left: Vec<Line> = lines.iter().filter(|l| l.x < edge && l.y > 130.0 * k).cloned().collect();
        left.sort_by(|a, b| a.y.total_cmp(&b.y));
        let right: Vec<Line> = lines.iter().filter(|l| l.x >= edge && l.y > 125.0 * k).cloned().collect();
        // a name can take two lines
        let joined = |l: &Line, others: &[Line], centered: bool| {
            let next = |o: &&Line| {
                let d = o.y - l.y;
                let lined = if centered { ((o.x + o.w / 2.0) - (l.x + l.w / 2.0)).abs() < 12.0 * k } else { (o.x - l.x).abs() < 8.0 * k };
                0.0 < d && d < 27.0 * k && lined
            };
            others.iter().find(next).map(|o| {
                let a = l.x.min(o.x);
                Line { text: format!("{} {}", l.text, o.text), x: a, y: l.y, w: (l.x + l.w).max(o.x + o.w) - a, h: o.y + o.h - l.y }
            })
        };
        let brightest = |c: [u8; 3]| c[0].max(c[1]).max(c[2]) as f32;
        let darkest = |c: [u8; 3]| c[0].min(c[1]).min(c[2]) as f32;
        let mean = |v: &[f32]| v.iter().map(|v| *v as f64).sum::<f64>() / v.len().max(1) as f64;
        let mut r = Seen { k, w, ..Default::default() };
        for l in &right {
            for c in joined(l, &right, true).into_iter().chain([l.clone()]) {
                let Some(n) = self.which(&c.text).map(String::from) else { continue };
                let (x, y) = ((c.x + c.w / 2.0) as i64, (c.y - 38.0 * k) as i64);
                let icon: Vec<[u8; 3]> = p.crop(x - at(16.0), y - at(16.0), x + at(16.0), y + at(16.0)).collect();
                let light: Vec<f32> = icon.iter().map(|c| brightest(*c)).collect();
                if icon.is_empty() || mean(&light) < 38.0 {
                    break; // no drawing above: it is the text of a description
                }
                let mut letter: Vec<f32> = p.crop(c.x as i64, c.y as i64, (c.x + c.w) as i64 + 1, (c.y + c.h) as i64 + 1).map(brightest).collect();
                let mut s = SeenGem { x, y: (c.y - 70.0 * k) as i64, h: (c.h + 76.0 * k) as i64, active: percentile(&mut letter, 0.96) > 150.0, ..Default::default() };
                // its drawing in gray and a "!" in the corner, with the name lit: the chosen skill already has it
                let mut tint: Vec<f32> = icon.iter().filter(|c| brightest(**c) > 40.0).map(|c| brightest(*c) - darkest(*c)).collect();
                let mut sign: Vec<f32> = p.crop(x + at(58.0), (y - at(26.0)).max(0), x + at(76.0), y - at(8.0)).map(darkest).collect();
                s.placed = s.active && percentile(&mut tint, 0.5) < 12.0 && !sign.is_empty() && percentile(&mut sign, 0.98) > 110.0;
                for o in &right {
                    // below: "Level 10", or "Level 6 > level 10" if you already have it: the last number is the one it would have
                    let d = o.y - (c.y + c.h);
                    if 0.0 < d && d < 14.0 * k && ((o.x + o.w / 2.0) - x as f64).abs() < 30.0 * k {
                        let n = numbers(&o.text);
                        if let Some(last) = n.last() {
                            (s.level, s.have) = (Some(*last), if n.len() > 1 { Some(n[0]) } else { None });
                        }
                    }
                }
                match r.gems.iter_mut().find(|g| g.0 == n) {
                    Some(g) => g.1 = s,
                    None => r.gems.push((n, s)),
                }
                break;
            }
        }
        // the level the gem would give is the same for all: a lower number is the one you already have (something covers the rest)
        let top = r.gems.iter().filter_map(|g| g.1.level).max().unwrap_or(0);
        for (_, g) in &mut r.gems {
            if let Some(n) = g.level.filter(|n| *n != 0 && *n < top) {
                (g.have, g.level) = (g.have.filter(|h| *h != 0).or(Some(n)), Some(top));
            }
        }
        // golden labels of tier, on the left: "Recommended" shows almost all of them; "All", one or two on the screen
        let (gx0, gx1) = ((w / 2.0 - 334.0 * k) as i64, (w / 2.0 - 304.0 * k) as i64);
        let golden = |c: &[u8; 3]| c[0] > 90 && c[0] as f64 > 1.35 * c[2] as f64 && c[1] > 60;
        let (mut run, mut labels) = (0, 0);
        for y in at(125.0)..=at(925.0) {
            if y < at(925.0) && p.crop(gx0, y, gx1, y + 1).filter(golden).count() as f64 / (gx1 - gx0) as f64 > 0.55 {
                run += 1;
            } else {
                labels += (run > 0 && run as f64 >= 12.0 * k) as i32;
                run = 0;
            }
        }
        r.recommended = labels >= 3 && r.gems.len() <= 14;
        // words that only appear in the description of a gem (in Spanish or English)
        static DESCRIPTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"REQUI(ERE|SITO|RES)|CATEGOR|MULTIPLI|\bRESERVA").unwrap());
        r.covered = right.iter().any(|l| DESCRIPTION.is_match(&plain(&l.text)));
        let mut skip = 0.0;
        for l in &left {
            if l.y < skip || plain(&l.text).len() < 4 {
                continue;
            }
            let c = joined(l, &left, false).unwrap_or_else(|| l.clone());
            skip = c.y + c.h - 2.0;
            r.list.push(Listed { name: self.which(&c.text).map(String::from), x: c.x, y: c.y + c.h / 2.0 });
        }
        if r.list.len() > 2 {
            let mut xs: Vec<f64> = r.list.iter().map(|i| i.x).collect();
            xs.sort_by(f64::total_cmp);
            let mid = xs[xs.len() / 2];
            r.chosen = r.list.iter().position(|i| 4.0 * k < mid - i.x && mid - i.x < 12.0 * k); // the chosen one sticks out
            r.last = Some(r.list.len() - 1); // "All gems"
        }
        if let Some(i) = r.chosen {
            for n in 0..5 {
                let (x, y, b) = ((r.list[i].x + (-20.0 + 36.4 * n as f64) * k) as i64, (r.list[i].y + 40.0 * k) as i64, at(6.0));
                let center: Vec<f32> = p.crop(x - b, y - b, x + b, y + b).map(brightest).collect();
                let rim = 16 * b / 6;
                let mut ring: Vec<f32> = p.crop(x - rim, y - rim, x + rim, y + rim).map(brightest).collect();
                r.sockets.push(if mean(&center) > 75.0 { Socket::Full } else if percentile(&mut ring, 0.95) > 120.0 { Socket::Free } else { Socket::Closed });
            }
        }
        r
    }
}

// ---------------------------------------------------------------- advice

/// The name as it appears in the cutting window, which follows the language of the game.
fn shown(n: &str) -> String {
    if GAME.english("language") { n.to_string() } else { spanish_gem(n) }
}

/// Name in the window and, if the player sees gems in English, that one too.
fn both(n: &str) -> String {
    let (a, b) = (shown(n), gem(n));
    if a == b { a } else { format!("{a} ({b})") }
}

fn all<'a>(l: impl IntoIterator<Item = &'a String>, name: fn(&str) -> String) -> Vec<String> {
    l.into_iter().map(|n| name(n)).collect()
}

/// For the voice, all the missing ones (up to 3), not only the first one. `whose`: who lacks them.
fn missing_voice(gems: &[String], whose: Option<&str>) -> String {
    let l = all(gems.iter().take(3), shown);
    match (whose.map(shown), l.len()) {
        (Some(a), 1) => T!("A {} le falta {}.", a, l[0]),
        (Some(a), _) => T!("A {} le faltan {}.", a, join(&l)),
        (None, 1) => T!("Le falta {}.", l[0]),
        (None, _) => T!("Le faltan {}.", join(&l)),
    }
}

/// What the window itself says that you already have. It rules over your account, which can be behind, and over what was taken for done.
pub fn update_done(v: &Seen, cat: &Catalog, done: &mut Vec<(f64, Done)>, now: f64) {
    done.retain(|x| now - x.0 < 1800.0);
    if let Some(skill) = v.skill().filter(|_| v.of_supports(cat) && !v.recommended) {
        // in "Recommended" the game does not turn them gray
        for (n, g) in v.gems.iter().filter(|g| g.1.placed || g.1.active) {
            let h = Done::Support { skill: skill.into(), support: n.clone() };
            done.retain(|x| x.1 != h);
            if g.placed {
                done.push((now, h));
            }
        }
    }
    for (n, g) in &v.gems {
        if let Some(level) = g.have.filter(|h| *h != 0) {
            done.retain(|x| !matches!(&x.1, Done::Skill { skill, .. } if skill == n));
            done.push((now, Done::Skill { skill: n.clone(), level }));
        }
    }
}

/// `v`: what is seen; `d`: your gems against the guide; `remembered`: the tier of this gem, if it was seen in "Recommended".
/// It always answers something: you asked for it.
pub fn what_to_cut(v: &Seen, d: &Json, cat: &Catalog, remembered: i64) -> (Vec<Mark>, Card) {
    let (k, w, key) = (v.k, v.w, advice::key_of("gemas"));
    if v.gems.is_empty() {
        let c = Card::new(T!("No pude leer la ventana"), DOUBT, vec![(T!("Aparta el ratón de la lista y vuelve a apretar {}", key), None)]);
        return (vec![], c.say(T!("No pude leerla. Aparta el ratón y aprieta otra vez.")));
    }
    let supports = v.of_supports(cat);
    let follow = T!("Haz clic en la marca y aprieta {} otra vez", key);
    let tier = |n: &str| cat[n].0;
    let in_list = |i: &Listed| Mark::frame(w / 2.0 - 567.0 * k, i.y - 23.0 * k, 194.0 * k, 46.0 * k, true);
    let all_tab = || Mark::frame(w / 2.0 + 6.0 * k, 111.0 * k, 174.0 * k, 28.0 * k, true);
    let active = |n: &str| v.gem(n).is_some_and(|g| g.active);
    // the level this uncut gem would give: it is read below each name, and it is the same for all
    let gives = v.gems.iter().filter_map(|g| g.1.level).max().unwrap_or(0);
    let level_of = |n: &str| v.gem(n).and_then(|g| g.level).filter(|l| *l != 0).unwrap_or(gives);
    let guide = d.list("guia");
    let wants: Vec<String>;
    let mut c;
    let done: Box<dyn Fn(&str) -> Done>;
    if supports {
        let lit = v.gems.iter().filter(|(n, g)| g.active && cat[n].1).map(|g| tier(&g.0)).max().unwrap_or(0);
        let top = remembered.max(lit);
        // how far it reaches is known if one that is off was seen; if not, there can be more below
        let known = remembered != 0 || v.recommended || v.gems.iter().any(|g| !g.1.active);
        let everything: Vec<(String, Vec<String>)> = guide
            .iter()
            .filter(|x| x.yes("tengo"))
            .map(|x| {
                let l = x.list("faltan").iter().chain(x.list("cambia").iter().map(|c| &c[1])).map(show);
                (show(&x["nombre"]), l.filter(|n| cat.get(n).is_some_and(|c| c.1)).collect())
            })
            .collect();
        let asks: Vec<(&String, Vec<String>)> = everything
            .iter()
            .map(|(h, l)| {
                let mut l: Vec<String> = l.iter().filter(|n| tier(n) <= top || !known).cloned().collect();
                l.sort_by_key(|n| tier(n) > top);
                (h, l)
            })
            .filter(|x| !x.1.is_empty())
            .collect();
        if asks.is_empty() {
            let mut lines = vec![(T!("A tus habilidades no les falta nada que puedas tallar con esta gema"), None)];
            let other = everything.iter().flat_map(|x| &x.1).min_by_key(|n| tier(n));
            lines.extend(other.map(|o| (T!("Más adelante: {}, con una gema de grado {}", both(o), tier(o)), None)));
            return (vec![], Card::new(T!("No te falta ninguna"), INFO, lines).say(T!("Con esta gema no te falta nada por ahora.")));
        }
        let sheet = |n: &str| guide.iter().find(|x| x["nombre"] == *n).unwrap_or(&Json::Null);
        let chosen = v.skill().filter(|h| asks.iter().any(|x| x.0 == h));
        let placed = v.sockets.iter().filter(|s| **s == Socket::Full).count() as i64;
        if let Some(h) = chosen.filter(|h| v.recommended && placed > sheet(h).opt("puestos").map(data::as_int).unwrap_or(9)) {
            // it carries more gems than the ones I know: it could be that one already. Only "All" tells, so nothing is claimed
            let c = Card::new(T!("Pasa a «Todas»"), INFO, vec![(T!("{} lleva una gema que aún no conozco, y ahí se ve cuál es", shown(h)), None)]);
            return (vec![all_tab()], c.say(T!("Pasa a la pestaña Todas y aprieta otra vez. Así veo cuáles ya tiene.")).foot(follow));
        }
        // the slots of the chosen one are seen here; those of the others are told by your account
        let full = |n: &str| (chosen == Some(n) && !v.sockets.is_empty()).then(|| !v.sockets.contains(&Socket::Free));
        // skill, what you can already put in it, what needs another slot
        let fits: Vec<(&String, Vec<String>, Vec<String>)> = asks
            .iter()
            .map(|(n, l)| {
                let (now, not) = advice::fitting(sheet(n), l, full(n));
                (*n, now, not)
            })
            .collect();
        let with_room: Vec<&String> = fits.iter().filter(|x| !x.1.is_empty()).map(|x| x.0).collect();
        let fit = |n: &str| fits.iter().find(|x| x.0 == n).unwrap();
        let puts = |n: &str| if fit(n).1.is_empty() { &fit(n).2 } else { &fit(n).1 };
        let open = |n: &str| Some(&fit(n).2).filter(|l| !l.is_empty()).map(|l| (T!("Para {}, si le abres un hueco: {}", shown(n), all(l, both).join(", ")), None));
        let first_open = (T!("No le quedan huecos libres: ábrele otro antes"), Some(false));
        let but = format!(" {}", T!("Pero no le quedan huecos libres."));
        let Some(skill) = chosen.filter(|h| with_room.is_empty() || with_room.iter().any(|n| n == h)) else {
            // the one you chose needs nothing, or it does not fit and in another one it does
            let go: Vec<&String> = if with_room.is_empty() { asks.iter().map(|x| x.0).collect() } else { with_room.clone() };
            let place = go.iter().find_map(|n| v.list.iter().find(|i| i.name.as_ref() == Some(*n)));
            let n = place.and_then(|i| i.name.as_ref()).unwrap_or(go[0]);
            let mut lines = vec![(T!("Le falta: {}", all(puts(n), both).join(", ")), Some(true))];
            if with_room.is_empty() {
                lines.push(first_open);
            } else {
                lines.extend(open(n));
            }
            lines.extend(chosen.and_then(open));
            if let Some(i) = place {
                let title = T!("Elige {}", shown(n));
                let voice = format!("{title}. {}{}", missing_voice(puts(n), None), if with_room.is_empty() { &but } else { "" });
                return (vec![in_list(i)], Card::new(title, GOOD, lines).say(voice).foot(follow));
            }
            lines.insert(0, (T!("Está en la lista de la izquierda, más abajo"), None));
            let c = Card::new(T!("Busca {}", shown(n)), GOOD, lines);
            return (vec![], c.say(T!("Busca {} en la lista de la izquierda.", shown(n))).foot(T!("Al elegirla, aprieta {} otra vez", key)));
        };
        wants = puts(skill).clone();
        let mine = sheet(skill);
        let swaps: Vec<(String, String)> = mine.list("cambia").iter().map(|c| (show(&c[0]), show(&c[1]))).collect();
        let mut lines = vec![(T!("Para {}: {}", shown(skill), all(&wants, both).join(", ")), Some(true))];
        lines.extend(swaps.iter().filter(|s| wants.contains(&s.1)).map(|(a, b)| (T!("{} reemplaza a {}", both(b), both(a)), None)));
        c = Card::new(T!("Talla {}", shown(&wants[0])), GOOD, lines).say(missing_voice(&wants, Some(skill)));
        let is_full = full(skill).unwrap_or_else(|| mine.opt("sitio").map(data::as_int) == Some(0));
        if is_full && !swaps.iter().any(|s| s.1 == wants[0]) {
            c.lines.push(match mine.list("quita").first() {
                Some(q) => (T!("No le quedan huecos libres: quita {}", both(&show(q))), Some(false)),
                None => first_open,
            });
            c.voice += &but;
        }
        if !with_room.is_empty() {
            c.lines.extend(open(skill));
        }
        let skill = skill.to_string();
        done = Box::new(move |n| Done::Support { skill: skill.clone(), support: n.into() });
    } else {
        let spirit = v.gems.iter().filter(|g| cat[&g.0].2).count() * 2 > v.gems.len();
        let mine: Vec<&Json> = guide.iter().filter(|x| cat.get(x.text("nombre")).is_some_and(|c| c.2 == spirit) && !x.yes("dada")).collect();
        // the level of this uncut gem: what is lit in the window
        let top = v.gems.iter().filter(|(n, g)| g.active && !cat[n].1).map(|g| tier(&g.0)).max().unwrap_or(0);
        let reaches = |n: &str| v.gem(n).map(|g| g.active).unwrap_or_else(|| tier(n) <= top);
        let name = |x: &Json| show(&x["nombre"]);
        let lack: Vec<&Json> = mine.iter().copied().filter(|x| !x.yes("tengo")).collect();
        let new: Vec<&Json> = lack.iter().copied().filter(|x| advice::why_not(x, d, 0).is_none() && reaches(x.text("nombre"))).collect();
        let up: Vec<&Json> = mine.iter().copied().filter(|x| x.yes("sube") && x.int("sube").min(level_of(x.text("nombre"))) > x.int("nivel")).collect();
        done = Box::new(move |n| Done::Skill { skill: n.into(), level: gives.max(1) });
        if !new.is_empty() || !up.is_empty() {
            wants = new.iter().chain(&up).map(|x| name(x)).collect();
            let what = if new.is_empty() { T!("Sube {}", shown(&wants[0])) } else { T!("Talla {}", shown(&wants[0])) };
            let new = new.iter().map(|x| T!("Nueva: {}", both(x.text("nombre"))));
            let up = up.iter().map(|x| T!("Sube: {}, de {} a {}", both(x.text("nombre")), show(&x["nivel"]), x.int("sube").min(level_of(x.text("nombre")))));
            let lines = new.chain(up).take(5).enumerate().map(|(i, t)| (format!("{}. {t}", i + 1), Some(true))).collect();
            let others = all(wants.iter().skip(1).take(2), shown); // the voice names all of them, not only the first one
            let voice = format!("{what}.") + &if others.is_empty() { String::new() } else { format!(" {}", T!("También: {}.", join(&others))) };
            c = Card::new(what, GOOD, lines).say(voice);
        } else {
            // keeping it only makes sense if it is a matter of waiting (level, attributes), not if your weapon cannot use it
            let later: Vec<(String, String)> = lack
                .iter()
                .filter(|x| reaches(x.text("nombre")) && !x.yes("arma"))
                .map(|x| (name(x), advice::why_not(x, d, 0).unwrap_or_default()))
                .collect();
            // high level guide: a skill to level up with, for your weapon and like the build
            let mut begin = if spirit { vec![] } else { advice::to_begin(d, cat, reaches) };
            if begin.is_empty() {
                if let Some(first) = later.first() {
                    let lines = later.iter().take(3).map(|(n, p)| (format!("{}: {p}", both(n)), None)).collect();
                    return (vec![], Card::new(T!("Guarda esta gema"), DOUBT, lines).say(T!("Guarda esta gema para {}.", shown(&first.0))));
                }
                let mut lines = vec![(T!("Tu guía no necesita nada de esta gema ahora"), None)];
                let voice = lines[0].0.clone() + ".";
                let other = lack.iter().map(|x| name(x)).filter(|n| !reaches(n)).min_by_key(|n| tier(n));
                lines.extend(other.map(|o| (T!("Lo siguiente es {}, desde una gema de nivel {}", both(&o), tier(&o)), None)));
                return (vec![], Card::new(T!("No te hace falta"), INFO, lines).say(voice));
            }
            begin.sort_by_key(|x| !active(&x.0)); // first the ones in sight
            begin.truncate(3);
            wants = begin.iter().map(|x| x.0.clone()).collect();
            let mut lines = vec![(T!("Para empezar: tu guía pide habilidades de más nivel"), None)];
            lines.extend(begin.iter().enumerate().map(|(i, (n, p))| (format!("{}. {}: {p}", i + 1, both(n)), Some(true))));
            lines.extend(later.first().map(|(n, p)| (T!("Más adelante: {}, {}", both(n), p), None)));
            c = Card::new(T!("Talla {}", shown(&wants[0])), GOOD, lines).say(T!("Para empezar, talla {}.", join_with(&all(&wants, shown), &T!(" o "))));
        }
    }
    c.foot = T!("La marca dorada te muestra cuál");
    c.lines.extend(advice::to_level_up(d));
    let marks: Vec<Mark> = wants
        .iter()
        .filter_map(|n| Some((n, v.gem(n).filter(|g| g.active)?)))
        .take(3)
        .enumerate()
        .map(|(i, (n, g))| Mark { done: Some(done(n)), ..Mark::frame(g.x as f64 - 78.0 * k, g.y as f64, 156.0 * k, g.h as f64, i == 0) })
        .collect();
    if !marks.is_empty() {
        return (marks, c);
    }
    if let Some(n) = wants.iter().find(|n| v.gem(n).is_some()) {
        // it is there, but this uncut gem is not enough
        let c = Card::new(T!("Esta gema no alcanza"), DOUBT, vec![(T!("{} pide una gema sin tallar de más nivel.", both(n)), None)]);
        return (vec![], c.say(T!("Esta gema no alcanza para {}.", shown(n))));
    }
    if v.covered {
        return (vec![], c.foot(T!("Una descripción tapa la lista: aparta el ratón y aprieta {} otra vez", key)));
    }
    if supports && v.recommended {
        return (vec![all_tab()], c.foot(format!("{}. {follow}", T!("Está en «Todas»"))));
    }
    if let (false, Some(i)) = (supports, v.last.filter(|i| v.chosen != Some(*i))) {
        return (vec![in_list(&v.list[i])], c.foot(format!("{}. {follow}", T!("Está en «Todas las gemas»"))));
    }
    // it is not in sight: which way to move the list, sorted by tier and name
    let order = |n: &str| (tier(n), plain(&shown(n)));
    let (first, last) = (v.gems.iter().map(|g| order(&g.0)).min().unwrap(), v.gems.iter().map(|g| order(&g.0)).max().unwrap());
    let (mine, name) = (order(&wants[0]), shown(&wants[0]));
    let arrow = if mine > last {
        Mark::arrow((w / 2.0).trunc(), 840.0 * k, 0.0, 1.0, T!("{}: más abajo", name))
    } else if mine > first {
        return (vec![], c.foot(T!("Algo la tapa: aparta el ratón y aprieta {} otra vez", key)));
    } else {
        Mark::arrow((w / 2.0).trunc(), 190.0 * k, 0.0, -1.0, T!("{}: más arriba", name))
    };
    (vec![arrow], c.foot(T!("Mueve la lista y aprieta {} otra vez", key)))
}
