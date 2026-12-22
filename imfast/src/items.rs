//! Reads an item copied from the game, in Spanish or in English, and turns it into the English that Path of Building understands.
use crate::data::{self, Get, Json, is_word};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $s:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).unwrap());
    };
}

re!(NUM, r"[+-]?\d+(?:[.,]\d+)?");
re!(TAG, r"(?i)\s*\((implicit|impl[ií]cit[oa]|rune|r[uú]nic[oa]|runa|enchant|mejor[ií]a|crafted|de fabricaci[oó]n|fractured|fracturad[oa]|desecrated|profanad[oa])\)$");
re!(
    PROPERTIES,
    r"(?i)^(?:(?:Requiere|Requisitos|Nivel|Fue|Des|Int|Calidad|Engarces|Daño (?:físico|elemental|de \w+)|Probabilidad de (?:impacto crítico|bloqueo)|Ataques por segundo|Evasión|Armadura|Escudo de energía|Barrera rúnica|Espíritu|Tiempo de recarga|Espacios para vial|Nota|Radio|Límite|Tamaño de la pila)\b[^:]*:|(?:Level|Str|Dex|Int|Quality|(?:Physical|Elemental|Fire|Cold|Lightning|Chaos) Damage|Critical Hit Chance|Block chance|Attacks per Second|Evasion Rating|Armour|Energy Shield|Runic Ward|Spirit|Reload Time|Charm Slots|Weapon Range|Note|Radius|Limited to|Stack Size)\b[^:]*:)"
);
re!(
    GEAR,
    r"Mace|Sword|Axe|Staff|Wand|Spear|Crossbow|Dagger|Flail|Claw|Talisman|TrapTool|Shield|Buckler|Targe|Focus|Sceptre|Bow|Quiver|Body Armour|Helmet|Gloves|Boots|Ring|Amulet|Belt|Flask|Charm|Jewel"
);
re!(SPACES, r"\s+");
re!(NOTE, r"\s+—\s+.*$");
re!(RANGE, r"(\d)\(-?[\d.,]+(?:-|–| a )-?[\d.,]+\)");
re!(QUALITY_WORD, r"(?i)\s+(?:Superior(?:es)?|excepcional(?:es)?)$|^(?:Superior|Exceptional)\s+");
re!(STACK, r"(?:Tamaño de la pila|Stack Size):\s*([\d.,]+)");
re!(LEVEL, r"(?:Nivel|Level):?\s*(\d+)");
re!(IMPLICIT_HEAD, r"(?i)impl[ií]cit|mejor[ií]a|run[ae]\b|rúnic|enchant");
re!(IMPLICIT_TAG, r"(?i)^(?:impl|run|rún|ench|mejor)");
re!(CUT, r"(?m)^-{8}\s*$");

struct Stat {
    en: String,
    negative: bool,
    value: Option<String>,
}

pub struct Dictionary {
    /// Spanish name -> (English name, category)
    bases: HashMap<String, (String, String)>,
    from_english: HashMap<String, String>,
    by_length: Vec<String>,
    en_by_length: Vec<String>,
    uniques: HashMap<String, String>,
    gems: HashMap<String, String>,
    others: HashMap<String, String>,
    stats: HashMap<String, Stat>,
    molds: HashSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub class: String,
    pub rarity: String,
    pub name: String,
    pub identified: bool,
    pub corrupted: bool,
    pub item_level: i64,
    /// Currency, runes, essences...: its name in English.
    pub thing: Option<String>,
    pub detail: Vec<String>,
    pub gem: Option<String>,
    pub amount: i64,
    pub base_es: Option<String>,
    pub base: Option<String>,
    pub category: String,
    pub requires: i64,
    pub untranslated: Vec<String>,
    pub unique: Option<String>,
    pub quality: i64,
    pub sockets: usize,
    pub attributes: Vec<String>,
    /// The text that Path of Building reads.
    pub raw: Option<String>,
}

fn pairs(v: &Json) -> HashMap<String, String> {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), data::show(v))).collect()).unwrap_or_default()
}

fn by_length(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut l: Vec<String> = names.collect();
    l.sort_by_key(|n| std::cmp::Reverse(data::chars(n)));
    l
}

