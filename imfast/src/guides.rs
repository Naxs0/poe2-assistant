//! Loads a guide from a link and leaves it ready for the assistant and the item filter.
//!
//! It reads Maxroll guides, Path of Building links or codes, and pages that include one of those links. An `Err` is a message for the player.
use crate::T;
use crate::data::{self, Get, Json, as_int, show, texts, truthy};
use crate::engine::Engine;
use crate::http;
use crate::lang::{self, GAME};
use crate::names;
use regex::Regex;
use serde_json::{Map, json};
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;

pub type Result<T> = std::result::Result<T, String>;

const ACTS: [i64; 7] = [1, 1, 16, 33, 46, 54, 61];
const MAXROLL: &str = "https://maxroll.gg/poe2/build-guides";

fn regex(t: &str) -> Regex {
    Regex::new(t).unwrap()
}

macro_rules! regex {
    ($t:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| regex($t));
        &*R
    }};
}

fn active_file() -> PathBuf {
    data::path("datos/guia.json")
}

fn file_of(id: &str) -> PathBuf {
    let id: String = id.chars().filter(|c| data::is_word(*c) || *c == '-').collect();
    data::path("datos/guias").join(format!("{id}.json"))
}

fn read(p: &std::path::Path) -> Result<Json> {
    data::read_json(p).ok_or_else(|| format!("{}: {}", T!("Algo falló"), p.display()))
}

fn write(p: &std::path::Path, d: &Json) -> Result<()> {
    data::write_json(p, d).map_err(|e| e.to_string())
}

fn progress(t: String) {
    println!("AVANCE {t}");
}

fn today() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://"))?;
    let all = rest.split(['/', '?', '#']).next()?;
    let host = all.rsplit('@').next()?.split(':').next()?.to_lowercase();
    (!host.is_empty()).then_some(host)
}

pub fn download(url: &str) -> Result<String> {
    if !host_of(url).is_some_and(|h| h.contains('.') && !h.chars().all(|c| c.is_ascii_digit() || c == '.')) {
        return Err(T!("Ese enlace no es válido."));
    }
    let r = http::get(url, 30).map_err(|_| T!("No pude abrir esa página. Revisa el enlace o tu internet."))?;
    match r.status {
        200..=299 => Ok(String::from_utf8_lossy(&r.body).into_owned()),
        401 | 403 | 429 => Err(T!("Esa página no permite que los programas la lean. Busca en ella el botón de Path of Building, copia el código y pégalo aquí.")),
        n => Err(T!("La página respondió con un error ({}).", n)),
    }
}

fn number(t: &str) -> i64 {
    t.parse().unwrap_or(i64::MAX)
}

/// The level a stage starts at, taken from its name.
pub fn level_of(t: &str, default: i64) -> i64 {
    let named = regex!(r"(?i)(?:level|lvl|lv|nivel)\.?\s*(\d+)");
    if let Some(m) = named.captures(t).or_else(|| regex!(r"\b(\d{1,3})\s*(?:-|–|to)\s*\d{1,3}\b").captures(t)) {
        return number(&m[1]).min(100);
    }
    if let Some(m) = regex!(r"(?i)(?:act|acto)\s*(\d)").captures(t).filter(|m| (1..=6).contains(&number(&m[1]))) {
        let step = regex!(r"(?i)step\s*(\d)").captures(t).map(|s| 6 * (number(&s[1]) - 1)).unwrap_or(0);
        return ACTS[number(&m[1]) as usize] + step;
    }
    default
}

/// The value, or the other one if it is missing, empty or zero.
fn or<'a>(v: &'a Json, other: &'a Json) -> &'a Json {
    if truthy(v) { v } else { other }
}

fn all(v: &Json) -> &[Json] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

// ---------------------------------------------------------------- Maxroll

fn find_guide(o: &Json, depth: usize) -> Option<&Json> {
    if depth > 18 {
        return None;
    }
    match o {
        Json::Object(m) if m.contains_key("mainset") && o.yes("data") && o["game"] == "poe2" => Some(o),
        Json::Object(m) => m.values().find_map(|x| find_guide(x, depth + 1)),
        Json::Array(l) => l.iter().find_map(|x| find_guide(x, depth + 1)),
        _ => None,
    }
}

