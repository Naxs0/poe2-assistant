"""Lee un objeto copiado del juego, en espanol o en ingles, y lo pasa al ingles que entiende Path of Building."""
import itertools
import json
import os
import re

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NUM = re.compile(r"[+-]?\d+(?:[.,]\d+)?")
RAREZAS = {"normal": "NORMAL", "mágico": "MAGIC", "raro": "RARE", "único": "UNIQUE",
           "magic": "MAGIC", "rare": "RARE", "unique": "UNIQUE"}
MARCA = re.compile(r"\s*\((implicit|impl[ií]cit[oa]|rune|r[uú]nic[oa]|runa|enchant|mejor[ií]a|crafted|de fabricaci[oó]n|fractured|fracturad[oa]|desecrated|profanad[oa])\)$", re.I)
PROPIEDADES = re.compile(r"^(Requiere|Requisitos|Nivel|Fue|Des|Int|Calidad|Engarces|Daño (físico|elemental|de \w+)|Probabilidad de (impacto crítico|bloqueo)|Ataques por segundo|"
                         r"Evasión|Armadura|Escudo de energía|Barrera rúnica|Espíritu|Tiempo de recarga|Espacios para vial|Nota|Radio|Límite|Tamaño de la pila)\b[^:]*:|"
                         r"^(Level|Str|Dex|Int|Quality|(Physical|Elemental|Fire|Cold|Lightning|Chaos) Damage|Critical Hit Chance|Block chance|Attacks per Second|Evasion Rating|Armour|Energy Shield|"
                         r"Runic Ward|Spirit|Reload Time|Charm Slots|Weapon Range|Note|Radius|Limited to|Stack Size)\b[^:]*:", re.I)

EQUIPO = re.compile(r"Mace|Sword|Axe|Staff|Wand|Spear|Crossbow|Dagger|Flail|Claw|Talisman|TrapTool|Shield|Buckler|Targe|Focus|Sceptre|Bow|Quiver|Body Armour|Helmet|Gloves|Boots|Ring|Amulet|Belt|Flask|Charm|Jewel")


class Diccionario:
    def __init__(self):
        with open(os.path.join(RAIZ, "datos", "objetos-es.json"), encoding="utf-8") as f:
            d = json.load(f)
        self.bases, self.unicos, self.gemas, self.otros = d["bases"], d["unicos"], d["gemas"], d["otros"]
        self.por_largo = sorted(self.bases, key=len, reverse=True)
        self.del_ingles = {v[0]: k for k, v in self.bases.items()}  # hay quien juega con los nombres en ingles
        self.stats = {}
        for es, en, neg, valor in d["stats"]:
            self.stats.setdefault(es.lower().strip(), (en, neg, valor))
        # con el juego en ingles, los nombres y atributos ya vienen como los entiende Path of Building
        self.en_por_largo = sorted(self.del_ingles, key=len, reverse=True)
        self.unicos.update({en: en for en in list(self.unicos.values())})
        self.gemas.update({en: en for en in list(self.gemas.values())})
        self.moldes = {self.molde(en) for _, en, _, _ in d["stats"]}

    @staticmethod
    def molde(t):
        """Un atributo en ingles sin sus numeros, para reconocerlo: +45 to maximum Life -> # to maximum life"""
        t = re.sub(r"\s+", " ", NUM.sub("#", t)).strip().lower()
        for a, b in (("reduced", "increased"), ("less ", "more "), ("lose ", "gain ")):
            t = t.replace(a, b)
        return t

    @staticmethod
    def limpia(texto):
        t = re.sub(r"\s+—\s+.*$", "", texto.strip())
        return re.sub(r"(\d)\(-?[\d.,]+(?:-|–| a )-?[\d.,]+\)", r"\1", t)  # 3(2-3) -> 3

    def linea_en(self, texto):
        """Un atributo ya en ingles. Devuelve None si no lo conoce; si lleva numeros y no lo conoce, que lo juzgue Path of Building."""
        t = self.limpia(texto)
        return t if self.molde(t) in self.moldes or "\n" not in t and re.search(r"\d", t) else None

    def linea(self, texto):
        """Traduce una linea de atributo. Devuelve None si no la conoce."""
        t = self.limpia(texto)
        nums = list(NUM.finditer(t))
        for fijos in sorted(itertools.product((False, True), repeat=min(len(nums), 4)), key=sum):
            fijos = list(fijos) + [False] * (len(nums) - len(fijos))
            s, pos, vals = "", 0, []
            for n, fijo in zip(nums, fijos):
                s += t[pos:n.start()] + (n[0] if fijo else "#")
                pos = n.end()
                if not fijo:
                    vals.append(n[0].replace(",", "."))
            hallado = self.stats.get((s + t[pos:]).lower())
            if not hallado:
                continue
            en, neg, valor = hallado
            if valor is not None and en.count("#") > len(vals):
                vals = [str(valor)] + vals
            if neg:
                cambio = en
                for a, b in (("increased", "reduced"), ("more", "less"), ("Gain ", "Lose ")):
                    if a in en:
                        cambio = en.replace(a, b, 1)
                        break
                if cambio == en and vals:
                    vals[0] = "-" + vals[0].lstrip("+-")
                en = cambio
            if en.count("#") != len(vals):
                continue
            for v in vals:
                en = en.replace("#", v, 1)
            return en
        return None

    def base(self, nombre):
        n = re.sub(r"\s+(Superior(es)?|excepcional(es)?)$|^(Superior|Exceptional)\s+", "", nombre.strip(), flags=re.I)
        if n in self.bases:
            return n
        if n in self.del_ingles:
            return self.del_ingles[n]
        dentro = lambda l: next((b for b in l if b in n and re.search(r"(?<!\w)" + re.escape(b) + r"(?!\w)", n)), None)
        return dentro(self.por_largo) or self.del_ingles.get(dentro(self.en_por_largo))


