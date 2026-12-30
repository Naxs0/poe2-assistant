//! Turns the numbers of Path of Building into short advice: a title, a few lines and a sentence for the voice.
use crate::data::{self, Get, Json, capitalize, chars, first_max, is_word, lower_first, show, upper_first};
use crate::guide::{self, WEAPONS};
use crate::items::Item;
use crate::lang::{self, decimal, fill, plural};
use crate::names::{self, Nodes, currency, gem, node};
use crate::prices;
use crate::T;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

pub const GOOD: u32 = 0x9fd67a;
pub const BAD: u32 = 0xff9b73;
pub const DOUBT: u32 = 0xf0d58a;
pub const INFO: u32 = 0x8be4f5;

/// A line of a card: its text and whether it is good news, bad news or neither.
pub type Line = (String, Option<bool>);
/// Gem in English -> (tier, is a support, uses spirit)
pub type Catalog = HashMap<String, (i64, bool, bool)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub color: u32,
    pub lines: Vec<Line>,
    pub voice: String,
    pub foot: String,
    /// Seconds on screen, when it needs more than usual.
    pub seconds: Option<u64>,
    /// Which of the player's options rules it: "nivel", "objetos"...
    pub kind: &'static str,
    pub slot: String,
    pub case: &'static str,
}

impl Card {
    pub fn new(title: impl Into<String>, color: u32, lines: Vec<Line>) -> Self {
        let title = title.into();
        Card { voice: title.clone(), title, color, lines, ..Default::default() }
    }
    /// What it says aloud; without it, the title.
    pub fn say(mut self, voice: impl Into<String>) -> Self {
        let v = voice.into();
        if !v.is_empty() {
            self.voice = v;
        }
        self
    }
    pub fn foot(mut self, foot: impl Into<String>) -> Self {
        self.foot = foot.into();
        self
    }
    pub fn kind(mut self, kind: &'static str) -> Self {
        self.kind = kind;
        self
    }
    fn lasting(mut self, least: usize, base: usize) -> Self {
        self.seconds = Some(least.max(base + chars(&self.voice) / 13) as u64);
        self
    }
}

const ATTRIBUTES: [&str; 4] = ["el atributo que te falte", "fuerza", "destreza", "inteligencia"];
const ATTRIBUTE: [(&str, &str); 3] = [("Str", "fuerza"), ("Dex", "destreza"), ("Int", "inteligencia")];
const RESISTANCES: [(&str, &str); 3] = [("FireResist", "fuego"), ("ColdResist", "hielo"), ("LightningResist", "rayo")];

/// How a slot is called; `two`: when you carry two weapons.
fn slot_name(slot: &str, two: bool) -> Option<&'static str> {
    Some(match (slot, two) {
        ("Weapon 1", true) => "primera arma",
        ("Weapon 2", true) => "segunda arma",
        ("Weapon 1", false) => "arma",
        ("Weapon 2", false) => "segunda mano",
        ("Helmet", false) => "casco",
        ("Body Armour", false) => "pechera",
        ("Gloves", false) => "guantes",
        ("Boots", false) => "botas",
        ("Amulet", false) => "amuleto",
        ("Ring 1", false) => "anillo izquierdo",
        ("Ring 2", false) => "anillo derecho",
        ("Belt", false) => "cinturón",
        _ => return None,
    })
}

fn my_slot(slot: &str) -> String {
    T!(match slot {
        "Weapon 1" => "tu arma",
        "Weapon 2" => "tu segunda arma",
        "Helmet" => "tu casco",
        "Body Armour" => "tu pechera",
        "Gloves" => "tus guantes",
        "Boots" => "tus botas",
        "Belt" => "tu cinturón",
        "Amulet" => "tu amuleto",
        "Ring 1" => "tu anillo izquierdo",
        _ => "tu anillo derecho",
    })
}

// ---------------------------------------------------------------- voice

const ROMANS: [(&str, &str); 10] = [
    ("I", "uno"),
    ("II", "dos"),
    ("III", "tres"),
    ("IV", "cuatro"),
    ("V", "cinco"),
    ("VI", "seis"),
    ("VII", "siete"),
    ("VIII", "ocho"),
    ("IX", "nueve"),
    ("X", "diez"),
];

/// How English words sound for a Spanish voice, corrected by hand. The rest are in datos/suena.json.
const BY_HAND: [(&str, &str); 29] = [
    ("of", "of"),
    ("the", "de"),
    ("and", "and"),
    ("i", "uno"),
    ("ii", "dos"),
    ("iii", "tres"),
    ("attunement", "atiúnment"),
    ("barrage", "barásh"),
    ("mirage", "mirásh"),
    ("opportunity", "oportiúniti"),
    ("projected", "proyéctid"),
    ("recovery", "ricóveri"),
    ("ricochet", "ricoshéi"),
    ("rakiata's", "rakiátas"),
    ("valako's", "valákos"),
    ("elemental", "eleméntal"),
    ("prolonged", "prolóngd"),
    ("ice-tipped", "áis tipt"),
    ("area", "éria"),
    ("charges", "chárches"),
    ("duration", "duréishon"),
    ("durability", "durabíliti"),
    ("siphoning", "sáifonin"),
    ("contagion", "contéiyon"),
    ("skeletal", "skéletal"),
    ("perpetual", "perpéchual"),
    ("kingsmarch", "kíngsmarch"),
    ("theopolis", "ziópolis"),
    ("ziggurat", "zígurat"),
];

struct Sounds {
    /// English names, to say them as they sound.
    names: HashSet<String>,
    longest: usize,
    words: HashMap<String, String>,
}

static SOUNDS: LazyLock<Sounds> = LazyLock::new(|| {
    let values = |v: &Json| v.as_object().into_iter().flatten().map(|(_, v)| show(v)).collect::<Vec<_>>();
    let d = data::read_json(&data::path("datos/objetos-es.json")).unwrap_or_default();
    let b = data::read_json(&data::path("datos/bases.json")).unwrap_or_default();
    let mut names: HashSet<String> = values(&d["gemas"]).into_iter().chain(values(&d["otros"])).chain(values(&b["unicos"])).collect();
    names.extend(b["bases"].as_object().into_iter().flatten().map(|(_, v)| show(&v[0])));
    names.extend(names::gem_slugs().into_iter().map(|k| k.replace('_', " ")));
    names.extend(prices::current().order.iter().cloned());
    let spots = CAMPAIGN.keys.iter().map(|k| zone(k)).chain(QUESTS.as_array().into_iter().flatten()).flat_map(|d| [d.opt("mapa"), d.opt("mapa_extra")]).flatten();
    let pairs = NAMES.iter().cloned().chain(quest_items()).chain(spots.map(|n| (show(&n[0]), show(&n[1]))));
    names.extend(pairs.filter(|(es, en)| es != en).map(|(_, en)| en));
    names.remove("");
    let mut words: HashMap<String, String> =
        data::read_json(&data::path("datos/suena.json")).unwrap_or_default().as_object().into_iter().flatten().map(|(k, v)| (k.clone(), show(v))).collect();
    words.extend(BY_HAND.iter().map(|(a, b)| (a.to_string(), b.to_string())));
    Sounds { longest: names.iter().map(|n| chars(n)).max().unwrap_or(0), names, words }
});

/// In Spanish, the names in English as they sound.
fn as_it_sounds(t: &str) -> String {
    let s = &*SOUNDS;
    let c: Vec<(usize, char)> = t.char_indices().collect();
    let at = |i: usize| c.get(i).map(|x| x.0).unwrap_or(t.len());
    let (mut out, mut i) = (String::with_capacity(t.len() + 16), 0);
    while i < c.len() {
        let start = i == 0 || !is_word(c[i - 1].1);
        let found = start.then(|| (i + 1..=(i + s.longest).min(c.len())).rev().find(|&j| c.get(j).is_none_or(|x| !is_word(x.1)) && s.names.contains(&t[at(i)..at(j)]))).flatten();
        match found {
            Some(j) => {
                let said: Vec<String> = t[at(i)..at(j)]
                    .split_whitespace()
                    .map(|w| s.words.get(&w.to_lowercase().trim_matches([',', ':', '(', ')']).replace('’', "'")).cloned().unwrap_or_else(|| w.to_string()))
                    .collect();
                out.push_str(&said.join(" "));
                i = j;
            }
            None => {
                out.push(c[i].1);
                i += 1;
            }
        }
    }
    out
}