/// None if there is no guide in that page.
pub fn from_maxroll(page: &str) -> Result<Option<Json>> {
    const START: &str = "window.__remixContext = ";
    let Some(i) = page.find(START) else { return Ok(None) };
    let Some(Ok(context)) = serde_json::Deserializer::from_str(&page[i + START.len()..]).into_iter::<Json>().next() else { return Ok(None) };
    let Some(p) = find_guide(&context["state"], 0) else { return Ok(None) };
    let d: Json = match &p["data"] {
        Json::String(t) => serde_json::from_str(t).map_err(|e| e.to_string())?,
        other => other.clone(),
    };
    let table = read(&data::path("datos/bases.json"))?;
    let (bases, uniques) = (&table["bases"], &table["unicos"]);
    let (mut stages, mut items): (Vec<Json>, Vec<Json>) = (vec![], vec![]);
    let item = |k: &Json| if d["items"].is_array() { k.as_u64().and_then(|k| d["items"].get(k as usize)) } else { d["items"].get(show(k)) };
    // from which level that part is, as the guide says or, if it does not, `other`. A 1 is a filler: there are guides that write it in all their stages
    let least = |o: &Json, other: i64| match o["buildMetadata"].int("minLevel") {
        n if n > 1 => n,
        _ => other,
    };
    let mut rest = [65, 85, 93, 97, 98, 99, 99, 99, 99].into_iter();
    for pf in all(&d["profiles"]) {
        let variants = all(&pf["passives"]["variants"]);
        if pf.yes("hidden") || variants.is_empty() {
            continue;
        }
        let name = pf.text("name");
        let campaign = regex!(r"(?i)camp|level|act\b|acts").is_match(name);
        let base = least(pf, if campaign || stages.is_empty() { 1 } else { rest.next().unwrap_or(99) });
        let mut groups: Vec<Json> = vec![];
        for s in all(&pf["skills"]["steps"]) {
            let ids = |k: &Json| -> Vec<Json> { k.list("gems").iter().filter(|x| x.yes("id")).map(|x| x["id"].clone()).collect() };
            let g: Vec<Vec<Json>> = s.list("skills").iter().map(ids).filter(|g| !g.is_empty()).collect();
            // the guide writes 20 (or 1) as a filler in almost all of them: it only counts in maps, when it sets a level in between
            let mut low = Map::new();
            for first in s.list("skills").iter().filter_map(|k| k.list("gems").first()).filter(|x| truthy(x)) {
                if !campaign && 1 < first.int("level") && first.int("level") < 18 {
                    low.insert(show(&first["id"]), first["level"].clone());
                }
            }
            let from = if groups.is_empty() { base } else { least(s, level_of(s.text("name"), base)) };
            groups.push(json!({"niveles": low, "nombre": or(&s["name"], &pf["name"]), "desde": from, "grupos": g}));
        }
        let mut priority = Map::new();
        for ev in all(&pf["equipment"]["variants"]) {
            for (h, v) in ev["priority"].as_object().into_iter().flatten() {
                let ids: Json = v.list("required").iter().chain(v.list("optional")).map(|x| x["id"].clone()).collect();
                priority.entry(h.clone()).or_insert(ids);
            }
            for (slot, k) in ev["items"].as_object().into_iter().flatten() {
                let Some(o) = item(k) else { continue };
                let Some(b) = bases.opt(o.text("base")) else { continue };
                let unique = if o["rarity"] == "unique" { or(&uniques[o.text("unique").trim_end_matches('_')], &o["name"]).clone() } else { Json::Null };
                let runes: Json = o.list("sockets").iter().filter_map(|s| bases.opt(&show(s))).map(|b| b[0].clone()).collect();
                items.push(json!({"hueco": slot, "base": b[0], "clase": b[1], "defensa": b[3], "nivel": base, "unico": unique, "runas": runes}));
            }
        }
        let mut before = 0;
        for (n, v) in variants.iter().enumerate() {
            let (mut order, mut known): (Vec<i64>, HashSet<i64>) = (vec![], HashSet::new());
            for h in v.list("history") {
                let one = [h.clone()];
                for x in if h.is_number() { &one[..] } else { h.list("add") } {
                    // the ones that come with a "set" are put with weapon set points, not with the normal ones
                    if x.is_number() && known.insert(as_int(x)) {
                        order.push(as_int(x));
                    }
                }
            }
            if order.is_empty() {
                continue;
            }
            // a second variant in the same stage (for example "respec") starts when the first one ends
            let from = if n == 0 { base } else { least(v, (base + 1).max(99.min(before - 16))) };
            let from = from.max(stages.last().map(|e| e.int("desde")).unwrap_or(1));
            before = order.len() as i64;
            let of = if n > 0 && v.yes("name") { format!(": {}", v.text("name")) } else { String::new() };
            let attributes = if v.yes("attributes") { v["attributes"].clone() } else { json!({}) };
            stages.push(json!({"nombre": format!("{name}{of}"), "desde": from, "pasivos": order, "atributos": attributes, "habilidades": groups, "equipo": priority}));
        }
    }
    if stages.is_empty() {
        return Err(T!("La guía no trae un árbol de pasivas que pueda leer."));
    }
    let choices = all(&d["profiles"]).iter().map(|x| &x["questMods"]).find(|x| truthy(x)).cloned().unwrap_or_else(|| json!({}));
    Ok(Some(json!({"id": format!("maxroll-{}", show(&p["id"])), "nombre": p["name"], "ascendencia_id": d["profiles"][0]["ascendancy"], "etapas": stages, "objetos": items, "elecciones": choices})))
}

