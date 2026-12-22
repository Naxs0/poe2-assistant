//! Approximate prices from poe.ninja (in exalted orbs). They are kept and renewed every 2 hours.
//!
//! GitHub reads them once an hour for everybody (herramientas/precios.py): here only that file is downloaded.
use crate::data::{self, Get, Json};
use crate::{T, http, lang};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::Duration;

const WEB: &str = "https://raw.githubusercontent.com/Naxs0/poe2-assistant/data/prices.json";

#[derive(Default)]
pub struct Prices {
    pub time: f64,
    pub divine: f64,
    pub things: HashMap<String, f64>,
    /// In the order of the file: the filter sorts by price and keeps this order between equals.
    pub order: Vec<String>,
    pub uniques: Vec<(String, String, f64)>,
}

static PRICES: LazyLock<RwLock<Arc<Prices>>> = LazyLock::new(Default::default);

pub fn current() -> Arc<Prices> {
    PRICES.read().unwrap().clone()
}

fn file() -> std::path::PathBuf {
    data::path("datos/precios.json")
}

/// The saved ones.
pub fn load() {
    if let Some(d) = data::read_json(&file()) {
        *PRICES.write().unwrap() = Arc::new(Prices::from_json(&d));
    }
}

pub fn renew() -> Result<(), String> {
    if data::now() - current().time < 7200.0 {
        return Ok(());
    }
    let r = http::get(WEB, 30)?;
    if r.status != 200 {
        return Err(format!("HTTP Error {}", r.status));
    }
    let d: Json = serde_json::from_slice(&r.body).map_err(|e| e.to_string())?;
    if !d["cosas"].is_object() {
        return Err("not the file of prices".into());
    }
    let p = Prices::from_json(&d);
    if p.time <= current().time {
        return Ok(());
    }
    println!("  Precios: {} objetos y {} unicos", p.things.len(), p.uniques.len());
    *PRICES.write().unwrap() = Arc::new(p);
    data::write_json(&file(), &d).map_err(|e| e.to_string())
}

/// Renews them while the program runs; without internet, or if the page changes, it goes on with the saved ones.
pub fn watch() {
    std::thread::spawn(|| {
        loop {
            if let Err(e) = renew() {
                println!("  Precios no disponibles: {e}");
            }
            std::thread::sleep(Duration::from_secs(900));
        }
    });
}

impl Prices {
    pub fn from_json(d: &Json) -> Self {
        let things = d["cosas"].as_object();
        Prices {
            time: d.num("hora"),
            divine: d.num("divino"),
            order: things.map(|o| o.keys().cloned().collect()).unwrap_or_default(),
            things: things.map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect()).unwrap_or_default(),
            uniques: d.list("unicos").iter().map(|x| (data::show(&x[0]), data::show(&x[1]), x[2].as_f64().unwrap_or(0.0))).collect(),
        }
    }

    pub fn thing(&self, name: &str) -> Option<f64> {
        self.things.get(name).copied()
    }

    pub fn unique(&self, name: &str) -> Option<f64> {
        self.uniques.iter().filter(|u| u.0 == name).map(|u| u.2).reduce(f64::min)
    }

    /// The uniques that share a base, the most expensive first.
    pub fn uniques_of(&self, base: &str) -> Vec<(&str, f64)> {
        let mut m: Vec<(&str, f64)> = vec![];
        for (n, b, p) in &self.uniques {
            if b == base {
                match m.iter_mut().find(|x| x.0 == n) {
                    Some(x) => x.1 = x.1.min(*p),
                    None => m.push((n, *p)),
                }
            }
        }
        m.sort_by(|a, b| b.1.total_cmp(&a.1));
        m
    }

    /// (written, spoken)
    pub fn text(&self, ex: f64) -> (String, String) {
        let d = self.divine;
        if d != 0.0 && ex >= d * 0.8 {
            let v = if ex >= d * 9.5 { format!("{:.0}", ex / d) } else { lang::decimal(format!("{:.1}", ex / d).trim_end_matches(".0")) };
            return if v == "1" { (T!("~1 divino"), T!("cerca de un divino")) } else { (T!("~{} divinos", v), T!("cerca de {} divinos", v)) };
        }
        if ex >= 1.0 {
            let v = format!("{ex:.0}");
            return if v == "1" { (T!("~1 exaltado"), T!("cerca de un exaltado")) } else { (T!("~{} exaltados", v), T!("cerca de {} exaltados", v)) };
        }
        (T!("menos de 1 exaltado"), T!("menos de un exaltado"))
    }
}