/// Only for the voice: numerals, signs and pauses, so that it does not break off.
pub fn pronounce(text: &str) -> String {
    static PAUSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[;:]\s+").unwrap());
    static BRACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[()]\s*").unwrap());
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
    let mut t = if lang::spanish() { as_it_sounds(text) } else { text.to_string() };
    t = PAUSE.replace_all(&t, ", ").replace('→', &T!(" a ")).replace('%', &T!(" por ciento"));
    t = numerals(&BRACKET.replace_all(&t, ", "));
    // a comma right before another one, or before a full stop
    let c: Vec<char> = t.chars().collect();
    let (mut out, mut i) = (String::with_capacity(t.len()), 0);
    while i < c.len() {
        if c[i] == ',' {
            let j = (i + 1..c.len()).find(|&j| !c[j].is_whitespace()).unwrap_or(c.len());
            if j < c.len() && (c[j] == ',' || c[j] == '.') {
                i = j;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    let t = SPACES.replace_all(&out, " ").trim().to_string();
    // the capital letter marks the pause between sentences
    let mut r = String::with_capacity(t.len());
    let mut fresh = true;
    for ch in t.chars() {
        if fresh && is_word(ch) { r.extend(ch.to_uppercase()) } else { r.push(ch) }
        fresh = ch == ' ' && r.ends_with(". ");
    }
    r
}

/// Gems carry their tier in Roman numerals (Brutality II): the voice says them as numbers.
fn numerals(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let ends = |x: Option<&char>| x.is_none_or(|x| x.is_whitespace() || ",.;:!?)".contains(*x));
    let (mut out, mut i) = (String::with_capacity(t.len()), 0);
    while i < c.len() {
        if i >= 2 && c[i - 1] == ' ' && is_word(c[i - 2]) {
            let run: String = c[i..].iter().take_while(|x| "IVX".contains(**x)).collect();
            if let Some((_, n)) = ROMANS.iter().find(|r| r.0 == run).filter(|_| ends(c.get(i + run.len()))) {
                out.push_str(&T!(n));
                i += run.len();
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

// ---------------------------------------------------------------- writing

fn sign(v: f64) -> &'static str {
    if v > 0.0 { "+" } else { "−" }
}

fn signed(v: f64, unit: &str) -> String {
    format!("{}{:.0}{unit}", sign(v), v.abs())
}

/// How a change is said: "más 12 por ciento de aguante", "menos 8 de rayo".
fn spoken(v: f64, what: &str, percent: bool) -> String {
    let n = format!("{:.0}", v.abs());
    match (v > 0.0, percent) {
        (true, true) => T!("más {} por ciento de {}", n, what),
        (false, true) => T!("menos {} por ciento de {}", n, what),
        (true, false) => T!("más {} de {}", n, what),
        (false, false) => T!("menos {} de {}", n, what),
    }
}

/// ["a", "b", "c"] -> "a, b y c"
pub fn join(l: &[String]) -> String {
    let last = l.last().map(String::as_str).unwrap_or("");
    let sounds_i = last.strip_prefix('h').unwrap_or(last).strip_prefix('i').is_some_and(|r| !r.starts_with('e')); // "destreza e inteligencia", but "agua y hielo"
    join_with(l, &if lang::spanish() && sounds_i { " e ".to_string() } else { T!(" y ") })
}

pub fn join_with(l: &[String], and: &str) -> String {
    match l {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{}{and}{last}", most.join(", ")),
    }
}

/// A number for the voice: -12 -> "menos 12".
fn with_sign(v: f64) -> String {
    if v < 0.0 { T!("menos {}", format!("{:.0}", v.abs())) } else { format!("{v:.0}") }
}

fn some(l: Vec<String>) -> String {
    l.join(", ")
}

// ---------------------------------------------------------------- flasks

/// Life or mana flask: whether it recovers more than yours and how many times it can be used. `r`: what the engine worked out.
pub fn of_flask(r: &Json, o: &Item) -> Card {
    let (n, a) = (&r["nuevo"], r.opt("actual"));
    let what = if r.yes("vida") { T!("vida") } else { T!("maná") };
    let uses = |x: &Json| if x.num("usa") != 0.0 { (x.num("cargas") / x.num("usa")).floor() as i64 } else { 0 };
    let line = |x: &Json| {
        let max = r.num("maximo");
        let pct = if max != 0.0 { T!(" ({}% de tu {})", format!("{:.0}", 100.0 * x.num("total") / max), what) } else { String::new() };
        let at_once = x.num("instantaneo");
        let fast = if at_once >= 100.0 {
            T!(", de golpe")
        } else if at_once != 0.0 {
            T!(", {}% de golpe", format!("{at_once:.0}"))
        } else {
            String::new()
        };
        let secs = format!("{:.1}", x.num("duracion"));
        T!("Recupera {}{} en {} s{}; {} usos", format!("{:.0}", x.num("total")), pct, decimal(secs.strip_suffix(".0").unwrap_or(&secs)), fast, uses(x))
    };
    let mut lines: Vec<Line> = vec![(T!("Este: {}", line(n)), None)];
    let foot = a.map(|a| T!("Comparado con el que llevas: {}", show(&a["nombre"]))).unwrap_or_default();
    let asks = if o.requires != 0 { o.requires } else { n.int("nivel") }; // what the item itself says comes first
    let too_soon = asks as f64 > r.num("nivel");
    let (mut title, mut voice, color, detail);
    match a {
        None => {
            (title, color) = (T!("Póntelo: no llevas frasco de {}", what), GOOD);
            voice = T!("Póntelo, no llevas frasco de {}.", what);
            detail = T!("No llevas frasco de {}.", what);
        }
        Some(a) => {
            lines.push((T!("El tuyo: {}", line(a)), None));
            let gain = if a.num("total") != 0.0 { n.num("total") / a.num("total") - 1.0 } else { 1.0 };
            let (more_uses, faster) = (uses(n) - uses(a), n.num("instantaneo") - a.num("instantaneo"));
            if gain >= 0.1 && more_uses >= -1 {
                let p = format!("{:.0}", 100.0 * gain);
                detail = T!("Recupera un {} por ciento más de {}.", p, what);
                (title, color, voice) = (T!("Póntelo, es mejor"), GOOD, format!("{} {detail}", T!("Póntelo.")));
                let extra = if more_uses > 0 { plural(more_uses, " y tiene 1 uso más", " y tiene {} usos más") } else { String::new() };
                lines.insert(0, (T!("Recupera {}% más", p) + &extra, Some(true)));
            } else if gain <= -0.05 || (gain < 0.1 && more_uses < 0 && faster <= 0.0) {
                (title, color, detail) = (T!("No mejora el que llevas"), BAD, String::new());
                voice = if gain < 0.0 { T!("No mejora el que llevas. Recupera menos.") } else { T!("No mejora el que llevas. Recupera casi lo mismo.") };
            } else {
                let mut diffs = vec![];
                match more_uses {
                    0 => {}
                    u if u > 0 => diffs.push(plural(u, "1 uso más", "{} usos más")),
                    u => diffs.push(plural(-u, "1 uso menos", "{} usos menos")),
                }
                if faster.abs() >= 10.0 {
                    diffs.push(if faster > 0.0 { T!("recupera más de golpe") } else { T!("recupera menos de golpe") });
                }
                (title, color, detail) = (T!("Da casi lo mismo"), DOUBT, String::new());
                voice = T!("Da casi lo mismo.") + &diffs.first().map(|d| " ".to_string() + &T!("Pero {}.", d)).unwrap_or_default();
                if !diffs.is_empty() {
                    lines.insert(0, (T!("Diferencia: {}", some(diffs)), None));
                }
            }
        }
    }
    if too_soon && color == GOOD {
        title = T!("Guárdalo para el nivel {}", asks);
        voice = format!("{} {detail}", T!("Guárdalo para el nivel {}.", asks));
    }
    if color == BAD {
        let (t, end, _) = destiny(o);
        lines.push((t, Some(true)));
        lines.extend(what_it_gives(o));
        voice += &format!(" {end}.");
    }
    Card::new(title, color, lines).say(voice).foot(foot)
}

// ---------------------------------------------------------------- what to do with an item you will not wear

/// What players usually look for: (text in English, least that counts, how it is called)
static WANTED: LazyLock<Vec<(Regex, f64, &str)>> = LazyLock::new(|| {
    [
        (r"([\d.]+) to maximum Life$", 80.0, "vida"),
        (r"([\d.]+)% to (?:Fire|Cold|Lightning|Chaos) Resistance", 30.0, "resistencia"),
        (r"([\d.]+)% to all Elemental Resistances", 12.0, "resistencias"),
        (r"([\d.]+)% increased Movement Speed$", 25.0, "velocidad de movimiento"),
        (r"([\d.]+) to Spirit$", 30.0, "espíritu"),
        (r"([\d.]+) to Level of all", 2.0, "niveles de gemas"),
        (r"([\d.]+)% increased Physical Damage$", 110.0, "daño físico"),
        (r"([\d.]+)% increased Attack Speed$", 15.0, "velocidad de ataque"),
        (r"([\d.]+)% increased Cast Speed$", 20.0, "velocidad de lanzamiento"),
        (r"([\d.]+)% increased (?:Spell|Elemental|Cold|Fire|Lightning|Chaos) Damage", 70.0, "daño"),
        (r"Adds [\d.]+ to ([\d.]+) (?:Physical|Cold|Fire|Lightning|Chaos) damage", 45.0, "daño añadido"),
        (r"([\d.]+)% (?:increased )?Critical Damage Bonus", 25.0, "daño crítico"),
        (r"([\d.]+)% increased Rarity of Items", 18.0, "rareza"),
        (r"(\d+) additional Arrow", 1.0, "flechas"),
        (r"([\d.]+)% increased (?:Evasion|Armour|Energy Shield)", 90.0, "defensas"),
    ]
    .into_iter()
    .map(|(r, n, t)| (Regex::new(&format!("(?i){r}")).unwrap(), n, t))
    .collect()
});

/// (text, voice, whether it can sell well). It is an estimate from its attributes, not a price.
fn destiny(o: &Item) -> (String, String, Option<bool>) {
    let mut good: Vec<(&String, &str)> = vec![];
    for a in &o.attributes {
        if good.iter().any(|g| g.0 == a) {
            continue;
        }
        let hit = WANTED.iter().find(|(r, least, _)| r.captures(a).and_then(|m| m[1].parse::<f64>().ok()).is_some_and(|v| v >= *least));
        if let Some((_, _, name)) = hit {
            good.push((a, name));
        }
    }
    let mut list: Vec<String> = good.iter().map(|g| T!(g.1)).collect();
    list.sort();
    list.dedup();
    let list = list.join(", ");
    if good.len() >= 3 {
        return (T!("Puede venderse bien: {}", list), T!("Ponlo a la venta a otros jugadores"), Some(true));
    }
    if good.len() == 2 && o.rarity == "RARE" {
        return (T!("Quizá se venda: {}", list), T!("Quizá se venda a otros jugadores"), None);
    }
    if o.sockets != 0 || o.quality != 0 {
        return (T!("Recíclalo en la mesa de reciclaje"), T!("Recíclalo"), None);
    }
    if o.rarity == "RARE" || o.rarity == "MAGIC" {
        return (T!("Desencántalo con el mercader"), T!("Desencántalo"), None);
    }
    (T!("Véndelo al mercader por oro"), T!("Véndelo por oro"), None)
}

/// What you get from each way out (salvage, disenchant, sell), with its value if it is known: to compare.
fn what_it_gives(o: &Item) -> Vec<Line> {
    let worth = |orb: &str| match prices::current().thing(orb) {
        Some(v) if v >= 0.1 => T!(", ~{} exaltados", decimal(&format!("{v:.1}"))),
        _ => String::new(),
    };
    let mut r = vec![];
    if o.quality != 0 || o.sockets != 0 {
        let scrap = match o.category.as_str() {
            "Body Armour" | "Helmet" | "Gloves" | "Boots" | "Shield" | "Buckler" | "Targe" | "CrestShield" => "Armourer's Scrap",
            "Wand" | "Staff" | "Sceptre" | "Focus" | "Ring" | "Amulet" => "Arcanist's Etcher",
            _ => "Blacksmith's Whetstone",
        };
        let mut gives = vec![];
        if o.quality != 0 {
            gives.push(T!("{} (por su calidad)", currency(scrap)));
        }
        if o.sockets != 0 {
            gives.push(T!("{} (por sus engarces)", currency("Artificer's Shard")));
        }
        r.push((T!("Reciclar da: {}", join(&gives)), None));
    }
    if o.rarity == "RARE" {
        r.push((T!("Desencantar da: 1 {} (10 = 1 {}{})", currency("Regal Shard"), currency("Regal Orb"), worth("Regal Orb")), None));
    } else if o.rarity == "MAGIC" {
        r.push((T!("Desencantar da: 1 {} (10 = 1 {}{})", currency("Transmutation Shard"), currency("Orb of Transmutation"), worth("Orb of Transmutation")), None));
    }
    r.push((T!("Venderlo da oro: sirve para reasignar puntos del árbol"), None));
    r
}

// ---------------------------------------------------------------- currency, runes, essences

/// Runes and essences that serve a bow and cold build.
fn for_cold_bow(en: &str) -> Option<String> {
    let fixed = match en {
        "Breath of Aldur" => "pasa a hielo el daño de tu arco",
        "Ancient Rune of Splinters" => "flechas extra en el arco",
        "Rune of Accumulation" => "hielo en el arco",
        "Hawk Idol" => "desvío en la pechera",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.into());
    }
    let plain = ["Lesser ", "Greater ", "Perfect "].iter().find_map(|p| en.strip_prefix(p)).unwrap_or(en);
    Some(match plain {
        "Glacial Rune" => "hielo en el arco o resistencia al hielo".into(),
        "Iron Rune" => "daño físico en el arco o evasión".into(),
        "Adept Rune" => "destreza".into(),
        "Essence of Abrasion" => "fabricar daño físico".into(),
        "Essence of Ice" => "fabricar daño de hielo".into(),
        "Essence of Battle" => "fabricar ataque".into(),
        "Essence of Seeking" => "fabricar crítico".into(),
        _ => return None,
    })
}

/// Currency, runes, essences, fragments...
fn of_thing(o: &Item, en: &str) -> Option<Card> {
    let (p, g, n) = (prices::current(), guide::active(), o.amount);
    let v = p.thing(en);
    let own = if g.d.text("id") == "maxroll-3511pr0g" { for_cold_bow(en) } else { None };
    let use_ = own.or_else(|| g.runes.contains(en).then(|| "la usa tu guía en el equipo".to_string()));
    if v.is_none() && use_.is_none() {
        return None;
    }
    let mut lines = vec![(names::item(o) + &if n > 1 { format!(" x{n}") } else { String::new() }, None)];
    let mut voice = vec![];
    if let Some(u) = &use_ {
        let t = T!("Te sirve: {}", T!(u));
        lines.push((t.clone(), Some(true)));
        voice.push(t);
    }
    if let Some(v) = v {
        let (t, mut h) = p.text(v);
        lines.push((if n > 1 { T!("Vale {} cada uno", t) } else { T!("Vale {}", t) }, None));
        if n > 1 {
            let (all, said) = p.text(v * n as f64);
            lines.push((T!("La pila: {}", all), None));
            h = T!("{} en total", said);
        }
        voice.push(T!("Vale {}", h));
    }
    let v = v.unwrap_or(0.0) * n as f64;
    let (title, color) = if p.divine != 0.0 && v >= p.divine * 0.5 {
        (T!("¡Muy valioso, guárdalo!"), GOOD)
    } else if v >= 5.0 {
        (T!("Guárdalo o véndelo"), GOOD)
    } else if use_.is_some() {
        (T!("Guárdalo para tu build"), GOOD)
    } else {
        (T!("Vale poco, úsalo"), DOUBT)
    };
    let said = std::iter::once(title.trim_matches(['¡', '!']).to_string()).chain(voice).collect::<Vec<_>>().join(". ") + ".";
    Some(Card::new(title, color, lines).say(said).foot(T!("Precio aproximado de poe.ninja")))
}

/// An essence: in which of your pieces it gives the most and what to watch out for. `r`: what the engine works out for each piece you wear.
pub fn of_essence(o: &Item, r: &Json, level: i64) -> Card {
    static NUMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:[.,]\d+)?").unwrap());
    const SWAPS: [&str; 6] = ["Hysteria", "Delirium", "Horror", "Insanity", "the Abyss", "the Breach"];
    let thing = o.thing.as_deref().unwrap_or("");
    // these do not turn a magic piece into a rare one: they swap a random attribute of a rare one
    let swaps = thing.starts_with("Perfect") || SWAPS.iter().any(|x| thing.strip_prefix("Essence of ") == Some(x));
    let numbers = |t: &str| NUMBERS.find_iter(t).map(|m| m.as_str().to_string()).collect::<Vec<_>>();
    let effects: Vec<(&str, &str)> = o.detail.iter().filter(|l| l.contains(|c: char| c.is_ascii_digit())).filter_map(|l| l.split_once(':')).collect();
    let mine = |x: &Json| my_slot(x.text("hueco"));
    // what it adds, said as in the game: the line of the copied text with those numbers
    let effect = |x: &Json| {
        let adds = data::texts(x.list("agrega"));
        let wanted = numbers(&adds.join(" "));
        lower_first(&effects.iter().find(|e| numbers(e.1) == wanted).map(|e| e.1.trim().to_string()).unwrap_or_else(|| adds.join(" / ")))
    };
    let gives = |x: &Json, voice: bool| {
        let mut r = vec![];
        for (k, n) in [("dps", "daño"), ("ehp", "aguante")] {
            let v = x.num(k);
            if v.abs() >= 0.5 {
                r.push(if voice { spoken(v, &T!(n), true) } else { T!("{} de {}", signed(v, "%"), T!(n)) });
            }
        }
        let m = x.num("mana");
        if m >= 1.0 {
            r.push(if voice { spoken(m, &T!("maná"), false) } else { T!("+{} de maná", format!("{m:.0}")) });
        }
        join(&r)
    };
    let score = |x: &Json| x.num("dps") + x.num("ehp") + if x.yes("mana") { 0.01 } else { 0.0 };
    let mut all: Vec<&Json> = r.list("piezas").iter().filter(|x| !x.yes("fallo")).collect();
    all.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let good = all.iter().copied().filter(|x| x.text("rareza") == if swaps { "RARE" } else { "MAGIC" } && !x.yes("repetido"));
    let (fit, high): (Vec<&Json>, Vec<&Json>) = good.partition(|x| x.int("quedaria") <= level);
    let (mut lines, mut color): (Vec<Line>, u32) = (vec![], DOUBT);
    let (mut title, mut voice);
    let mut where_ = all.is_empty();
    if swaps {
        title = T!("Cuidado: borra un atributo");
        voice = T!("Cuidado con esta: borra un atributo al azar de una pieza rara.");
        match fit.iter().find(|x| !gives(x, false).is_empty()) {
            Some(x) => {
                lines.push((T!("En {}: {} ({})", mine(x), effect(x), gives(x, false)), Some(true)));
                lines.push((T!("Pero le quita uno de sus {} atributos, y no eliges cuál", show(&x["atributos"])), Some(false)));
                voice += &format!(" {}", T!("En {} daría {}.", mine(x), gives(x, true)));
            }
            None => lines.push((T!("Le quita un atributo al azar a una pieza rara y le pone uno fijo"), Some(false))),
        }
        lines.push((T!("Déjala para una pieza que te vaya a durar y tenga atributos que no te sirven"), None));
    } else if let Some(x) = fit.first().filter(|x| !gives(x, false).is_empty()) {
        (title, color, voice) = (T!("Úsala en {}", mine(x)), GOOD, T!("Úsala en {}: {}.", mine(x), gives(x, true)));
        lines.push((format!("{}: {}", upper_first(&effect(x)), gives(x, false)), Some(true)));
        lines.push((T!("Pasa de mágica a rara y conserva lo que ya tenía"), None));
        if let Some(y) = fit[1..].iter().find(|y| !gives(y, false).is_empty()) {
            lines.push((T!("También en {}: {}", mine(y), gives(y, false)), None));
        }
        if x.num("dps") + x.num("ehp") < 0.5 {
            // only mana: do not spend on it a magic piece that could carry something better
            (title, color, voice) = (T!("Solo si te falta maná"), DOUBT, T!("Solo si te falta maná. Daría {} en {}.", gives(x, true), mine(x)));
            lines.push((T!("Iría en {}, pero ahí te rendiría más una esencia de vida", mine(x)), None));
        } else if thing.starts_with("Greater") && level < 65 {
            (title, color) = (T!("Guárdala para una pieza que te dure"), DOUBT);
            lines.push((T!("Es de las buenas: hoy iría en {}, pero esa pieza la cambiarás pronto", mine(x)), None));
            voice = T!("Es de las buenas. Guárdala para una pieza que te dure. Hoy iría en {}.", mine(x));
        }
    } else if let Some(x) = high.first() {
        let (needs, big) = (x.int("quedaria"), upper_first(&mine(x)));
        title = T!("Guárdala hasta el nivel {}", needs);
        voice = T!("Guárdala. {} pasaría a pedir nivel {}, y eres {}.", big, needs, level);
        lines.push((T!("{} pasaría a pedir nivel {} y no te lo podrías poner: eres {}", big, needs, level), Some(false)));
        let g = gives(x, false);
        lines.push((T!("Daría {}", effect(x)) + &if g.is_empty() { g } else { format!(" ({g})") }, None));
    } else {
        let white = all.iter().find(|x| x.text("rareza") == "NORMAL" && x.int("quedaria") <= level && !gives(x, false).is_empty());
        if let Some(x) = white {
            let orb = currency("Orb of Transmutation");
            title = T!("Primero haz mágica una pieza");
            voice = T!("Primero usa un {} en {}, y después la esencia.", orb, mine(x));
            lines.push((T!("{}: {} y después la esencia ({})", upper_first(&mine(x)), orb, gives(x, false)), Some(true)));
        } else if let Some(x) = fit.first() {
            title = T!("No te aporta ahora");
            voice = T!("No te aporta ahora: no cambia tu daño ni tu aguante.");
            lines.push((T!("Iría en {}: {}, pero no cambia tu daño ni tu aguante", mine(x), effect(x)), None));
        } else {
            (title, voice) = (T!("Guárdala por ahora"), T!("Guárdala por ahora. Solo sirve en piezas mágicas."));
            let why = if all.is_empty() {
                T!("No llevas ninguna pieza donde se pueda usar")
            } else {
                T!("Solo sirve en piezas mágicas, y las tuyas donde va ya son raras o ya tienen ese atributo")
            };
            lines.push((why, None));
            where_ = true;
        }
    }
    if where_ {
        lines.extend(effects.iter().take(3).map(|(a, b)| (format!("{}: {}", a.trim(), b.trim()), None)));
    }
    let p = prices::current();
    if let Some(v) = p.thing(thing) {
        let one = p.text(v).0;
        lines.push((if o.amount > 1 { T!("Vale {} cada una; la pila, {}", one, p.text(v * o.amount as f64).0) } else { T!("Vale {}", one) }, None));
        if v >= 5.0 && color != GOOD {
            lines.push((T!("Con ese precio, quizá te convenga más venderla"), Some(true)));
        }
    }
    lines.insert(0, (names::item(o), None));
    Card::new(title, color, lines).say(voice).foot(T!("Clic derecho en la esencia y clic izquierdo en la pieza"))
}

/// Lines with the price of a unique: by its name, or by its base if it is not identified. -> (lines, voice, value)
fn of_unique(o: &Item) -> (Vec<Line>, String, f64) {
    let p = prices::current();
    if let (true, Some(u)) = (o.identified, &o.unique) {
        let Some(v) = p.unique(u) else { return (vec![], String::new(), 0.0) };
        let (t, h) = p.text(v);
        return (vec![(T!("Vale {}", t), (v >= 5.0).then_some(true))], T!("Vale {}", h), v);
    }
    let l = p.uniques_of(o.base.as_deref().unwrap_or(""));
    let Some(&(_, top)) = l.first() else { return (vec![], String::new(), 0.0) };
    let mine = &guide::active().uniques;
    let lines = l.iter().take(3).map(|(n, v)| (T!(if mine.contains(*n) { "Puede ser {}: {} (lo usa tu guía)" } else { "Puede ser {}: {}" }, n, p.text(*v).0), None)).collect();
    let voice = if top >= 1.0 { T!("Puede valer hasta {}", p.text(top).1.replace(&T!("cerca de "), "")) } else { T!("Suele valer poco") };
    (lines, voice, top)
}

// ---------------------------------------------------------------- any copied item

/// `r`: what the engine answered about the item, `e`: the state of the character. `case` keeps the verdict, so that nobody has to look at the title.
pub fn of_item(o: &Item, r: Option<&Json>, e: &Json, flask: Option<&Json>) -> Option<Card> {
    if let Some(thing) = &o.thing {
        return of_thing(o, thing);
    }
    if let Some(g) = &o.gem {
        for group in e["objetivoGemas"].list("grupos") {
            for k in group.list("gemas").iter().filter(|k| k.text("nombre") == g) {
                if k.yes("tengo") {
                    return Some(Card::new(T!("Ya la tienes"), INFO, vec![(gem(g), None)]));
                }
                let goes = if group.text("nombre") != g { T!("Va con {}", gem(group.text("nombre"))) } else { T!("Es una de las habilidades principales") };
                let title = T!("La guía la pide");
                let voice = format!("{title}. {goes}.");
                return Some(Card::new(title, GOOD, vec![(gem(g), None), (goes, None)]).say(voice));
            }
        }
        return Some(Card::new(T!("No está en la guía ahora"), DOUBT, vec![(gem(g), None)]));
    }
    let base = o.base.as_ref()?;
    let (cat, rarity, g) = (o.category.as_str(), o.rarity.as_str(), guide::active());
    let worn = |slot: &str| e.list("equipo").iter().rev().find(|x| x.text("ranura") == slot);
    let name: Line = (names::item(o), None);
    if let ("Flask", Some(f)) = (cat, flask.filter(|f| !f.yes("error"))) {
        let mut c = of_flask(f, o);
        if !o.identified {
            c.lines.push((T!("Sin identificar: sus atributos aún no cuentan"), None));
        }
        return Some(c);
    }
    let said = |title: String, end: String| [title, end].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". ") + ".";
    if !g.uses(cat) {
        if ["Flask", "Charm", "Jewel"].contains(&cat) {
            return Some(Card::new(T!("Este compáralo a ojo"), DOUBT, vec![name, (T!("El cálculo no mide bien frascos, viales ni joyas."), None)]));
        }
        if !WEAPONS.iter().any(|w| w.0 == cat) {
            return None;
        }
        if rarity == "UNIQUE" {
            let (lines, voice, v) = of_unique(o);
            let c = Card::new(T!("Único, no es para tu build"), if v >= 5.0 { GOOD } else { DOUBT }, [vec![name], lines].concat());
            return Some(c.say(said(T!("Único, pero no es para tu build"), voice)));
        }
        let title = T!("No es para tu build");
        if !o.identified {
            let voice = format!("{title}.");
            return Some(Card::new(title, BAD, vec![name, (T!("Identifícalo solo si te sobran pergaminos."), None)]).say(voice));
        }
        let (t, voice, good) = destiny(o);
        let sells = good == Some(true);
        let mut lines = vec![name, (t, Some(true))];
        if !sells {
            lines.extend(what_it_gives(o));
        }
        return Some(Card::new(title.clone(), if sells { GOOD } else { BAD }, lines).say(said(title, voice)));
    }
    if !o.identified && rarity == "UNIQUE" {
        let (lines, voice, _) = of_unique(o);
        return Some(Card::new(T!("¡Único! Identifícalo"), GOOD, [vec![name], lines].concat()).say(said(T!("Es un único, identifícalo"), voice)));
    }
    if !o.identified {
        let slot = match cat {
            "Ring" => "Ring 1",
            c if guide::ARMOUR.contains(&c) => c,
            "Quiver" | "Focus" | "Buckler" | "Targe" | "CrestShield" | "Shield" | "Sceptre" => "Weapon 2",
            _ => "Weapon 1",
        };
        if rarity == "MAGIC" && worn(slot).is_some_and(|x| ["RARE", "UNIQUE"].contains(&x.text("rareza"))) {
            let c = Card::new(T!("Mágico sin identificar"), DOUBT, vec![name, (T!("Lo que llevas es raro: casi nunca lo supera."), None)]);
            return Some(c.say(T!("Mágico sin identificar. Difícilmente mejora lo que llevas.")));
        }
        return Some(Card::new(T!("Identifícalo primero"), INFO, vec![name, (T!("Luego vuelve a copiarlo."), None)]));
    }
    let Some(r) = r.filter(|r| !r.yes("error") && !r.list("opciones").is_empty()) else {
        let mut lines = vec![name];
        if o.rarity == "UNIQUE" {
            lines.extend(of_unique(o).0);
        }
        return Some(Card::new(T!("No pude calcularlo"), DOUBT, lines));
    };
    let level = e.num("nivel");
    let goal = if level < 65.0 { 30.0 } else { 75.0 };
    let speed = |op: &Json| (op["despues"].num("EffectiveMovementSpeedMod") - op["antes"].num("EffectiveMovementSpeedMod")) * 100.0;
    let score = |op: &&Json| {
        let (a, d) = (&op["antes"], &op["despues"]);
        let mut t = op.num("dps") + 0.7 * op.num("ehp");
        for (k, _) in RESISTANCES {
            let (x, y) = (a.num(k).min(75.0), d.num(k).min(75.0));
            t += (y - x) * if x.min(y) < goal { 0.35 } else { 0.08 };
        }
        t + speed(op) * 0.8
    };
    let options = r.list("opciones");
    if let Some(same) = options.iter().find(|x| x.yes("mismo")) {
        // exactly the one you wear in that slot: there is nothing to compare
        let slot = same.text("hueco");
        let h = (options.len() > 1).then(|| slot_name(slot, true)).flatten().or_else(|| slot_name(slot, false)).unwrap_or("equipo");
        let t = T!("Es el que llevas puesto");
        let voice = format!("{t}.");
        let c = Card::new(t, INFO, vec![name, (T!("Lo llevas como {}", T!(h)), None)]).say(voice);
        return Some(Card { slot: slot.into(), case: "puesto", ..c });
    }
    let op = first_max(options.iter(), score)?;
    let (n, a, d, slot) = (score(&op), &op["antes"], &op["despues"], op.text("hueco"));
    let (dps, ehp) = (op.num("dps"), op.num("ehp"));
    let current = worn(slot);
    // (weight, text, good, voice)
    let mut changes: Vec<(f64, String, bool, String)> = vec![];
    for (v, what) in [(dps, T!("daño")), (ehp, T!("aguante"))] {
        if v.abs() >= 1.0 {
            changes.push((v.abs() * 1.5, format!("{} {what}", signed(v, "%")), v > 0.0, spoken(v, &what, true)));
        }
    }
    for (k, what) in RESISTANCES.iter().chain(&[("ChaosResist", "caos")]) {
        let v = d.num(k) - a.num(k);
        if v.abs() >= 1.0 {
            let text = T!("{} resistencia a {} (queda en {}%)", signed(v, "%"), T!(what), format!("{:.0}", d.num(k)));
            changes.push((v.abs() * 0.8, text, v > 0.0, spoken(v, &T!(&format!("{what}||resistencia")), false)));
        }
    }
    let v = speed(op);
    if v.abs() >= 1.0 {
        changes.push((v.abs() * 2.0, format!("{} {}", signed(v, "%"), T!("velocidad de movimiento")), v > 0.0, spoken(v, &T!("velocidad"), true)));
    }
    for (k, what, weight) in [("Life", T!("vida"), 0.1), ("Mana", T!("maná"), 0.03), ("Spirit", T!("espíritu"), 0.6)] {
        let v = d.num(k) - a.num(k);
        if v.abs() >= 1.0 {
            changes.push((v.abs() * weight, format!("{} {what}", signed(v, "")), v > 0.0, spoken(v, &what, false)));
        }
    }
    changes.sort_by(|x, y| y.0.total_cmp(&x.0));
    let mut warnings = vec![];
    for (k, what) in ATTRIBUTE {
        let need = format!("Req{k}");
        let (lack, before) = (d.num(&need) - d.num(k), a.num(&need) - a.num(k));
        if lack > 0.0 && lack > before {
            warnings.push(T!("Te faltaría {} de {}", format!("{lack:.0}"), T!(what)));
        }
    }
    if d.num("SpiritUnreserved") < 0.0 && a.num("SpiritUnreserved") >= 0.0 {
        warnings.push(T!("No te alcanzaría el espíritu para tus auras"));
    }
    let needs = o.requires.max(r.int("requiere"));
    let odd: Vec<String> = o.untranslated.iter().cloned().chain(data::texts(r.list("noCalcula"))).collect();
    let (small, big) = (dps.abs().min(ehp.abs()), dps.abs().max(ehp.abs()));
    let (mut case, mut title, mut color) = if changes.is_empty() && current.is_some_and(|c| c.text("base") == base) {
        ("igual", T!("Es igual al que llevas"), INFO)
    } else if needs as f64 > level.max(r.num("nivel")) {
        // your level now, even if the account is behind
        if n > 1.0 { ("espera", T!("Guárdalo para el nivel {}", needs), DOUBT) } else { ("no", T!("No te sirve"), BAD) }
    } else if !warnings.is_empty() && n > 1.0 {
        ("falta", T!("Es mejor, pero te falta algo"), DOUBT)
    } else if dps * ehp < 0.0 && small >= 5.0 && small > 0.5 * big {
        ("cambio", if dps > 0.0 { T!("Más daño, menos aguante") } else { T!("Más aguante, menos daño") }, DOUBT)
    } else if n > 4.0 {
        ("ponte", T!("Póntelo"), GOOD)
    } else if n > 1.0 {
        ("poco", T!("Es un poco mejor"), GOOD)
    } else if n > -1.0 {
        ("casi", T!("Da casi lo mismo"), DOUBT)
    } else {
        ("no", T!("No te sirve"), BAD)
    };
    let (mut end, mut lines) = (String::new(), vec![]);
    if rarity == "UNIQUE" {
        let v;
        (lines, end, v) = of_unique(o);
        if color == BAD {
            (case, title, color) = if o.unique.as_ref().is_some_and(|u| g.uniques.contains(u)) {
                ("guarda", T!("¡Guárdalo! Lo usa tu guía"), GOOD)
            } else if v >= 5.0 {
                ("vende", T!("No mejora, pero véndelo"), GOOD)
            } else {
                ("no", T!("No mejora lo que llevas"), DOUBT)
            };
        }
    } else if color == BAD || case == "casi" {
        let (t, voice, good) = destiny(o);
        end = voice;
        lines.push((t, Some(true)));
        if good == Some(true) {
            (case, title, color) = ("vende", T!("No te sirve, pero véndelo"), GOOD);
        } else {
            lines.extend(what_it_gives(o));
        }
    }
    let room = 2.max(6i64 - lines.len() as i64) as usize;
    lines.extend(changes.iter().take(room).map(|c| (c.1.clone(), Some(c.2))));
    lines.extend(warnings.iter().map(|x| (x.clone(), Some(false))));
    if let Some(first) = odd.first() {
        let first: String = first.chars().take(60).collect();
        lines.push((if odd.len() == 1 { T!("Sin contar 1 atributo: {}", first) } else { T!("Sin contar {} atributos: {}", odd.len(), first) }, None));
    }
    let how_many = if ["igual", "espera", "falta", "cambio", "ponte", "poco"].contains(&case) { 2 } else { 1 };
    let mut voice = vec![title.clone()];
    voice.extend(changes.iter().take(how_many).map(|c| c.3.clone()));
    voice.extend(warnings.first().cloned());
    voice.extend(Some(end).filter(|e| !e.is_empty()));
    let place = slot_name(slot, false).map(|s| T!(s)).unwrap_or_default();
    let wearing = current.map(|c| show(&c["nombre"])).filter(|n| !n.is_empty() && n != "null");
    let mut foot = T!("{}: cambiaría {}", capitalize(&place), wearing.clone().unwrap_or_else(|| T!("un hueco vacío")));
    if (case == "ponte" || case == "poco") && slot.starts_with("Ring") {
        voice.insert(1, T!("en el {}", place));
    }
    if slot.starts_with("Weapon") && options.len() > 1 {
        // you carry two weapons: which one to replace
        if color == BAD {
            foot = T!("Comparada con tus dos armas");
        } else {
            foot = T!("Ponla como {}, en lugar de {}", T!(slot_name(slot, true).unwrap_or("arma")), wearing.unwrap_or_else(|| T!("nada")));
            if ["ponte", "poco", "espera"].contains(&case) {
                voice.insert(1, foot.clone());
            }
            if let Some(x) = options.iter().find(|x| !std::ptr::eq(*x, op)) {
                lines.push((T!("En la otra mano: {} daño, {} aguante", signed(x.num("dps"), "%"), signed(x.num("ehp"), "%")), None));
            }
        }
    }
    let voice = voice.iter().map(|x| upper_first(x)).collect::<Vec<_>>().join(". ") + ".";
    Some(Card { slot: slot.into(), case, ..Card::new(title, color, lines).say(voice).foot(foot) })
}

// ---------------------------------------------------------------- the passive tree

/// Next passives of the guide, in order: (number, the way to which other one)
pub fn next_nodes(e: &Json, how_many: usize) -> Vec<(i64, String)> {
    let mut t = vec![];
    for p in e["guia"].list("pasos") {
        for i in p.list("ids") {
            t.push((data::as_int(i), node(p.text("nombre"), Some(p.int("id")))));
            if t.len() == how_many {
                return t;
            }
        }
    }
    t
}

/// What to put in that point: its name or, if it is an attribute, which one to choose.
pub fn what_to_put(i: i64, e: &Json, nodes: &Nodes) -> String {
    let n = nodes.get(&i).map(String::as_str).unwrap_or("");
    if n != "Attribute" {
        return node(n, Some(i));
    }
    let k = i.to_string();
    let of = |list: &str| e[list].get(&k).map(data::as_int).filter(|v| *v != 0);
    T!(ATTRIBUTES[of("atributosGuia").or_else(|| of("atributosLuego")).unwrap_or(0).clamp(0, 3) as usize])
}

/// What to type in the search box of the tree to see the next point: its name if there are few like it; if not, where it leads.
pub fn to_search(e: &Json, nodes: &Nodes) -> Option<String> {
    let (i, to) = next_nodes(e, 1).pop()?;
    let n = nodes.get(&i).map(String::as_str).unwrap_or("");
    Some(if n != "Attribute" && nodes.values().filter(|x| *x == n).count() <= 4 { node(n, Some(i)) } else { to })
}

pub fn ascendancy_title(n: i64) -> String {
    plural(n, "Tienes 1 punto de ascendencia", "Tienes {} puntos de ascendencia")
}

/// Where to put the ascendancy points.
pub fn of_ascendancy(n: i64, e: &Json) -> Card {
    let l: Vec<String> = e["guia"].list("ascendencia").iter().take(n.clamp(0, 2) as usize).map(|x| node(x.text("nombre"), Some(x.int("id")))).collect();
    let t = ascendancy_title(n);
    if l.is_empty() {
        let voice = format!("{t}.");
        return Card::new(t, INFO, vec![(T!("Tu guía no dice dónde ponerlos en esta etapa"), None)]).say(voice);
    }
    let voice = format!("{t}. {}.", T!("Pon {}", join(&l)));
    let lines = l.iter().enumerate().map(|(i, x)| (format!("{}. {x}", i + 1), Some(true))).collect();
    Card::new(t, GOOD, lines).say(voice).foot(T!("Están en el círculo de tu personaje"))
}

/// Where to put the n points you have.
pub fn of_points(n: i64, e: &Json, nodes: &Nodes, title: &str, voice: &str) -> Card {
    let foot = T!("Con el árbol abierto, {} te lo marca", key_of("puntos"));
    let n = n.max(1) as usize;
    let t = next_nodes(e, 3.max(n.min(5)));
    if t.is_empty() {
        return Card::new(title, INFO, vec![(T!("Ya tienes toda la ruta de esta etapa."), None)]).say(voice);
    }
    // in green the ones you can put now; the others, so that you know what comes
    let puts: Vec<String> = t.iter().map(|x| what_to_put(x.0, e, nodes)).collect();
    let lines = t
        .iter()
        .zip(&puts)
        .enumerate()
        .map(|(k, ((_, to), p))| (format!("{}. {p}", k + 1) + &if p != to { T!(", hacia {}", to) } else { String::new() }, (k < n).then_some(true)))
        .collect();
    let now = n.min(3).min(t.len());
    let mut parts: Vec<(&String, usize)> = vec![];
    for p in &puts[..now] {
        match parts.last_mut() {
            Some(x) if x.0 == p => x.1 += 1,
            _ => parts.push((p, 1)),
        }
    }
    let said = some(parts.iter().map(|(q, c)| q.to_string() + &if *c > 1 { T!(", {} veces", c) } else { String::new() }).collect());
    let to = &t[now - 1].1;
    let end = if puts[now - 1] != *to { T!(", hacia {}", to) } else { String::new() };
    Card::new(title, GOOD, lines).say(format!("{voice} {}", T!("Pon {}", said)).trim().to_string() + &end + ".").foot(foot)
}

pub fn points(n: i64) -> String {
    plural(n, "un punto", "{} puntos")
}

// ---------------------------------------------------------------- shortcuts

const QUESTIONS: [(&str, &str); 7] = [
    ("ahora", "¿qué hago ahora?"),
    ("puntos", "¿dónde pongo mi punto?"),
    ("gemas", "¿qué habilidades pongo?"),
    ("resumen", "¿cómo voy?"),
    ("ayuda", "ver estos atajos"),
    ("repetir", "repetir el último aviso"),
    ("silencio", "callar o activar la voz"),
];

/// The keys the player chose in the application.
pub fn shortcut(order: &str) -> Option<String> {
    let t = data::read_text(&data::path("datos/atajos.ini"))?;
    t.lines().filter_map(|l| l.trim().split_once('=')).filter(|l| l.0 == order).last().map(|l| l.1.to_string()).filter(|k| !k.is_empty())
}

/// The combination for that order, to name it in the texts.
pub fn key_of(order: &str) -> String {
    shortcut(order).unwrap_or_else(|| T!("el atajo"))
}

pub fn help() -> Card {
    let mut lines = vec![(format!("Ctrl+C:  {}", T!("¿me sirve este objeto? Si es de misión, a dónde va")), None)];
    lines.extend(QUESTIONS.iter().filter_map(|(o, q)| Some((format!("{}:  {}", shortcut(o)?, T!(q)), None))));
    lines.push((T!("Con el árbol abierto, {} te marca el punto; al tallar, {} te marca la gema", key_of("puntos"), key_of("gemas")), Some(true)));
    let c = Card::new(T!("Atajos del asistente"), INFO, lines).say(T!("Estos son los atajos."));
    Card { seconds: Some(15), ..c.foot(T!("Se cambian en el menú de la flecha, junto al reloj")) }
}

// ---------------------------------------------------------------- skills

/// The attributes named in a list of the engine ({} comes as [] when it is empty), in the usual order.
fn attributes(v: &Json) -> Vec<(&'static str, &'static str, &Json)> {
    ATTRIBUTE.iter().filter_map(|(k, n)| Some((*k, *n, v.as_object()?.get(*k)?))).collect()
}

/// The weapons that a skill asks for ("One Hand Mace, Two Hand Mace"), as they are called. Empty if almost any of them will do.
pub fn with_weapon(asks: &str) -> String {
    let name = |a: &str| guide::WEAPONS.iter().find(|w| w.0 == if a == "Quarterstaff" { "Warstaff" } else { a }).map(|w| T!(w.2));
    let l: Option<Vec<String>> = asks.split(", ").map(name).collect();
    l.map(|l| join_with(&l, &T!(" o "))).unwrap_or_default()
}

/// Where the gems come from while you level up, if they are not those of your build: so that nobody is confused when seeing others.
pub fn to_level_up(d: &Json) -> Option<Line> {
    let s = d.opt("subiendo").filter(|s| data::truthy(s))?;
    Some((T!("Son para subir de nivel, de «{}». Desde el {}, las de tu build", s.text("nombre"), show(&s["hasta"])), None))
}

/// What stops you from using that skill now, or None if you can put it. `voice`: 0 = in short; the whole sentence, with {} where the skill goes (1) or where several go (2).
pub fn why_not(x: &Json, d: &Json, voice: usize) -> Option<String> {
    let say = |short: String, one: String, several: String| Some([short, one, several].into_iter().nth(voice).unwrap());
    if x.text("dada") == "ascendencia" {
        let p = &x["punto"];
        let short = if p.yes("nombre") { T!("la da el punto {} de tu ascendencia", node(p.text("nombre"), Some(p.int("id")))) } else { T!("la da un punto de ascendencia") };
        return say(short, T!("{} la da un punto de ascendencia", "{}"), T!("{} las da un punto de ascendencia", "{}"));
    }
    if x.yes("dada") {
        let several = T!("{} no se tallan: las dan objetos u otras habilidades", "{}");
        return say(T!("no se talla: la da un objeto u otra habilidad"), T!("{} no se talla: la da un objeto u otra habilidad", "{}"), several);
    }
    if x.yes("pideNivel") {
        let n = show(&x["pideNivel"]);
        return say(T!("desde nivel {}", n), T!("{} podrás usarla desde nivel {}", "{}", n), T!("{} podrás usarlas desde nivel {}", "{}", n));
    }
    let at = attributes(&x["pideAt"]);
    if x.yes("pideAt") {
        return Some(if voice > 0 {
            T!("Para {} te falta {}", "{}", join(&at.iter().map(|a| T!(a.1)).collect::<Vec<_>>()))
        } else {
            join(&at.iter().map(|(k, n, v)| T!("falta {} ({}, tienes {})", T!(n), show(v), format!("{:.0}", d["atributos"].num(k)))).collect::<Vec<_>>())
        });
    }
    if x.yes("arma") {
        let with = with_weapon(x.text("con"));
        let short = if with.is_empty() { T!("no funciona con tu arma") } else { T!("no funciona con tu arma, pide {}", with) };
        return say(short, T!("{} no funciona con tu arma", "{}"), T!("{} no funcionan con tu arma", "{}"));
    }
    if x.yes("sinEspiritu") {
        return Some(if voice > 0 {
            T!("Para {} te falta {}", "{}", T!("espíritu"))
        } else {
            T!("falta espíritu (usa {}, te quedan {})", show(&x["espiritu"]), format!("{:.0}", x.num("quedan")))
        });
    }
    None
}

fn gem_of(x: &Json) -> String {
    gem(x.text("nombre"))
}

fn gems_of(l: &[&Json]) -> Vec<String> {
    l.iter().map(|x| gem_of(x)).collect()
}

fn mine(d: &Json) -> Vec<&Json> {
    d.list("guia").iter().filter(|x| x.yes("tengo")).collect()
}

/// What to put and in which order, what you have, what comes later and what you can remove.
pub fn my_skills(d: &Json, foot: Option<String>) -> Card {
    if d.list("guia").is_empty() {
        return Card::new(T!("Esta guía no trae habilidades"), INFO, vec![(T!("Prueba con otra guía en Mi guía y filtro."), None)]);
    }
    let have = mine(d);
    let (mut now, mut not) = (vec![], vec![]);
    for x in d.list("guia").iter().filter(|x| !x.yes("tengo")) {
        match why_not(x, d, 0) {
            None => now.push(x),
            Some(p) => not.push((x, p)),
        }
    }
    not.sort_by(|a, b| a.0.num("pideNivel").total_cmp(&b.0.num("pideNivel")));
    let (mut lines, mut voice): (Vec<Line>, Vec<String>) = (vec![], vec![]);
    if !have.is_empty() {
        lines.push((T!("Ya tienes: {}", some(gems_of(&have))), None));
    }
    for (n, x) in now.iter().enumerate() {
        let spirit = if x.yes("espiritu") { T!(" (usa {} de espíritu)", show(&x["espiritu"])) } else { String::new() };
        lines.push((T!("{}. Pon {}", n + 1, gem_of(x)) + &spirit, Some(true)));
    }
    for (n, (x, p)) in not.iter().enumerate() {
        lines.push((format!("{}. {}: {p}", now.len() + n + 1, gem_of(x)), Some(false)));
    }
    if !now.is_empty() {
        voice.push(T!("Pon {}||habilidad", join_with(&gems_of(&now[..now.len().min(3)]), &T!(" y después "))) + ".");
    } else if !not.is_empty() {
        voice.push(T!("Por ahora no puedes poner ninguna nueva."));
    } else {
        voice.push(T!("Tienes todas las habilidades de la guía."));
    }
    let mut reasons: Vec<(String, Vec<&Json>)> = vec![]; // the ones that fail for the same reason are said together
    for (x, _) in &not {
        let why = why_not(x, d, 2).unwrap_or_default();
        match reasons.iter_mut().find(|r| r.0 == why) {
            Some(r) => r.1.push(x),
            None => reasons.push((why, vec![x])),
        }
    }
    for (why, xs) in reasons.iter().take(3) {
        let l = gems_of(xs);
        let who = if l.len() < 3 { join(&l) } else { T!("{}, {} y otras", l[0], l[1]) };
        let one = why_not(xs[0], d, 1).unwrap_or_default();
        voice.push(fill(if l.len() > 1 { why } else { &one }, &[&who]) + ".");
    }
    let (keep, remove): (Vec<&Json>, Vec<&Json>) = d.list("sobran").iter().partition(|x| x.yes("luego"));
    if !remove.is_empty() {
        let l = gems_of(&remove);
        voice.push(T!("Ya puedes quitar {}.", join(&l[..l.len().min(4)])));
        lines.push((T!("Ya no necesitas: {}", some(l)), None));
        if let Some((x, _)) = not.iter().find(|(x, _)| x.yes("pideNivel") && !x.yes("espiritu") && !x.yes("dada")) {
            lines.push((T!("Si te sirven, déjalas hasta tener {}", gem_of(x)), None));
        }
    }
    if !keep.is_empty() {
        lines.push((T!("Guarda para después: {}", some(keep.iter().map(|x| T!("{} (nivel {})", gem_of(x), show(&x["luego"]))).collect())), None));
    }
    if let Some(l) = d.opt("luego").filter(|l| data::truthy(l)) {
        lines.push((T!("Desde nivel {}: {}", show(&l["desde"]), some(l.list("nuevas").iter().take(5).map(|x| gem(&show(x))).collect())), None));
    }
    lines.extend(to_level_up(d));
    let foot = foot.unwrap_or_else(|| T!("{} otra vez: nivel de tus gemas", shortcut("gemas").unwrap_or_else(|| T!("Pídelo"))));
    Card::new(T!("1 de 3: tus habilidades a nivel {}", show(&d["nivel"])), INFO, lines).say(voice.join(" ")).foot(foot).lasting(14, 4)
}

/// Something you already have, even if your account does not show it yet: seen in the cutting window, or the marked gem you clicked.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Support { skill: String, support: String },
    Skill { skill: String, level: i64 },
}

pub fn with_done(d: &Json, done: &[(f64, Done)]) -> Json {
    let mut d = d.clone();
    if done.is_empty() || d.list("guia").is_empty() {
        return d;
    }
    for (_, h) in done {
        let name = match h {
            Done::Support { skill, .. } | Done::Skill { skill, .. } => skill,
        };
        let x = d["guia"].as_array_mut().and_then(|l| l.iter_mut().find(|x| x.text("nombre") == name));
        match h {
            Done::Support { support, .. } => {
                let Some(x) = x else { continue };
                let left = x.list("faltan").iter().position(|k| k == support);
                if let Some(i) = left {
                    x["faltan"].as_array_mut().unwrap().remove(i);
                    x["puestos"] = (x.int("puestos") + 1).into();
                    if x.int("sitio") > 0 {
                        x["sitio"] = (x.int("sitio") - 1).into();
                    }
                }
                if let Some(l) = x["cambia"].as_array_mut() {
                    l.retain(|p| p[1] != *support);
                }
            }
            Done::Skill { level, .. } => {
                if let Some(x) = x {
                    let level = x.int("nivel").max(*level); // your account can be behind, but a level never goes down
                    x["nivel"] = level.into();
                    x["tengo"] = true.into();
                    let up = x.int("sube");
                    let o = x.as_object_mut().unwrap();
                    o.entry("puestos").or_insert(0.into());
                    if up != 0 && up <= level {
                        o.shift_remove("sube");
                    }
                }
                if d.list("inicio").iter().any(|i| i.text("nombre") == name) {
                    d["inicio"] = Json::Array(vec![]); // you already have one to begin with
                }
            }
        }
    }
    d
}

/// High level guide: while you do not have its main skill, one to level up with that uses your weapon and is like the build.
/// `fits`: whether this uncut gem is enough for that skill. -> [(name, why)]
pub fn to_begin(d: &Json, cat: &Catalog, fits: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let g = guide::active();
    let main: Vec<&str> = g.d.list("principales").iter().take(2).filter_map(Json::as_str).collect();
    if mine(d).iter().any(|x| main.contains(&x.text("nombre"))) {
        return vec![];
    }
    let ok = |n: &str| cat.get(n).is_some_and(|c| !c.1 && !c.2) && fits(n);
    let why = |x: &Json| if x.yes("ahora") { T!("usa tu arma de ahora") } else { T!("usa el arma de tu guía") };
    d.list("inicio").iter().filter(|x| ok(x.text("nombre"))).map(|x| (x.text("nombre").to_string(), why(x))).collect()
}

/// An uncut gem you copied: "Uncut Skill Gem (Level 9)" -> ("Skill", 9)
pub fn uncut(name: &str) -> Option<(&str, i64)> {
    let rest = name.strip_prefix("Uncut ")?;
    let kind = ["Skill", "Spirit", "Support"].into_iter().find(|k| rest.strip_prefix(k).is_some_and(|r| r.starts_with(" Gem")))?;
    let level = rest[kind.len() + 4..].strip_prefix(" (Level ").and_then(|r| r[..r.find(')')?].parse().ok()).filter(|n| *n != 0);
    Some((kind, level.unwrap_or(99)))
}

/// Of the supports that a skill lacks: (the ones that already fit, the ones that need another open slot). Without free slots, only the one that
/// replaces another fits, or the one that takes the place of one the guide does not ask for. `full`: what the window shows; if not, what your account says.
pub fn fitting(x: &Json, asks: &[String], full: Option<bool>) -> (Vec<String>, Vec<String>) {
    if !full.unwrap_or_else(|| x.opt("sitio").map(crate::data::as_int) == Some(0)) {
        return (asks.to_vec(), vec![]);
    }
    let swaps: Vec<String> = x.list("cambia").iter().map(|c| show(&c[1])).collect();
    let spare = asks.iter().filter(|k| !swaps.contains(k)).take(x.list("quita").len());
    let fit: Vec<&String> = swaps.iter().chain(spare).collect();
    asks.iter().cloned().partition(|k| fit.contains(&k))
}

/// What is best to use it for.
pub fn of_uncut(kind: &str, level: i64, d: &Json, cat: &Catalog) -> Option<Card> {
    let tier = |n: &str| cat.get(n).map(|c| c.0);
    let (mut new, mut up): (Vec<Line>, Vec<Line>) = (vec![], vec![]);
    let (mut voice, mut later, mut no_room) = (vec![], vec![], vec![]);
    let foot = T!("Clic derecho en ella y {}: te marco cuál elegir", key_of("gemas"));
    let serves = |what: String| T!("Te sirve: {}", what) + ".";
    if kind == "Support" {
        for x in mine(d) {
            let l: Vec<String> = x
                .list("faltan")
                .iter()
                .chain(x.list("cambia").iter().map(|c| &c[1]))
                .map(show)
                .filter(|k| tier(k).unwrap_or(99) <= level)
                .collect();
            let (now, not) = fitting(x, &l, None);
            let names = |l: &[String]| l.iter().map(|k| gem(k)).collect::<Vec<_>>();
            if let Some(first) = now.first() {
                voice.push(serves(T!("{} para {}", gem(first), gem_of(x))));
                new.push((T!("Para {}: {}", gem_of(x), some(names(&now))), Some(true)));
            }
            if let Some(first) = not.first() {
                no_room.push(format!("{} {}", serves(T!("{} para {}", gem(first), gem_of(x))), T!("Pero no le quedan huecos libres.")));
                up.push((T!("Para {}, si le abres un hueco: {}", gem_of(x), some(names(&not))), None));
            }
        }
    } else {
        for x in d.list("guia") {
            let Some(&(needs, _, spirit)) = cat.get(x.text("nombre")) else { continue };
            if spirit != (kind == "Spirit") || x.yes("dada") {
                continue;
            }
            let have = x.yes("tengo");
            if !have && needs <= level && why_not(x, d, 0).is_none() {
                new.push((T!("Nueva: {}", gem_of(x)), Some(true)));
                voice.insert(0, serves(gem_of(x)));
            } else if x.yes("sube") && level > x.int("nivel") {
                up.push((T!("Sube {}: de {} a {}", gem_of(x), show(&x["nivel"]), x.int("sube").min(level)), Some(true)));
                voice.push(serves(T!("para subir {}", gem_of(x))));
            } else if !have && needs <= level && !x.yes("arma") {
                later.push(x); // if your weapon cannot use it, there is no point in keeping it
            }
        }
    }
    let mut lines = [new, up].concat();
    if lines.is_empty() && kind == "Skill" {
        let l = to_begin(d, cat, |n| tier(n).is_some_and(|t| t <= level));
        if !l.is_empty() {
            let mut lines = vec![(T!("Tu guía empieza con habilidades de más nivel"), None)];
            lines.extend(l.iter().take(3).enumerate().map(|(i, (n, p))| (format!("{}. {}: {p}", i + 1, gem(n)), Some(true))));
            lines.extend(later.first().map(|x| (T!("Más adelante: {}, {}", gem_of(x), why_not(x, d, 0).unwrap_or_default()), None)));
            return Some(Card::new(T!("Te sirve para empezar"), GOOD, lines).say(T!("Te sirve para empezar: {}.", gem(&l[0].0))).foot(foot));
        }
    }
    if lines.is_empty() {
        let x = later.first()?; // it is no use for anything in the guide: better to say nothing
        let line = T!("Para {}: {}", gem_of(x), why_not(x, d, 0).unwrap_or_default());
        return Some(Card::new(T!("Guárdala"), DOUBT, vec![(line, None)]).say(T!("Guárdala para {}.", gem_of(x))));
    }
    lines.truncate(6);
    voice.append(&mut no_room);
    Some(Card::new(T!("Te sirve para tallar"), GOOD, lines).say(voice.remove(0)).foot(foot))
}

/// Second page: the level each gem should have now, in the order of the guide.
pub fn my_levels(d: &Json) -> Card {
    let have = mine(d);
    let up: Vec<&Json> = have.iter().copied().filter(|x| x.yes("sube")).collect();
    let held: Vec<&Json> = have.iter().copied().filter(|x| x.yes("maximo")).collect();
    let mut lines: Vec<Line> = vec![];
    if d.yes("gema") {
        lines.push((T!("Con tu nivel puedes usar gemas hasta nivel {}", show(&d["gema"])), None));
    }
    for (n, x) in up.iter().enumerate() {
        let fixed = if x.yes("fija") { T!(", como dice la guía") } else { String::new() };
        lines.push((T!("{}. Sube {}: de {} a {}", n + 1, gem_of(x), show(&x["nivel"]), show(&x["sube"])) + &fixed, Some(true)));
    }
    let mut same: Vec<((String, String), Vec<String>)> = vec![]; // one line for each requirement, not for each gem
    for x in &held {
        let have = |k: &str| format!("{:.0}", d["atributos"].num(k));
        // in the order the engine gives them
        let at = x["frena"].as_object().into_iter().flatten().map(|(k, q)| T!("{} de {} (tienes {})", show(q), attribute(k), have(k))).collect::<Vec<_>>();
        let key = (show(&x["maximo"]), join(&at));
        match same.iter_mut().find(|s| s.0 == key) {
            Some(s) => s.1.push(gem_of(x)),
            None => same.push((key, vec![gem_of(x)])),
        }
    }
    lines.extend(same.into_iter().map(|((m, at), l)| (T!("Para nivel {} necesitas {}: {}", m, at, some(l)), Some(false))));
    let fine: Vec<&Json> = have.iter().copied().filter(|x| !up.contains(x) && !held.contains(x)).collect();
    if !fine.is_empty() {
        lines.push((T!("Al día: {}", some(gems_of(&fine))), None));
    }
    if d.yes("proxima") {
        lines.push((T!("Próxima subida: gemas nivel {}, cuando llegues a nivel {}", d.int("gema") + 1, show(&d["proxima"])), None));
    }
    let mut voice = vec![];
    if !up.is_empty() {
        voice.push(T!("Sube {}.", join(&up.iter().take(3).map(|x| T!("{} a nivel {}", gem_of(x), show(&x["sube"]))).collect::<Vec<_>>())));
        if up.len() > 3 {
            voice.push(T!("Y {} más.", up.len() - 3));
        }
    } else {
        voice.push(if !have.is_empty() && held.is_empty() { T!("Tus gemas están al día.") } else { T!("No puedes subir ninguna gema ahora.") });
    }
    if let Some(x) = held.first() {
        let who: Vec<String> = x["frena"].as_object().into_iter().flatten().map(|(k, _)| attribute(k)).collect();
        voice.push(T!("A {} la frena {}.", gem_of(x), join(&who)));
    }
    if d.yes("proxima") {
        voice.push(T!("La próxima subida llega en el nivel {}.", show(&d["proxima"])));
    }
    let c = Card::new(T!("2 de 3: nivel de tus gemas"), INFO, lines).say(voice.join(" "));
    c.foot(T!("Se suben con gemas sin tallar de ese nivel. Otra vez: gemas de asistencia")).lasting(14, 4)
}

fn attribute(k: &str) -> String {
    ATTRIBUTE.iter().find(|a| a.0 == k).map(|a| T!(a.1)).unwrap_or_default()
}

/// Third page: what to change inside each skill you already have.
pub fn my_supports(d: &Json) -> Card {
    let (mut lines, mut left): (Vec<Line>, Vec<String>) = (vec![], vec![]);
    for x in mine(d) {
        let mut p: Vec<String> = x.list("cambia").iter().map(|c| T!("cambia {} por {}", gem(&show(&c[0])), gem(&show(&c[1])))).collect();
        let missing: Vec<String> = x.list("faltan").iter().map(show).collect();
        let (now, not) = fitting(x, &missing, None);
        let names = |l: &[String]| some(l.iter().map(|k| gem(k)).collect());
        if !now.is_empty() {
            p.push(T!("pon {}", names(&now)));
        }
        if x.yes("quita") && !missing.is_empty() {
            p.push(T!("quita {}", names(&x.list("quita").iter().map(show).collect::<Vec<_>>())));
        }
        if !not.is_empty() {
            p.push(T!("ábrele un hueco y pon {}", names(&not)));
        }
        if !p.is_empty() {
            lines.push((format!("{}: {}", gem_of(x), p.join("; ")), None));
            left.push(gem_of(x));
        }
    }
    let mut lineage: Vec<String> = vec![];
    for k in mine(d).iter().flat_map(|x| x.list("linaje")).map(show) {
        if !lineage.contains(&k) {
            lineage.push(k);
        }
    }
    let voice = if !left.is_empty() {
        T!("Te faltan gemas de asistencia en {}.", join(&left[..left.len().min(4)]))
    } else if !lineage.is_empty() {
        T!("Solo te faltan gemas que no se tallan.")
    } else {
        T!("Tus gemas de asistencia están como pide la guía.")
    };
    if !lineage.is_empty() {
        lines.push((T!("No se tallan, caen o se compran: {}", some(lineage.iter().map(|k| gem(k)).collect())), None));
    }
    if lines.is_empty() {
        lines.push((T!("Todo está como pide la guía."), Some(true)));
    }
    Card::new(T!("3 de 3: gemas de asistencia"), INFO, lines).say(voice).foot(T!("Cada una, solo si ya tienes esa gema")).lasting(16, 4)
}

/// The guide moved on to another step.
pub fn of_gems(d: &Json) -> Option<Card> {
    if d.list("guia").iter().all(|x| x.yes("tengo")) {
        return None;
    }
    let mut c = my_skills(d, None);
    c.title = T!("La guía cambia de habilidades");
    c.voice = format!("{}. {}", c.title, c.voice);
    Some(c)
}

// ---------------------------------------------------------------- how you are doing

/// Your resistances below what is safe, the lowest first: (value, name)
fn low_resistances(e: &Json) -> Vec<(f64, &'static str)> {
    let goal = if e.num("nivel") < 65.0 { 30.0 } else { 75.0 };
    let mut l: Vec<(f64, &str)> = RESISTANCES.iter().map(|(k, n)| (e["stats"].num(k), *n)).filter(|x| x.0 < goal).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
    l
}

pub fn summary(e: &Json, free: i64, sheet: Option<&Sheet>) -> Card {
    let (s, g, low) = (&e["stats"], &e["guia"], low_resistances(e));
    let damage = thousands(s.num("CombinedDPS"));
    let mut lines = vec![
        (T!("Daño {}, vida {}, evasión {}%", damage, format!("{:.0}", s.num("Life")), format!("{:.0}", s.num("EvadeChance"))), None),
        (T!("Resistencias: {}", some(RESISTANCES.iter().map(|(k, n)| format!("{} {:.0}%", T!(n), s.num(k))).collect())), Some(low.is_empty())),
        (T!("Árbol: {} de {} puntos de la guía", show(&g["hechos"]), show(&g["total"])), None),
    ];
    if free != 0 {
        lines.push((T!("Tienes {} sin usar", points(free)), Some(false)));
    }
    if let Some(f) = sheet {
        let l = missing_rewards(f, e);
        if !l.is_empty() || f.act > 1 {
            let t = if l.is_empty() {
                T!("Premios permanentes de la campaña: al día")
            } else {
                plural(l.len() as i64, "Te falta un premio permanente de la campaña", "Te faltan {} premios permanentes de la campaña")
            };
            lines.push((t, Some(l.is_empty())));
            lines.extend(l.iter().take(3).map(|(k, _)| (reward(k, f.zone.as_deref().unwrap_or("")), None)));
        }
    }
    let mut voice = vec![match low.first() {
        Some((v, n)) => T!("Lo más urgente: resistencia a {}, la tienes en {}.", T!(n), with_sign(*v)),
        None => T!("Vas bien de resistencias."),
    }];
    if free != 0 {
        voice.push(T!("Y tienes {} sin usar.", points(free)));
    }
    Card::new(T!("Nivel {}: así vas", show(&e["nivel"])), INFO, lines).say(voice.join(" "))
}

/// 12345.6 -> "12.346" or "12,346"
fn thousands(v: f64) -> String {
    let n = format!("{:.0}", v.abs());
    let mark = if lang::spanish() { '.' } else { ',' };
    let mut r = String::from(if v < 0.0 { "-" } else { "" });
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i) % 3 == 0 {
            r.push(mark);
        }
        r.push(c);
    }
    r
}