// ---------------------------------------------------------------- Path of Building

fn from_base64(t: &str) -> Vec<u8> {
    let (mut r, mut bits, mut n) = (Vec::with_capacity(t.len() * 3 / 4), 0u32, 0);
    for c in t.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            r.push((bits >> n) as u8);
        }
    }
    r
}

pub fn xml_of(code: &str) -> Option<String> {
    let b = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&from_base64(code), 30_000_000).ok()?;
    let x = String::from_utf8_lossy(&b).into_owned();
    starts_with(&x, "<PathOfBuilding").then_some(x)
}

/// Whether it appears among the first letters.
fn starts_with(x: &str, what: &str) -> bool {
    x.find(what).is_some_and(|i| i < 385)
}

fn crc32(b: &[u8]) -> u32 {
    !b.iter().fold(!0u32, |c, x| (0..8).fold(c ^ *x as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
}

/// The same code is always the same guide.
pub fn id_of(xml: &str) -> String {
    format!("pob-{:08x}", crc32(xml.as_bytes()))
}

/// Runs one order in an engine of its own.
fn ask(order: &str, d: Json) -> Result<Json> {
    let engine = Engine::default();
    let r = ask_to(&engine, order, d);
    engine.stop();
    r
}

fn ask_to(engine: &Engine, order: &str, d: Json) -> Result<Json> {
    let r = engine.ask(order, d)?;
    if r.yes("error") { Err(show(&r["error"])) } else { Ok(r) }
}

fn from_pob(xml: &str, name: Option<String>, id: String) -> Result<Json> {
    if !starts_with(xml, "<PathOfBuilding2") {
        return Err(T!("Ese código es de Path of Exile 1. Necesito uno de Path of Exile 2."));
    }
    progress(T!("Calculando con Path of Building"));
    guide_of_pob(&ask("leer_pob", json!({"xml": xml}))?, name, id)
}

/// A .build file: the one of the build planner of the game, which can also be downloaded from pages like Mobalytics.
fn from_build(text: &str, name: Option<String>) -> Result<Json> {
    let d: Json = serde_json::from_str(text).unwrap_or_default();
    if !d["passives"].is_array() {
        return Err(T!("Ese archivo no es una build del juego."));
    }
    let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| if d.yes("name") { show(&d["name"]) } else { String::new() });
    let name = regex!(r"\s+").replace_all(name.strip_prefix("Imported - ").unwrap_or(&name), " ").trim().chars().take(70).collect::<String>().trim().to_string();
    progress(T!("Calculando con Path of Building"));
    guide_of_pob(&ask("leer_build", json!({"build": d}))?, Some(name).filter(|n| !n.is_empty()), format!("build-{:08x}", crc32(text.as_bytes())))
}

/// `r`: what the engine read in the code.
pub fn guide_of_pob(r: &Json, name: Option<String>, id: String) -> Result<Json> {
    let mut rest = [65, 85, 93, 97].into_iter();
    let read_stages = r.list("etapas");
    let mut stages = vec![];
    for (n, e) in read_stages.iter().enumerate() {
        let name = e.text("nombre");
        let campaign = regex!(r"(?i)camp|level|lvl|act\b|acto|\b\d+\s*-\s*\d+").is_match(name);
        let from = if read_stages.len() > 1 { level_of(name, if n == 0 || campaign { 1 } else { rest.next().unwrap_or(99) }) } else { 1 };
        let mut e = e.clone();
        let o = e.as_object_mut().unwrap();
        let gems = o.shift_remove("gemas").unwrap_or_default();
        o.insert("desde".into(), from.into());
        o.insert("habilidades".into(), all(&gems).iter().map(|h| json!({"nombre": h["nombre"], "desde": from, "grupos": h["grupos"]})).collect());
        o.insert("equipo".into(), json!({}));
        if !o.get("atributos").is_some_and(Json::is_object) {
            o.insert("atributos".into(), json!({}));
        }
        stages.push(e);
    }
    stages.sort_by_key(|e| e.int("desde"));
    let table = read(&data::path("datos/bases.json"))?;
    let find = |b: &Json| table["bases"].as_object().into_iter().flatten().map(|x| x.1).filter(|v| v[0] == *b).last();
    let items: Json = r
        .list("objetos")
        .iter()
        .filter_map(|o| {
            let b = find(&o["base"])?;
            let runes = if o.yes("runas") { o["runas"].clone() } else { json!([]) };
            Some(json!({"hueco": o["hueco"], "base": o["base"], "clase": b[1], "defensa": b[3], "nivel": 65, "unico": o.get("unico"), "runas": runes}))
        })
        .collect();
    let of = r.text("ascendencia");
    let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| T!("{} de Path of Building", names::class(of)));
    let mut g = json!({"id": id, "nombre": name, "ascendencia": of, "clase": r["clase"], "etapas": stages, "objetos": items, "elecciones": {}});
    if r.yes("perdidos") {
        g["aviso"] = T!("{} puntos del árbol ya no existen en esta versión del juego: la guía es antigua.", show(&r["perdidos"])).into();
    }
    Ok(g)
}