/// Finds a whole name inside a text ("Daga de vidrio" inside "Daga de vidrio del zorro").
pub fn holds(text: &str, name: &str) -> bool {
    !name.is_empty()
        && text.match_indices(name).any(|(i, _)| {
            !text[..i].chars().next_back().is_some_and(is_word) && !text[i + name.len()..].chars().next().is_some_and(is_word)
        })
}

impl Dictionary {
    pub fn load() -> Self {
        let d = data::read_json(&data::path("datos/objetos-es.json")).unwrap_or_default();
        let list = d["bases"].as_object().cloned().unwrap_or_default();
        let bases: HashMap<_, _> = list.iter().map(|(k, v)| (k.clone(), (data::show(&v[0]), data::show(&v[1])))).collect();
        let from_english: HashMap<_, _> = list.iter().map(|(k, v)| (data::show(&v[0]), k.clone())).collect(); // some play with the names in English
        let (mut stats, mut molds) = (HashMap::new(), HashSet::new());
        for s in d.list("stats") {
            let (es, en) = (data::show(&s[0]), data::show(&s[1]));
            molds.insert(Self::mold(&en));
            stats.entry(es.to_lowercase().trim().to_string()).or_insert_with(|| Stat {
                en,
                negative: data::truthy(&s[2]),
                value: (!s[3].is_null()).then(|| data::show(&s[3])),
            });
        }
        // with the game in English, names and attributes already come as Path of Building understands them
        let with_english = |v: &Json| {
            let mut m = pairs(v);
            m.extend(m.values().map(|en| (en.clone(), en.clone())).collect::<Vec<_>>());
            m
        };
        let mut seen = HashSet::new();
        Dictionary {
            by_length: by_length(list.keys().cloned()),
            en_by_length: by_length(list.values().map(|v| data::show(&v[0])).filter(|n| seen.insert(n.clone()))),
            uniques: with_english(&d["unicos"]),
            gems: with_english(&d["gemas"]),
            others: pairs(&d["otros"]),
            bases,
            from_english,
            stats,
            molds,
        }
    }

    /// An English attribute without its numbers, to recognise it: +45 to maximum Life -> # to maximum life
    fn mold(t: &str) -> String {
        let t = NUM.replace_all(t, "#");
        let mut t = SPACES.replace_all(&t, " ").trim().to_lowercase();
        for (a, b) in [("reduced", "increased"), ("less ", "more "), ("lose ", "gain ")] {
            if t.contains(a) {
                t = t.replace(a, b);
            }
        }
        t
    }

    fn clean(text: &str) -> String {
        let t = NOTE.replace(text.trim(), "").into_owned();
        RANGE.replace_all(&t, "$1").into_owned() // 3(2-3) -> 3
    }

    /// An attribute already in English. If it has numbers and is not known, Path of Building will judge it.
    fn line_en(&self, text: &str) -> Option<String> {
        let t = Self::clean(text);
        (self.molds.contains(&Self::mold(&t)) || !t.contains('\n') && t.contains(|c: char| c.is_ascii_digit())).then_some(t)
    }

    /// Translates one attribute, or None if it is not known.
    fn line_es(&self, text: &str) -> Option<String> {
        let t = Self::clean(text);
        let nums: Vec<_> = NUM.find_iter(&t).collect();
        let n = nums.len().min(4);
        // some numbers belong to the sentence: first all of them as values, then keeping one, then two...
        let mut masks: Vec<u32> = (0..1u32 << n).collect();
        masks.sort_by_key(|m| m.count_ones());
        for mask in masks {
            let fixed = |i: usize| i < n && mask >> (n - 1 - i) & 1 == 1;
            let (mut key, mut pos, mut vals) = (String::with_capacity(t.len()), 0, vec![]);
            for (i, m) in nums.iter().enumerate() {
                key.push_str(&t[pos..m.start()]);
                key.push_str(if fixed(i) { m.as_str() } else { "#" });
                pos = m.end();
                if !fixed(i) {
                    vals.push(m.as_str().replace(',', "."));
                }
            }
            key.push_str(&t[pos..]);
            let Some(stat) = self.stats.get(&key.to_lowercase()) else { continue };
            let mut en = stat.en.clone();
            if let Some(v) = &stat.value {
                if en.matches('#').count() > vals.len() {
                    vals.insert(0, v.clone());
                }
            }
            if stat.negative {
                match [("increased", "reduced"), ("more", "less"), ("Gain ", "Lose ")].iter().find(|(a, _)| en.contains(a)) {
                    Some((a, b)) => en = en.replacen(a, b, 1),
                    None => {
                        if let Some(v) = vals.first_mut() {
                            *v = format!("-{}", v.trim_start_matches(['+', '-']));
                        }
                    }
                }
            }
            if en.matches('#').count() != vals.len() {
                continue;
            }
            for v in vals {
                en = en.replacen('#', &v, 1);
            }
            return Some(en);
        }
        None
    }