pub fn of_start(e: &Json) -> Card {
    // in act 1 there is no penalty yet: talking about resistances there only confuses
    let act = e.int("acto").max(1);
    let low = if act > 1 || e.num("nivel") >= 15.0 { low_resistances(e) } else { vec![] };
    let mut lines: Vec<Line> = low.iter().map(|(v, n)| (T!("Resistencia a {}: {}%", T!(n), format!("{v:.0}")), Some(false))).collect();
    lines.extend(next_nodes(e, 1).first().map(|t| (T!("Vas hacia {}", t.1), None)));
    let title = T!("Asistente listo");
    let mut voice = format!("{title}.");
    if let Some((v, n)) = low.first() {
        voice += &format!(" {}", T!("Lo más urgente: sube la resistencia a {}, la tienes en {}.", T!(n), with_sign(*v)));
    }
    Card::new(title, INFO, lines).say(voice).foot(T!("{}: ver todos los atajos", shortcut("ayuda").unwrap_or_else(|| T!("Menú de la flecha"))))
}

fn ago(t: f64) -> String {
    match ((data::now() - t) / 3600.0).round_ties_even() as i64 {
        ..2 => T!("de hace un rato"),
        h @ 2..48 => T!("de hace {} horas", h),
        h => T!("de hace {} días", (h as f64 / 24.0).round_ties_even()),
    }
}