/// (what was found, where its code is)
pub fn pob_link(t: &str) -> Option<(String, String)> {
    static LINKS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        vec![
            (regex(r"maxroll\.gg/poe2/pob/([\w-]+)"), "https://maxroll.gg/poe2/api/pob/{}"),
            (regex(r"pobb\.in/([\w-]+)"), "https://pobb.in/pob/{}"),
            (regex(r"pob\.codes/b/([\w-]+)"), "https://api.pob.codes/{}/raw"),
            (regex(r"poe2db\.tw/(?:\w+/)?pob/([\w-]+)"), "https://poe2db.tw/pob/{}/raw"),
            (regex(r"pastebin\.com/(?:raw/)?(\w+)"), "https://pastebin.com/raw/{}"),
        ]
    });
    LINKS.iter().find_map(|(r, code)| r.captures(t).map(|m| (m[0].to_string(), code.replace("{}", &m[1]))))
}

/// &amp; -> &
pub fn unescape(t: &str) -> String {
    let named = |n: &str| {
        Some(match n {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            "ndash" => '–',
            "mdash" => '—',
            "rsquo" => '’',
            "lsquo" => '‘',
            _ => {
                let n = n.strip_prefix('#')?;
                char::from_u32(n.strip_prefix(['x', 'X']).map(|h| u32::from_str_radix(h, 16)).unwrap_or_else(|| n.parse()).ok()?)?
            }
        })
    };
    regex!(r"&(#?\w+);").replace_all(t, |m: &regex::Captures| named(&m[1]).map(String::from).unwrap_or_else(|| m[0].to_string())).into_owned()
}

