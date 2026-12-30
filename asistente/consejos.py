"""Convierte los numeros de Path of Building en un consejo corto: titulo, lineas y frase para la voz."""
import functools
import json
import os
import re
import time

import idioma
from idioma import T, coma, plural
from objetos import RAIZ

with open(os.path.join(RAIZ, "datos", "es.json"), encoding="utf-8") as _f:
    ES = json.load(_f)



def _gemas_nuevas():
    """Gemas que es.json aun no tiene (las del ultimo parche): se completan con el diccionario de objetos."""
    try:
        with open(os.path.join(RAIZ, "datos", "objetos-es.json"), encoding="utf-8") as f:
            for es, en in json.load(f)["gemas"].items():
                k = re.sub(r"['’,]", "", en.replace(" ", "_"))
                if ES["gemas"].get(k, en) == en:  # no estaba, o estaba sin traducir
                    ES["gemas"][k] = es.strip()
    except (OSError, ValueError, KeyError):
        pass


_gemas_nuevas()
AT = ["el atributo que te falte", "fuerza", "destreza", "inteligencia"]
HUECO = {"Weapon 1": "arma", "Weapon 2": "segunda mano", "Weapon 1 dos": "primera arma", "Weapon 2 dos": "segunda arma", "Helmet": "casco", "Body Armour": "pechera", "Gloves": "guantes", "Boots": "botas",
         "Amulet": "amuleto", "Ring 1": "anillo izquierdo", "Ring 2": "anillo derecho", "Belt": "cinturón"}
ARMADURA = {"Body Armour", "Helmet", "Gloves", "Boots", "Ring", "Amulet", "Belt"}
# clase de objeto (nombre del diccionario) -> (clase en los filtros del juego, como se dice)
ARMAS = {"Bow": ("Bows", "arco"), "Quiver": ("Quivers", "carcaj"), "Crossbow": ("Crossbows", "ballesta"), "Spear": ("Spears", "lanza"), "Warstaff": ("Quarterstaves", "bastón de combate"),
         "Staff": ("Staves", "báculo"), "Wand": ("Wands", "varita"), "Sceptre": ("Sceptres", "cetro"), "Focus": ("Foci", "foco"), "Buckler": ("Bucklers", "broquel"), "Targe": ("Targes", "tarja"),
         "CrestShield": ("Crest Shields", "escudo blasonado"), "Shield": ("Tower Shields", "escudo de torre"), "One Hand Mace": ("One Hand Maces", "maza de una mano"),
         "Two Hand Mace": ("Two Hand Maces", "maza a dos manos"), "One Hand Sword": ("One Hand Swords", "espada de una mano"), "Two Hand Sword": ("Two Hand Swords", "espada a dos manos"),
         "Dagger": ("Daggers", "daga"), "Talisman": ("Talismans", "talismán de druida"), "TrapTool": ("Traps", "trampa")}


class Guia:
    """La guia activa. Se puede cambiar desde la aplicacion sin cerrar nada."""

    def __init__(self):
        self.leer()

    def leer(self):
        with open(os.path.join(RAIZ, "datos", "guia.json"), encoding="utf-8") as f:
            self.d = json.load(f)
        p = self.d.get("perfil") or {}
        self.armas = set(p.get("armas") or [])
        self.unicos, self.runas = set(p.get("unicos") or []), set(p.get("runas") or [])
        self.elige = self.d.get("elecciones") or {}

    def sirve(self, cat):
        return cat in ARMADURA or cat in ARMAS and (ARMAS[cat][0] in self.armas or not self.armas)

    def nombres_armas(self):
        return ", ".join(n for c, n in ARMAS.values() if c in self.armas)

    def eleccion(self, extra):
        """En los premios a elegir, dice cual recomienda la guia."""
        def op(clave, a, b):
            v = self.elige.get(clave)
            return None if v is None else (a if v == 0 else b)
        t = T
        for marca, texto in (("{talisman}", op("QuestFlagRewardPassiveMedallion", t("cargas de viales"), t("duración de los viales"))),
                             ("{veneno}", {0: t("umbral de aturdimiento"), 1: t("umbral de estados alterados"), 2: t("regeneración de maná")}.get(self.elige.get("QuestFlagRewardPassiveSnakeLadyPotion_"))),
                             ("{frasco}", op("QuestFlagRewardPassiveJusticeScaleActive", t("curación de frascos de vida"), t("recuperación de frascos de maná"))),
                             ("{karui}", op("QuestFlagRewardPassiveAct4Totem", t("la lección de Kaom, más defensas"), t("la lección de Rakiata, la de desvío"))),
                             ("{tatuaje}", op("QuestFlagRewardPassiveTattoo1_", t("los atributos"), t("las resistencias")))):
            extra = extra.replace(marca, t(". Tu guía elige {}", texto) if texto else t(". Elige la que prefieras"))
        return extra


GUIA = Guia()
RES = [("FireResist", "fuego"), ("ColdResist", "hielo"), ("LightningResist", "rayo")]
BIEN, MAL, DUDA, INFO = "#9fd67a", "#ff9b73", "#f0d58a", "#8be4f5"


def slug(n):
    return re.sub(r"['’,]", "", n.replace(" ", "_"))


def nodo(n, i=None):
    """Nombre tal como lo ve el jugador, para poder pegarlo en el buscador del arbol. Si no se conoce, queda en ingles: nunca se inventa.
    i: el punto. Hay puntos que en ingles se llaman igual y en espanol no."""
    if IDIOMA.ingles("language"):
        return n.strip()
    a = ES["arbol"].get(str(i))
    return a[1] if a and a[0] == n.strip() else ES["nodos"].get(slug(n.strip()), {}).get("nombre") or n.strip()


def completar(nombres):
    """Si un parche trajo puntos que no estan en es.json, busca sus nombres en segundo plano, para que el proximo aviso ya los diga bien."""
    import threading
    falta = [n for n in set(nombres) if n and n != "Attribute" and not ES["nodos"].get(slug(n), {}).get("nombre")]
    if not falta or IDIOMA.ingles("language"):
        return

    def buscar():
        try:
            import guias
            for k, v in guias.traducir(falta).items():
                ES["nodos"].setdefault(k, {"stats": []})["nombre"] = v
        except Exception as ex:
            print("  Traducir:", ex, flush=True)
    threading.Thread(target=buscar, daemon=True).start()


def para_buscar(e, nombres):
    """Que escribir en el buscador del arbol para ver el proximo punto: su nombre si hay pocos iguales; si no, el destino."""
    t = proximos(e, 1)
    if not t:
        return None
    i, hacia = t[0]
    n = nombres.get(i, "")
    return nodo(n, i) if n != "Attribute" and sum(1 for x in nombres.values() if x == n) <= 4 else hacia


IDIOMA = idioma.JUEGO


def gema(n):
    return n if IDIOMA.ingles("show_english_skill_names") else ES["gemas"].get(slug(n), n)


def nombre_objeto(o):
    """El nombre tal como lo ves en el juego."""
    if IDIOMA.ingles("show_english_item_names"):
        return o.get("cosa") or o.get("unico") or o.get("base") or o["nombre"]
    return o["nombre"] if o.get("cosa") or o.get("unico") else o.get("base_es") or o["nombre"]


# Como suena el ingles escrito para una voz en espanol
# datos/suena.json trae como se lee cada palabra inglesa del juego (herramientas/suena.py); aqui, las corregidas a mano
with open(os.path.join(RAIZ, "datos", "suena.json"), encoding="utf-8") as _f:
    SUENA = json.load(_f)
SUENA.update({"of": "of", "the": "de", "and": "and", "i": "uno", "ii": "dos", "iii": "tres", "attunement": "atiúnment", "barrage": "barásh", "mirage": "mirásh", "opportunity": "oportiúniti", "projected": "proyéctid",
              "recovery": "ricóveri", "ricochet": "ricoshéi", "rakiata's": "rakiátas", "valako's": "valákos", "elemental": "eleméntal", "prolonged": "prolóngd", "ice-tipped": "áis tipt",
              "area": "éria", "charges": "chárches", "duration": "duréishon", "durability": "durabíliti", "siphoning": "sáifonin", "contagion": "contéiyon", "skeletal": "skéletal", "perpetual": "perpéchual",
              "kingsmarch": "kíngsmarch", "theopolis": "ziópolis", "ziggurat": "zígurat"})
_INGLES = None


def pronunciar(texto):
    """Solo para la voz: en espanol, los nombres en ingles como suenan; y siempre la puntuacion, para que no se corte."""
    global _INGLES
    t = texto
    if idioma.actual == "es":
        if _INGLES is None:
            with open(os.path.join(RAIZ, "datos", "objetos-es.json"), encoding="utf-8") as f:
                d = json.load(f)
            with open(os.path.join(RAIZ, "datos", "bases.json"), encoding="utf-8") as f:
                b = json.load(f)
            n = set(d["gemas"].values()) | set(d["otros"].values()) | {x[0] for x in b["bases"].values()} | set(b["unicos"].values()) | {k.replace("_", " ") for k in ES["gemas"]}
            sitios = [d[q] for d in [*CAMPANA.values(), *(g for _, g in MISION.values())] for q in ("mapa", "mapa_extra") if q in d]
            n |= {en for es, en in [*NOMBRES, *(par for par, _ in MISION.values()), *sitios] if es != en}
            if PRECIOS:
                n |= set(PRECIOS.d["cosas"])
            n = sorted((x for x in n if x), key=len, reverse=True)
            _INGLES = re.compile(r"(?<!\w)(?:" + "|".join(map(re.escape, n)) + r")(?!\w)")
        t = _INGLES.sub(lambda m: " ".join(SUENA.get(p.lower().strip(",:()").replace("’", "'"), p) for p in m[0].split()), t)
    t = re.sub(r"\s*[;:]\s+", ", ", t).replace("→", T(" a ")).replace("%", T(" por ciento"))
    t = re.sub(r"\s*[()]\s*", ", ", t)
    # las gemas llevan su nivel en numeros romanos (Brutalidad I, Brutality II): la voz los dice como numeros
    t = re.sub(r"(?<=\w )(VIII|VII|VI|IV|IX|V|X|III|II|I)(?=[\s,.;:!?)]|$)", lambda m: T(ROMANOS[m[1]]), t)
    t = re.sub(r"\s+", " ", re.sub(r",\s*(?=[,.])", "", t)).strip()
    return re.sub(r"(^|[.] )(\w)", lambda m: m[1] + m[2].upper(), t)  # la mayuscula marca la pausa entre frases


