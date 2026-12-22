//! The active guide. It can be changed from the application without closing anything.
use crate::T;
use crate::data::{self, Get, Json};
use std::collections::HashSet;
use std::sync::{Arc, LazyLock, RwLock};

pub const ARMOUR: [&str; 7] = ["Body Armour", "Helmet", "Gloves", "Boots", "Ring", "Amulet", "Belt"];
/// Category of the item -> (class in the item filters of the game, how it is called)
pub const WEAPONS: [(&str, &str, &str); 20] = [
    ("Bow", "Bows", "arco"),
    ("Quiver", "Quivers", "carcaj"),
    ("Crossbow", "Crossbows", "ballesta"),
    ("Spear", "Spears", "lanza"),
    ("Warstaff", "Quarterstaves", "bastón de combate"),
    ("Staff", "Staves", "báculo"),
    ("Wand", "Wands", "varita"),
    ("Sceptre", "Sceptres", "cetro"),
    ("Focus", "Foci", "foco"),
    ("Buckler", "Bucklers", "broquel"),
    ("Targe", "Targes", "tarja"),
    ("CrestShield", "Crest Shields", "escudo blasonado"),
    ("Shield", "Tower Shields", "escudo de torre"),
    ("One Hand Mace", "One Hand Maces", "maza de una mano"),
    ("Two Hand Mace", "Two Hand Maces", "maza a dos manos"),
    ("One Hand Sword", "One Hand Swords", "espada de una mano"),
    ("Two Hand Sword", "Two Hand Swords", "espada a dos manos"),
    ("Dagger", "Daggers", "daga"),
    ("Talisman", "Talismans", "talismán de druida"),
    ("TrapTool", "Traps", "trampa"),
];

pub fn weapon_class(category: &str) -> Option<&'static str> {
    WEAPONS.iter().find(|w| w.0 == category).map(|w| w.1)
}

#[derive(Default)]
pub struct Guide {
    pub d: Json,
    weapons: HashSet<String>,
    pub uniques: HashSet<String>,
    pub runes: HashSet<String>,
}

static GUIDE: LazyLock<RwLock<Arc<Guide>>> = LazyLock::new(Default::default);

pub fn active() -> Arc<Guide> {
    GUIDE.read().unwrap().clone()
}

pub fn set(d: Json) {
    let of = |k: &str| data::texts(d["perfil"].list(k)).into_iter().collect();
    *GUIDE.write().unwrap() = Arc::new(Guide { weapons: of("armas"), uniques: of("unicos"), runes: of("runas"), d });
}

pub fn load() {
    if let Some(d) = data::read_json(&data::path("datos/guia.json")) {
        set(d);
    }
}

impl Guide {
    /// Whether this build can wear that kind of item.
    pub fn uses(&self, category: &str) -> bool {
        ARMOUR.contains(&category) || weapon_class(category).is_some_and(|c| self.weapons.is_empty() || self.weapons.contains(c))
    }

    /// In the rewards where you choose one, says which one the guide recommends.
    pub fn choice(&self, reward: &str) -> String {
        let of = |k: &str| self.d["elecciones"].opt(k).map(data::as_int);
        let two = |k: &str, a: &str, b: &str| of(k).map(|v| if v == 0 { T!(a) } else { T!(b) });
        let poison = match of("QuestFlagRewardPassiveSnakeLadyPotion_") {
            Some(0) => Some(T!("umbral de aturdimiento")),
            Some(1) => Some(T!("umbral de estados alterados")),
            Some(2) => Some(T!("regeneración de maná")),
            _ => None,
        };
        let marks = [
            ("{talisman}", two("QuestFlagRewardPassiveMedallion", "cargas de viales", "duración de los viales")),
            ("{veneno}", poison),
            ("{frasco}", two("QuestFlagRewardPassiveJusticeScaleActive", "curación de frascos de vida", "recuperación de frascos de maná")),
            ("{karui}", two("QuestFlagRewardPassiveAct4Totem", "la lección de Kaom, más defensas", "la lección de Rakiata, la de desvío")),
            ("{tatuaje}", two("QuestFlagRewardPassiveTattoo1_", "los atributos", "las resistencias")),
        ];
        let mut t = reward.to_string();
        for (mark, option) in marks {
            if t.contains(mark) {
                t = t.replace(mark, &option.map(|o| T!(". Tu guía elige {}", o)).unwrap_or_else(|| T!(". Elige la que prefieras")));
            }
        }
        t
    }
}