/// Reads a guide from what the player pasted.
pub fn load(input: &str) -> Result<Json> {
    let mut e = input.trim().to_string();
    if e.is_empty() {
        return Err(T!("Pega un enlace o un código."));
    }
    let file = e.trim_matches('"').to_string();
    if file.to_lowercase().ends_with(".build") && !e.starts_with("http") {
        let text = std::fs::read(&file).ok().and_then(|b| String::from_utf8(b).ok()).ok_or_else(|| T!("No pude abrir ese archivo."))?;
        let name = std::path::Path::new(&file).file_stem().map(|n| n.to_string_lossy().into_owned());
        return from_build(text.trim_start_matches('\u{feff}').trim(), name);
    }
    if e.starts_with('{') {
        return from_build(&e, None);
    }
    if !regex!(r"^https?://").is_match(&e) && regex!(r"^(?:www\.)?[\w-]+(?:\.[\w-]+)+/").is_match(&e) {
        e = format!("https://{e}");
    }
    if !e.starts_with("http") {
        let x = xml_of(&e).ok_or_else(|| T!("Eso no parece un enlace ni un código de Path of Building."))?;
        return from_pob(&x, None, id_of(&x));
    }
    if regex!(r"^https?://(?:www\.)?poe2?\.ninja/").is_match(&e) {
        return Err(T!("poe.ninja no deja que otros programas lean sus builds. Abre el personaje, copia su código de Path of Building y pégalo aquí."));
    }
    let mut name = None;
    let link = match pob_link(&e) {
        Some(l) => l,
        None => {
            progress(T!("Leyendo la página"));
            let page = download(&e)?;
            if host_of(&e).is_some_and(|h| h.contains("maxroll.gg")) {
                if let Some(mut g) = from_maxroll(&page)? {
                    g["fuente"] = e.into();
                    return Ok(g);
                }
            }
            name = regex!(r"<title>([^<]+)").captures(&page).map(|t| unescape(&t[1]).split('|').next().unwrap_or("").trim().chars().take(70).collect());
            pob_link(&unescape(&page).replace("\\/", "/"))
                .ok_or_else(|| T!("No encontré una guía legible en esa página. Si tiene un botón de Path of Building, copia ese enlace o código y pégalo aquí."))?
        }
    };
    progress(T!("Leyendo el código de Path of Building"));
    let x = xml_of(&download(&link.1)?).ok_or_else(|| T!("El enlace de Path of Building no funciona o ya no existe."))?;
    let id = regex!(r"\W+").replace_all(&link.0, "-").into_owned();
    let id: String = id.chars().skip(id.chars().count().saturating_sub(40)).collect();
    let mut g = from_pob(&x, name, format!("pob-{id}"))?;
    g["fuente"] = e.into();
    Ok(g)
}

// ---------------------------------------------------------------- what the build uses, and saving it

fn set_of<'a>(l: impl Iterator<Item = &'a Json>) -> Json {
    l.filter(|x| truthy(x)).map(show).collect::<BTreeSet<_>>().into_iter().collect()
}

pub fn finish(g: &mut Json, save: bool) -> Result<()> {
    let engine = Engine::default();
    let r = finish_with(&engine, g, save);
    engine.stop();
    r
}

fn finish_with(engine: &Engine, g: &mut Json, save: bool) -> Result<()> {
    let info = ask_to(engine, "info_guia", json!({"guia": g}))?;
    fill_in(g, &info)?;
    if !GAME.english("language") {
        translate(&texts(info.list("nombres")), "nodos", |i, n| progress(T!("Nombres en español {} de {}", i, n)))?;
    }
    g["guardada"] = today().into();
    if save { write(&file_of(g.text("id")), g) } else { Ok(()) }
}

/// `info`: what the engine tells about the guide.
pub fn fill_in(g: &mut Json, info: &Json) -> Result<()> {
    for k in ["clase", "ascendencia"] {
        if g.get(k).is_none() {
            g[k] = info[k].clone();
        }
    }
    let (good, total) = (info.int("validos"), info.int("total"));
    if good < 10 {
        return Err(T!("El árbol de esa guía no sirve para la versión actual del juego."));
    }
    if total - good > 5 && !g.yes("aviso") {
        g["aviso"] = T!("{} puntos del árbol ya no existen: la guía puede ser antigua.", total - good).into();
    }
    g["principales"] = info["principales"].clone();
    g["dano"] = info["dano"].clone();
    let items = g.list("objetos").to_vec();
    let mut count: Vec<(String, i64)> = vec![];
    for d in items.iter().filter(|o| o.yes("defensa")).map(|o| show(&o["defensa"])) {
        match count.iter_mut().find(|c| c.0 == d) {
            Some(c) => c.1 += 1,
            None => count.push((d, 1)),
        }
    }
    let all = count.iter().map(|c| c.1).sum::<i64>().max(1) as f64;
    count.sort_by_key(|c| -c.1);
    let defences: Json = count.into_iter().filter(|c| c.1 as f64 / all >= 0.15).map(|c| c.0).collect();
    let flask = |o: &&Json| matches!(o.text("clase"), "Life Flasks" | "Mana Flasks");
    let held = |o: &&Json| o.text("hueco").starts_with("Weapon") || o.text("hueco").starts_with("Offhand");
    let profile = json!({
        "armas": set_of(items.iter().filter(held).map(|o| &o["clase"])),
        "defensas": defences,
        "unicos": set_of(items.iter().map(|o| &o["unico"])),
        "bases_unicas": set_of(items.iter().filter(|o| o.yes("unico")).map(|o| &o["base"])),
        "bases": set_of(items.iter().filter(|o| !o.yes("unico") && !flask(o)).map(|o| &o["base"])),
        "runas": set_of(items.iter().flat_map(|o| o.list("runas"))),
    });
    g["perfil"] = profile;
    Ok(())
}