ROMANOS = {"I": "uno", "II": "dos", "III": "tres", "IV": "cuatro", "V": "cinco", "VI": "seis", "VII": "siete", "VIII": "ocho", "IX": "nueve", "X": "diez"}


def consejo(titulo, color, lineas=(), voz=None, pie=""):
    return {"titulo": titulo, "color": color, "lineas": list(lineas), "voz": voz or titulo, "pie": pie}


def signo(v, u="%"):
    return f"{'+' if v > 0 else '−'}{abs(v):.0f}{u}"


def hablado(v, que, por_ciento=False):
    """Como se dice un cambio: "mas 12 por ciento de aguante", "menos 8 de rayo"."""
    n = f"{abs(v):.0f}"
    if por_ciento:
        return T("más {} por ciento de {}", n, que) if v > 0 else T("menos {} por ciento de {}", n, que)
    return T("más {} de {}", n, que) if v > 0 else T("menos {} de {}", n, que)


# Lo que suelen buscar los jugadores: (texto en ingles, minimo para que cuente, como se llama)
BUSCADO = [(r"([\d.]+) to maximum Life$", 80, "vida"), (r"([\d.]+)% to (?:Fire|Cold|Lightning|Chaos) Resistance", 30, "resistencia"),
           (r"([\d.]+)% to all Elemental Resistances", 12, "resistencias"), (r"([\d.]+)% increased Movement Speed$", 25, "velocidad de movimiento"),
           (r"([\d.]+) to Spirit$", 30, "espíritu"), (r"([\d.]+) to Level of all", 2, "niveles de gemas"), (r"([\d.]+)% increased Physical Damage$", 110, "daño físico"),
           (r"([\d.]+)% increased Attack Speed$", 15, "velocidad de ataque"), (r"([\d.]+)% increased Cast Speed$", 20, "velocidad de lanzamiento"),
           (r"([\d.]+)% increased (?:Spell|Elemental|Cold|Fire|Lightning|Chaos) Damage", 70, "daño"), (r"Adds [\d.]+ to ([\d.]+) (?:Physical|Cold|Fire|Lightning|Chaos) damage", 45, "daño añadido"),
           (r"([\d.]+)% (?:increased )?Critical Damage Bonus", 25, "daño crítico"), (r"([\d.]+)% increased Rarity of Items", 18, "rareza"), (r"(\d+) additional Arrow", 1, "flechas"),
           (r"([\d.]+)% increased (?:Evasion|Armour|Energy Shield)", 90, "defensas")]
# Runas y esencias utiles para una build de arco y hielo
BUILD_HIELO = {"Breath of Aldur": "pasa a hielo el daño de tu arco", "Ancient Rune of Splinters": "flechas extra en el arco", "Rune of Accumulation": "hielo en el arco",
         "Hawk Idol": "desvío en la pechera"}
for _n, _t in [("Glacial Rune", "hielo en el arco o resistencia al hielo"), ("Iron Rune", "daño físico en el arco o evasión"), ("Adept Rune", "destreza")]:
    for _p in ("Lesser ", "", "Greater ", "Perfect "):
        BUILD_HIELO[_p + _n] = _t
for _n, _t in [("Abrasion", "daño físico"), ("Ice", "daño de hielo"), ("Battle", "ataque"), ("Seeking", "crítico")]:
    for _p in ("Lesser ", "", "Greater ", "Perfect "):
        BUILD_HIELO[f"{_p}Essence of {_n}"] = f"fabricar {_t}"
PRECIOS = None  # lo pone el asistente al arrancar