/// The session of your account lasts 7 days. Without it, what you wear and the points you put cannot be seen.
pub fn unlinked(read: f64) -> Card {
    let mut lines = vec![(T!("No puedo ver lo que llevas puesto ahora"), Some(false)), (T!("Clic derecho en mi icono, junto al reloj: Conectar mi cuenta"), None)];
    let mut voice = T!("Falta conectar tu cuenta.");
    if read != 0.0 {
        lines.insert(1, (T!("Uso tus datos {}", ago(read)), None));
        voice += &format!(" {}", T!("Mientras tanto uso tus datos {}.", ago(read)));
    }
    Card::new(T!("Falta conectar tu cuenta"), DOUBT, lines).say(voice).foot(T!("Hay que conectarla cada 7 días"))
}

/// Your account is connected, but your character could not be read yet, not even once.
pub fn unread() -> Card {
    let t = T!("Todavía no pude leer tu personaje");
    Card::new(t.clone(), DOUBT, vec![(T!("Lo intento otra vez cuando vuelvas al pueblo"), None)]).say(format!("{t}."))
}

pub fn linked() -> Card {
    Card::new(T!("Cuenta conectada"), GOOD, vec![(T!("Ya veo lo que llevas puesto ahora"), Some(true))])
}

/// For an item, when your account is not connected.
pub fn without_account(read: f64) -> Line {
    let known = read != 0.0;
    (if known { T!("Sin tu cuenta conectada: comparo con tu equipo {}", ago(read)) } else { T!("Sin tu cuenta conectada no sé qué llevas puesto") }, None)
}

