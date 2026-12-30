//! Writes a PoE2 item filter from a guide: what the build uses stands out and makes a sound, the rest is hidden.
//! Names and classes come from datos/bases.json and objetos-es.json; the value of currency and uniques, from poe.ninja.
use crate::T;
use crate::data::{self, Get, Json, show, texts};
use crate::prices;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

const NM: &str = "Rarity Normal Magic";
const NMR: &str = "Rarity Normal Magic Rare";
const R: &str = "Rarity Rare";
const M: &str = "Rarity Magic";
const N: &str = "Rarity Normal";
const U: &str = "Rarity Unique";
const NC: &str = "Corrupted False";
const CAMPAIGN: &str = "AreaLevel <= 64";
const MAPS: &str = "AreaLevel >= 65";
const T4: &str = "UnidentifiedItemTier >= 4";
const WEAPONS: [&str; 20] = [
    "Bows", "Quivers", "Crossbows", "Spears", "Quarterstaves", "Staves", "Wands", "Sceptres", "Foci", "Bucklers", "Targes", "Crest Shields", "Tower Shields", "One Hand Maces",
    "Two Hand Maces", "One Hand Swords", "Two Hand Swords", "Daggers", "Talismans", "Traps",
];
const TWO_HANDED: [&str; 8] = ["Bows", "Crossbows", "Quarterstaves", "Staves", "Talismans", "Traps", "Two Hand Maces", "Two Hand Swords"];
const PIECES: [&str; 4] = ["Body Armours", "Boots", "Gloves", "Helmets"];
/// Kind of defence: how the filter calls it and how it is said.
const DEFENCES: [(&str, &str, &str); 3] = [("str", "BaseArmour", "armadura"), ("dex", "BaseEvasion", "evasión"), ("int", "BaseEnergyShield", "escudo de energía")];

/// Size, text, border, background, sound, beam, icon on the map.
type Style = (u8, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str);

const JACKPOT: Style = (45, "255 0 0 255", "255 0 0 255", "255 255 255 255", "6 300", "Red", "0 Red Star");
const BEST: Style = (45, "0 20 40 255", "255 255 255 255", "90 225 255 255", "5 300", "Cyan", "0 Cyan Star");
const WEAPON: Style = (42, "150 240 255 255", "90 225 255 255", "0 45 75 255", "4 300", "Cyan", "1 Cyan Triangle");
const GEAR: Style = (40, "255 240 120 255", "90 225 255 255", "0 35 55 255", "3 250", "Cyan Temp", "2 Cyan Diamond");
const GEAR2: Style = (36, "225 215 130 255", "60 130 150 255", "10 25 35 230", "", "", "");
const BASE: Style = (38, "200 235 255 255", "120 180 220 255", "25 35 70 240", "2 150", "Blue Temp", "2 Blue Square");
const QUIET: Style = (34, "190 200 210 255", "90 100 110 255", "15 18 22 220", "", "", "");
const COIN_A: Style = (45, "255 255 255 255", "255 255 255 255", "240 90 35 255", "1 300", "Red", "0 Red Circle");
const COIN_B: Style = (42, "0 0 0 255", "0 0 0 255", "245 125 80 255", "2 300", "Yellow", "1 Yellow Circle");
const COIN_C: Style = (40, "0 0 0 255", "0 0 0 255", "240 190 110 255", "2 200", "White Temp", "2 White Circle");
const COIN_D: Style = (36, "235 205 150 255", "170 140 90 255", "45 32 15 240", "", "", "");
const COIN_E: Style = (32, "190 175 145 255", "90 80 60 255", "25 20 12 210", "", "", "");
const UNIQUE_A: Style = (45, "255 255 255 255", "255 255 255 255", "188 96 37 255", "1 300", "Red", "0 Orange Star");
const UNIQUE_B: Style = (40, "222 120 50 255", "188 96 37 255", "45 20 5 255", "3 250", "Brown", "1 Brown Star");
const UNIQUE_C: Style = (36, "200 110 50 255", "120 65 30 255", "30 15 5 230", "", "", "2 Brown Star");
const GEM: Style = (40, "60 240 215 255", "30 200 180 255", "0 40 40 255", "3 200", "Cyan Temp", "2 Cyan Cross");
const GEM_A: Style = (45, "255 255 255 255", "30 230 200 255", "0 95 85 255", "1 300", "Cyan", "0 Cyan Cross");
const JEWEL: Style = (42, "120 190 255 255", "120 190 255 255", "20 10 80 255", "3 300", "Blue", "1 Blue Hexagon");
const JEWEL2: Style = (36, "120 170 255 255", "70 110 200 255", "15 8 50 255", "", "", "2 Blue Hexagon");
const MAP_A: Style = (42, "0 0 0 255", "255 60 60 255", "235 235 235 255", "3 300", "White", "1 White Square");
const MAP: Style = (38, "0 0 0 255", "120 120 120 255", "190 190 190 255", "", "White Temp", "2 White Square");
const FRAGMENT: Style = (42, "255 255 255 255", "255 255 255 255", "150 60 200 255", "1 250", "Purple", "1 Purple Hexagon");
const FRAGMENT2: Style = (38, "215 130 240 255", "150 70 190 255", "40 5 60 255", "2 200", "Purple Temp", "2 Purple Hexagon");
const QUEST: Style = (42, "75 230 60 255", "75 230 60 255", "0 30 0 255", "3 250", "Green", "0 Green Pentagon");
const GOLD: Style = (34, "240 215 110 255", "110 95 40 255", "25 20 5 210", "", "", "");
const GOLD_A: Style = (38, "240 215 110 255", "110 95 40 255", "25 20 5 210", "", "", "");
const GOLD_B: Style = (28, "240 215 110 255", "110 95 40 255", "25 20 5 210", "", "", "");
const RARE: Style = (42, "255 0 255 255", "255 0 255 255", "60 0 60 255", "3 250", "Pink", "1 Pink Circle");
const SCRAP: Style = (30, "170 170 170 255", "170 170 170 255", "20 20 20 200", "", "", "");
const SCRAP2: Style = (30, "150 150 150 255", "110 110 110 255", "20 20 20 200", "", "", "");