def pila(texto):
    m = re.search(r"(?:Tamaño de la pila|Stack Size):\s*([\d.,]+)", texto)
    return int(re.sub(r"\D", "", m[1])) if m else 1


def es_objeto(texto):
    return texto.lstrip("\ufeff").startswith(("Clase de objeto:", "Item Class:"))


def leer(texto, dic):
    """-> dict con clase, rareza, nombre, base_es, base, categoria, crudo (para PoB) y sin_traducir."""
    ingles = texto.lstrip("\ufeff").startswith("Item Class:")
    sec = [[l.strip() for l in s.strip().splitlines() if l.strip()] for s in re.split(r"(?m)^-{8}\s*$", texto.lstrip("\ufeff").replace("\r", ""))]
    cab = sec[0]
    val = lambda l: l.split(":", 1)[1].strip()
    o = {"clase": val(cab[0]), "rareza": None, "sin_traducir": [], "identificado": True, "corrupto": False, "nivel_objeto": 0}
    i = 1
    if i < len(cab) and cab[i].startswith(("Rareza:", "Rarity:")):
        o["rareza"] = RAREZAS.get(val(cab[i]).lower(), val(cab[i]))
        i += 1
    nombres = [l for l in cab[i:] if not l.startswith(("No puedes usar", "You cannot use"))]
    o["nombre"] = nombres[0] if nombres else "?"
    base = dic.base(nombres[-1]) if nombres else None
    if o["nombre"] in dic.del_ingles:
        o["nombre"] = dic.del_ingles[o["nombre"]]
    exacto = dic.otros.get(o["nombre"])
    if not exacto and o["nombre"] in dic.bases and not EQUIPO.search(dic.bases[o["nombre"]][1]):
        exacto = dic.bases[o["nombre"]][0]
    if exacto or not base:
        o["cosa"], o["detalle"] = exacto, [l for s in sec[1:] for l in s if not l.startswith(("Tamaño de la pila", "Stack Size"))]
        o["gema"] = None if exacto else dic.gemas.get(o["nombre"])
        o["cantidad"] = pila(texto)
        return o
    o["base_es"], (o["base"], o["categoria"]) = base, dic.bases[base]
    o["cantidad"] = pila(texto)
    calidad, engarces, imp, exp, avanzado, tipo = 0, "", [], [], "{ " in texto, None
    for s in sec[1:]:
        if s and s[0].startswith(("Requiere", "Requisitos", "Requires", "Requirements")):
            m = re.search(r"(?:Nivel|Level):?\s*(\d+)", " ".join(s))
            o["requiere"] = int(m[1]) if m else 0
            continue
        k = 0
        while k < len(s):
            l = s[k]
            k += 1
            if l.startswith(("Nivel de objeto:", "Item Level:")):
                o["nivel_objeto"] = int(NUM.search(l)[0])
            elif l.startswith(("Calidad", "Quality")):
                calidad = int(NUM.search(l)[0])
            elif l.startswith(("Engarces:", "Sockets:")):
                engarces = val(l)
            elif l in ("Sin identificar", "Unidentified"):
                o["identificado"] = False
            elif l in ("Corrupto", "Doblemente corrupto", "Corrupted", "Twice Corrupted"):
                o["corrupto"] = True
            elif l.startswith("{"):
                tipo = "i" if re.search(r"impl[ií]cit|mejor[ií]a|run[ae]\b|rúnic|enchant", l, re.I) else "e"
            elif PROPIEDADES.match(l) or l.startswith(("Solo se puede", "Colócalo", "Haz clic", "Reflejado", "Objeto fracturado", "Santificado", "(",
                                                             "Can only be", "Place into", "Right click", "Shift click", "Mirrored", "Fractured Item", "Sanctified", "Recovers ", "Consumes ", "Currently has", "Lasts ")):
                continue
            else:
                m = MARCA.search(l)
                en = None
                for n in (3, 2, 1):  # algunos atributos ocupan varias lineas
                    if k - 1 + n <= len(s):
                        en = (dic.linea_en if ingles else dic.linea)("\n".join(MARCA.sub("", x) for x in s[k - 1:k - 1 + n]))
                        if en:
                            k += n - 1
                            break
                if en:
                    es_imp = bool(m and re.match(r"impl|run|rún|ench|mejor", m[1], re.I)) if m or not avanzado else tipo == "i"
                    (imp if es_imp else exp).extend(en.split("\n"))
                elif (m or re.search(r"\d", l) or (avanzado and tipo)) and o["rareza"] != "UNIQUE":
                    o["sin_traducir"].append(l)
                elif o["rareza"] == "UNIQUE" and re.search(r"\d", l):
                    o["sin_traducir"].append(l)
        if avanzado:
            tipo = None
    nombre = dic.unicos.get(o["nombre"], "Objeto copiado") if o["rareza"] == "UNIQUE" else "Objeto copiado"
    o["unico"] = dic.unicos.get(o["nombre"]) if o["rareza"] == "UNIQUE" else None
    r = ["Rarity: " + (o["rareza"] if o["rareza"] in ("UNIQUE", "NORMAL") else "RARE")]
    r += [nombre, o["base"]] if o["rareza"] != "NORMAL" else [o["base"]]
    r += [f"Item Level: {o['nivel_objeto']}", f"Quality: {calidad}"]
    if engarces:
        r.append("Sockets: " + engarces)
    r += [f"Implicits: {len(imp)}"] + imp + exp
    o["calidad"], o["engarces"] = calidad, len(re.findall(r"[A-Z]", engarces))
    o["atributos"], o["crudo"] = imp + exp, "\n".join(r)
    return o