// ---------------------------------------------------------------- the campaign

/// What the game log tells about one character.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: Option<String>,
    pub level: Option<i64>,
    pub class: Option<String>,
    pub zone: Option<String>,
    pub zone_level: Option<i64>,
    /// First time this character steps on the zone.
    pub new: bool,
    pub act: i64,
    pub visited: Vec<String>,
    pub entries: i64,
    pub free: i64,
    /// Passive points given by quests: where you were and how many zones you had visited.
    pub books: Vec<(Option<String>, usize)>,
    /// Passives you put lately: (when, internal name)
    pub allocated: Vec<(f64, String)>,
}

struct Campaign {
    keys: Vec<String>,
    zones: Json,
}

static CAMPAIGN: LazyLock<Campaign> = LazyLock::new(|| {
    let zones = data::read_json(&data::path("datos/campana.json")).unwrap_or_default();
    Campaign { keys: zones.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default(), zones }
});

/// Quest items: where each one goes and what to do with it.
static QUESTS: LazyLock<Json> = LazyLock::new(|| data::read_json(&data::path("datos/misiones.json")).unwrap_or_default());

/// The zones, characters and places that the texts of the campaign name: (in Spanish, in English).
static NAMES: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let more = data::read_json(&data::path("datos/nombres.json")).unwrap_or_default();
    let zones = CAMPAIGN.keys.iter().map(|k| (zone(k).text("nombre").to_string(), zone(k).text("en").to_string()));
    zones.chain(more.as_array().into_iter().flatten().map(|n| (show(&n[0]), show(&n[1])))).collect()
});