// ---------------------------------------------------------------- incomplete guides

fn of_campaign(t: &str) -> bool {
    regex!(r"(?i)camp|level|early|act\b|acts|\bact \d").is_match(t)
}

/// How it is looked for with what to complete it: if it gets better, the ones that were not completed are looked for again.
const SEARCH: i64 = 2;

/// It only has the finished build (typical of a Path of Building code): it does not tell how to level up.
pub fn incomplete(g: &Json) -> bool {
    let e = g.list("etapas");
    if e.is_empty() || g.yes("complemento") {
        return false;
    }
    let campaign = e.iter().any(|e| of_campaign(e.text("nombre")) || e.list("habilidades").iter().any(|h| of_campaign(h.text("nombre"))));
    !campaign && e.iter().map(|e| e.list("habilidades").len()).sum::<usize>() <= 2
}

/// What a guide without the campaign was completed with.
pub struct Complement {
    pub name: String,
    pub until: i64,
    /// It is the same build, and not only the same class.
    pub same: bool,
    pub weapon: String,
}

/// Looks in Maxroll for how to level up to a build that only has the end: another guide of the SAME build (same ascendancy, and it does damage with the same)
/// or, if there is none, the campaign of its class that does damage in the most similar way. -> (guide, whether it is the same build, the weapon it uses)
/// It never changes the build.
fn find_complement(g: &mut Json) -> Result<Option<(Json, bool, String)>> {
    progress(T!("Buscando una guía que complete la tuya"));
    let page = download(MAXROLL)?;
    let pages: BTreeSet<String> = regex!(r"/poe2/build-guides/([\w-]+)").captures_iter(&page).map(|m| m[1].to_string()).collect();
    let engine = Engine::default();
    let r = best_complement(&engine, g, &pages);
    engine.stop();
    r
}

fn best_complement(engine: &Engine, g: &mut Json, pages: &BTreeSet<String>) -> Result<Option<(Json, bool, String)>> {
    if g.get("dano").is_none() {
        finish_with(engine, g, false)?; // saved by an earlier version
    }
    let which = ask_to(engine, "candidatas", json!({"guia": g, "paginas": pages}))?;
    let (mut best, mut seen): (Option<((bool, i64), Json, String)>, HashSet<String>) = (None, HashSet::new());
    for group in ["misma", "clase"] {
        for s in texts(which.list(group)) {
            if !seen.insert(s.clone()) {
                continue;
            }
            let Ok(mut h) = load(&format!("{MAXROLL}/{s}")) else { continue };
            if finish_with(engine, &mut h, false).is_err() {
                continue;
            }
            let stages = h.list("etapas");
            if !stages.iter().any(|e| of_campaign(e.text("nombre"))) || !stages.iter().any(|e| e.int("desde") < 60) {
                continue; // it does not tell how to level up
            }
            let c = ask_to(engine, "comparar", json!({"guia": g, "otra": h}))?;
            let order = (c.yes("misma"), c.int("nota"));
            if order.1 != 0 && best.as_ref().is_none_or(|b| order > b.0) {
                best = Some((order, h, c.text("arma").to_string()));
            }
        }
        if best.as_ref().is_some_and(|b| b.0.0) {
            break; // the same build: there is no need to look at the others of its class
        }
    }
    Ok(best.map(|(order, h, weapon)| (h, order.0, weapon)))
}

/// Your guide, with the levelling part of another one. From the level where that one leaves the campaign on, yours rules.
/// If it is not the same build, only its gems are taken: the tree is always yours, and there is nothing to refund.
pub fn join(g: &mut Json, h: &Json, same: bool) {
    let (mut up, later): (Vec<Json>, Vec<Json>) = h.list("etapas").iter().cloned().partition(|e| e.int("desde") < 60);
    if up.is_empty() {
        return;
    }
    let until = later.first().map(|e| e.int("desde")).unwrap_or(65).clamp(55, 80);
    for e in &mut up {
        e["nombre"] = T!("Para subir: {}", e.text("nombre")).into();
        if !same {
            for k in ["pasivos", "atributos"] {
                e[k] = g["etapas"][0][k].clone();
            }
        }
    }
    for e in g.list("etapas") {
        let mut e = e.clone();
        e["desde"] = e.int("desde").max(1).max(until).into();
        up.push(e);
    }
    g["etapas"] = up.into();
    g["complemento"] = json!({"nombre": h["nombre"], "fuente": h.get("fuente"), "hasta": until, "misma": same});
    let none = json!({});
    g["elecciones"] = or(&g["elecciones"], if same { or(&h["elecciones"], &none) } else { &none }).clone();
}