struct Base {
    name: String,
    class: String,
    level: i64,
    defence: String,
}

struct Writer {
    out: Vec<String>,
    rules: usize,
    valid: HashSet<String>,
}

impl Writer {
    fn list<S: AsRef<str>>(&self, l: impl IntoIterator<Item = S>) -> String {
        let mut known = HashSet::new();
        let l = l.into_iter().map(|x| x.as_ref().to_string()).filter(|x| self.valid.contains(x) && known.insert(x.clone()));
        l.map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(" ")
    }
    fn exactly<S: AsRef<str>>(&self, l: impl IntoIterator<Item = S>) -> String {
        format!("BaseType == {}", self.list(l))
    }
    fn like<S: AsRef<str>>(&self, l: impl IntoIterator<Item = S>) -> String {
        format!("BaseType {}", self.list(l))
    }
    fn section(&mut self, t: String) {
        let line = "=".repeat(70);
        self.out.push(format!("\n#{line}\n# {t}\n#{line}"));
    }
    fn rule<S: AsRef<str>>(&mut self, name: String, conditions: &[S], s: Style) {
        let mut l = vec![format!("SetFontSize {}", s.0), format!("SetTextColor {}", s.1), format!("SetBorderColor {}", s.2), format!("SetBackgroundColor {}", s.3)];
        for (k, v) in [("PlayAlertSound", s.4), ("PlayEffect", s.5), ("MinimapIcon", s.6)] {
            if !v.is_empty() {
                l.push(format!("{k} {v}"));
            }
        }
        self.write(name, "Show", conditions, l);
    }
    fn hide<S: AsRef<str>>(&mut self, name: String, conditions: &[S]) {
        self.write(name, "Hide", conditions, vec!["SetFontSize 18".into()]);
    }
    fn write<S: AsRef<str>>(&mut self, name: String, kind: &str, conditions: &[S], style: Vec<String>) {
        let c: Vec<&str> = conditions.iter().map(AsRef::as_ref).collect();
        if c.iter().any(|c| matches!(c.trim_end(), "BaseType" | "Class" | "BaseType ==" | "Class ==")) {
            return; // without valid names there is no rule
        }
        self.rules += 1;
        let body: Vec<String> = c.iter().map(|x| x.to_string()).chain(style).map(|x| format!("\t{x}")).collect();
        self.out.push(format!("\n# {name}\n{kind}\n{}", body.join("\n")));
    }
}

fn class<S: AsRef<str>>(l: &[S]) -> String {
    format!("Class == {}", l.iter().map(|x| format!("\"{}\"", x.as_ref())).collect::<Vec<_>>().join(" "))
}