/// The same of the quest items.
fn quest_items() -> impl Iterator<Item = (String, String)> {
    QUESTS.as_array().into_iter().flatten().flat_map(|g| g.list("objetos")).map(|n| (show(&n[0]), show(&n[1])))
}

fn zone(k: &str) -> &'static Json {
    &CAMPAIGN.zones[k]
}

/// To find those names in a text.
struct Finder {
    search: Regex,
    /// Name without its article, in lower case -> (name in the other language, whether one of the two brings its own article, option of the game it depends on)
    other: HashMap<String, (String, bool, &'static str)>,
}

fn finder(spanish: bool) -> Finder {
    let bare = |n: &str| ["El ", "La ", "Los ", "Las ", "The "].iter().find_map(|a| n.strip_prefix(a)).map(str::to_string);
    let places = NAMES.iter().cloned().map(|n| (n, "language"));
    let (mut names, mut other) = (vec![], HashMap::new());
    for ((es, en), option) in places.chain(quest_items().map(|n| (n, "show_english_item_names"))) {
        let (mine, theirs) = if spanish { (es, en) } else { (en, es) };
        let own_article = bare(&mine).is_some() || bare(&theirs).is_some();
        let name = bare(&mine).unwrap_or(mine);
        other.insert(name.to_lowercase(), (theirs, own_article, option));
        names.push(name);
    }
    names.sort_by_key(|n| std::cmp::Reverse(chars(n)));
    // in Spanish the first letter can be in lower case: "busca el camino del luto"
    let any_case = |n: &String| {
        let c = n.chars().next().unwrap_or(' ');
        format!("[{}{}]{}", c.to_lowercase(), c.to_uppercase(), regex::escape(&n[c.len_utf8()..]))
    };
    let names: Vec<String> = names.iter().map(|n| if spanish { any_case(n) } else { regex::escape(n) }).collect();
    let article = if spanish { "al|del|[Ee]l|[Ll]a|[Ll]os|[Ll]as" } else { "[Tt]he" };
    Finder { search: Regex::new(&format!(r"\b(?:({article}) )?({})\b", names.join("|"))).unwrap(), other }
}

/// A text of the campaign with each zone, character, place and item as your game shows it: it can be in another language than the application.
fn as_in_game(t: String) -> String {
    static FINDERS: [LazyLock<Finder>; 2] = [LazyLock::new(|| finder(false)), LazyLock::new(|| finder(true))];
    let spanish = lang::spanish();
    let foreign: Vec<&str> = ["language", "show_english_item_names"].into_iter().filter(|o| lang::GAME.english(o) == spanish).collect();
    if foreign.is_empty() {
        return t;
    }
    let f = &*FINDERS[spanish as usize];
    let change = |m: &regex::Captures| {
        let (name, own_article, option) = &f.other[&m[2].to_lowercase()];
        match m.get(1).map(|a| a.as_str()) {
            _ if !foreign.contains(option) => m[0].to_string(),
            Some(a) if !own_article => format!("{a} {name}"),
            // if one of the two names brings its article, the one of the sentence is left over: "al bosque singular" -> "a The Grelwood"
            Some("al") => format!("a {name}"),
            Some("del") => format!("de {name}"),
            _ => name.clone(),
        }
    };
    f.search.replace_all(&t, change).into_owned()
}

/// "G4_3" -> 4
fn act_of(k: &str) -> Option<i64> {
    k.strip_prefix('G')?.chars().next()?.to_digit(10).map(i64::from)
}

/// The zone as your game calls it.
pub fn place(k: &str) -> String {
    zone(k).text(if lang::GAME.english("language") { "en" } else { "nombre" }).to_string()
}

/// Its name and, if it is not in the act you are in, which act it belongs to.
fn place_from(k: &str, here: &str) -> String {
    if act_of(k) == act_of(here) { place(k) } else { T!("{} (acto {})", place(k), act_of(k).unwrap_or(0)) }
}

/// The name that the map of the game shows when you get close to that spot. `d`: what campana.json or misiones.json say.
fn on_map(d: &Json, which: &str) -> Option<String> {
    d.opt(which).map(|m| show(&m[lang::GAME.english("language") as usize]))
}

fn with_map(text: String, m: Option<&String>) -> String {
    if let Some(m) = m { T!("{} (en el mapa: {})", text, m) } else { text }
}

fn map_foot(named: bool, other: &str) -> String {
    T!(if named { "Los nombres del mapa salen cuando estás cerca" } else { other })
}

fn been(k: &str, visited: &[String]) -> bool {
    visited.iter().any(|v| v == k)
}

/// Whether you already went beyond that zone.
pub fn passed(k: &str, visited: &[String]) -> bool {
    zone(k).list("hacia").iter().any(|x| been(x.as_str().unwrap_or(""), visited))
}

/// Where the story is: the last zone you stepped on without having gone beyond it.
fn story_at(visited: &[String]) -> Option<&str> {
    let act = visited.iter().filter(|k| zone(k).yes("sigue")).map(|k| act_of(k)).max()?;
    let mut last = visited.iter().rev().filter(|k| zone(k).yes("sigue") && act_of(k) == act).map(String::as_str);
    last.clone().find(|k| !passed(k, visited)).or_else(|| last.next())
}

/// Where to go once you finish that zone. When the order is free (the islands, the relics), what you have not visited yet.
fn next_from(k: &str, visited: &[String]) -> String {
    let free = &zone(k)["faltan"];
    let unseen = |chain: &Json| chain.as_array()?.iter().filter_map(Json::as_str).find(|x| !been(x, visited)).map(place);
    let left: Vec<String> = free[1].as_array().into_iter().flatten().filter_map(unseen).collect();
    as_in_game(if left.is_empty() { T!(zone(k).text("sigue")) } else { T!(free[0].as_str().unwrap_or(""), join_with(&left, &T!(" o "))) })
}

fn story(at: &str, here: &str, visited: &[String]) -> String {
    T!("La historia va en {}. Si ya terminaste ahí, ve a {}", place_from(at, here), next_from(at, visited))
}

fn reward_text(k: &str) -> String {
    let z = zone(k);
    guide::active().choice(&as_in_game(T!(z.text(if z.yes("falta") { "falta" } else { "extra" }))))
}

/// What to do in a zone. `lacks`: if you already left it behind, whether its reward is missing.
/// `tell`: you asked, so the voice also says where the story is if it is not here any more.
pub fn of_zone(k: &str, visited: &[String], lacks: Option<bool>, tell: bool) -> Option<Card> {
    let z = zone(k);
    let what = as_in_game(T!(z.opt("haz")?.as_str()?));
    let (mut goal, mut prize) = (on_map(z, "mapa"), on_map(z, "mapa_extra"));
    let (mut lines, mut voice): (Vec<Line>, String) = (vec![], format!("{}.", place(k)));
    let color = match lacks {
        None => {
            voice += &format!(" {what}.");
            lines.push((with_map(what, goal.as_ref()), None));
            if z.yes("extra") {
                let extra = guide::active().choice(&as_in_game(T!(z.text("extra"))));
                voice += &format!(" {}", T!("Ojo con el premio: {}.", extra));
                lines.push((with_map(T!("Premio: {}", extra), prize.as_ref().filter(|_| prize != goal)), Some(true)));
            }
            INFO
        }
        Some(true) => {
            let t = T!("Te falta aquí: {}", reward_text(k));
            voice += &format!(" {t}.");
            lines.push((with_map(t, prize.as_ref()), Some(false)));
            goal = None;
            DOUBT
        }
        Some(false) => {
            let t = T!("Ya tienes el premio de aquí");
            voice += &format!(" {t}.");
            lines.push((t, Some(true)));
            (goal, prize) = (None, None);
            GOOD
        }
    };
    if let Some(m) = &prize {
        voice += &format!(" {}", T!("En el mapa se llama {}.", m));
    }
    let at = story_at(visited);
    if z.yes("sigue") && (!passed(k, visited) || at.is_some_and(|p| z.list("hacia").iter().any(|x| x == p))) {
        lines.push((T!("Después: {}", next_from(k, visited)), None));
    } else if let Some(p) = at {
        let t = story(p, k, visited);
        if tell {
            voice += &format!(" {t}.");
        }
        lines.push((t, None));
    }
    Some(Card::new(place(k), color, lines).say(voice).foot(map_foot(goal.or(prize).is_some(), "Guía de campaña")))
}

/// Some zones have variants (G2_8 and G2_8a): they are the same one.
fn same_zone(z: &str) -> &str {
    let b = z.strip_suffix(['a', 'b', 's']).unwrap_or(z);
    if zone(b).is_object() { b } else { z }
}

fn gives_points(k: &str) -> bool {
    zone(k).get("puntos").is_some()
}

/// Zones that give passive points and already gave them: the log notes each reward and where you were.
fn collected(f: &Sheet) -> HashSet<String> {
    let mut done: HashSet<String> = HashSet::new();
    for (z, until) in &f.books {
        let z = same_zone(z.as_deref().unwrap_or(""));
        if gives_points(z) && !done.contains(z) {
            done.insert(z.into());
            continue;
        }
        let act = |k: &str| k.chars().take(2).collect::<String>();
        let c: Vec<&str> = f.visited[..(*until).min(f.visited.len())]
            .iter()
            .rev()
            .map(|k| same_zone(k))
            .filter(|k| gives_points(k) && !done.contains(*k) && act(k) == act(z))
            .collect();
        // handed over in town: the last one that is collected there
        if let Some(k) = c.iter().find(|k| zone(k).text("puntos") != "aqui").or(c.first()) {
            done.insert(k.to_string());
        }
    }
    done
}

/// Permanent rewards of the campaign that you could already have and do not: [(zone, whether it was left in a previous act)].
/// Your account tells about the passives; the log, about the points (and only if it saw the character from the beginning).
pub fn missing_rewards(f: &Sheet, e: &Json) -> Vec<(String, bool)> {
    let here = same_zone(f.zone.as_deref().unwrap_or(""));
    let visited: HashSet<&str> = f.visited.iter().map(|z| same_zone(z)).collect();
    let have: HashSet<i64> = e.list("asignados").iter().map(data::as_int).collect();
    let done = collected(f);
    let giving = visited.iter().filter(|k| gives_points(k)).count() as i64;
    let spent = e.opt("gastados").unwrap_or(&e["puntos"]);
    let books = (data::as_int(spent) + f.free - (e.int("nivel") - 1)).div_euclid(2); // how many your own points tell
    let counts = visited.contains("G1_1") && books < giving;
    let mut r: Vec<(String, bool)> = vec![];
    for k in &CAMPAIGN.keys {
        let Some(act) = act_of(k) else { continue };
        let z = zone(k);
        if act > f.act || k == here || (z.get("nodos").is_none() && !gives_points(k)) {
            continue;
        }
        let before = act < f.act;
        if !visited.contains(k.as_str()) && !before {
            continue; // of this act and not visited: you will get there
        }
        let lacks_nodes = z.list("nodos").iter().any(|n| !have.contains(&data::as_int(n)));
        if lacks_nodes || gives_points(k) && counts && !done.contains(k) {
            r.push((k.clone(), before));
        }
    }
    r.sort_by_key(|x| !x.1);
    r
}

/// Whether the permanent reward of that zone is missing, or None if it has none or it cannot be known.
pub fn lacks_reward(k: &str, f: &Sheet, e: &Json) -> Option<bool> {
    let k = same_zone(k);
    if zone(k).get("nodos").is_none() && !gives_points(k) {
        return None;
    }
    if missing_rewards(&Sheet { zone: None, ..f.clone() }, e).iter().any(|x| x.0 == k) {
        return Some(true);
    }
    (!gives_points(k) || been("G1_1", &f.visited)).then_some(false)
}

/// Where it is, seen from the zone you are in, and what to do there to have it.
pub fn reward(k: &str, here: &str) -> String {
    format!("{}: {}", place_from(k, here), reward_text(k))
}

fn rewards_title(n: i64) -> String {
    plural(n, "Te falta un premio de antes", "Te faltan {} premios de antes")
}

/// For the voice: how many are missing and, if they are few, where.
fn rewards_said(l: &[(String, bool)]) -> String {
    let t = rewards_title(l.len() as i64);
    if l.len() <= 3 { T!("{}, en {}.", t, join(&l.iter().map(|x| place(&x.0)).collect::<Vec<_>>())) } else { format!("{t}.") }
}

/// Card with the missing rewards. `here`: the zone you are in.
pub fn of_rewards(l: &[(String, bool)], here: &str) -> Card {
    let mut lines: Vec<Line> = l.iter().take(3).map(|(k, _)| (reward(k, here), None)).collect();
    if l.len() > 3 {
        lines.push((T!("Y {} más", l.len() - 3), None));
    }
    Card::new(rewards_title(l.len() as i64), DOUBT, lines).say(rewards_said(l)).foot(T!("Son para siempre: vale la pena volver por ellos"))
}

/// Zones with a reward, in the same act as `at`, that you can already enter and that the story does not go through.
fn aside(at: &str, visited: &[String]) -> Vec<String> {
    let on_the_way: HashSet<&str> = CAMPAIGN.keys.iter().flat_map(|k| zone(k).list("hacia")).filter_map(Json::as_str).collect();
    let open = |k: &str| zone(k).opt("tras").or(zone(k).opt("desde")).and_then(Json::as_str).is_some_and(|x| been(x, visited));
    let named = |k: &String| {
        let (z, from) = (zone(k), zone(k).text("desde"));
        let how = if z.yes("como") { as_in_game(T!(z.text("como"))) } else if from.ends_with("_town") { return place(k) } else { T!("desde {}", place(from)) };
        format!("{} ({how})", place(k))
    };
    CAMPAIGN.keys.iter().filter(|k| act_of(k) == act_of(at) && zone(k).yes("extra") && !on_the_way.contains(k.as_str()) && !been(k, visited) && open(k)).take(3).map(named).collect()
}

/// Answers "what now?": the current zone or, if you are in a town, where the story is.
pub fn what_now(here: &str, visited: &[String], e: &Json, sheet: Option<&Sheet>) -> Option<Card> {
    let (at, mut l, mut lacks) = (story_at(visited), sheet.map(|f| missing_rewards(f, e)).unwrap_or_default(), None);
    let back = at.is_some_and(|p| act_of(here).unwrap_or(9) < act_of(p).unwrap_or(0)); // in an act you already finished
    let mut c = if zone(here).get("haz").is_some() && (at == Some(here) || !here.ends_with("_town")) {
        lacks = sheet.filter(|_| passed(here, visited)).and_then(|f| lacks_reward(here, f, e));
        of_zone(here, visited, lacks, lacks != Some(true))?
    } else {
        let p = at?;
        let t = story(p, here, visited);
        if back && !l.is_empty() {
            l.sort_by_key(|x| act_of(&x.0) != act_of(here)); // surely you came back for them: first, the ones of this act
            let mut c = of_rewards(&l, here);
            c.voice += &format!(" {t}.");
            c.lines.push((t, None));
            return Some(c);
        }
        let m = on_map(zone(p), "mapa");
        let lines = vec![
            (T!("La historia va en {}", place_from(p, here)), None),
            (with_map(as_in_game(T!(zone(p).text("haz"))), m.as_ref()), None),
            (T!("Después: {}", next_from(p, visited)), None),
        ];
        Card::new(T!("Sigue por aquí"), INFO, lines).say(format!("{t}.")).foot(map_foot(m.is_some(), "Guía de campaña"))
    };
    let others = at.filter(|_| !back).map(|p| aside(p, visited)).unwrap_or_default();
    if !others.is_empty() {
        c.lines.push((T!("Con premio y sin pisar: {}", some(others)), None));
    }
    if !l.is_empty() {
        c.lines.extend(l.iter().take(2).map(|(k, _)| (T!("Te falta en {}", reward(k, here)), Some(false))));
        if l.len() > 2 {
            c.lines.push((T!("Y {} más", l.len() - 2), Some(false)));
        }
        if lacks != Some(true) {
            c.voice += &format!(" {}", rewards_said(&l)); // if the one of this zone is missing, the voice only talks about it
        }
    }
    Some(c)
}

/// A quest item: where it goes, what to do with it and what you get. None if it is not one.
pub fn of_quest(o: &Item, here: &str, visited: &[String]) -> Option<Card> {
    static KIND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)misi[oó]n|quest").unwrap());
    static USE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)clic derecho|right[- ]click").unwrap());
    const FOOT: &str = "Objeto de misión";
    let name = o.name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let same = |names: &&Json| names.as_array().into_iter().flatten().any(|n| show(n).to_lowercase() == name);
    let Some((names, g)) = QUESTS.as_array().into_iter().flatten().find_map(|g| Some((g.list("objetos").iter().find(same)?, g))) else {
        if o.thing.is_some() || !KIND.is_match(&format!("{} {}", o.class, o.rarity)) {
            return None;
        }
        // it is not in my notes: at least, what the item itself says
        let usable = o.detail.iter().any(|x| USE.is_match(x));
        let t = if usable { T!("Úsalo ya") } else { T!("Es de una misión") };
        let mut lines: Vec<Line> = std::iter::once(&o.name).chain(o.detail.iter().take(3)).map(|x| (x.clone(), None)).collect();
        if !usable {
            lines.push((T!("No tengo anotado a dónde va"), None));
        }
        let voice = format!("{}. {t}.", o.name);
        return Some(Card::new(t, if usable { GOOD } else { DOUBT }, lines).say(voice).foot(T!(FOOT)));
    };
    let name = show(&names[lang::GAME.english("show_english_item_names") as usize]);
    let gives = g.opt("da").map(|d| guide::active().choice(&T!(d.as_str().unwrap_or(""))));
    let given = gives.as_ref().map(|d| format!(" {}", T!("Te da {}.", d))).unwrap_or_default();
    let prize = gives.map(|d| (T!("Premio: {}", d), Some(true)));
    let Some(what) = g.opt("haz").and_then(Json::as_str).map(|t| as_in_game(T!(t))) else {
        let t = T!("Úsalo ya");
        let voice = format!("{name}. {t}.{given}");
        let lines = [(name, None), (T!("Clic derecho en él, en tu inventario"), None)].into_iter().chain(prize).collect();
        return Some(Card::new(t, GOOD, lines).say(voice).foot(T!(FOOT)));
    };
    let (k, m, someone) = (g.text("zona"), on_map(g, "mapa"), g.yes("quien"));
    let from = zone(k).text("desde");
    let (title, whereabouts) = if someone {
        let w = if k != here {
            T!("Está en {}", place_from(k, here))
        } else if k.ends_with("_town") {
            T!("Está aquí, en el pueblo")
        } else {
            T!("Está aquí, en esta zona")
        };
        (T!("Llévaselo a {}", g.text("quien")), Some(w))
    } else if g.yes("sitio") {
        (T!("Llévalo a {}", as_in_game(T!(g.text("sitio")))), None)
    } else if k.is_empty() {
        (T!("Se usa ahí mismo"), None)
    } else if k == here {
        (T!("Se usa aquí"), None)
    } else if been(k, visited) {
        (T!("Llévalo a {}", place_from(k, here)), Some(T!("Ya estuviste ahí: ve por el punto de ruta")))
    } else if been(from, visited) {
        (T!("Llévalo a {}", place_from(k, here)), Some(T!("Se entra desde {}", place(from))))
    } else {
        (T!("Guárdalo para {}", place_from(k, here)), Some(T!("Aún no llegas ahí: está más adelante")))
    };
    let mut voice = format!("{name}. {title}.");
    if let Some(w) = whereabouts.as_ref().filter(|_| someone) {
        voice += &format!(" {w}.");
    }
    if let Some(m) = &m {
        voice += &format!(" {}", T!("En el mapa se llama {}.", m));
    }
    voice += &format!(" {what}.{given}");
    let on = m.as_ref().map(|m| T!("En el mapa: {}", m));
    let lines = [Some(name), whereabouts, on, Some(what)].into_iter().flatten().map(|x| (x, None)).chain(prize).collect();
    Some(Card::new(title, GOOD, lines).say(voice).foot(map_foot(m.is_some(), FOOT)))
}

/// Every zone of the campaign, in order.
pub fn zones() -> &'static [String] {
    &CAMPAIGN.keys
}
