//! Official names: what the player sees in the game, in the language of the game. What is not known stays in English: nothing is made up.
use crate::data::{self, Get, Json};
use crate::items::Item;
use crate::lang::GAME;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

/// Name of each passive by its number, as the class of the player sees it.
pub type Nodes = HashMap<i64, String>;

#[derive(Default)]
struct Spanish {
    nodes: HashMap<String, String>,
    /// Some passives share their English name and not the Spanish one: by number, (English, Spanish).
    tree: HashMap<i64, (String, String)>,
    gems: HashMap<String, String>,
    classes: HashMap<String, String>,
}

static SPANISH: LazyLock<RwLock<Arc<Spanish>>> = LazyLock::new(|| RwLock::new(Arc::new(load())));

fn load() -> Spanish {
    let d = data::read_json(&data::path("datos/es.json")).unwrap_or_default();
    let obj = |k: &str| d[k].as_object().into_iter().flatten();
    let mut s = Spanish {
        nodes: obj("nodos").filter_map(|(k, v)| Some((k.clone(), v.opt("nombre")?.as_str()?.to_string()))).collect(),
        tree: obj("arbol").filter_map(|(k, v)| Some((k.parse().ok()?, (data::show(&v[0]), data::show(&v[1]))))).collect(),
        gems: obj("gemas").map(|(k, v)| (k.clone(), data::show(v))).collect(),
        classes: obj("clases").map(|(k, v)| (k.clone(), data::show(v))).collect(),
    };
    // gems that es.json does not have yet (those of the last patch): from the dictionary of items
    let items = data::read_json(&data::path("datos/objetos-es.json")).unwrap_or_default();
    for (es, en) in items["gemas"].as_object().into_iter().flatten() {
        let en = data::show(en);
        let k = slug(&en);
        if s.gems.get(&k).is_none_or(|x| *x == en) {
            s.gems.insert(k, es.trim().to_string());
        }
    }
    s
}

pub fn reload() {
    let new = Arc::new(load());
    *SPANISH.write().unwrap() = new;
}

fn spanish() -> Arc<Spanish> {
    SPANISH.read().unwrap().clone()
}

/// "Kaom's Command" -> "Kaoms_Command"
pub fn slug(n: &str) -> String {
    n.chars().filter(|c| !matches!(c, '\'' | '’' | ',')).map(|c| if c == ' ' { '_' } else { c }).collect()
}

/// Name of a passive just as the player sees it, to be able to paste it in the search box of the tree.
pub fn node(n: &str, id: Option<i64>) -> String {
    let n = n.trim();
    if GAME.english("language") {
        return n.to_string();
    }
    let s = spanish();
    match id.and_then(|i| s.tree.get(&i)).filter(|x| x.0 == n) {
        Some(x) => x.1.clone(),
        None => s.nodes.get(&slug(n)).filter(|x| !x.is_empty()).cloned().unwrap_or_else(|| n.to_string()),
    }
}

pub fn knows_node(n: &str) -> bool {
    spanish().nodes.get(&slug(n)).is_some_and(|x| !x.is_empty())
}

pub fn gem(n: &str) -> String {
    if GAME.english("show_english_skill_names") { n.to_string() } else { spanish_gem(n) }
}

pub fn spanish_gem(n: &str) -> String {
    spanish().gems.get(&slug(n)).cloned().unwrap_or_else(|| n.to_string())
}

/// A class or ascendancy as your game calls it: Deadeye -> Tiradora
pub fn class(n: &str) -> String {
    if n.is_empty() || GAME.english("language") { n.to_string() } else { spanish().classes.get(n).cloned().unwrap_or_else(|| n.to_string()) }
}

/// The name of an item as you see it in the game.
pub fn item(o: &Item) -> String {
    let known = o.thing.as_ref().or(o.unique.as_ref());
    if GAME.english("show_english_item_names") {
        return known.or(o.base.as_ref()).unwrap_or(&o.name).clone();
    }
    if known.is_some() { o.name.clone() } else { o.base_es.clone().unwrap_or_else(|| o.name.clone()) }
}

/// Official name of a currency, as the player sees it.
pub fn currency(en: &str) -> String {
    static NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        let d = data::read_json(&data::path("datos/objetos-es.json")).unwrap_or_default();
        d["bases"].as_object().into_iter().flatten().map(|(es, v)| (data::show(&v[0]), es.clone())).collect()
    });
    if GAME.english("show_english_item_names") { en.to_string() } else { NAMES.get(en).cloned().unwrap_or_else(|| en.to_string()) }
}

pub fn gem_slugs() -> Vec<String> {
    spanish().gems.keys().cloned().collect()
}

pub fn raw_file() -> Json {
    data::read_json(&data::path("datos/es.json")).unwrap_or_default()
}