    fn base(&self, name: &str) -> Option<String> {
        let n = QUALITY_WORD.replace_all(name.trim(), "").into_owned();
        if self.bases.contains_key(&n) {
            return Some(n);
        }
        if let Some(es) = self.from_english.get(&n) {
            return Some(es.clone());
        }
        self.by_length.iter().find(|b| holds(&n, b)).cloned().or_else(|| self.from_english.get(self.en_by_length.iter().find(|b| holds(&n, b))?).cloned())
    }

    /// Every name in English, for the voice.
    pub fn english_names(&self) -> impl Iterator<Item = &String> {
        self.gems.values().chain(self.others.values())
    }
}

fn stack(text: &str) -> i64 {
    STACK.captures(text).and_then(|m| m[1].chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()).unwrap_or(1)
}

fn strip_mark(t: &str) -> &str {
    t.trim_start_matches('\u{feff}')
}

pub fn is_item(text: &str) -> bool {
    let t = strip_mark(text);
    t.starts_with("Clase de objeto:") || t.starts_with("Item Class:")
}

fn starts(l: &str, with: &[&str]) -> bool {
    with.iter().any(|w| l.starts_with(w))
}

fn after_colon(l: &str) -> String {
    l.split_once(':').map(|x| x.1.trim().to_string()).unwrap_or_default()
}

fn first_number(l: &str) -> i64 {
    NUM.find(l).and_then(|m| m.as_str().parse::<i64>().ok()).unwrap_or(0)
}