def de_frasco(r, o):
    """Frasco de vida o mana: si recupera mas que el que llevas y cuantas veces se puede usar. r: lo que calcula el motor."""
    if not r or r.get("error"):
        return None
    n, a, que = r["nuevo"], r.get("actual"), T("vida") if r["vida"] else T("maná")
    usos = lambda x: int(x["cargas"] // x["usa"]) if x["usa"] else 0

    def linea(x):
        pct = T(" ({}% de tu {})", f"{100 * x['total'] / r['maximo']:.0f}", que) if r["maximo"] else ""
        rapido = T(", de golpe") if x["instantaneo"] >= 100 else T(", {}% de golpe", f"{x['instantaneo']:.0f}") if x["instantaneo"] else ""
        return T("Recupera {}{} en {} s{}; {} usos", f"{x['total']:.0f}", pct, coma(f"{x['duracion']:.1f}".removesuffix(".0")), rapido, usos(x))
    lineas = [(T("Este: {}", linea(n)), None)]
    pie = T("Comparado con el que llevas: {}", a["nombre"]) if a else None
    pide = o.get("requiere") or n["nivel"]  # lo que dice el propio objeto manda
    falta_nivel = pide > (r.get("nivel") or 0)
    if not a:
        titulo, color, voz, detalle = T("Póntelo: no llevas frasco de {}", que), BIEN, T("Póntelo, no llevas frasco de {}.", que), T("No llevas frasco de {}.", que)
    else:
        lineas.append((T("El tuyo: {}", linea(a)), None))
        cuanto = n["total"] / a["total"] - 1 if a["total"] else 1
        mas_usos, mas_rapido = usos(n) - usos(a), n["instantaneo"] - a["instantaneo"]
        if cuanto >= 0.1 and mas_usos >= -1:
            p = f"{100 * cuanto:.0f}"
            detalle = T("Recupera un {} por ciento más de {}.", p, que)
            titulo, color, voz = T("Póntelo, es mejor"), BIEN, T("Póntelo.") + " " + detalle
            lineas.insert(0, (T("Recupera {}% más", p) + (plural(mas_usos, " y tiene 1 uso más", " y tiene {} usos más") if mas_usos > 0 else ""), True))
        elif cuanto <= -0.05 or (cuanto < 0.1 and mas_usos < 0 and mas_rapido <= 0):
            titulo, color, voz = T("No mejora el que llevas"), MAL, T("No mejora el que llevas. Recupera menos.") if cuanto < 0 else T("No mejora el que llevas. Recupera casi lo mismo.")
        else:
            difs = ([plural(mas_usos, "1 uso más", "{} usos más") if mas_usos > 0 else plural(-mas_usos, "1 uso menos", "{} usos menos")] if mas_usos else []) + \
                   ([T("recupera más de golpe") if mas_rapido > 0 else T("recupera menos de golpe")] if abs(mas_rapido) >= 10 else [])
            titulo, color = T("Da casi lo mismo"), DUDA
            voz = T("Da casi lo mismo.") + (" " + T("Pero {}.", difs[0]) if difs else "")
            if difs:
                lineas.insert(0, (T("Diferencia: {}", ", ".join(difs)), None))
    if falta_nivel and color == BIEN:
        titulo, voz = T("Guárdalo para el nivel {}", pide), T("Guárdalo para el nivel {}.", pide) + " " + detalle
    if color == MAL:
        t, final, bien = destino(o)
        lineas += [(t, True)] + que_da(o)
        voz += f" {final}."
    return consejo(titulo, color, lineas, voz, pie)


def destino(o):
    """Que hacer con un objeto que no te vas a poner: (texto, voz). Es una estimacion por sus atributos, no un precio."""
    buenos = {}
    for a in o.get("atributos", []):
        for patron, minimo, nombre in BUSCADO:
            m = re.search(patron, a, re.I)
            if m and float(m[1]) >= minimo:
                buenos[a] = nombre
                break
    lista = ", ".join(sorted({T(n) for n in buenos.values()}))
    if len(buenos) >= 3:
        return T("Puede venderse bien: {}", lista), T("Ponlo a la venta a otros jugadores"), True
    if len(buenos) == 2 and o["rareza"] == "RARE":
        return T("Quizá se venda: {}", lista), T("Quizá se venda a otros jugadores"), None
    if o.get("engarces") or o.get("calidad"):
        return T("Recíclalo en la mesa de reciclaje"), T("Recíclalo"), None
    if o["rareza"] in ("RARE", "MAGIC"):
        return T("Desencántalo con el mercader"), T("Desencántalo"), None
    return T("Véndelo al mercader por oro"), T("Véndelo por oro"), None


_MONEDAS = None


def moneda(en):
    """Nombre oficial de una moneda, como la ve el jugador."""
    global _MONEDAS
    if IDIOMA.ingles("show_english_item_names"):
        return en
    if _MONEDAS is None:
        try:
            with open(os.path.join(RAIZ, "datos", "objetos-es.json"), encoding="utf-8") as f:
                _MONEDAS = {v[0]: k for k, v in json.load(f)["bases"].items()}
        except (OSError, ValueError, KeyError):
            _MONEDAS = {}
    return _MONEDAS.get(en, en)


# con que calidad se recicla cada clase de objeto
CALIDAD = {"Body Armour": "Armourer's Scrap", "Helmet": "Armourer's Scrap", "Gloves": "Armourer's Scrap", "Boots": "Armourer's Scrap",
           "Shield": "Armourer's Scrap", "Buckler": "Armourer's Scrap", "Targe": "Armourer's Scrap", "CrestShield": "Armourer's Scrap",
           "Wand": "Arcanist's Etcher", "Staff": "Arcanist's Etcher", "Sceptre": "Arcanist's Etcher", "Focus": "Arcanist's Etcher",
           "Ring": "Arcanist's Etcher", "Amulet": "Arcanist's Etcher"}


def que_da(o):
    """Lo que sacas de cada salida (reciclar, desencantar, vender), con su valor si se conoce: para comparar."""
    def vale(orbe):
        v = PRECIOS.cosa(orbe) if PRECIOS else None
        return T(", ~{} exaltados", coma(f"{v:.1f}")) if v and v >= 0.1 else ""
    r = []
    if o.get("calidad") or o.get("engarces"):
        q = CALIDAD.get(o.get("categoria"), "Blacksmith's Whetstone")
        da = ([T("{} (por su calidad)", moneda(q))] if o.get("calidad") else []) + ([T("{} (por sus engarces)", moneda("Artificer's Shard"))] if o.get("engarces") else [])
        r.append((T("Reciclar da: {}", enlazar(da)), None))
    if o["rareza"] == "RARE":
        r.append((T("Desencantar da: 1 {} (10 = 1 {}{})", moneda("Regal Shard"), moneda("Regal Orb"), vale("Regal Orb")), None))
    elif o["rareza"] == "MAGIC":
        r.append((T("Desencantar da: 1 {} (10 = 1 {}{})", moneda("Transmutation Shard"), moneda("Orb of Transmutation"), vale("Orb of Transmutation")), None))
    r.append((T("Venderlo da oro: sirve para reasignar puntos del árbol"), None))
    return r


def de_cosa(o):
    """Moneda, runas, esencias, fragmentos..."""
    en, n = o["cosa"], o.get("cantidad", 1)
    v, uso = PRECIOS.cosa(en) if PRECIOS else None, (BUILD_HIELO.get(en) if GUIA.d["id"] == "maxroll-3511pr0g" else None) or ("la usa tu guía en el equipo" if en in GUIA.runas else None)
    if v is None and not uso:
        return None
    lineas = [(nombre_objeto(o) + (f" x{n}" if n > 1 else ""), None)]
    voz = []
    if uso:
        t = T("Te sirve: {}", T(uso))
        lineas.append((t, True))
        voz.append(t)
    if v is not None:
        t, h = PRECIOS.texto(v)
        lineas.append((T("Vale {} cada uno", t) if n > 1 else T("Vale {}", t), None))
        if n > 1:
            lineas.append((T("La pila: {}", PRECIOS.texto(v * n)[0]), None))
            h = T("{} en total", PRECIOS.texto(v * n)[1])
        voz.append(T("Vale {}", h))
    v = (v or 0) * n
    if PRECIOS and PRECIOS.d["divino"] and v >= PRECIOS.d["divino"] * 0.5:
        titulo, color = T("¡Muy valioso, guárdalo!"), BIEN
    elif v >= 5:
        titulo, color = T("Guárdalo o véndelo"), BIEN
    elif uso:
        titulo, color = T("Guárdalo para tu build"), BIEN
    else:
        titulo, color = T("Vale poco, úsalo"), DUDA
    return consejo(titulo, color, lineas, ". ".join([titulo.strip("¡!")] + voz) + ".", T("Precio aproximado de poe.ninja"))


MI = {"Weapon 1": "tu arma", "Weapon 2": "tu segunda arma", "Helmet": "tu casco", "Body Armour": "tu pechera", "Gloves": "tus guantes", "Boots": "tus botas",
      "Belt": "tu cinturón", "Amulet": "tu amuleto", "Ring 1": "tu anillo izquierdo", "Ring 2": "tu anillo derecho"}
# las que no suben de magico a raro: cambian un modificador al azar de una pieza rara (y todas las "Perfect")
ESENCIA_CAMBIA = {f"Essence of {x}" for x in ("Hysteria", "Delirium", "Horror", "Insanity", "the Abyss", "the Breach")}


def de_esencia(o, r, nivel):
    """Una esencia: en que pieza tuya rinde mas y que cuidado tener. r: lo que calcula el motor al ponerla en cada pieza que llevas."""
    cambia = o["cosa"].startswith("Perfect") or o["cosa"] in ESENCIA_CAMBIA
    numeros = lambda t: re.findall(r"\d+(?:[.,]\d+)?", t)
    efectos = [l.split(":", 1) for l in o.get("detalle", []) if ":" in l and re.search(r"\d", l)]
    grande = lambda t: t[:1].upper() + t[1:]
    mi = lambda x: T(MI[x["hueco"]])

    def efecto(x):
        """Lo que agrega, dicho como en el juego: la linea del texto copiado que lleva esos numeros."""
        t = next((e[1].strip() for e in efectos if numeros(e[1]) == numeros(" ".join(x["agrega"]))), " / ".join(x["agrega"]))
        return t[:1].lower() + t[1:]

    def gana(x, voz=False):
        r = [(hablado(x[k], T(n), True) if voz else T("{} de {}", signo(x[k]), T(n))) for k, n in (("dps", "daño"), ("ehp", "aguante")) if abs(x[k]) >= 0.5]
        m = x.get("mana") or 0
        return enlazar(r + ([hablado(m, T("maná")) if voz else T("+{} de maná", f"{m:.0f}")] if m >= 1 else []))
    nota = lambda x: x["dps"] + x["ehp"] + (0.01 if x.get("mana") else 0)
    todas = sorted((x for x in r.get("piezas", []) if not x.get("fallo")), key=nota, reverse=True)
    buenas = [x for x in todas if x["rareza"] == ("RARE" if cambia else "MAGIC") and not x.get("repetido")]
    valen, altas = [x for x in buenas if x["quedaria"] <= nivel], [x for x in buenas if x["quedaria"] > nivel]
    lineas, color, pie, donde = [], DUDA, T("Clic derecho en la esencia y clic izquierdo en la pieza"), not todas
    if cambia:
        titulo, voz = T("Cuidado: borra un atributo"), T("Cuidado con esta: borra un atributo al azar de una pieza rara.")
        x = next((x for x in valen if gana(x)), None)
        if x:
            lineas += [(T("En {}: {} ({})", mi(x), efecto(x), gana(x)), True), (T("Pero le quita uno de sus {} atributos, y no eliges cuál", x["atributos"]), False)]
            voz += " " + T("En {} daría {}.", mi(x), gana(x, True))
        else:
            lineas.append((T("Le quita un atributo al azar a una pieza rara y le pone uno fijo"), False))
        lineas.append((T("Déjala para una pieza que te vaya a durar y tenga atributos que no te sirven"), None))
    elif valen and gana(valen[0]):
        x = valen[0]
        titulo, color, voz = T("Úsala en {}", mi(x)), BIEN, T("Úsala en {}: {}.", mi(x), gana(x, True))
        lineas += [(f"{grande(efecto(x))}: {gana(x)}", True), (T("Pasa de mágica a rara y conserva lo que ya tenía"), None)]
        otra = next((y for y in valen[1:] if gana(y)), None)
        if otra:
            lineas.append((T("También en {}: {}", mi(otra), gana(otra)), None))
        if x["dps"] + x["ehp"] < 0.5:  # solo mana: no gastar en eso una pieza magica que podria llevar algo mejor
            titulo, color, voz = T("Solo si te falta maná"), DUDA, T("Solo si te falta maná. Daría {} en {}.", gana(x, True), mi(x))
            lineas.append((T("Iría en {}, pero ahí te rendiría más una esencia de vida", mi(x)), None))
        elif o["cosa"].startswith("Greater") and nivel < 65:
            titulo, color = T("Guárdala para una pieza que te dure"), DUDA
            lineas.append((T("Es de las buenas: hoy iría en {}, pero esa pieza la cambiarás pronto", mi(x)), None))
            voz = T("Es de las buenas. Guárdala para una pieza que te dure. Hoy iría en {}.", mi(x))
    elif altas:
        x = altas[0]
        titulo, voz = T("Guárdala hasta el nivel {}", x["quedaria"]), T("Guárdala. {} pasaría a pedir nivel {}, y eres {}.", grande(mi(x)), x["quedaria"], nivel)
        lineas += [(T("{} pasaría a pedir nivel {} y no te lo podrías poner: eres {}", grande(mi(x)), x["quedaria"], nivel), False), (T("Daría {}", efecto(x)) + (f" ({gana(x)})" if gana(x) else ""), None)]
    else:
        blanca = next((x for x in todas if x["rareza"] == "NORMAL" and x["quedaria"] <= nivel and gana(x)), None)
        if blanca:
            titulo, voz = T("Primero haz mágica una pieza"), T("Primero usa un {} en {}, y después la esencia.", moneda("Orb of Transmutation"), mi(blanca))
            lineas.append((T("{}: {} y después la esencia ({})", grande(mi(blanca)), moneda("Orb of Transmutation"), gana(blanca)), True))
        elif valen:
            titulo, voz = T("No te aporta ahora"), T("No te aporta ahora: no cambia tu daño ni tu aguante.")
            lineas.append((T("Iría en {}: {}, pero no cambia tu daño ni tu aguante", mi(valen[0]), efecto(valen[0])), None))
        else:
            titulo, voz, donde = T("Guárdala por ahora"), T("Guárdala por ahora. Solo sirve en piezas mágicas."), True
            lineas.append((T("Solo sirve en piezas mágicas, y las tuyas donde va ya son raras o ya tienen ese atributo") if todas else T("No llevas ninguna pieza donde se pueda usar"), None))
    if donde:
        lineas += [(f"{a.strip()}: {b.strip()}", None) for a, b in efectos[:3]]
    v = PRECIOS.cosa(o["cosa"]) if PRECIOS else None
    if v is not None:
        n = o.get("cantidad", 1)
        lineas.append((T("Vale {} cada una; la pila, {}", PRECIOS.texto(v)[0], PRECIOS.texto(v * n)[0]) if n > 1 else T("Vale {}", PRECIOS.texto(v)[0]), None))
        if v >= 5 and color != BIEN:
            lineas.append((T("Con ese precio, quizá te convenga más venderla"), True))
    return consejo(titulo, color, [(nombre_objeto(o), None)] + lineas, voz, pie)


def de_unico(o):
    """Lineas de precio de un unico: por nombre, o por base si no esta identificado."""
    if not PRECIOS:
        return [], "", 0
    if o["identificado"] and o.get("unico"):
        v = PRECIOS.unico(o["unico"])
        if v is None:
            return [], "", 0
        t, h = PRECIOS.texto(v)
        return [(T("Vale {}", t), v >= 5 or None)], T("Vale {}", h), v
    l = PRECIOS.unicos_de(o["base"])
    if not l:
        return [], "", 0
    caro = PRECIOS.texto(l[0][1])[1]
    return ([(T("Puede ser {}: {} (lo usa tu guía)" if n in GUIA.unicos else "Puede ser {}: {}", n, PRECIOS.texto(v)[0]), None) for n, v in l[:3]],
            T("Puede valer hasta {}", caro.replace(T("cerca de "), "")) if l[0][1] >= 1 else T("Suele valer poco"), l[0][1])


def de_objeto(o, r, e, frasco=None):
    """o: objeto leido, r: respuesta del motor (o None), e: estado del personaje. En "caso" va el veredicto, para no tener que mirar el titulo."""
    if o.get("cosa"):
        return de_cosa(o)
    if o.get("gema"):
        for g in e["objetivoGemas"]["grupos"]:
            for k in g["gemas"]:
                if k["nombre"] == o["gema"]:
                    if k["tengo"]:
                        return consejo(T("Ya la tienes"), INFO, [(gema(o["gema"]), None)])
                    va = T("Va con {}", gema(g["nombre"])) if g["nombre"] != o["gema"] else T("Es una de las habilidades principales")
                    return consejo(T("La guía la pide"), BIEN, [(gema(o["gema"]), None), (va, None)], f"{T('La guía la pide')}. {va}.")
        return consejo(T("No está en la guía ahora"), DUDA, [(gema(o["gema"]), None)])
    if "base" not in o:
        return None
    cat, lleva, nombre = o["categoria"], {x["ranura"]: x for x in e["equipo"]}, (nombre_objeto(o), None)
    if cat == "Flask" and frasco and not frasco.get("error"):  # vida o mana: se compara con el que llevas
        c = de_frasco(frasco, o)
        if not o["identificado"]:
            c["lineas"].append((T("Sin identificar: sus atributos aún no cuentan"), None))
        return c
    con_voz = lambda titulo, final: ". ".join(x for x in (titulo, final) if x) + "."
    if not GUIA.sirve(cat):
        if cat in ("Flask", "Charm", "Jewel"):
            return consejo(T("Este compáralo a ojo"), DUDA, [nombre, (T("El cálculo no mide bien frascos, viales ni joyas."), None)])
        if cat in ARMAS:
            if o["rareza"] == "UNIQUE":
                ls, vz, v = de_unico(o)
                return consejo(T("Único, no es para tu build"), BIEN if v >= 5 else DUDA, [nombre] + ls, con_voz(T("Único, pero no es para tu build"), vz))
            if not o["identificado"]:
                return consejo(T("No es para tu build"), MAL, [nombre, (T("Identifícalo solo si te sobran pergaminos."), None)], T("No es para tu build") + ".")
            t, vz, bien = destino(o)
            return consejo(T("No es para tu build"), BIEN if bien else MAL, [nombre, (t, True if bien is None else bien)] + ([] if bien else que_da(o)), con_voz(T("No es para tu build"), vz))
        return None
    if not o["identificado"] and o["rareza"] == "UNIQUE":
        ls, vz, _ = de_unico(o)
        return consejo(T("¡Único! Identifícalo"), BIEN, [nombre] + ls, con_voz(T("Es un único, identifícalo"), vz))
    if not o["identificado"]:
        h = "Ring 1" if cat == "Ring" else cat if cat in ARMADURA else "Weapon 2" if cat in ("Quiver", "Focus", "Buckler", "Targe", "CrestShield", "Shield", "Sceptre") else "Weapon 1"
        if o["rareza"] == "MAGIC" and lleva.get(h, {}).get("rareza") in ("RARE", "UNIQUE"):
            return consejo(T("Mágico sin identificar"), DUDA, [nombre, (T("Lo que llevas es raro: casi nunca lo supera."), None)], T("Mágico sin identificar. Difícilmente mejora lo que llevas."))
        return consejo(T("Identifícalo primero"), INFO, [nombre, (T("Luego vuelve a copiarlo."), None)])
    if not r or r.get("error") or not r.get("opciones"):
        return consejo(T("No pude calcularlo"), DUDA, [nombre] + (de_unico(o)[0] if o["rareza"] == "UNIQUE" else []))
    meta = 30 if e["nivel"] < 65 else 75

    def nota(op):
        a, d, t = op["antes"], op["despues"], op["dps"] + 0.7 * op["ehp"]
        for k, _ in RES:
            x, y = min(a[k], 75), min(d[k], 75)
            t += (y - x) * (0.35 if min(x, y) < meta else 0.08)
        t += (d["EffectiveMovementSpeedMod"] - a["EffectiveMovementSpeedMod"]) * 100 * 0.8
        return t
    puesto = next((x for x in r["opciones"] if x.get("mismo")), None)
    if puesto:  # exactamente el que llevas en ese hueco: no hay nada que comparar
        h = HUECO.get(puesto["hueco"] + " dos") if len(r["opciones"]) > 1 else None
        t = T("Es el que llevas puesto")
        return dict(consejo(t, INFO, [nombre, (T("Lo llevas como {}", T(h or HUECO.get(puesto["hueco"], "equipo"))), None)], t + "."), hueco=puesto["hueco"], caso="puesto")
    op = max(r["opciones"], key=nota)
    n, a, d = nota(op), op["antes"], op["despues"]
    actual = lleva.get(op["hueco"], {})
    cambios = []
    for v, que in [(op["dps"], T("daño")), (op["ehp"], T("aguante"))]:
        if abs(v) >= 1:
            cambios.append((abs(v) * 1.5, f"{signo(v)} {que}", v > 0, hablado(v, que, True)))
    for k, que in RES + [("ChaosResist", "caos")]:
        v = d[k] - a[k]
        if abs(v) >= 1:
            cambios.append((abs(v) * 0.8, T("{} resistencia a {} (queda en {}%)", signo(v), T(que), f"{d[k]:.0f}"), v > 0, hablado(v, T(que + "||resistencia"))))
    v = (d["EffectiveMovementSpeedMod"] - a["EffectiveMovementSpeedMod"]) * 100
    if abs(v) >= 1:
        cambios.append((abs(v) * 2, f"{signo(v)} {T('velocidad de movimiento')}", v > 0, hablado(v, T("velocidad"), True)))
    for k, que in [("Life", T("vida")), ("Mana", T("maná")), ("Spirit", T("espíritu"))]:
        v = d[k] - a[k]
        if abs(v) >= 1:
            cambios.append((abs(v) * {"Spirit": 0.6, "Life": 0.1, "Mana": 0.03}[k], f"{signo(v, '')} {que}", v > 0, hablado(v, que)))
    cambios.sort(key=lambda c: -c[0])
    avisos = []
    for k in ATRIBUTO:
        falta, antes = d["Req" + k] - d[k], a["Req" + k] - a[k]
        if falta > 0 and falta > antes:
            avisos.append(T("Te faltaría {} de {}", f"{falta:.0f}", T(ATRIBUTO[k])))
    if d["SpiritUnreserved"] < 0 <= a["SpiritUnreserved"]:
        avisos.append(T("No te alcanzaría el espíritu para tus auras"))
    nivel = max(o.get("requiere") or 0, r.get("requiere") or 0)
    raros = o["sin_traducir"] + [x for x in r.get("noCalcula", [])]
    if not cambios and actual.get("base") == o["base"]:
        caso, titulo, color = "igual", T("Es igual al que llevas"), INFO
    elif nivel > max(e["nivel"], r.get("nivel") or 0):  # tu nivel de ahora, aunque la cuenta vaya atrasada
        caso, titulo, color = ("espera", T("Guárdalo para el nivel {}", nivel), DUDA) if n > 1 else ("no", T("No te sirve"), MAL)
    elif avisos and n > 1:
        caso, titulo, color = "falta", T("Es mejor, pero te falta algo"), DUDA
    elif op["dps"] * op["ehp"] < 0 and min(abs(op["dps"]), abs(op["ehp"])) >= 5 and min(abs(op["dps"]), abs(op["ehp"])) > 0.5 * max(abs(op["dps"]), abs(op["ehp"])):
        caso, titulo, color = "cambio", T("Más daño, menos aguante") if op["dps"] > 0 else T("Más aguante, menos daño"), DUDA
    elif n > 4:
        caso, titulo, color = "ponte", T("Póntelo"), BIEN
    elif n > 1:
        caso, titulo, color = "poco", T("Es un poco mejor"), BIEN
    elif n > -1:
        caso, titulo, color = "casi", T("Da casi lo mismo"), DUDA
    else:
        caso, titulo, color = "no", T("No te sirve"), MAL
    final = ""
    ls = []
    if o["rareza"] == "UNIQUE":
        ls, final, v = de_unico(o)
        if color == MAL:
            caso, titulo, color = ("guarda", T("¡Guárdalo! Lo usa tu guía"), BIEN) if o.get("unico") in GUIA.unicos else ("vende", T("No mejora, pero véndelo"), BIEN) if v >= 5 else ("no", T("No mejora lo que llevas"), DUDA)
    elif color == MAL or caso == "casi":
        t, final, bien = destino(o)
        ls = [(t, True if bien is None else bien)] + ([] if bien else que_da(o))
        if bien:
            caso, titulo, color = "vende", T("No te sirve, pero véndelo"), BIEN
    lineas = ls + [(c[1], c[2]) for c in cambios[:max(2, 6 - len(ls))]] + [(x, False) for x in avisos]
    if raros:
        lineas.append((T("Sin contar 1 atributo: {}", raros[0][:60]) if len(raros) == 1 else T("Sin contar {} atributos: {}", len(raros), raros[0][:60]), None))
    voz = [titulo] + [c[3] for c in cambios[:2 if caso in ("igual", "espera", "falta", "cambio", "ponte", "poco") else 1]] + avisos[:1] + ([final] if final else [])
    hueco = T(HUECO[op["hueco"]]) if op["hueco"] in HUECO else ""
    pie = T("{}: cambiaría {}", hueco.capitalize(), actual.get("nombre") or T("un hueco vacío"))
    if caso in ("ponte", "poco") and op["hueco"].startswith("Ring"):
        voz.insert(1, T("en el {}", hueco))
    if op["hueco"].startswith("Weapon") and len(r["opciones"]) > 1:  # llevas dos armas: cual reemplazar
        if color == MAL:
            pie = T("Comparada con tus dos armas")
        else:
            pie = T("Ponla como {}, en lugar de {}", T(HUECO[op["hueco"] + " dos"]), actual.get("nombre") or T("nada"))
            if caso in ("ponte", "poco", "espera"):
                voz.insert(1, pie)
            otra = next((x for x in r["opciones"] if x is not op), None)
            if otra:
                lineas.append((T("En la otra mano: {} daño, {} aguante", signo(otra["dps"]), signo(otra["ehp"])), None))
    return dict(consejo(titulo, color, lineas, ". ".join(x[:1].upper() + x[1:] for x in voz) + ".", pie), hueco=op["hueco"], caso=caso)


def proximos(e, cuantos=3):
    """Siguientes nodos de la guia, en orden: (id, hacia donde)."""
    t = []
    for p in e["guia"]["pasos"]:
        for i in p["ids"]:
            t.append((i, nodo(p["nombre"], p["id"])))
            if len(t) == cuantos:
                return t
    return t


def decir(i, e, nombres):
    """Que poner en ese punto: su nombre o, si es de atributo, cual elegir."""
    n = nombres.get(i, "")
    if n == "Attribute":
        at = e["atributosGuia"] if isinstance(e["atributosGuia"], dict) else {}
        lu = e["atributosLuego"] if isinstance(e["atributosLuego"], dict) else {}
        return T(AT[at.get(str(i)) or lu.get(str(i)) or 0])
    return nodo(n, i)


def titulo_ascendencia(n):
    return plural(n, "Tienes 1 punto de ascendencia", "Tienes {} puntos de ascendencia")


def de_ascendencia(n, e):
    """Donde poner los puntos de ascendencia."""
    l = [nodo(x["nombre"], x["id"]) for x in e["guia"]["ascendencia"][:min(n, 2)]]
    t = titulo_ascendencia(n)
    if not l:
        return consejo(t, INFO, [(T("Tu guía no dice dónde ponerlos en esta etapa"), None)], t + ".")
    return consejo(t, BIEN, [(f"{i}. {x}", True) for i, x in enumerate(l, 1)], f"{t}. " + T("Pon {}", enlazar(l)) + ".", T("Están en el círculo de tu personaje"))


def de_puntos(n, e, nombres, titulo, voz, pie=None):
    """Donde poner los n puntos que tienes libres."""
    pie = pie or T("Con el árbol abierto, {} te lo marca", tecla("puntos"))
    n = max(1, n)
    t = proximos(e, max(3, min(n, 5)))
    if not t:
        return consejo(titulo, INFO, [(T("Ya tienes toda la ruta de esta etapa."), None)], voz)

    # en verde los que puedes poner ya; los demas, para que sepas lo que viene
    lineas = [(f"{k + 1}. {decir(i, e, nombres)}" + (T(", hacia {}", h) if decir(i, e, nombres) != h else ""), True if k < n else None) for k, (i, h) in enumerate(t)]
    ya = t[:min(n, 3)]
    partes = []
    for i, _ in ya:
        if partes and partes[-1][0] == decir(i, e, nombres):
            partes[-1][1] += 1
        else:
            partes.append([decir(i, e, nombres), 1])
    dicho = ", ".join(q + (T(", {} veces", c) if c > 1 else "") for q, c in partes)
    hacia = ya[-1][1]
    return consejo(titulo, BIEN, lineas, f"{voz} {T('Pon {}', dicho)}".strip() + (T(", hacia {}", hacia) if decir(ya[-1][0], e, nombres) != hacia else "") + ".", pie)


def puntos(n):
    return plural(n, "un punto", "{} puntos")


PREGUNTAS = {"ahora": "¿qué hago ahora?", "puntos": "¿dónde pongo mi punto?", "gemas": "¿qué habilidades pongo?", "resumen": "¿cómo voy?",
             "ayuda": "ver estos atajos", "repetir": "repetir el último aviso", "silencio": "callar o activar la voz"}


def atajos():
    """Las teclas que eligio el jugador en la aplicacion: {orden: "Ctrl+Alt+W"}"""
    try:
        with open(os.path.join(RAIZ, "datos", "atajos.ini"), encoding="utf-8-sig") as f:
            return dict(l.strip().split("=", 1) for l in f if "=" in l)
    except OSError:
        return {}


def tecla(orden):
    """La combinacion que eligio el jugador para esa orden, para nombrarla en los textos."""
    return atajos().get(orden) or T("el atajo")


def ayuda():
    a = atajos()
    c = consejo(T("Atajos del asistente"), INFO, [("Ctrl+C:  " + T("¿me sirve este objeto? Si es de misión, a dónde va"), None)] + [(f"{a[o]}:  {T(q)}", None) for o, q in PREGUNTAS.items() if a.get(o)] +
                [(T("Con el árbol abierto, {} te marca el punto; al tallar, {} te marca la gema", tecla("puntos"), tecla("gemas")), True)],
                T("Estos son los atajos."), T("Se cambian en el menú de la flecha, junto al reloj"))
    c["dura"] = 15
    return c


ATRIBUTO = {"Str": "fuerza", "Dex": "destreza", "Int": "inteligencia"}


def enlazar(l, y=None):
    """["a", "b", "c"] -> "a, b y c" """
    y = y or (" e " if l and idioma.actual == "es" and re.match(r"h?i(?!e)", l[-1]) else T(" y "))  # destreza e inteligencia
    return ", ".join(l[:-1]) + y + l[-1] if len(l) > 1 else "".join(l)


def con_arma(pide):
    """Las armas que pide una habilidad ("One Hand Mace, Two Hand Mace"), como se dicen. "" si le sirve casi cualquiera."""
    l = [ARMAS.get("Warstaff" if a == "Quarterstaff" else a) for a in (pide or "").split(", ")]
    return enlazar([T(a[1]) for a in l], T(" o ")) if all(l) else ""


def para_subir(d):
    """De donde salen las gemas mientras subes de nivel, si no son las de tu build: que nadie se confunda al ver otras."""
    s = d.get("subiendo")
    return [(T("Son para subir de nivel, de «{}». Desde el {}, las de tu build", s["nombre"], s["hasta"]), None)] if s else []


def por_que_no(x, d, voz=0):
    """Lo que impide usar esa habilidad ahora, o None si ya puedes ponerla. voz: la frase entera, con {} donde va la habilidad (1) o donde van varias (2)."""
    if x.get("dada") == "ascendencia":
        if voz:
            return T("{} las da un punto de ascendencia", "{}") if voz > 1 else T("{} la da un punto de ascendencia", "{}")
        return T("la da el punto {} de tu ascendencia", nodo(x["punto"]["nombre"], x["punto"]["id"])) if x.get("punto") else T("la da un punto de ascendencia")
    if x.get("dada"):
        return T("{} no se tallan: las dan objetos u otras habilidades", "{}") if voz > 1 else T("{} no se talla: la da un objeto u otra habilidad", "{}") if voz else T("no se talla: la da un objeto u otra habilidad")
    if x.get("pideNivel"):
        n = x["pideNivel"]
        return T("{} podrás usarlas desde nivel {}", "{}", n) if voz > 1 else T("{} podrás usarla desde nivel {}", "{}", n) if voz else T("desde nivel {}", n)
    at = x.get("pideAt") or {}
    if at:
        if voz:
            return T("Para {} te falta {}", "{}", enlazar([T(ATRIBUTO[k]) for k in ATRIBUTO if k in at]))
        return enlazar([T("falta {} ({}, tienes {})", T(ATRIBUTO[k]), at[k], f"{d['atributos'][k]:.0f}") for k in ATRIBUTO if k in at])
    if x.get("arma"):
        if voz:
            return T("{} no funcionan con tu arma", "{}") if voz > 1 else T("{} no funciona con tu arma", "{}")
        con = con_arma(x.get("con"))
        return T("no funciona con tu arma, pide {}", con) if con else T("no funciona con tu arma")
    if x.get("sinEspiritu"):
        return T("Para {} te falta {}", "{}", T("espíritu")) if voz else T("falta espíritu (usa {}, te quedan {})", x["espiritu"], f"{x['quedan']:.0f}")
    return None


def mis_habilidades(d, pie=""):
    """Que poner y en que orden, que ya tienes, que viene despues y que sobra."""
    tengo = [x for x in d["guia"] if x.get("tengo")]
    falta = [(x, por_que_no(x, d)) for x in d["guia"] if not x.get("tengo")]
    ya, no = [x for x, p in falta if not p], [(x, p) for x, p in falta if p]
    no.sort(key=lambda t: t[0].get("pideNivel") or 0)
    nombres = lambda l: ", ".join(gema(x["nombre"]) for x in l)
    lineas, voz = [], []
    if tengo:
        lineas.append((T("Ya tienes: {}", nombres(tengo)), None))
    for n, x in enumerate(ya, 1):
        lineas.append((T("{}. Pon {}", n, gema(x["nombre"])) + (T(" (usa {} de espíritu)", x["espiritu"]) if x.get("espiritu") else ""), True))
    for n, (x, p) in enumerate(no, len(ya) + 1):
        lineas.append((f"{n}. {gema(x['nombre'])}: {p}", False))
    if ya:
        voz.append(T("Pon {}||habilidad", enlazar([gema(x["nombre"]) for x in ya[:3]], T(" y después "))) + ".")
    elif falta:
        voz.append(T("Por ahora no puedes poner ninguna nueva."))
    else:
        voz.append(T("Tienes todas las habilidades de la guía."))
    motivos = {}  # las que fallan por lo mismo se dicen juntas
    for x, _ in no:
        motivos.setdefault(por_que_no(x, d, 2), []).append(x)
    for que, xs in list(motivos.items())[:3]:
        l = [gema(x["nombre"]) for x in xs]
        voz.append((que if len(l) > 1 else por_que_no(xs[0], d, 1)).format(enlazar(l) if len(l) < 3 else T("{}, {} y otras", l[0], l[1])) + ".")
    quita, guarda = [x for x in d["sobran"] if not x.get("luego")], [x for x in d["sobran"] if x.get("luego")]
    if quita:
        lineas.append((T("Ya no necesitas: {}", nombres(quita)), None))
        voz.append(T("Ya puedes quitar {}.", enlazar([gema(x["nombre"]) for x in quita[:4]])))
        espera = [gema(x["nombre"]) for x, p in no if x.get("pideNivel") and not x.get("espiritu") and not x.get("dada")]
        if espera:
            lineas.append((T("Si te sirven, déjalas hasta tener {}", espera[0]), None))
    if guarda:
        lineas.append((T("Guarda para después: {}", ", ".join(T("{} (nivel {})", gema(x["nombre"]), x["luego"]) for x in guarda)), None))
    if d.get("luego"):
        lineas.append((T("Desde nivel {}: {}", d["luego"]["desde"], ", ".join(gema(x) for x in d["luego"]["nuevas"][:5])), None))
    lineas += para_subir(d)
    if not d["guia"]:
        return consejo(T("Esta guía no trae habilidades"), INFO, [(T("Prueba con otra guía en Mi guía y filtro."), None)])
    c = consejo(T("1 de 3: tus habilidades a nivel {}", d["nivel"]), INFO, lineas, " ".join(voz), pie or T("{} otra vez: nivel de tus gemas", atajos().get("gemas") or T("Pídelo")))
    c["dura"] = max(14, 4 + len(c["voz"]) // 13)
    return c


def reparto(x, pide, lleno=None):
    """De los soportes que le faltan a una habilidad: (los que le caben ya, los que piden abrirle otro hueco). Sin huecos libres solo
    entra el que reemplaza a otro, o el que ocupa el lugar de uno que la guia no pide. lleno: lo que se ve en la ventana; si no, lo que dice tu cuenta."""
    if not (x.get("sitio") == 0 if lleno is None else lleno):
        return pide, []
    cambia = [c[1] for c in x["cambia"]]
    caben = cambia + [k for k in pide if k not in cambia][:len(x["quita"])]
    return [k for k in pide if k in caben], [k for k in pide if k not in caben]


BRUTO = re.compile(r"Uncut (Skill|Spirit|Support) Gem(?: [(]Level (\d+)[)])?")


def con_hechas(d, hechas):
    """Lo que ya tienes aunque tu cuenta aun no lo muestre: lo que se vio en la ventana de tallado o la gema marcada que tocaste.
    hechas: [(hora, ("sop", habilidad, soporte) | ("hab", habilidad, nivel))]"""
    if not hechas or not d.get("guia"):
        return d
    import copy
    d = copy.deepcopy(d)
    for _, h in hechas:
        x = next((x for x in d["guia"] if x["nombre"] == h[1]), None)
        if h[0] == "sop" and x:
            if h[2] in x["faltan"]:
                x["faltan"].remove(h[2])
                x["puestos"] = x.get("puestos", 0) + 1
                if x.get("sitio"):
                    x["sitio"] -= 1
            x["cambia"] = [p for p in x["cambia"] if p[1] != h[2]]
        elif h[0] == "hab":
            if x:
                x["nivel"], x["tengo"] = max(x.get("nivel") or 0, h[2]), True  # tu cuenta puede ir atrasada, pero un nivel no baja
                x.setdefault("puestos", 0)
                if x.get("sube") and x["sube"] <= x["nivel"]:
                    del x["sube"]
            if any(i["nombre"] == h[1] for i in d.get("inicio") or []):
                d["inicio"] = []  # ya tienes una para empezar
    return d


def para_empezar(d, cat, cabe):
    """Guia de nivel alto: mientras no tengas su habilidad principal, una para ir subiendo que use tu arma
    y se parezca a la build. cabe(nombre): si esta gema en bruto alcanza. -> [(nombre, por que)]"""
    principales = (GUIA.d.get("principales") or [])[:2] if hasattr(GUIA, "d") else []
    if any(x.get("tengo") for x in d.get("guia", []) if x["nombre"] in principales):
        return []
    r = []
    for x in d.get("inicio") or []:
        if x["nombre"] in cat and not cat[x["nombre"]][1] and not cat[x["nombre"]][2] and cabe(x["nombre"]):
            r.append((x["nombre"], T("usa tu arma de ahora") if x.get("ahora") else T("usa el arma de tu guía")))
    return r


def de_bruto(m, d, cat):
    """Una gema sin tallar que copiaste: en que conviene usarla. cat: {nombre: [grado, soporte, espiritu]}"""
    tipo, nivel = m[1], int(m[2] or 0) or 99
    nuevas, suben, voz, luego, sin_sitio = [], [], [], [], []
    pie = T("Clic derecho en ella y {}: te marco cuál elegir", tecla("gemas"))
    if tipo == "Support":
        for x in d["guia"]:
            l = [k for k in x["faltan"] + [c[1] for c in x["cambia"]] if cat.get(k, [99])[0] <= nivel] if x.get("tengo") else []
            ya, no = reparto(x, l) if l else ([], [])
            if ya:
                nuevas.append((T("Para {}: {}", gema(x["nombre"]), ", ".join(map(gema, ya))), True))
                voz.append(T("Te sirve: {}", T("{} para {}", gema(ya[0]), gema(x["nombre"]))) + ".")
            if no:
                suben.append((T("Para {}, si le abres un hueco: {}", gema(x["nombre"]), ", ".join(map(gema, no))), None))
                sin_sitio.append(T("Te sirve: {}", T("{} para {}", gema(no[0]), gema(x["nombre"]))) + ". " + T("Pero no le quedan huecos libres."))
    else:
        for x in d["guia"]:
            if x["nombre"] not in cat or cat[x["nombre"]][2] != (tipo == "Spirit") or x.get("dada"):
                continue
            if not x.get("tengo") and not por_que_no(x, d) and cat[x["nombre"]][0] <= nivel:
                nuevas.append((T("Nueva: {}", gema(x["nombre"])), True))
                voz.insert(0, T("Te sirve: {}", gema(x["nombre"])) + ".")
            elif x.get("sube") and nivel > x["nivel"]:
                suben.append((T("Sube {}: de {} a {}", gema(x["nombre"]), x["nivel"], min(x["sube"], nivel)), True))
                voz.append(T("Te sirve: {}", T("para subir {}", gema(x["nombre"]))) + ".")
            elif not x.get("tengo"):
                if cat[x["nombre"]][0] <= nivel and not x.get("arma"):  # si tu arma no la usa, guardarla no sirve
                    luego.append(x)
    lineas = nuevas + suben
    ini = para_empezar(d, cat, lambda n: cat[n][0] <= nivel)[:3] if not lineas and tipo == "Skill" else []
    if ini:
        return consejo(T("Te sirve para empezar"), BIEN, [(T("Tu guía empieza con habilidades de más nivel"), None)] +
                       [(f"{i}. {gema(n)}: {p}", True) for i, (n, p) in enumerate(ini, 1)] +
                       [(T("Más adelante: {}, {}", gema(x["nombre"]), por_que_no(x, d)), None) for x in luego[:1]],
                       T("Te sirve para empezar: {}.", gema(ini[0][0])), pie)
    if not lineas and luego:
        x = luego[0]
        return consejo(T("Guárdala"), DUDA, [(T("Para {}: {}", gema(x["nombre"]), por_que_no(x, d)), None)], T("Guárdala para {}.", gema(x["nombre"])))
    if not lineas:
        return None  # no sirve para nada de la guia: mejor no decir nada
    return consejo(T("Te sirve para tallar"), BIEN, lineas[:6], (voz + sin_sitio)[0], pie)


def mis_niveles(d):
    """Segunda pagina: a que nivel deberia ir cada gema ahora, en el orden de la guia."""
    tengo = [x for x in d["guia"] if x.get("tengo")]
    sube = [x for x in tengo if x.get("sube")]
    frena = [x for x in tengo if x.get("maximo")]
    lineas = [(T("Con tu nivel puedes usar gemas hasta nivel {}", d["gema"]), None)] if d.get("gema") else []
    lineas += [(T("{}. Sube {}: de {} a {}", n, gema(x["nombre"]), x["nivel"], x["sube"]) + (T(", como dice la guía") if x.get("fija") else ""), True) for n, x in enumerate(sube, 1)]
    iguales = {}  # una linea por requisito, no por gema
    for x in frena:
        at = enlazar([T("{} de {} (tienes {})", q, T(ATRIBUTO[k]), f"{d['atributos'][k]:.0f}") for k, q in x["frena"].items()])
        iguales.setdefault((x["maximo"], at), []).append(gema(x["nombre"]))
    lineas += [(T("Para nivel {} necesitas {}: {}", m, at, ", ".join(l)), False) for (m, at), l in iguales.items()]
    bien = [gema(x["nombre"]) for x in tengo if x not in sube and x not in frena]
    if bien:
        lineas.append((T("Al día: {}", ", ".join(bien)), None))
    if d.get("proxima"):
        lineas.append((T("Próxima subida: gemas nivel {}, cuando llegues a nivel {}", d["gema"] + 1, d["proxima"]), None))
    if sube:
        voz = [T("Sube {}.", enlazar([T("{} a nivel {}", gema(x["nombre"]), x["sube"]) for x in sube[:3]]))] + ([T("Y {} más.", len(sube) - 3)] if len(sube) > 3 else [])
    else:
        voz = [T("Tus gemas están al día.") if tengo and not frena else T("No puedes subir ninguna gema ahora.")]
    if frena:
        voz.append(T("A {} la frena {}.", gema(frena[0]["nombre"]), enlazar([T(ATRIBUTO[k]) for k in frena[0]["frena"]])))
    if d.get("proxima"):
        voz.append(T("La próxima subida llega en el nivel {}.", d["proxima"]))
    c = consejo(T("2 de 3: nivel de tus gemas"), INFO, lineas, " ".join(voz), T("Se suben con gemas sin tallar de ese nivel. Otra vez: gemas de asistencia"))
    c["dura"] = max(14, 4 + len(c["voz"]) // 13)
    return c


def mis_soportes(d):
    """Tercera pagina: que cambiar dentro de cada habilidad que ya tienes."""
    lineas, pendientes = [], []
    juntas = lambda l: ", ".join(gema(k) for k in l)
    for x in d["guia"]:
        if not x.get("tengo"):
            continue
        p = [T("cambia {} por {}", gema(a), gema(b)) for a, b in x["cambia"]]
        ya, no = reparto(x, x["faltan"])
        if ya:
            p.append(T("pon {}", juntas(ya)))
        if x["quita"] and x["faltan"]:
            p.append(T("quita {}", juntas(x["quita"])))
        if no:
            p.append(T("ábrele un hueco y pon {}", juntas(no)))
        if p:
            lineas.append((f"{gema(x['nombre'])}: " + "; ".join(p), None))
            pendientes.append(gema(x["nombre"]))
    linaje = list(dict.fromkeys(k for x in d["guia"] if x.get("tengo") for k in x.get("linaje") or []))
    if linaje:
        lineas.append((T("No se tallan, caen o se compran: {}", juntas(linaje)), None))
    voz = T("Te faltan gemas de asistencia en {}.", enlazar(pendientes[:4])) if pendientes else T("Solo te faltan gemas que no se tallan.") if linaje else T("Tus gemas de asistencia están como pide la guía.")
    c = consejo(T("3 de 3: gemas de asistencia"), INFO, lineas or [(T("Todo está como pide la guía."), True)], voz, T("Cada una, solo si ya tienes esa gema"))
    c["dura"] = max(16, 4 + len(voz) // 13)
    return c


def como_voy(e, libres, ficha=None):
    s, g = e["stats"], e["guia"]
    meta = 30 if e["nivel"] < 65 else 75
    bajas = sorted((s[k], n) for k, n in RES if s[k] < meta)
    dano = f"{s['CombinedDPS']:,.0f}"
    lineas = [(T("Daño {}, vida {}, evasión {}%", dano.replace(",", ".") if idioma.actual == "es" else dano, f"{s['Life']:.0f}", f"{s['EvadeChance']:.0f}"), None),
              (T("Resistencias: {}", ", ".join(f"{T(n)} {s[k]:.0f}%" for k, n in RES)), not bajas),
              (T("Árbol: {} de {} puntos de la guía", g["hechos"], g["total"]), None)]
    if libres:
        lineas.append((T("Tienes {} sin usar", puntos(libres)), False))
    l = premios_faltan(ficha, e) if ficha else []
    if ficha and (l or ficha["acto"] > 1):
        lineas.append((plural(len(l), "Te falta un premio permanente de la campaña", "Te faltan {} premios permanentes de la campaña") if l else T("Premios permanentes de la campaña: al día"), not l))
        lineas += [(premio(k, ficha["zona"]), None) for k, _ in l[:3]]
    voz = [T("Lo más urgente: resistencia a {}, la tienes en {}.", T(bajas[0][1]), con_signo(bajas[0][0])) if bajas else T("Vas bien de resistencias.")]
    if libres:
        voz.append(T("Y tienes {} sin usar.", puntos(libres)))
    return consejo(T("Nivel {}: así vas", e["nivel"]), INFO, lineas, " ".join(voz))


def con_signo(v):
    """Un numero para la voz: -12 -> "menos 12"."""
    return T("menos {}", f"{abs(v):.0f}") if v < 0 else f"{v:.0f}"


def de_gemas(d):
    """Aviso al llegar a otro paso de la guia."""
    c = mis_habilidades(d) if any(not x.get("tengo") for x in d["guia"]) else None
    if c:
        t = T("La guía cambia de habilidades")
        c["titulo"], c["voz"] = t, f"{t}. {c['voz']}"
    return c


def de_inicio(e):
    s = e["stats"]
    meta = 30 if e["nivel"] < 65 else 75
    # en el acto 1 aun no hay penalizacion: hablar de resistencias ahi solo confunde
    bajas = sorted((s[k], n) for k, n in RES if s[k] < meta) if (e.get("acto") or 1) > 1 or e["nivel"] >= 15 else []
    lineas = [(T("Resistencia a {}: {}%", T(n), f"{v:.0f}"), False) for v, n in bajas]
    t = proximos(e, 1)
    if t:
        lineas.append((T("Vas hacia {}", t[0][1]), None))
    voz = T("Asistente listo") + "." + (" " + T("Lo más urgente: sube la resistencia a {}, la tienes en {}.", T(bajas[0][1]), con_signo(bajas[0][0])) if bajas else "")
    return consejo(T("Asistente listo"), INFO, lineas, voz, T("{}: ver todos los atajos", atajos().get("ayuda") or T("Menú de la flecha")))


def hace(t):
    h = round((time.time() - t) / 3600)
    return T("de hace un rato") if h < 2 else T("de hace {} horas", h) if h < 48 else T("de hace {} días", round(h / 24))


def sin_cuenta(leido):
    """La sesion de tu cuenta dura 7 dias. Sin ella no se ve lo que llevas puesto ni los puntos que pusiste."""
    lineas = [(T("No puedo ver lo que llevas puesto ahora"), False), (T("Clic derecho en mi icono, junto al reloj: Conectar mi cuenta"), None)]
    voz = T("Falta conectar tu cuenta.")
    if leido:
        lineas.insert(1, (T("Uso tus datos {}", hace(leido)), None))
        voz += " " + T("Mientras tanto uso tus datos {}.", hace(leido))
    return consejo(T("Falta conectar tu cuenta"), DUDA, lineas, voz, T("Hay que conectarla cada 7 días"))


def sin_leer():
    """Tu cuenta esta conectada, pero aun no se pudo leer a tu personaje ni una vez."""
    t = T("Todavía no pude leer tu personaje")
    return consejo(t, DUDA, [(T("Lo intento otra vez cuando vuelvas al pueblo"), None)], t + ".")


def con_cuenta():
    return consejo(T("Cuenta conectada"), BIEN, [(T("Ya veo lo que llevas puesto ahora"), True)])


with open(os.path.join(RAIZ, "datos", "campana.json"), encoding="utf-8") as _f:
    CAMPANA = json.load(_f)
with open(os.path.join(RAIZ, "datos", "misiones.json"), encoding="utf-8") as _f:
    MISION = {n.lower(): (par, g) for g in json.load(_f) for par in g["objetos"] for n in par}  # nombre del objeto -> (nombres, a donde va)
with open(os.path.join(RAIZ, "datos", "nombres.json"), encoding="utf-8") as _f:
    NOMBRES = [(z["nombre"], z["en"]) for z in CAMPANA.values()] + json.load(_f)  # zonas, personajes y lugares de los textos: [en espanol, en ingles]
ARTICULO = re.compile("^(?:El|La|Los|Las|The) ")


@functools.lru_cache(None)
def _propios(es):
    """Para encontrar en un texto esos nombres y los de los objetos de mision: como se llama cada uno en el otro idioma, y la opcion del juego de la que depende.
    es: si el texto esta en espanol."""
    tabla = {}
    for opcion, pares in ("language", NOMBRES), ("show_english_item_names", [par for par, _ in MISION.values()]):
        for par in pares:
            mio, otro = par if es else par[::-1]
            tabla[ARTICULO.sub("", mio)] = otro, bool(ARTICULO.match(mio) or ARTICULO.match(otro)), opcion
    # el mas largo primero; en espanol, la primera letra puede ir en minuscula: "busca el camino del luto"
    l = "|".join((f"[{n[0].lower()}{n[0].upper()}]" if es else n[0]) + re.escape(n[1:]) for n in sorted(tabla, key=len, reverse=True))
    return re.compile(rf"\b(?:({'al|del|[Ee]l|[Ll]a|[Ll]os|[Ll]as' if es else '[Tt]he'}) )?({l})\b"), {n.lower(): x for n, x in tabla.items()}


def TC(texto, *a):
    """T para los textos de la campana: nombra cada zona, personaje, lugar y objeto como lo muestra tu juego, que puede tenerlo en otro idioma que la aplicacion."""
    t, es = T(texto, *a), idioma.actual == "es"
    ajenos = [q for q in ("language", "show_english_item_names") if IDIOMA.ingles(q) == es]  # lo que tu juego muestra en el otro idioma
    if not ajenos:
        return t
    busca, tabla = _propios(es)

    def cambia(m):
        otro, con_articulo, opcion = tabla[m[2].lower()]
        if opcion not in ajenos:
            return m[0]
        if not m[1] or con_articulo:  # si alguno de los dos nombres trae su articulo, sobra el de la frase: "al bosque singular" -> "a The Grelwood"
            return {"al": "a ", "del": "de "}.get(m[1], "") + otro
        return f"{m[1]} {otro}"
    return busca.sub(cambia, t)


def lugar(k):
    """La zona como se llama en tu juego."""
    return CAMPANA[k]["en" if IDIOMA.ingles("language") else "nombre"]


def acto_de(k):
    """ "G4_3" -> 4 """
    a = re.match(r"G(\d)", k or "")
    return int(a[1]) if a else None


def sitio(k, zona):
    """La zona como se llama en tu juego y, si no es del acto en que estas, de cual es."""
    return lugar(k) if acto_de(k) == acto_de(zona) else T("{} (acto {})", lugar(k), acto_de(k))


def en_mapa(d, cual="mapa"):
    """El nombre que sale en el mapa del juego al acercarte a ese sitio, o None. d: lo que dice campana.json o misiones.json."""
    return d[cual][IDIOMA.ingles("language")] if cual in d else None


def con_mapa(texto, m):
    return T("{} (en el mapa: {})", texto, m) if m else texto


def pie_mapa(m, otro):
    return T("Los nombres del mapa salen cuando estás cerca") if m else T(otro)


def pasada(k, visitadas):
    """Si ya fuiste mas alla de esa zona."""
    return any(x in visitadas for x in CAMPANA.get(k, {}).get("hacia", []))


def paso(visitadas):
    """La zona por donde va la historia: la ultima que pisaste sin haber ido mas alla."""
    v = [k for k in visitadas if CAMPANA.get(k, {}).get("sigue")]
    v = [k for k in v if acto_de(k) == max(map(acto_de, v))]
    return next((k for k in reversed(v) if not pasada(k, visitadas)), v[-1] if v else None)


def despues(k, visitadas):
    """A donde ir al terminar esa zona. Cuando el orden es libre (las islas, las reliquias), lo que aun no pisas."""
    texto, cadenas = CAMPANA[k].get("faltan") or ("", [])
    quedan = [lugar(z) for c in cadenas for z in [x for x in c if x not in visitadas][:1]]
    return TC(texto, enlazar(quedan, T(" o "))) if quedan else TC(CAMPANA[k]["sigue"])


def historia(p, zona, visitadas):
    return T("La historia va en {}. Si ya terminaste ahí, ve a {}", sitio(p, zona), despues(p, visitadas))


def texto_premio(k):
    return GUIA.eleccion(TC(CAMPANA[k].get("falta") or CAMPANA[k]["extra"]))


def de_zona(zona, visitadas, falta=None, dilo=False):
    """Que hacer en una zona. falta: si ya la dejaste atras, True si te falta su premio y False si ya lo tienes.
    dilo: lo preguntaste, asi que la voz tambien dice por donde va la historia si ya no es aqui."""
    z = CAMPANA.get(zona) or {}
    if "haz" not in z:
        return None
    m, mp, lineas, voz = en_mapa(z), en_mapa(z, "mapa_extra"), [], lugar(zona) + "."
    if falta is None:
        lineas.append((con_mapa(TC(z["haz"]), m), None))
        voz += f" {TC(z['haz'])}."
        if z["extra"]:
            extra = GUIA.eleccion(TC(z["extra"]))
            lineas.append((con_mapa(T("Premio: {}", extra), mp if mp != m else None), True))
            voz += " " + T("Ojo con el premio: {}.", extra)
    elif falta:
        t, m = T("Te falta aquí: {}", texto_premio(zona)), None
        lineas.append((con_mapa(t, mp), False))
        voz += f" {t}."
    else:
        t, m, mp = T("Ya tienes el premio de aquí"), None, None
        lineas.append((t, True))
        voz += f" {t}."
    if mp:
        voz += " " + T("En el mapa se llama {}.", mp)
    p = paso(visitadas)
    if z["sigue"] and (not pasada(zona, visitadas) or p in z["hacia"]):
        lineas.append((T("Después: {}", despues(zona, visitadas)), None))
    elif p:
        lineas.append((historia(p, zona, visitadas), None))
        if dilo:
            voz += f" {historia(p, zona, visitadas)}."
    return consejo(lugar(zona), INFO if falta is None else DUDA if falta else BIEN, lineas, voz, pie_mapa(m or mp, "Guía de campaña"))


def misma(zona):
    """Algunas zonas tienen variantes (G2_8 y G2_8a): son la misma."""
    b = re.sub(r"[abs]$", "", zona or "")
    return b if b in CAMPANA else zona


def cobrados(f):
    """Zonas que dan puntos de pasiva y ya los dieron: el registro anota cada entrega y donde estabas. f: la ficha del personaje."""
    dan, hechas = {k for k, z in CAMPANA.items() if "puntos" in z}, set()
    for zona, hasta in f["libros"]:
        zona = misma(zona)
        if zona in dan and zona not in hechas:
            hechas.add(zona)
            continue
        c = [k for k in map(misma, reversed(f["visitadas"][:hasta])) if k in dan and k not in hechas and k[:2] == zona[:2]]
        c = [k for k in c if CAMPANA[k]["puntos"] != "aqui"] or c  # entregado en el pueblo: el ultimo que se cobra ahi
        hechas.update(c[:1])
    return hechas


def premios_faltan(f, e):
    """Premios permanentes de la campana que ya podrias tener y no tienes: [(zona, True si quedo en un acto anterior)].
    Los nodos los dice tu cuenta; los puntos, el registro (y solo si vio al personaje desde el principio)."""
    aqui, visitadas, r = misma(f["zona"]), {misma(z) for z in f["visitadas"]}, []
    tiene, hechas = set(e["asignados"]), cobrados(f)
    dan = [k for k in visitadas if "puntos" in CAMPANA.get(k, {})]
    libros = (e.get("gastados", e["puntos"]) + f["libres"] - (e["nivel"] - 1)) // 2  # cuantos dicen tus propios puntos
    cuenta_bien = "G1_1" in visitadas and libros < len(dan)
    for k, z in CAMPANA.items():
        a = re.match(r"G(\d)", k)
        if not a or int(a[1]) > f["acto"] or k == aqui or ("nodos" not in z and "puntos" not in z):
            continue
        antes = int(a[1]) < f["acto"]
        if k not in visitadas and not antes:
            continue  # de este acto y sin pisar: ya llegaras
        if ("nodos" in z and not set(z["nodos"]) <= tiene) or ("puntos" in z and cuenta_bien and k not in hechas):
            r.append((k, antes))
    return sorted(r, key=lambda x: not x[1])


def falta_en(zona, f, e):
    """Si te falta el premio permanente de esa zona, o None si no tiene o no se puede saber."""
    k = misma(zona)
    z = CAMPANA.get(k, {})
    if "nodos" not in z and "puntos" not in z:
        return None
    if any(k == x for x, _ in premios_faltan(dict(f, zona=None), e)):
        return True
    return None if "puntos" in z and "G1_1" not in f["visitadas"] else False


def premio(k, zona):
    """Donde es, visto desde la zona en que estas, y que hacer ahi para tenerlo."""
    return f"{sitio(k, zona)}: {texto_premio(k)}"


def titulo_premios(n):
    return plural(n, "Te falta un premio de antes", "Te faltan {} premios de antes")


def dicho_premios(l):
    """Para la voz: cuantos faltan y, si son pocos, donde."""
    t = titulo_premios(len(l))
    return T("{}, en {}.", t, enlazar([lugar(k) for k, _ in l])) if len(l) <= 3 else t + "."


def de_premios(l, zona):
    """Tarjeta con los premios que faltan. l: lo que da premios_faltan; zona: donde estas."""
    return consejo(titulo_premios(len(l)), DUDA, [(premio(k, zona), None) for k, _ in l[:3]] + ([(T("Y {} más", len(l) - 3), None)] if len(l) > 3 else []), dicho_premios(l),
                   T("Son para siempre: vale la pena volver por ellos"))


def sin_pisar(p, visitadas):
    """Zonas con premio, del mismo acto que p, a las que ya puedes entrar y por las que la historia no pasa."""
    camino, l = {x for z in CAMPANA.values() for x in z.get("hacia", [])}, []
    for k, z in CAMPANA.items():
        if acto_de(k) == acto_de(p) and z.get("extra") and k not in camino and k not in visitadas and z.get("tras", z["desde"]) in visitadas:
            como = TC(z["como"]) if "como" in z else "" if z["desde"].endswith("_town") else T("desde {}", lugar(z["desde"]))
            l.append(lugar(k) + (f" ({como})" if como else ""))
    return l[:3]


def que_hago(zona, visitadas, e, nombres, ficha=None):
    """Respuesta a "y ahora que": la zona actual o, si estas en un pueblo, por donde va la historia."""
    p, l, falta = paso(visitadas), premios_faltan(ficha, e) if ficha else [], None
    volviste = bool(p) and (acto_de(zona) or 9) < acto_de(p)  # a un acto que ya terminaste
    if "haz" in CAMPANA.get(zona, {}) and (zona == p or not zona.endswith("_town")):
        falta = falta_en(zona, ficha, e) if ficha and pasada(zona, visitadas) else None
        c = de_zona(zona, visitadas, falta, not falta)
    elif not p:
        return None
    elif volviste and l:  # seguramente volviste por ellos: primero los de este acto
        c = de_premios(sorted(l, key=lambda x: acto_de(x[0]) != acto_de(zona)), zona)
        c["lineas"].append((historia(p, zona, visitadas), None))
        c["voz"] += f" {historia(p, zona, visitadas)}."
        return c
    else:
        z, m = CAMPANA[p], en_mapa(CAMPANA[p])
        c = consejo(T("Sigue por aquí"), INFO, [(T("La historia va en {}", sitio(p, zona)), None), (con_mapa(TC(z["haz"]), m), None), (T("Después: {}", despues(p, visitadas)), None)],
                    historia(p, zona, visitadas) + ".", pie_mapa(m, "Guía de campaña"))
    otras = sin_pisar(p, visitadas) if p and not volviste else []
    if otras:
        c["lineas"].append((T("Con premio y sin pisar: {}", ", ".join(otras)), None))
    if l:
        c["lineas"] += [(T("Te falta en {}", premio(k, zona)), False) for k, _ in l[:2]] + ([(T("Y {} más", len(l) - 2), False)] if len(l) > 2 else [])
        if not falta:  # si te falta el de aqui, la voz solo habla de ese
            c["voz"] += " " + dicho_premios(l)
    return c


def de_mision(o, zona, visitadas):
    """Un objeto de mision: a donde va, que se hace con el y que te dan. None si no es de mision."""
    pie = "Objeto de misión"
    par, g = MISION.get(" ".join(o["nombre"].lower().split()), (None, None))
    if not g:
        if o.get("cosa") or not re.search(r"misi[oó]n|quest", f"{o['clase']} {o['rareza']}", re.I):
            return None
        dice = o.get("detalle") or []  # no lo tengo anotado: al menos, lo que dice el propio objeto
        usalo = any(re.search(r"clic derecho|right[- ]click", x, re.I) for x in dice)
        t = T("Úsalo ya") if usalo else T("Es de una misión")
        return consejo(t, BIEN if usalo else DUDA, [(x, None) for x in [o["nombre"]] + dice[:3] + ([] if usalo else [T("No tengo anotado a dónde va")])], f"{o['nombre']}. {t}.", T(pie))
    nombre, da, donde = par[IDIOMA.ingles("show_english_item_names")], GUIA.eleccion(T(g["da"])) if "da" in g else None, []
    fin, te_da = [(T("Premio: {}", da), True)] if da else [], " " + T("Te da {}.", da) if da else ""
    if "haz" not in g:
        t = T("Úsalo ya")
        return consejo(t, BIEN, [(nombre, None), (T("Clic derecho en él, en tu inventario"), None)] + fin, f"{nombre}. {t}.{te_da}", T(pie))
    k, m, haz = g.get("zona"), en_mapa(g), TC(g["haz"])
    if "quien" in g:
        t = T("Llévaselo a {}", g["quien"])
        donde = [T("Está en {}", sitio(k, zona)) if k != zona else T("Está aquí, en el pueblo") if k.endswith("_town") else T("Está aquí, en esta zona")]
    elif not k:
        t = T("Llévalo a {}", TC(g["sitio"])) if "sitio" in g else T("Se usa ahí mismo")
    elif k == zona:
        t = T("Se usa aquí")
    elif k in visitadas:
        t, donde = T("Llévalo a {}", sitio(k, zona)), [T("Ya estuviste ahí: ve por el punto de ruta")]
    elif CAMPANA[k]["desde"] in visitadas:
        t, donde = T("Llévalo a {}", sitio(k, zona)), [T("Se entra desde {}", lugar(CAMPANA[k]["desde"]))]
    else:
        t, donde = T("Guárdalo para {}", sitio(k, zona)), [T("Aún no llegas ahí: está más adelante")]
    voz = ". ".join([nombre, t] + (donde if "quien" in g else [])) + "." + (" " + T("En el mapa se llama {}.", m) if m else "") + f" {haz}.{te_da}"
    return consejo(t, BIEN, [(x, None) for x in [nombre] + donde + ([T("En el mapa: {}", m)] if m else []) + [haz]] + fin, voz, pie_mapa(m, pie))
