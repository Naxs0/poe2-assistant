"""Crea un filtro de objetos de PoE2 a partir de una guia: lo que usa la build destaca y suena, lo demas se oculta.

Los nombres y clases salen de datos/bases.json y objetos-es.json; el valor de monedas y unicos, de poe.ninja.
"""
import ctypes
import json
import os
import re
import time

from idioma import T
from objetos import RAIZ

NM, NMR = "Rarity Normal Magic", "Rarity Normal Magic Rare"
R, M, N, U, NC = "Rarity Rare", "Rarity Magic", "Rarity Normal", "Rarity Unique", "Corrupted False"
CAMP, MAPS, T4 = "AreaLevel <= 64", "AreaLevel >= 65", "UnidentifiedItemTier >= 4"
ARMAS = ["Bows", "Quivers", "Crossbows", "Spears", "Quarterstaves", "Staves", "Wands", "Sceptres", "Foci", "Bucklers", "Targes", "Crest Shields", "Tower Shields", "One Hand Maces", "Two Hand Maces",
         "One Hand Swords", "Two Hand Swords", "Daggers", "Talismans", "Traps"]
PIEZAS = ["Body Armours", "Boots", "Gloves", "Helmets"]
RUNAS = ["Adept", "Body", "Charging", "Desert", "Glacial", "Inspiration", "Iron", "Mind", "Rebirth", "Resolve", "Robust", "Stone", "Storm", "Ward"]
DEFENSA = {"str": "BaseArmour", "dex": "BaseEvasion", "int": "BaseEnergyShield"}
DICE = {"str": "armadura", "dex": "evasión", "int": "escudo de energía"}


def est(tam, texto, borde, fondo, sonido=None, haz=None, icono=None):
    return [f"SetFontSize {tam}", f"SetTextColor {texto}", f"SetBorderColor {borde}", f"SetBackgroundColor {fondo}"] + (
        [f"PlayAlertSound {sonido}"] if sonido else []) + ([f"PlayEffect {haz}"] if haz else []) + ([f"MinimapIcon {icono}"] if icono else [])


S = {
    "gordo": est(45, "255 0 0 255", "255 0 0 255", "255 255 255 255", "6 300", "Red", "0 Red Star"),
    "mejor": est(45, "0 20 40 255", "255 255 255 255", "90 225 255 255", "5 300", "Cyan", "0 Cyan Star"),
    "arma": est(42, "150 240 255 255", "90 225 255 255", "0 45 75 255", "4 300", "Cyan", "1 Cyan Triangle"),
    "equipo": est(40, "255 240 120 255", "90 225 255 255", "0 35 55 255", "3 250", "Cyan Temp", "2 Cyan Diamond"),
    "equipo2": est(36, "225 215 130 255", "60 130 150 255", "10 25 35 230"),
    "base": est(38, "200 235 255 255", "120 180 220 255", "25 35 70 240", "2 150", "Blue Temp", "2 Blue Square"),
    "callado": est(34, "190 200 210 255", "90 100 110 255", "15 18 22 220"),
    "mA": est(45, "255 255 255 255", "255 255 255 255", "240 90 35 255", "1 300", "Red", "0 Red Circle"),
    "mB": est(42, "0 0 0 255", "0 0 0 255", "245 125 80 255", "2 300", "Yellow", "1 Yellow Circle"),
    "mC": est(40, "0 0 0 255", "0 0 0 255", "240 190 110 255", "2 200", "White Temp", "2 White Circle"),
    "mD": est(36, "235 205 150 255", "170 140 90 255", "45 32 15 240"),
    "mE": est(32, "190 175 145 255", "90 80 60 255", "25 20 12 210"),
    "uA": est(45, "255 255 255 255", "255 255 255 255", "188 96 37 255", "1 300", "Red", "0 Orange Star"),
    "uB": est(40, "222 120 50 255", "188 96 37 255", "45 20 5 255", "3 250", "Brown", "1 Brown Star"),
    "uC": est(36, "200 110 50 255", "120 65 30 255", "30 15 5 230", None, None, "2 Brown Star"),
    "gema": est(40, "60 240 215 255", "30 200 180 255", "0 40 40 255", "3 200", "Cyan Temp", "2 Cyan Cross"),
    "gemaA": est(45, "255 255 255 255", "30 230 200 255", "0 95 85 255", "1 300", "Cyan", "0 Cyan Cross"),
    "joya": est(42, "120 190 255 255", "120 190 255 255", "20 10 80 255", "3 300", "Blue", "1 Blue Hexagon"),
    "joya2": est(36, "120 170 255 255", "70 110 200 255", "15 8 50 255", None, None, "2 Blue Hexagon"),
    "mapaA": est(42, "0 0 0 255", "255 60 60 255", "235 235 235 255", "3 300", "White", "1 White Square"),
    "mapa": est(38, "0 0 0 255", "120 120 120 255", "190 190 190 255", None, "White Temp", "2 White Square"),
    "frag": est(42, "255 255 255 255", "255 255 255 255", "150 60 200 255", "1 250", "Purple", "1 Purple Hexagon"),
    "frag2": est(38, "215 130 240 255", "150 70 190 255", "40 5 60 255", "2 200", "Purple Temp", "2 Purple Hexagon"),
    "mision": est(42, "75 230 60 255", "75 230 60 255", "0 30 0 255", "3 250", "Green", "0 Green Pentagon"),
    "oro": est(34, "240 215 110 255", "110 95 40 255", "25 20 5 210"),
    "oroA": est(38, "240 215 110 255", "110 95 40 255", "25 20 5 210"),
    "oroB": est(28, "240 215 110 255", "110 95 40 255", "25 20 5 210"),
    "raro": est(42, "255 0 255 255", "255 0 255 255", "60 0 60 255", "3 250", "Pink", "1 Pink Circle"),
}