/// Reads the text the game copies.
pub fn read(text: &str, dic: &Dictionary) -> Item {
    let text = strip_mark(text);
    let english = text.starts_with("Item Class:");
    let clean = text.replace('\r', "");
    let sections: Vec<Vec<&str>> = CUT.split(&clean).map(|s| s.trim().lines().map(str::trim).filter(|l| !l.is_empty()).collect()).collect();
    let head = &sections[0];
    let mut o = Item { class: head.first().map(|l| after_colon(l)).unwrap_or_default(), identified: true, ..Default::default() };
    let mut i = 1;
    if head.get(i).is_some_and(|l| starts(l, &["Rareza:", "Rarity:"])) {
        let r = after_colon(head[i]);
        o.rarity = match r.to_lowercase().as_str() {
            "normal" => "NORMAL".into(),
            "mágico" | "magic" => "MAGIC".into(),
            "raro" | "rare" => "RARE".into(),
            "único" | "unique" => "UNIQUE".into(),
            _ => r,
        };
        i += 1;
    }
    let names: Vec<&str> = head.iter().skip(i).copied().filter(|l| !starts(l, &["No puedes usar", "You cannot use"])).collect();
    o.name = names.first().unwrap_or(&"?").to_string();
    let base = names.last().and_then(|n| dic.base(n));
    if let Some(es) = dic.from_english.get(&o.name) {
        o.name = es.clone();
    }
    let mut exact = dic.others.get(&o.name).filter(|x| !x.is_empty()).cloned();
    if let (None, Some((en, category))) = (&exact, dic.bases.get(&o.name)) {
        if !GEAR.is_match(category) {
            exact = Some(en.clone());
        }
    }
    o.amount = stack(text);
    let Some(base) = base.filter(|_| exact.is_none()) else {
        o.detail = sections[1..].iter().flatten().filter(|l| !starts(l, &["Tamaño de la pila", "Stack Size"])).map(|l| l.to_string()).collect();
        o.gem = if exact.is_some() { None } else { dic.gems.get(&o.name).cloned() };
        o.thing = exact;
        return o;
    };
    let (en_base, category) = dic.bases[&base].clone();
    (o.base_es, o.base, o.category) = (Some(base), Some(en_base.clone()), category);
    let (mut quality, mut sockets, mut implicits, mut explicits) = (0, String::new(), vec![], vec![]);
    let advanced = text.contains("{ ");
    let mut kind: Option<bool> = None; // in the advanced text: whether the next attribute is an implicit
    for s in &sections[1..] {
        if s.first().is_some_and(|l| starts(l, &["Requiere", "Requisitos", "Requires", "Requirements"])) {
            o.requires = LEVEL.captures(&s.join(" ")).and_then(|m| m[1].parse().ok()).unwrap_or(0);
            continue;
        }
        let mut k = 0;
        while k < s.len() {
            let l = s[k];
            k += 1;
            if starts(l, &["Nivel de objeto:", "Item Level:"]) {
                o.item_level = first_number(l);
            } else if starts(l, &["Calidad", "Quality"]) {
                quality = first_number(l);
            } else if starts(l, &["Engarces:", "Sockets:"]) {
                sockets = after_colon(l);
            } else if l == "Sin identificar" || l == "Unidentified" {
                o.identified = false;
            } else if ["Corrupto", "Doblemente corrupto", "Corrupted", "Twice Corrupted"].contains(&l) {
                o.corrupted = true;
            } else if l.starts_with('{') {
                kind = Some(IMPLICIT_HEAD.is_match(l));
            } else if PROPERTIES.is_match(l)
                || starts(
                    l,
                    &[
                        "Solo se puede", "Colócalo", "Haz clic", "Reflejado", "Objeto fracturado", "Santificado", "(", "Can only be", "Place into", "Right click", "Shift click",
                        "Mirrored", "Fractured Item", "Sanctified", "Recovers ", "Consumes ", "Currently has", "Lasts ",
                    ],
                )
            {
                continue;
            } else {
                let tag = TAG.captures(l).map(|m| m[1].to_string());
                let mut en = None;
                for n in [3, 2, 1] {
                    // some attributes take several lines
                    if k - 1 + n <= s.len() {
                        let t = s[k - 1..k - 1 + n].iter().map(|x| TAG.replace(x, "")).collect::<Vec<_>>().join("\n");
                        en = if english { dic.line_en(&t) } else { dic.line_es(&t) }.filter(|t| !t.is_empty());
                        if en.is_some() {
                            k += n - 1;
                            break;
                        }
                    }
                }
                if let Some(en) = en {
                    let implicit = if tag.is_some() || !advanced { tag.as_ref().is_some_and(|t| IMPLICIT_TAG.is_match(t)) } else { kind == Some(true) };
                    (if implicit { &mut implicits } else { &mut explicits }).extend(en.split('\n').map(String::from));
                } else {
                    let digits = l.contains(|c: char| c.is_ascii_digit());
                    if digits || o.rarity != "UNIQUE" && (tag.is_some() || advanced && kind.is_some()) {
                        o.untranslated.push(l.to_string());
                    }
                }
            }
        }
        if advanced {
            kind = None;
        }
    }
    let unique = (o.rarity == "UNIQUE").then(|| dic.uniques.get(&o.name).cloned());
    let name = unique.clone().flatten().unwrap_or_else(|| "Objeto copiado".into());
    o.unique = unique.flatten();
    let mut r = vec![format!("Rarity: {}", if o.rarity == "UNIQUE" || o.rarity == "NORMAL" { &o.rarity } else { "RARE" })];
    if o.rarity != "NORMAL" {
        r.push(name);
    }
    r.extend([en_base, format!("Item Level: {}", o.item_level), format!("Quality: {quality}")]);
    if !sockets.is_empty() {
        r.push(format!("Sockets: {sockets}"));
    }
    r.push(format!("Implicits: {}", implicits.len()));
    o.quality = quality;
    o.sockets = sockets.chars().filter(char::is_ascii_uppercase).count();
    o.attributes = implicits.into_iter().chain(explicits).collect();
    r.extend(o.attributes.iter().cloned());
    o.raw = Some(r.join("\n"));
    o
}
