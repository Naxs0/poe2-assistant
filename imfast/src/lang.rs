//! The texts of the application in the player's language.
//!
//! The original is the Spanish text written in the code: `T!("Te falta {}", x)`. Every other language is a file datos/idiomas/xx.json with
//! {Spanish text: translation}; to add one, translate that file. Whatever is missing shows in Spanish.
//! Names of gems, items and passives do not go through here: they are shown as the game shows them (see `Game`).
use crate::data;
use regex::Regex;
use std::collections::HashMap;
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::SystemTime;

struct Current {
    lang: String,
    table: HashMap<String, String>,
}

static CURRENT: LazyLock<RwLock<Arc<Current>>> = LazyLock::new(|| RwLock::new(Arc::new(Current { lang: "es".into(), table: HashMap::new() })));

/// The language of Windows, in case the settings of the game are not found.
static WINDOWS: LazyLock<&'static str> =
    LazyLock::new(|| if unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF == 0x0A { "es" } else { "en" });

fn file_of(lang: &str) -> PathBuf {
    data::path("datos/idiomas").join(format!("{lang}.json"))
}

pub fn lang() -> String {
    CURRENT.read().unwrap().lang.clone()
}

pub fn spanish() -> bool {
    CURRENT.read().unwrap().lang == "es"
}

/// Changes the language of everything said from now on.
pub fn set(lang: &str) {
    let mut new = Current { lang: "es".into(), table: HashMap::new() };
    if lang != "es" {
        if let Some(serde_json::Value::Object(o)) = data::read_json(&file_of(lang)) {
            new.lang = lang.into();
            new.table = o.into_iter().filter_map(|(k, v)| Some((k, v.as_str().filter(|t| !t.is_empty())?.to_string()))).collect();
        }
    }
    *CURRENT.write().unwrap() = Arc::new(new);
}

/// `wanted`: what the player chose, or "auto" to follow the game. A language we do not have is shown in English.
pub fn choose(wanted: Option<&str>, of_game: Option<&str>) {
    let c = match wanted {
        Some(w) if !w.is_empty() && w != "auto" => w,
        _ => of_game.filter(|g| !g.is_empty()).unwrap_or(&WINDOWS),
    };
    set(if c == "es" || file_of(c).exists() { c } else { "en" });
}

pub fn start() {
    let of_game = GAME.language();
    choose(data::setting("idioma").as_str(), of_game.as_deref());
}

/// The text in the chosen language. What follows "||" is a hint for the translator and is never shown.
pub fn tr(text: &str) -> String {
    let c = CURRENT.read().unwrap().clone();
    c.table.get(text).cloned().unwrap_or_else(|| text.split("||").next().unwrap_or("").to_string())
}

/// Fills each {} in order; a translation can reorder them with {0}, {1}.
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let (mut out, mut next, mut rest) = (String::with_capacity(template.len() + 32), 0, template);
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let c = &rest[i..i + 1];
        rest = &rest[i + 1..];
        if rest.starts_with(c) {
            out.push_str(c);
            rest = &rest[1..];
        } else if c == "{" {
            let end = rest.find('}').unwrap_or(rest.len());
            let n = rest[..end].parse().unwrap_or_else(|_| {
                next += 1;
                next - 1
            });
            if let Some(a) = args.get(n) {
                let _ = write!(out, "{a}");
            }
            rest = rest.get(end + 1..).unwrap_or("");
        }
    }
    out.push_str(rest);
    out
}

pub fn trf(text: &str, args: &[&dyn Display]) -> String {
    static JOIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(a|de) el\b").unwrap());
    let t = fill(&tr(text), args);
    if spanish() && t.contains(" el") { JOIN.replace_all(&t, "${1}l").into_owned() } else { t } // "ve a el acto 5" -> "ve al acto 5"
}

#[macro_export]
macro_rules! T {
    ($s:expr) => { $crate::lang::tr($s) };
    ($s:expr, $($a:expr),+ $(,)?) => { $crate::lang::trf($s, &[$(&$a as &dyn std::fmt::Display),+]) };
}

pub fn plural(n: i64, one: &str, many: &str) -> String {
    if n == 1 { tr(one) } else { trf(many, &[&n]) }
}

/// A number already written, with the decimal mark of the language.
pub fn decimal(n: &str) -> String {
    if spanish() { n.replace('.', ",") } else { n.to_string() }
}

/// How the game shows names: a player can have gems or items in English and still play in Spanish.
pub struct Game {
    path: PathBuf,
    state: Mutex<GameState>,
}

#[derive(Default)]
struct GameState {
    forced: bool,
    date: Option<SystemTime>,
    options: HashMap<String, String>,
}

pub static GAME: LazyLock<Game> = LazyLock::new(|| Game {
    path: crate::win::documents().join("My Games").join("Path of Exile 2").join("poe2_production_Config.ini"),
    state: Mutex::default(),
});

impl Game {
    /// For the tests: as if the game had these options.
    pub fn force(&self, options: HashMap<String, String>) {
        *self.state.lock().unwrap() = GameState { forced: true, date: None, options };
    }

    /// The language of the game, or None if it is not known.
    pub fn language(&self) -> Option<String> {
        self.english("language");
        self.state.lock().unwrap().options.get("language").cloned()
    }

    /// Whether that is shown in English. In the languages we do not have, names are in English too.
    pub fn english(&self, what: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        if !s.forced {
            let date = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
            if date.is_some() && date != s.date {
                if let Some(t) = data::read_text(&self.path) {
                    s.options = t
                        .lines()
                        .filter_map(|l| {
                            let (k, v) = l.split_once('=')?;
                            let word = |t: &str| !t.is_empty() && t.chars().all(data::is_word);
                            let v: String = v.chars().take_while(|c| data::is_word(*c)).collect();
                            ((k == "language" || k.strip_prefix("show_english_").is_some_and(word)) && !v.is_empty()).then(|| (k.to_string(), v))
                        })
                        .collect();
                    s.date = date;
                }
            }
        }
        let l = s.options.get("language").map(String::as_str).filter(|l| !l.is_empty()).unwrap_or(&WINDOWS);
        s.options.get(what).is_some_and(|v| v == "true") || !l.starts_with("es")
    }
}