def crear(g, carpeta=None):
    with open(os.path.join(RAIZ, "datos", "bases.json"), encoding="utf-8") as f:
        bases = list(json.load(f)["bases"].values())
    with open(os.path.join(RAIZ, "datos", "objetos-es.json"), encoding="utf-8") as f:
        d = json.load(f)
    validos = {v[0] for v in d["bases"].values()} | set(d["otros"].values()) | set(d["gemas"].values()) | {b[0] for b in bases}
    import precios
    pr = precios.Precios()
    try:
        pr.renovar()
    except Exception:  # sin internet: usa los precios guardados
        pass
    p = g["perfil"]
    salida, total = [], [0]

    def lista(l):
        return " ".join(f'"{x}"' for x in dict.fromkeys(l) if x in validos)

    def sec(t):
        salida.append(f"\n#{'=' * 70}\n# {t}\n#{'=' * 70}")

    def regla(nombre, cond, estilo, tipo="Show"):
        if any(re.match(r"(BaseType|Class)( ==)?\s*$", c) for c in cond):
            return  # sin nombres validos no hay regla
        total[0] += 1
        salida.append(f"\n# {nombre}\n{tipo}\n" + "\n".join("\t" + x for x in cond + estilo))

    def ocultar(nombre, cond):
        regla(nombre, cond, ["SetFontSize 18"], "Hide")
    eq, como, clase = (lambda l: "BaseType == " + lista(l)), (lambda l: "BaseType " + lista(l)), (lambda l: "Class == " + " ".join(f'"{x}"' for x in l))

    # ---- que usa esta build
    armas = [a for a in ARMAS if a in p["armas"]] or ARMAS
    propias = set(p["bases"])

    def grupos(cls, defensa=None):
        """(mejores, buenas) bases de una clase: las de nivel mas alto y las que nombra la guia."""
        l = [b for b in bases if b[1] == cls and (defensa is None or b[3] == defensa) and not b[0].startswith(("Runeforged", "Runemastered"))]
        if not l:
            return [], []
        tope = max(b[2] for b in l)
        a = [b[0] for b in l if b[2] >= tope - 5 or b[0] in propias and b[2] >= 40]
        return a, [b[0] for b in l if tope - 14 <= b[2] < tope - 5 and b[0] not in a]

    sec(T("1. UNICOS"))
    regla(T("Los que usa la guia: {}", ", ".join(p["unicos"])[:150]), [U, eq(p["bases_unicas"])], S["gordo"])
    caro, medio = {}, {}
    for _, b, v in pr.d["unicos"]:
        if v >= pr.d["divino"] * 0.8:
            caro[b] = 1
        elif v >= 5:
            medio[b] = 1
    regla(T("Bases que pueden ser muy valiosas"), [U, eq(caro)], S["gordo"])
    regla(T("Bases que pueden venderse"), [U, eq(medio)], S["uA"])
    regla(T("Joyas unicas"), [U, clase(["Jewels"])], S["uA"])
    regla(T("De las clases que usas"), [U, clase(armas + ["Rings", "Amulets", "Belts"])], S["uB"])
    regla(T("Los demas, sin sonido"), [U], S["uC"])

    sec(T("2. MISION, LLAVES Y ORO"))
    regla(T("Objetos de mision"), [clase(["Instance Local Items", "Quest Items"])], S["mision"])
    regla(T("Llaves"), [eq(["Bronze Key", "Gold Key", "Silver Key"])], S["mision"])
    regla(T("Oro: un monton grande"), ["StackSize >= 2000", 'BaseType == "Gold"'], S["oroA"])
    regla(T("Oro en campana"), ['BaseType == "Gold"', CAMP], S["oro"])
    regla(T("Oro"), ['BaseType == "Gold"'], S["oroB"])

    sec(T("3. MONEDAS, RUNAS, ESENCIAS Y DEMAS, SEGUN SU PRECIO EN POE.NINJA"))
    regla(T("Runas que la guia lleva en el equipo"), [eq(p["runas"])], S["mB"])
    # lo que sirve para subir de nivel vale poco, pero en campana tiene que oirse; en mapas, las runas comunes sobran
    # solo nombres que el juego conoce: con uno que no, el filtro entero no carga
    comunes = [f"{p}{r} Rune" for p in ("", "Lesser ") for r in RUNAS]
    ayuda = [f"{p}{r} Rune" for p in ("Greater ", "") for r in RUNAS] + sorted(n for n in validos if "Essence of " in n or n.startswith("Gnawed "))
    chicos = ["Orb of Transmutation", "Orb of Augmentation"]
    regla(T("Varios orbes exaltados juntos"), ["StackSize >= 5", eq(["Exalted Orb"])], S["mA"])
    regla(T("Campana: joyero menor, abre huecos para gemas"), [eq(["Lesser Jeweller's Orb"]), CAMP], S["mB"])
    tramos, dv = {"gordo": [], "mA": [], "mB": [], "mC": [], "mD": []}, pr.d["divino"] or 300
    for n, v in sorted(pr.d["cosas"].items(), key=lambda x: -x[1]):
        if n.startswith("Uncut") or v < 0.6 and n in comunes + chicos:
            continue
        tramos["gordo" if v >= dv * 0.5 else "mA" if v >= 15 else "mB" if v >= 3 else "mC" if v >= 0.6 else "mD"].append(n)
    regla(T("Campana: orbes que sirven para mejorar equipo"), [eq(["Regal Orb", "Exalted Orb", "Orb of Alchemy", "Greater Orb of Augmentation", "Greater Orb of Transmutation", "Artificer's Orb", "Lesser Jeweller's Orb", "Vaal Orb", "Chaos Orb"]), CAMP], S["mC"])
    for k, t in (("gordo", T("Medio divino o mas")), ("mA", T("15 exaltados o mas")), ("mB", T("3 exaltados o mas")), ("mC", T("Cerca de un exaltado")), ("mD", T("Valen poco, sin sonido"))):
        if k == "mD":
            regla(T("Campana: esencias, runas y huesos para mejorar equipo"), [eq(ayuda), CAMP], S["mC"])
        regla(t, [eq(tramos[k])], S[k])
    regla(T("Campana: runas menores y orbes chicos"), [eq(comunes + chicos), CAMP], S["mD"])
    regla(T("Mapas: orbes chicos"), [eq(chicos)], S["mE"])
    ocultar(T("Mapas: runas comunes"), [eq(comunes)])
    menor = ["Scroll of Wisdom", "Regal Shard", "Artificer's Shard", "Transmutation Shard", "Alchemy Shard"]
    regla(T("Campana: pergaminos y fragmentos"), [eq(menor), CAMP], S["mE"])
    ocultar(T("Mapas: pergaminos y fragmentos"), [eq(menor)])
    regla(T("Otras runas y nucleos"), [clase(["Augment", "Wombgifts"])], S["mC"])
    regla(T("Monedas nuevas, que este filtro no conoce"), [clase(["Stackable Currency", "Incubators", "Omen", "Coin"])], S["raro"])

    sec(T("4. GEMAS"))
    regla(T("En bruto nivel 20"), ["GemLevel >= 20", 'BaseType "Uncut Skill Gem" "Uncut Spirit Gem"'], S["gordo"])
    regla(T("En bruto nivel 19 y soporte nivel 5"), ["GemLevel 19", 'BaseType "Uncut Skill Gem" "Uncut Spirit Gem"'], S["gemaA"])
    regla(T("Soporte nivel 5"), ["GemLevel >= 5", 'BaseType "Uncut Support Gem"'], S["gemaA"])
    regla(T("Espiritu y soporte"), ['BaseType "Uncut Spirit Gem" "Uncut Support Gem"'], S["gema"])
    regla(T("Habilidad en campana"), ['BaseType "Uncut Skill Gem"', CAMP], S["gema"])
    for n, a in ((18, 100), (17, 78), (16, 75), (15, 71), (14, 67)):
        regla(T("Habilidad nivel {}", n), [f"GemLevel {n}", 'BaseType "Uncut Skill Gem"', f"AreaLevel <= {a}"], S["gema"])
    ocultar(T("Habilidad ya superada"), ['BaseType "Uncut Skill Gem"'])
    regla(T("Otras gemas"), [clase(["Skill Gems", "Support Gems"])], S["gema"])

    sec(T("5. JOYAS"))
    joyas = [b[0] for b in bases if b[1] == "Jewels" and b[0] in propias]
    regla(T("Las que usa la guia"), [NMR, clase(["Jewels"]), eq(joyas)], S["joya"])
    regla(T("Time-Lost y Diamond: para vender"), [NMR, clase(["Jewels"]), eq(["Time-Lost Emerald", "Time-Lost Sapphire", "Time-Lost Ruby", "Time-Lost Diamond", "Diamond"])], S["joya"])
    regla(T("Las demas, sin sonido"), [NMR, clase(["Jewels"])], S["joya2"])

    sec(T("6. WAYSTONES, FRAGMENTOS Y LLAVES"))
    w = clase(["Waystones"])
    regla(T("Waystones 15 y 16"), ["WaystoneTier >= 15", w], S["mapaA"])
    for t, a in ((14, 78), (12, 75), (10, 73), (8, 71), (6, 69), (4, 67), (1, 64)):
        regla(T("Waystone {}+ que te hace subir", t), [f"WaystoneTier >= {t}", w, f"AreaLevel <= {a}"], S["mapaA"])
    ocultar(T("Waystones bajas en mapas altos"), ["WaystoneTier <= 9", w, "AreaLevel >= 79"])
    regla(T("Resto de waystones"), [w], S["mapa"])
    regla(T("Llaves de jefes y bitacoras"), [clase(["Pinnacle Keys", "Vault Keys", "Expedition Logbook"])], S["frag"])
    regla(T("Pruebas de ascension"), [eq(["Djinn Barya", "Inscribed Ultimatum"])], S["frag2"])
    regla(T("Tablillas y fragmentos"), ['Class "Map Fragments" "Tablet"'], S["frag2"])

    sec(T("7. ARMAS DE LA BUILD: {}", ", ".join(armas)))
    for c in armas:
        a, b = grupos(c)
        cl = clase([c])
        regla(T("{}: mejores bases con sockets de mas", c), [NMR, NC, f"Sockets >= {3 if c in ('Bows', 'Crossbows', 'Quarterstaves', 'Staves', 'Talismans', 'Traps', 'Two Hand Maces', 'Two Hand Swords') else 2}", cl, como(a)], S["mejor"])
        regla(T("{}: mejores bases con mas calidad de la normal", c), [NMR, NC, "Quality >= 21", cl, como(a)], S["mejor"])
        regla(T("{}: raro de tier alto", c), [R, T4, cl, MAPS], S["mejor"])
        regla(T("{}: mejores bases raras", c), [R, "ItemLevel >= 78", cl, como(a)], S["mejor"])
        regla(T("{}: buenas bases raras", c), [R, cl, como(a + b)], S["arma"])
        regla(T("{}: cualquier raro en campana y primeros mapas", c), [R, cl, "AreaLevel <= 74"], S["arma"])
        regla(T("{}: raros restantes", c), [R, cl], S["equipo2"])
        regla(T("{}: bases para craftear", c), [NM, NC, "ItemLevel >= 82", cl, como(a)], S["base"])
        prog = sorted({(b[2], b[0]) for b in bases if b[1] == c and b[2] <= 64 and not b[0].startswith("Rune")})
        for nivel, nombre in prog:
            regla(T("{} magico", nombre), [M, cl, eq([nombre]), f"AreaLevel >= {max(1, nivel - 1)}", f"AreaLevel <= {nivel + 10}"], S["equipo"])
        for nivel, nombre in prog:
            regla(T("{} blanco", nombre), [N, cl, eq([nombre]), f"AreaLevel >= {max(1, nivel - 1)}", f"AreaLevel <= {nivel + 8}"], S["callado"])

    sec(T("8. ARMADURAS"))
    ar = clase(PIEZAS)
    for df in p["defensas"] or ["str", "dex", "int"]:
        tipos = [t for t in ("str", "dex", "int") if t in df.split("_")]
        dice = T(" y ").join(T(DICE[t]) for t in tipos)
        cond = [f"{v} {'> 0' if k in tipos else '0'}" for k, v in DEFENSA.items()]
        a, b = [], []
        for c in PIEZAS:
            x, y = grupos(c, df)
            a, b = a + x, b + y
        regla(T("{}: sockets de mas", dice), [NMR, NC, "Sockets >= 2", clase(["Boots", "Gloves", "Helmets"]), como(a)], S["mejor"])
        regla(T("{}: pechera con sockets de mas", dice), [NMR, NC, "Sockets >= 3", clase(["Body Armours"]), como(a)], S["mejor"])
        regla(T("{}: mejores bases con mas calidad de la normal", dice), [NMR, NC, "Quality >= 21", ar, como(a)], S["mejor"])
        regla(T("{}: rara de tier alto", dice), [R, T4, ar, *cond, MAPS], S["mejor"])
        regla(T("{}: mejores bases raras", dice), [R, "ItemLevel >= 80", ar, como(a)], S["mejor"])
        regla(T("{}: buenas bases raras", dice), [R, ar, como(a + b)], S["equipo"])
        regla(T("{}: raras hasta mapas medios", dice), [R, ar, *cond, "AreaLevel <= 74"], S["equipo"])
        regla(T("{}: bases para craftear", dice), [NM, NC, "ItemLevel >= 82", ar, como(a)], S["base"])
        regla(T("{}: magicas en campana", dice), [M, ar, *cond, "AreaLevel <= 45"], S["callado"])
        regla(T("{}: blancas al empezar", dice), [N, ar, *cond, "AreaLevel <= 12"], S["callado"])
    for t in dict.fromkeys(x for df in p["defensas"] for x in df.split("_")):
        regla(T("Otras raras con {} en campana", T(DICE[t])), [R, ar, f"{DEFENSA[t]} > 0", CAMP], S["equipo2"])
    regla(T("Botas magicas en campana (velocidad)"), [M, clase(["Boots"]), CAMP], S["callado"])

    sec(T("9. ANILLOS, AMULETOS, CINTURONES, FRASCOS Y VIALES"))
    jw = clase(["Rings", "Amulets", "Belts"])
    regla(T("Raro de tier alto"), [R, T4, jw, MAPS], S["mejor"])
    regla(T("Cinturon blanco: con Orb of Chance puede salir Headhunter o Mageblood"), [N, NC, eq(["Heavy Belt", "Utility Belt"]), MAPS], S["uA"])
    regla(T("Raros"), [R, jw], S["equipo"])
    regla(T("Magicos en campana"), [M, jw, CAMP], S["equipo2"])
    regla(T("Blancos al empezar"), [N, jw, "AreaLevel <= 30"], S["callado"])
    for f, a in (("Lesser", 6), ("Medium", 12), ("Greater", 19), ("Grand", 26), ("Giant", 34), ("Colossal", 44), ("Gargantuan", 54), ("Transcendent", 64), ("Ultimate", 74)):
        regla(T("Frascos {}", f), [NM, eq([f"{f} Life Flask", f"{f} Mana Flask"]), f"AreaLevel <= {a}"], S["equipo2"])
    regla(T("Frascos Ultimate de nivel alto"), [NM, "ItemLevel >= 82", eq(["Ultimate Life Flask", "Ultimate Mana Flask"])], S["callado"])
    regla(T("Viales en campana"), [NM, clase(["Charms"]), CAMP], S["equipo2"])
    regla(T("Viales de la guia en mapas"), [NM, "ItemLevel >= 80", clase(["Charms"]), eq([b[0] for b in bases if b[1] == "Charms" and b[0] in propias] + ["Golden Charm", "Silver Charm"])], S["callado"])

    sec(T("10. LO QUE NO USA LA BUILD"))
    todo = PIEZAS + ARMAS
    regla(T("Campana: con socket sirve para desguazar"), [NMR, "Sockets > 0", clase(todo), CAMP], est(30, "170 170 170 255", "170 170 170 255", "20 20 20 200"))
    regla(T("Campana: con calidad sirve para desguazar"), [NMR, "Quality > 0", clase(todo), CAMP], est(30, "150 150 150 255", "110 110 110 255", "20 20 20 200"))
    ocultar(T("Resto del equipo"), [NMR, clase(todo + ["Rings", "Amulets", "Belts", "Charms", "Life Flasks", "Mana Flasks"])])
    sec(T("11. Lo que este filtro no conoce sale en rosa, para que nada se pierda"))
    regla(T("Desconocido"), [], S["raro"])

    cab = [f"#{'=' * 70}", "# " + T("Filtro para: {} ({})", g["nombre"], g.get("ascendencia", "")), "# " + T("Creado por Asistente PoE2 el {}", time.strftime("%d-%m-%Y")) + (T(" con la guia {}", g["fuente"]) if g.get("fuente") else ""),
           "# " + T("SONIDOS: 6 premio gordo, 5 lo mejor para la build, 4 arma de la build, 3 otro equipo y gemas, 1 caro, 2 moneda"), f"#{'=' * 70}"]
    texto = "\r\n".join(("\n".join(cab + salida) + "\n").split("\n"))
    if not carpeta:
        b = ctypes.create_unicode_buffer(260)
        ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, b)
        carpeta = os.path.join(b.value, "My Games", "Path of Exile 2")
    nombre = re.sub(r"[^A-Za-z0-9 _-]", "", g["nombre"])
    nombre = T("Asistente||filtro") + " - " + re.sub(r"\s+", " ", re.sub(r"(?i)\b(build|guide|leveling and endgame)\b", "", nombre)).strip()[:50]
    with open(os.path.join(carpeta, nombre + ".filter"), "w", encoding="utf-8", newline="") as f:
        f.write(texto)
    return f"{nombre}\t{total[0]}"