/// If the guide (the active one, unless it is said) is incomplete, completes it and saves it.
/// None: it did not need it or it was already looked for; Some(None): nothing was found.
pub fn complement(id: Option<&str>) -> Result<Option<Option<Complement>>> {
    let mut g = read(&id.map(file_of).unwrap_or_else(active_file))?;
    let until = g["complemento"].int("hasta");
    let (other, mut mine): (Vec<Json>, Vec<Json>) = g.list("etapas").iter().cloned().partition(|e| e.int("desde") < until);
    let levels: HashSet<i64> = other.iter().map(|e| e.int("desde")).collect();
    if g.get("dano").is_none() && levels.len() < other.len() {
        // 1.0.5 added to it a guide with the filler level 1 in all its stages: it is looked for again
        if let Some(e) = mine.first_mut() {
            e["desde"] = 1.into();
        }
        g["etapas"] = mine.into();
        for k in ["complemento", "complemento_buscado", "aviso"] {
            g.as_object_mut().map(|o| o.shift_remove(k));
        }
    }
    if !incomplete(&g) || g.yes("complemento_buscado") && g.int("busqueda") == SEARCH {
        return Ok(None);
    }
    g["complemento_buscado"] = today().into();
    g["busqueda"] = SEARCH.into();
    let other = find_complement(&mut g)?;
    let r = other.map(|(h, same, weapon)| {
        join(&mut g, &h, same);
        let (name, until) = (show(&h["nombre"]), g["complemento"].int("hasta"));
        let before = if g.yes("aviso") { format!("{} ", g.text("aviso")) } else { String::new() };
        let what = if same {
            T!("Le agregué la campaña de «{}» (Maxroll, misma build) hasta nivel {}.", name, until)
        } else {
            T!("Le agregué gemas para subir hasta el nivel {}, de «{}» (Maxroll): es de tu misma clase. El árbol sigue siendo el de tu build.", until, name)
        };
        g["aviso"] = (before + &what).into();
        Complement { name, until, same, weapon }
    });
    write(&file_of(g.text("id")), &g)?;
    if read(&active_file()).is_ok_and(|a| a["id"] == g["id"]) {
        write(&active_file(), &g)?;
    }
    Ok(Some(r))
}

// ---------------------------------------------------------------- official names