/// Makes the filter in that folder (by default, the one of the game). -> "name\thow many rules"
pub fn create(g: &Json, folder: Option<&std::path::Path>) -> Result<String, String> {
    if folder.is_none() {
        let _ = prices::renew(); // without internet, the saved prices are used
    }
    let (name, text, rules) = write(g)?;
    let folder = folder.map(|f| f.to_path_buf()).unwrap_or_else(|| crate::win::documents().join("My Games").join("Path of Exile 2"));
    std::fs::write(folder.join(format!("{name}.filter")), text).map_err(|e| format!("{}: {e}", T!("Algo falló")))?;
    Ok(format!("{name}\t{rules}"))
}

const RUNES: [&str; 14] = ["Adept", "Body", "Charging", "Desert", "Glacial", "Inspiration", "Iron", "Mind", "Rebirth", "Resolve", "Robust", "Stone", "Storm", "Ward"];

fn write(g: &Json) -> Result<(String, String, usize), String> {
    let read = |f: &str| data::read_json(&data::path(f)).ok_or_else(|| format!("{}: {f}", T!("Algo falló")));
    let (b, d) = (read("datos/bases.json")?, read("datos/objetos-es.json")?);
    let bases: Vec<Base> = b["bases"].as_object().into_iter().flatten().map(|(_, b)| Base { name: show(&b[0]), class: show(&b[1]), level: data::as_int(&b[2]), defence: show(&b[3]) }).collect();
    let values = |k: &str| d[k].as_object().into_iter().flatten().map(|x| x.1.clone()).collect::<Vec<_>>();
    let mut valid: HashSet<String> = values("bases").iter().map(|v| show(&v[0])).collect();
    valid.extend(values("otros").iter().chain(&values("gemas")).map(show));
    valid.extend(bases.iter().map(|b| b.name.clone()));
    let (p, prices) = (&g["perfil"], prices::current());
    let of = |k: &str| texts(p.list(k));
    let mut w = Writer { out: vec![], rules: 0, valid };

    // ---- what this build uses
    let used = of("armas");
    let mut weapons: Vec<&str> = WEAPONS.into_iter().filter(|a| used.iter().any(|u| u == a)).collect();
    if weapons.is_empty() {
        weapons = WEAPONS.to_vec();
    }
    let own: HashSet<String> = of("bases").into_iter().collect();
    // (best, good) bases of a class: the ones of the highest level and the ones the guide names
    let groups = |class: &str, defence: Option<&str>| -> (Vec<&str>, Vec<&str>) {
        let l: Vec<&Base> = bases.iter().filter(|b| b.class == class && defence.is_none_or(|d| b.defence == d) && !b.name.starts_with("Runeforged") && !b.name.starts_with("Runemastered")).collect();
        let Some(top) = l.iter().map(|b| b.level).max() else { return (vec![], vec![]) };
        let best: Vec<&str> = l.iter().filter(|b| b.level >= top - 5 || own.contains(&b.name) && b.level >= 40).map(|b| b.name.as_str()).collect();
        let good = l.iter().filter(|b| top - 14 <= b.level && b.level < top - 5 && !best.contains(&b.name.as_str())).map(|b| b.name.as_str()).collect();
        (best, good)
    };

    w.section(T!("1. UNICOS"));
    let named: String = of("unicos").join(", ").chars().take(150).collect();
    w.rule(T!("Los que usa la guia: {}", named), &[U.into(), w.exactly(of("bases_unicas"))], JACKPOT);
    let costly: Vec<&String> = prices.uniques.iter().filter(|u| u.2 >= prices.divine * 0.8).map(|u| &u.1).collect();
    let fair: Vec<&String> = prices.uniques.iter().filter(|u| u.2 < prices.divine * 0.8 && u.2 >= 5.0).map(|u| &u.1).collect();
    w.rule(T!("Bases que pueden ser muy valiosas"), &[U.into(), w.exactly(costly)], JACKPOT);
    w.rule(T!("Bases que pueden venderse"), &[U.into(), w.exactly(fair)], UNIQUE_A);
    w.rule(T!("Joyas unicas"), &[U.into(), class(&["Jewels"])], UNIQUE_A);
    w.rule(T!("De las clases que usas"), &[U.into(), class(&[&weapons[..], &["Rings", "Amulets", "Belts"]].concat())], UNIQUE_B);
    w.rule(T!("Los demas, sin sonido"), &[U], UNIQUE_C);

    w.section(T!("2. MISION, LLAVES Y ORO"));
    w.rule(T!("Objetos de mision"), &[class(&["Instance Local Items", "Quest Items"])], QUEST);
    w.rule(T!("Llaves"), &[w.exactly(["Bronze Key", "Gold Key", "Silver Key"])], QUEST);
    w.rule(T!("Oro: un monton grande"), &["StackSize >= 2000", "BaseType == \"Gold\""], GOLD_A);
    w.rule(T!("Oro en campana"), &["BaseType == \"Gold\"", CAMPAIGN], GOLD);
    w.rule(T!("Oro"), &["BaseType == \"Gold\""], GOLD_B);

    w.section(T!("3. MONEDAS, RUNAS, ESENCIAS Y DEMAS, SEGUN SU PRECIO EN POE.NINJA"));
    w.rule(T!("Runas que la guia lleva en el equipo"), &[w.exactly(of("runas"))], COIN_B);
    // what helps you level up is cheap, but in the campaign it has to be heard; in maps, the common runes are not needed
    // only names that the game knows: with one that it does not, the whole filter fails to load
    let runes = |a: &str, b: &str| -> Vec<String> { [a, b].iter().flat_map(|p| RUNES.iter().map(move |r| format!("{p}{r} Rune"))).collect() };
    let small = ["Orb of Transmutation", "Orb of Augmentation"].map(String::from);
    let common: Vec<String> = runes("", "Lesser ").into_iter().chain(small.clone()).collect();
    let mut essences: Vec<String> = w.valid.iter().filter(|n| n.contains("Essence of ") || n.starts_with("Gnawed ")).cloned().collect();
    essences.sort();
    let help: Vec<String> = runes("Greater ", "").into_iter().chain(essences).collect();
    w.rule(T!("Varios orbes exaltados juntos"), &["StackSize >= 5".into(), w.exactly(["Exalted Orb"])], COIN_A);
    w.rule(T!("Campana: joyero menor, abre huecos para gemas"), &[w.exactly(["Lesser Jeweller's Orb"]), CAMPAIGN.into()], COIN_B);
    let divine = if prices.divine != 0.0 { prices.divine } else { 300.0 };
    let mut things: Vec<(&String, f64)> = prices.order.iter().map(|n| (n, prices.things[n])).filter(|x| !x.0.starts_with("Uncut") && !(x.1 < 0.6 && common.contains(x.0))).collect();
    things.sort_by(|a, b| b.1.total_cmp(&a.1));
    let campaign_orbs = [
        "Regal Orb", "Exalted Orb", "Orb of Alchemy", "Greater Orb of Augmentation", "Greater Orb of Transmutation", "Artificer's Orb", "Lesser Jeweller's Orb", "Vaal Orb", "Chaos Orb",
    ];
    w.rule(T!("Campana: orbes que sirven para mejorar equipo"), &[w.exactly(campaign_orbs), CAMPAIGN.into()], COIN_C);
    let steps = [
        (f64::MAX, divine * 0.5, "Medio divino o mas", JACKPOT),
        (divine * 0.5, 15.0, "15 exaltados o mas", COIN_A),
        (15.0, 3.0, "3 exaltados o mas", COIN_B),
        (3.0, 0.6, "Cerca de un exaltado", COIN_C),
        (0.6, f64::MIN, "Valen poco, sin sonido", COIN_D),
    ];
    for (below, from, t, style) in steps {
        let l: Vec<&String> = things.iter().filter(|x| x.1 >= from && x.1 < below && !(from != divine * 0.5 && x.1 >= divine * 0.5)).map(|x| x.0).collect();
        if from == f64::MIN {
            w.rule(T!("Campana: esencias, runas y huesos para mejorar equipo"), &[w.exactly(&help), CAMPAIGN.into()], COIN_C);
        }
        w.rule(T!(t), &[w.exactly(l)], style);
    }
    w.rule(T!("Campana: runas menores y orbes chicos"), &[w.exactly(&common), CAMPAIGN.into()], COIN_D);
    w.rule(T!("Mapas: orbes chicos"), &[w.exactly(&small)], COIN_E);
    w.hide(T!("Mapas: runas comunes"), &[w.exactly(&common[..common.len() - 2])]);
    let minor = ["Scroll of Wisdom", "Regal Shard", "Artificer's Shard", "Transmutation Shard", "Alchemy Shard"];
    w.rule(T!("Campana: pergaminos y fragmentos"), &[w.exactly(minor), CAMPAIGN.into()], COIN_E);
    w.hide(T!("Mapas: pergaminos y fragmentos"), &[w.exactly(minor)]);
    w.rule(T!("Otras runas y nucleos"), &[class(&["Augment", "Wombgifts"])], COIN_C);
    w.rule(T!("Monedas nuevas, que este filtro no conoce"), &[class(&["Stackable Currency", "Incubators", "Omen", "Coin"])], RARE);

    w.section(T!("4. GEMAS"));
    const SKILL: &str = "BaseType \"Uncut Skill Gem\"";
    const SKILL_SPIRIT: &str = "BaseType \"Uncut Skill Gem\" \"Uncut Spirit Gem\"";
    w.rule(T!("En bruto nivel 20"), &["GemLevel >= 20", SKILL_SPIRIT], JACKPOT);
    w.rule(T!("En bruto nivel 19 y soporte nivel 5"), &["GemLevel 19", SKILL_SPIRIT], GEM_A);
    w.rule(T!("Soporte nivel 5"), &["GemLevel >= 5", "BaseType \"Uncut Support Gem\""], GEM_A);
    w.rule(T!("Espiritu y soporte"), &["BaseType \"Uncut Spirit Gem\" \"Uncut Support Gem\""], GEM);
    w.rule(T!("Habilidad en campana"), &[SKILL, CAMPAIGN], GEM);
    for (n, a) in [(18, 100), (17, 78), (16, 75), (15, 71), (14, 67)] {
        w.rule(T!("Habilidad nivel {}", n), &[format!("GemLevel {n}"), SKILL.into(), format!("AreaLevel <= {a}")], GEM);
    }
    w.hide(T!("Habilidad ya superada"), &[SKILL]);
    w.rule(T!("Otras gemas"), &[class(&["Skill Gems", "Support Gems"])], GEM);

    w.section(T!("5. JOYAS"));
    let of_guide = |c: &str| bases.iter().filter(|b| b.class == c && own.contains(&b.name)).map(|b| b.name.as_str()).collect::<Vec<_>>();
    let jewels = class(&["Jewels"]);
    w.rule(T!("Las que usa la guia"), &[NMR.into(), jewels.clone(), w.exactly(of_guide("Jewels"))], JEWEL);
    let to_sell = ["Time-Lost Emerald", "Time-Lost Sapphire", "Time-Lost Ruby", "Time-Lost Diamond", "Diamond"];
    w.rule(T!("Time-Lost y Diamond: para vender"), &[NMR.into(), jewels.clone(), w.exactly(to_sell)], JEWEL);
    w.rule(T!("Las demas, sin sonido"), &[NMR.into(), jewels], JEWEL2);

    w.section(T!("6. WAYSTONES, FRAGMENTOS Y LLAVES"));
    let ws = class(&["Waystones"]);
    w.rule(T!("Waystones 15 y 16"), &["WaystoneTier >= 15", &ws], MAP_A);
    for (t, a) in [(14, 78), (12, 75), (10, 73), (8, 71), (6, 69), (4, 67), (1, 64)] {
        w.rule(T!("Waystone {}+ que te hace subir", t), &[format!("WaystoneTier >= {t}"), ws.clone(), format!("AreaLevel <= {a}")], MAP_A);
    }
    w.hide(T!("Waystones bajas en mapas altos"), &["WaystoneTier <= 9", &ws, "AreaLevel >= 79"]);
    w.rule(T!("Resto de waystones"), &[ws], MAP);
    w.rule(T!("Llaves de jefes y bitacoras"), &[class(&["Pinnacle Keys", "Vault Keys", "Expedition Logbook"])], FRAGMENT);
    w.rule(T!("Pruebas de ascension"), &[w.exactly(["Djinn Barya", "Inscribed Ultimatum"])], FRAGMENT2);
    w.rule(T!("Tablillas y fragmentos"), &["Class \"Map Fragments\" \"Tablet\""], FRAGMENT2);

    w.section(T!("7. ARMAS DE LA BUILD: {}", weapons.join(", ")));
    for c in &weapons {
        let (best, good) = groups(c, None);
        let (cl, sockets) = (class(&[c]), if TWO_HANDED.contains(c) { 3 } else { 2 });
        let (top, all) = (w.like(&best), w.like(best.iter().chain(&good)));
        w.rule(T!("{}: mejores bases con sockets de mas", c), &[NMR, NC, &format!("Sockets >= {sockets}"), &cl, &top], BEST);
        w.rule(T!("{}: mejores bases con mas calidad de la normal", c), &[NMR, NC, "Quality >= 21", &cl, &top], BEST);
        w.rule(T!("{}: raro de tier alto", c), &[R, T4, &cl, MAPS], BEST);
        w.rule(T!("{}: mejores bases raras", c), &[R, "ItemLevel >= 78", &cl, &top], BEST);
        w.rule(T!("{}: buenas bases raras", c), &[R, &cl, &all], WEAPON);
        w.rule(T!("{}: cualquier raro en campana y primeros mapas", c), &[R, &cl, "AreaLevel <= 74"], WEAPON);
        w.rule(T!("{}: raros restantes", c), &[R, &cl], GEAR2);
        w.rule(T!("{}: bases para craftear", c), &[NM, NC, "ItemLevel >= 82", &cl, &top], BASE);
        let mut along: Vec<(i64, &str)> = bases.iter().filter(|b| b.class == *c && b.level <= 64 && !b.name.starts_with("Rune")).map(|b| (b.level, b.name.as_str())).collect();
        along.sort();
        along.dedup();
        for (rarity, t, more, style) in [(M, "{} magico", 10, GEAR), (N, "{} blanco", 8, QUIET)] {
            for (level, name) in &along {
                let area = [format!("AreaLevel >= {}", (level - 1).max(1)), format!("AreaLevel <= {}", level + more)];
                w.rule(T!(t, name), &[rarity, &cl, &w.exactly([name]), &area[0], &area[1]], style);
            }
        }
    }

    w.section(T!("8. ARMADURAS"));
    let (armour, wanted) = (class(&PIECES), of("defensas"));
    let every = ["str", "dex", "int"].map(String::from).to_vec();
    for df in if wanted.is_empty() { &every } else { &wanted } {
        let parts: Vec<&str> = df.split('_').collect();
        let said = DEFENCES.iter().filter(|d| parts.contains(&d.0)).map(|d| T!(d.2)).collect::<Vec<_>>().join(&T!(" y "));
        let has: Vec<String> = DEFENCES.iter().map(|d| format!("{} {}", d.1, if parts.contains(&d.0) { "> 0" } else { "0" })).collect();
        let (mut best, mut good) = (vec![], vec![]);
        for c in PIECES {
            let (a, b) = groups(c, Some(df));
            best.extend(a);
            good.extend(b);
        }
        let (top, all) = (w.like(&best), w.like(best.iter().chain(&good)));
        let with = |first: &[&str], last: &str| -> Vec<String> { first.iter().map(|x| x.to_string()).chain(has.iter().cloned()).chain([last.to_string()]).collect() };
        w.rule(T!("{}: sockets de mas", said), &[NMR, NC, "Sockets >= 2", &class(&["Boots", "Gloves", "Helmets"]), &top], BEST);
        w.rule(T!("{}: pechera con sockets de mas", said), &[NMR, NC, "Sockets >= 3", &class(&["Body Armours"]), &top], BEST);
        w.rule(T!("{}: mejores bases con mas calidad de la normal", said), &[NMR, NC, "Quality >= 21", &armour, &top], BEST);
        w.rule(T!("{}: rara de tier alto", said), &with(&[R, T4, &armour], MAPS), BEST);
        w.rule(T!("{}: mejores bases raras", said), &[R, "ItemLevel >= 80", &armour, &top], BEST);
        w.rule(T!("{}: buenas bases raras", said), &[R, &armour, &all], GEAR);
        w.rule(T!("{}: raras hasta mapas medios", said), &with(&[R, &armour], "AreaLevel <= 74"), GEAR);
        w.rule(T!("{}: bases para craftear", said), &[NM, NC, "ItemLevel >= 82", &armour, &top], BASE);
        w.rule(T!("{}: magicas en campana", said), &with(&[M, &armour], "AreaLevel <= 45"), QUIET);
        w.rule(T!("{}: blancas al empezar", said), &with(&[N, &armour], "AreaLevel <= 12"), QUIET);
    }
    let mut seen = HashSet::new();
    for t in wanted.iter().flat_map(|d| d.split('_')).filter(|t| seen.insert(t.to_string())) {
        if let Some(d) = DEFENCES.iter().find(|d| d.0 == t) {
            w.rule(T!("Otras raras con {} en campana", T!(d.2)), &[R, &armour, &format!("{} > 0", d.1), CAMPAIGN], GEAR2);
        }
    }
    w.rule(T!("Botas magicas en campana (velocidad)"), &[M, &class(&["Boots"]), CAMPAIGN], QUIET);

    w.section(T!("9. ANILLOS, AMULETOS, CINTURONES, FRASCOS Y VIALES"));
    let jw = class(&["Rings", "Amulets", "Belts"]);
    w.rule(T!("Raro de tier alto"), &[R, T4, &jw, MAPS], BEST);
    w.rule(T!("Cinturon blanco: con Orb of Chance puede salir Headhunter o Mageblood"), &[N, NC, &w.exactly(["Heavy Belt", "Utility Belt"]), MAPS], UNIQUE_A);
    w.rule(T!("Raros"), &[R, &jw], GEAR);
    w.rule(T!("Magicos en campana"), &[M, &jw, CAMPAIGN], GEAR2);
    w.rule(T!("Blancos al empezar"), &[N, &jw, "AreaLevel <= 30"], QUIET);
    let flasks = [("Lesser", 6), ("Medium", 12), ("Greater", 19), ("Grand", 26), ("Giant", 34), ("Colossal", 44), ("Gargantuan", 54), ("Transcendent", 64), ("Ultimate", 74)];
    for (f, a) in flasks {
        w.rule(T!("Frascos {}", f), &[NM, &w.exactly([format!("{f} Life Flask"), format!("{f} Mana Flask")]), &format!("AreaLevel <= {a}")], GEAR2);
    }
    w.rule(T!("Frascos Ultimate de nivel alto"), &[NM, "ItemLevel >= 82", &w.exactly(["Ultimate Life Flask", "Ultimate Mana Flask"])], QUIET);
    let charms = class(&["Charms"]);
    w.rule(T!("Viales en campana"), &[NM, &charms, CAMPAIGN], GEAR2);
    let kept = [of_guide("Charms"), vec!["Golden Charm", "Silver Charm"]].concat();
    w.rule(T!("Viales de la guia en mapas"), &[NM, "ItemLevel >= 80", &charms, &w.exactly(kept)], QUIET);

    w.section(T!("10. LO QUE NO USA LA BUILD"));
    let gear = [&PIECES[..], &WEAPONS[..]].concat();
    w.rule(T!("Campana: con socket sirve para desguazar"), &[NMR, "Sockets > 0", &class(&gear), CAMPAIGN], SCRAP);
    w.rule(T!("Campana: con calidad sirve para desguazar"), &[NMR, "Quality > 0", &class(&gear), CAMPAIGN], SCRAP2);
    let rest = [&gear[..], &["Rings", "Amulets", "Belts", "Charms", "Life Flasks", "Mana Flasks"]].concat();
    w.hide(T!("Resto del equipo"), &[NMR, &class(&rest)]);
    w.section(T!("11. Lo que este filtro no conoce sale en rosa, para que nada se pierda"));
    w.rule::<&str>(T!("Desconocido"), &[], RARE);

    let line = format!("#{}", "=".repeat(70));
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let made = T!("Creado por Asistente PoE2 el {}", format!("{:02}-{:02}-{:04}", t.wDay, t.wMonth, t.wYear));
    let source = if g.yes("fuente") { T!(" con la guia {}", g.text("fuente")) } else { String::new() };
    let head = vec![
        line.clone(),
        format!("# {}", T!("Filtro para: {} ({})", g.text("nombre"), g.text("ascendencia"))),
        format!("# {made}{source}"),
        format!("# {}", T!("SONIDOS: 6 premio gordo, 5 lo mejor para la build, 4 arma de la build, 3 otro equipo y gemas, 1 caro, 2 moneda")),
        line,
    ];
    let text = ([head, w.out].concat().join("\n") + "\n").replace('\n', "\r\n");
    static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(build|guide|leveling and endgame)\b").unwrap());
    let plain: String = g.text("nombre").chars().filter(|c| c.is_ascii_alphanumeric() || " _-".contains(*c)).collect();
    let short = WORDS.replace_all(&plain, "").split_whitespace().collect::<Vec<_>>().join(" ");
    let name = format!("{} - {}", T!("Asistente||filtro"), short.chars().take(50).collect::<String>());
    Ok((name, text, w.rules))
}
