//! Where the program lives, its settings, and short ways to read JSON the way the rest of the code needs it.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub type Json = Value;

static ROOT: LazyLock<PathBuf> = LazyLock::new(|| {
    let good = |p: &Path| p.join("datos").join("es.json").is_file();
    let exe = std::env::current_exe().unwrap_or_default();
    let own = exe.ancestors().skip(1).find(|p| good(p)).map(Path::to_path_buf);
    // the tests live outside of it, and they say which one to use
    own.or_else(|| std::env::var_os("POE2_ASSISTANT").map(PathBuf::from).filter(|p| good(p))).unwrap_or_else(|| PathBuf::from("."))
});

/// The folder that holds datos/, motor/, voz/ and config.json.
pub fn root() -> &'static Path {
    &ROOT
}

pub fn path(parts: &str) -> PathBuf {
    let mut p = ROOT.clone();
    p.extend(parts.split('/'));
    p
}

pub fn read_text(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
    Some(String::from_utf8_lossy(b).into_owned())
}

pub fn read_json(p: &Path) -> Option<Json> {
    serde_json::from_str(&read_text(p)?).ok()
}

/// Writes next to the file and then swaps it, so that a reader never finds it half written.
pub fn write_json(p: &Path, v: &Json) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, serde_json::to_vec(v)?)?;
    std::fs::rename(&tmp, p)
}

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// JSON read with defaults: a missing key is an empty text, a zero or an empty list.
pub trait Get {
    fn opt(&self, k: &str) -> Option<&Json>;
    fn text(&self, k: &str) -> &str;
    fn num(&self, k: &str) -> f64;
    fn int(&self, k: &str) -> i64;
    fn list(&self, k: &str) -> &[Json];
    fn yes(&self, k: &str) -> bool;
}

impl Get for Json {
    fn opt(&self, k: &str) -> Option<&Json> {
        self.get(k).filter(|v| !v.is_null())
    }
    fn text(&self, k: &str) -> &str {
        self.get(k).and_then(Json::as_str).unwrap_or("")
    }
    fn num(&self, k: &str) -> f64 {
        self.get(k).and_then(Json::as_f64).unwrap_or(0.0)
    }
    fn int(&self, k: &str) -> i64 {
        self.get(k).map(as_int).unwrap_or(0)
    }
    fn list(&self, k: &str) -> &[Json] {
        self.get(k).and_then(Json::as_array).map(Vec::as_slice).unwrap_or(&[])
    }
    fn yes(&self, k: &str) -> bool {
        self.get(k).is_some_and(truthy)
    }
}

pub fn as_int(v: &Json) -> i64 {
    v.as_i64().unwrap_or_else(|| v.as_f64().unwrap_or(0.0) as i64)
}

/// Lua and the settings mix `false`, 0, "" and missing: all of them mean "no".
pub fn truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Number(n) => n.as_f64() != Some(0.0),
        Json::String(s) => !s.is_empty(),
        Json::Array(a) => !a.is_empty(),
        Json::Object(o) => !o.is_empty(),
    }
}

/// A value as it is shown to the player: texts without quotes, numbers as they came.
pub fn show(v: &Json) -> String {
    match v {
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn texts(l: &[Json]) -> Vec<String> {
    l.iter().map(show).collect()
}

/// The first of the largest, as the rest of the logic expects (Iterator::max_by returns the last one).
pub fn first_max<T, F: Fn(&T) -> f64>(items: impl IntoIterator<Item = T>, key: F) -> Option<T> {
    let mut best: Option<(f64, T)> = None;
    for x in items {
        let k = key(&x);
        if best.as_ref().is_none_or(|b| k > b.0) {
            best = Some((k, x));
        }
    }
    best.map(|b| b.1)
}

pub fn upper_first(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

pub fn lower_first(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_lowercase().chain(c).collect()).unwrap_or_default()
}

/// First letter in upper case and the rest in lower case.
pub fn capitalize(t: &str) -> String {
    upper_first(&t.to_lowercase())
}

pub fn chars(t: &str) -> usize {
    t.chars().count()
}

pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

// ---------------------------------------------------------------- settings

static SETTINGS: LazyLock<Mutex<Json>> = LazyLock::new(|| {
    let mut c = read_json(&path("config.json")).filter(Json::is_object).unwrap_or_else(|| serde_json::json!({}));
    if c.opt("personaje").is_none() {
        c["personaje"] = "".into();
    }
    if !Path::new(c.text("registro")).exists() {
        if let Ok(r) = std::env::var("POE2_REGISTRO") {
            c["registro"] = r.into(); // the tray app finds it from the running game
        }
    }
    Mutex::new(c)
});

pub fn setting(k: &str) -> Json {
    SETTINGS.lock().unwrap().get(k).cloned().unwrap_or(Json::Null)
}

pub fn setting_text(k: &str, default: &str) -> String {
    setting(k).as_str().unwrap_or(default).to_string()
}

pub fn setting_num(k: &str, default: f64) -> f64 {
    let v = setting(k);
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(default)
}

/// Only in memory: for the tests.
pub fn set_setting(k: &str, v: Json) {
    SETTINGS.lock().unwrap()[k] = v;
}

pub fn save_setting(k: &str, v: Json) {
    let mut c = SETTINGS.lock().unwrap();
    c[k] = v;
    if let Ok(t) = serde_json::to_string_pretty(&*c) {
        if let Err(e) = std::fs::write(path("config.json"), t) {
            println!("  config.json: {e}");
        }
    }
}