/// Official names in Spanish that es.json does not have yet (those of a new patch), from poe2db. `kind`: "nodos" or "gemas".
/// What is not found stays in English: nothing is made up. -> how many were found
pub fn translate(names: &[String], kind: &str, progress: impl Fn(usize, usize)) -> Result<usize> {
    let file = data::path("datos/es.json");
    let es = read(&file)?;
    let mut known = HashSet::new();
    let missing: Vec<&String> = names.iter().filter(|n| !n.is_empty() && *n != "Attribute" && es[kind].get(names::slug(n)).is_none() && known.insert(*n)).collect();
    let mut found: Vec<(String, String)> = vec![];
    for (i, n) in missing.iter().enumerate() {
        progress(i + 1, missing.len());
        if let Ok(p) = download(&format!("https://poe2db.tw/sp/{}", http::quote(&names::slug(n)))) {
            // in skills, the name of the card is the good one: the title is sometimes an internal one
            let of_card = if kind == "gemas" { regex!(r#"class="lc">\s*([^<\s][^<]*)"#).captures(&p) } else { None };
            let name = of_card.or_else(|| regex!(r#"property="og:title" content="([^"]*)""#).captures(&p)).map(|m| unescape(&m[1]).trim().to_string());
            found.extend(name.filter(|t| !t.is_empty()).map(|t| (names::slug(n), t)));
        }
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    if !found.is_empty() {
        let mut es = read(&file)?; // in case somebody else changed it meanwhile
        for (k, v) in &found {
            if kind == "gemas" {
                es["gemas"][k] = v.clone().into();
            } else {
                if es["nodos"].get(k).is_none() {
                    es["nodos"][k] = json!({"stats": []});
                }
                es["nodos"][k]["nombre"] = v.clone().into();
            }
        }
        write(&file, &es)?;
        names::reload();
    }
    Ok(found.len())
}

/// If a patch brought passives that are not in es.json, looks for their names in the background, so that the next notice already says them well.
pub fn learn_names(l: Vec<String>) {
    if GAME.english("language") {
        return;
    }
    let l: Vec<String> = l.into_iter().filter(|n| !n.is_empty() && n != "Attribute" && !names::knows_node(n)).collect();
    if !l.is_empty() {
        std::thread::spawn(move || {
            if let Err(e) = translate(&l, "nodos", |_, _| ()) {
                println!("  Traducir: {e}");
            }
        });
    }
}

// ---------------------------------------------------------------- saved guides

fn files() -> Vec<Json> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(data::path("datos/guias")).into_iter().flatten().filter_map(|f| Some(f.ok()?.path())).collect();
    l.retain(|p| p.extension().is_some_and(|e| e == "json"));
    l.sort_by_key(|p| p.file_name().map(|n| n.to_os_string()));
    l.iter().filter_map(|p| data::read_json(p)).filter(|g| g.yes("id") && g.get("nombre").is_some()).collect()
}

/// The newest one first.
pub fn saved() -> Vec<Json> {
    let mut l = files();
    l.sort_by(|a, b| b.text("guardada").cmp(a.text("guardada")));
    l
}

/// Makes it the active guide.
pub fn activate(id: &str) -> Result<Json> {
    let f = file_of(id);
    if !f.exists() {
        return Err(T!("Esa guía ya no está guardada."));
    }
    let g = read(&f)?;
    write(&active_file(), &g)?;
    Ok(g)
}

/// The orders of the window of guides: what it prints is what that window shows.
pub fn command(args: &[String]) -> i32 {
    lang::start();
    match run(args) {
        Ok(lines) => {
            lines.iter().for_each(|l| println!("{l}"));
            0
        }
        Err(e) => {
            println!("ERROR {e}");
            0
        }
    }
}

fn from_input() -> String {
    use std::io::Read;
    let mut b = vec![];
    let _ = std::io::stdin().read_to_end(&mut b);
    String::from_utf8_lossy(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).into_owned()
}

fn run(args: &[String]) -> Result<Vec<String>> {
    let first = args.get(1).map(String::as_str);
    let ready = |g: &Json, note: &str| vec![format!("LISTO {}\t{}\t{}\t{note}", g.text("id"), g.text("nombre"), names::class(g.text("ascendencia")))];
    Ok(match args.first().map(String::as_str).unwrap_or("lista") {
        "cargar" => {
            let input = if first == Some("-") { from_input() } else { first.unwrap_or("").to_string() };
            let mut g = load(&input)?;
            finish(&mut g, true)?;
            if incomplete(&g) {
                // only the final build: looks for how to level up with it, and tells right now what was added
                if complement(Some(g.text("id"))).is_ok() {
                    g = read(&file_of(g.text("id")))?;
                }
            }
            activate(g.text("id"))?;
            ready(&g, g.text("aviso"))
        }
        "completar" => {
            let r = complement(first)?.flatten();
            vec![format!("LISTO {}", r.map(|c| format!("{}\t{}\t{}\t{}", c.name, c.until, if c.same { "1" } else { "" }, c.weapon)).unwrap_or_default())]
        }
        "usar" => ready(&activate(first.unwrap_or(""))?, ""),
        "borrar" => {
            let id = first.unwrap_or("");
            if read(&active_file()).is_ok_and(|a| a["id"] == id) {
                return Err(T!("Estás usando esa guía. Cambia a otra antes de borrarla."));
            }
            std::fs::remove_file(file_of(id)).map_err(|e| format!("{}: {e}", T!("Algo falló")))?;
            vec!["LISTO".into()]
        }
        "filtro" => {
            let g = read(&first.map(file_of).unwrap_or_else(active_file))?;
            vec![format!("LISTO {}", crate::filter::create(&g, None)?)]
        }
        "personaje" => {
            let name: String = from_input().trim().chars().take(40).collect();
            if !name.is_empty() {
                data::save_setting("personaje", name.into());
            }
            vec!["LISTO".into()]
        }
        _ => {
            let active = data::read_json(&active_file()).map(|g| show(&g["id"])).unwrap_or_default();
            let line = |g: &Json| {
                let of = names::class(g.text("ascendencia"));
                format!("GUIA {}\t{}\t{of}\t{}\t{}", g.text("id"), g.text("nombre"), (g.text("id") == active) as u8, g.text("guardada"))
            };
            files().iter().map(line).chain(["LISTO".into()]).collect()
        }
    })
}
