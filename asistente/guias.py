"""Carga una guia desde un enlace y la deja lista para el asistente y el filtro.

Sirve: guias de Maxroll, enlaces o codigos de Path of Building, y paginas que incluyan uno de esos enlaces.
Uso:  guias.py cargar <enlace o codigo> | lista | usar <id> | filtro [id] | borrar <id>
"""
import base64
import html
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.path.dirname(AQUI)
sys.path[:0] = [AQUI, RAIZ]
import idioma  # noqa: E402
from idioma import T  # noqa: E402

DATOS = os.path.join(RAIZ, "datos")
GUIAS = os.path.join(DATOS, "guias")
ACTIVA = os.path.join(DATOS, "guia.json")
ACTOS = [1, 1, 16, 33, 46, 54, 61]
AGENTE = "poe2-assistant (+https://github.com/Naxs0/poe2-assistant)"
POB = [(r"maxroll\.gg/poe2/pob/([\w-]+)", "https://maxroll.gg/poe2/api/pob/{}"), (r"pobb\.in/([\w-]+)", "https://pobb.in/pob/{}"),
       (r"pob\.codes/b/([\w-]+)", "https://api.pob.codes/{}/raw"),
       (r"poe2db\.tw/(?:\w+/)?pob/([\w-]+)", "https://poe2db.tw/pob/{}/raw"), (r"pastebin\.com/(?:raw/)?(\w+)", "https://pastebin.com/raw/{}")]


class Fallo(Exception):
    """Error con un mensaje para mostrar al jugador."""


def leer(ruta):
    with open(ruta, encoding="utf-8") as f:
        return json.load(f)


def escribir(ruta, d):
    os.makedirs(os.path.dirname(ruta), exist_ok=True)
    with open(ruta + ".tmp", "w", encoding="utf-8") as f:
        json.dump(d, f, ensure_ascii=False)
    os.replace(ruta + ".tmp", ruta)


def avance(t):
    print("AVANCE " + t, flush=True)


def bajar(url):
    u = urllib.parse.urlsplit(url)
    if u.scheme not in ("http", "https") or not u.hostname or "." not in u.hostname or re.fullmatch(r"[\d.:]+", u.hostname):
        raise Fallo(T("Ese enlace no es válido."))
    p = urllib.request.Request(url, headers={"User-Agent": AGENTE, "Accept": "*/*"})
    try:
        with urllib.request.urlopen(p, timeout=30) as r:
            return r.read(15_000_000).decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        if e.code in (401, 403, 429):
            raise Fallo(T("Esa página no permite que los programas la lean. Busca en ella el botón de Path of Building, copia el código y pégalo aquí.")) from None
        raise Fallo(T("La página respondió con un error ({}).", e.code)) from None
    except (urllib.error.URLError, TimeoutError, OSError):
        raise Fallo(T("No pude abrir esa página. Revisa el enlace o tu internet.")) from None


def nivel_de(texto, defecto):
    t = texto or ""
    m = re.search(r"(?:level|lvl|lv|nivel)\.?\s*(\d+)", t, re.I) or re.search(r"\b(\d{1,3})\s*(?:-|–|to)\s*\d{1,3}\b", t)
    if m:
        return min(100, int(m[1]))
    m = re.search(r"(?:act|acto)\s*(\d)", t, re.I)
    if m and 1 <= int(m[1]) <= 6:
        paso = re.search(r"step\s*(\d)", t, re.I)
        return ACTOS[int(m[1])] + (6 * (int(paso[1]) - 1) if paso else 0)
    return defecto


# ---------------------------------------------------------------- Maxroll
def de_maxroll(pagina):
    i = pagina.find("window.__remixContext = ")
    if i < 0:
        return None
    try:
        ctx = json.JSONDecoder().raw_decode(pagina, i + 24)[0]
    except ValueError:
        return None
    hallado = []

    def buscar(o, n=0):
        if n > 18 or hallado:
            return
        if isinstance(o, dict):
            if "mainset" in o and o.get("data") and o.get("game") == "poe2":
                hallado.append(o)
                return
            o = list(o.values())
        if isinstance(o, list):
            for x in o:
                buscar(x, n + 1)
    buscar(ctx.get("state"))
    if not hallado:
        return None
    p = hallado[0]
    d = json.loads(p["data"]) if isinstance(p["data"], str) else p["data"]
    tabla, etapas, objetos = leer(os.path.join(DATOS, "bases.json")), [], []
    items = d.get("items") or {}
    dame = (lambda k: items.get(str(k))) if isinstance(items, dict) else (lambda k: items[k] if isinstance(k, int) and k < len(items) else None)
    def minimo(o, x):
        """Desde que nivel es esa parte segun la guia o, si no lo dice, x. Un 1 es de relleno: hay guias que lo ponen en todas sus etapas."""
        n = (o.get("buildMetadata") or {}).get("minLevel") or 0
        return n if n > 1 else x

    resto = iter([65, 85, 93, 97, 98, 99, 99, 99, 99])
    for pf in d["profiles"]:
        if pf.get("hidden") or not (pf.get("passives") or {}).get("variants"):
            continue
        campana = bool(re.search(r"camp|level|act\b|acts", pf["name"], re.I))
        base = minimo(pf, 1 if campana or not etapas else next(resto))
        grupos = []
        for s in (pf.get("skills") or {}).get("steps") or []:
            g = [[x["id"] for x in k.get("gems", []) if x and x.get("id")] for k in s.get("skills", [])]
            # la guia pone 20 (o 1) de relleno en casi todas: solo vale en mapas, cuando fija un nivel intermedio
            bajas = {k["gems"][0]["id"]: k["gems"][0]["level"] for k in s.get("skills", []) if k.get("gems") and k["gems"][0] and not campana and 1 < (k["gems"][0].get("level") or 0) < 18}
            grupos.append({"niveles": bajas, "nombre": s.get("name") or pf["name"], "desde": base if not grupos else minimo(s, nivel_de(s.get("name"), base)), "grupos": [x for x in g if x]})
        prioridad = {}
        for ev in (pf.get("equipment") or {}).get("variants") or []:
            for h, v in (ev.get("priority") or {}).items():
                prioridad.setdefault(h, [x["id"] for x in (v.get("required") or []) + (v.get("optional") or [])])
            for hueco, k in (ev.get("items") or {}).items():
                o = dame(k)
                b = tabla["bases"].get((o or {}).get("base"))
                if b:
                    u = o.get("rarity") == "unique"
                    objetos.append({"hueco": hueco, "base": b[0], "clase": b[1], "defensa": b[3], "nivel": base,
                                    "unico": (tabla["unicos"].get(re.sub(r"_+$", "", o.get("unique") or "")) or o.get("name")) if u else None,
                                    "runas": [tabla["bases"][s][0] for s in o.get("sockets") or [] if s in tabla["bases"]]})
        antes = 0
        for n, v in enumerate(pf["passives"]["variants"]):
            orden = []
            for h in v.get("history") or []:
                for x in ([h] if isinstance(h, int) else (h.get("add") or [])):
                    if isinstance(x, int) and x not in orden:  # los que vienen con "set" se ponen con puntos de set de armas, no con los normales
                        orden.append(x)
            if not orden:
                continue
            # una segunda variante en la misma etapa (por ejemplo "respec") empieza cuando se acaba la primera
            desde = base if n == 0 else minimo(v, max(base + 1, min(99, antes - 16)))
            desde = max(desde, etapas[-1]["desde"] if etapas else 1)
            antes = len(orden)
            etapas.append({"nombre": pf["name"] + (f": {v['name']}" if n and v.get("name") else ""), "desde": desde, "pasivos": orden, "atributos": v.get("attributes") or {}, "habilidades": grupos, "equipo": prioridad})
    if not etapas:
        raise Fallo(T("La guía no trae un árbol de pasivas que pueda leer."))
    quest = next((x.get("questMods") for x in d["profiles"] if x.get("questMods")), {})
    return {"id": "maxroll-" + p["id"], "nombre": p["name"], "ascendencia_id": d["profiles"][0].get("ascendancy"), "etapas": etapas, "objetos": objetos, "elecciones": quest}


# ---------------------------------------------------------------- Path of Building
def xml_de_codigo(codigo):
    c = re.sub(r"\s+", "", codigo).replace("-", "+").replace("_", "/")
    try:
        b = base64.b64decode(c + "=" * (-len(c) % 4))
        x = zlib.decompressobj().decompress(b, 30_000_000).decode("utf-8", "replace")
    except (ValueError, zlib.error):
        return None
    return x if "<PathOfBuilding" in x[:400] else None


def de_pob(xml, nombre, ident):
    if "<PathOfBuilding2" not in xml[:400]:
        raise Fallo(T("Ese código es de Path of Exile 1. Necesito uno de Path of Exile 2."))
    return _con_motor("leer_pob", nombre, ident, xml=xml)


def de_build(texto, nombre=None):
    """Un archivo .build: el del planificador de builds del juego, que tambien se baja de paginas como Mobalytics."""
    try:
        d = json.loads(texto)
    except ValueError:
        d = None
    if not isinstance(d, dict) or not isinstance(d.get("passives"), list):
        raise Fallo(T("Ese archivo no es una build del juego."))
    nombre = re.sub(r"\s+", " ", re.sub(r"^Imported - ", "", nombre or str(d.get("name") or ""))).strip()[:70].strip()
    return _con_motor("leer_build", nombre, f"build-{zlib.crc32(texto.encode()):08x}", build=d)


def _con_motor(orden, nombre, ident, **datos):
    import nucleo
    avance(T("Calculando con Path of Building"))
    m = nucleo.Motor()
    try:
        r = m.pedir(orden, **datos)
    finally:
        if m.proc:
            m.proc.kill()
    if r.get("error"):
        raise Fallo(r["error"])
    etapas, resto = [], iter([65, 85, 93, 97] + [99] * 20)
    varias = len(r["etapas"]) > 1
    for n, e in enumerate(r["etapas"]):
        campana = re.search(r"camp|level|lvl|act\b|acto|\b\d+\s*-\s*\d+", e["nombre"], re.I)
        e["desde"] = nivel_de(e["nombre"], 1 if n == 0 or campana else next(resto)) if varias else 1
        e["habilidades"] = [{"nombre": h["nombre"], "desde": e["desde"], "grupos": h["grupos"]} for h in e.pop("gemas") or []]
        e["equipo"] = {}
        e["atributos"] = e["atributos"] if isinstance(e["atributos"], dict) else {}
        etapas.append(e)
    etapas.sort(key=lambda e: e["desde"])
    tabla = {v[0]: v for v in leer(os.path.join(DATOS, "bases.json"))["bases"].values()}
    objetos = [{"hueco": o["hueco"], "base": o["base"], "clase": tabla[o["base"]][1], "defensa": tabla[o["base"]][3], "nivel": 65, "unico": o.get("unico"), "runas": o.get("runas") or []}
               for o in r["objetos"] if o["base"] in tabla]
    g = {"id": ident, "nombre": nombre or T("{} de Path of Building", clase(r["ascendencia"])), "ascendencia": r["ascendencia"], "clase": r["clase"], "etapas": etapas, "objetos": objetos, "elecciones": {}}
    if r.get("perdidos"):
        g["aviso"] = T("{} puntos del árbol ya no existen en esta versión del juego: la guía es antigua.", r["perdidos"])
    return g


def enlace_pob(texto):
    for patron, api in POB:
        m = re.search(patron, texto)
        if m:
            return m[0], api.format(m[1])
    return None


def cargar(entrada):
    e = entrada.strip()
    if not e:
        raise Fallo(T("Pega un enlace o un código."))
    ruta = e.strip('"')
    if ruta.lower().endswith(".build") and not e.startswith("http"):
        try:
            with open(ruta, encoding="utf-8-sig", newline="") as f:
                e = f.read().strip()
        except (OSError, UnicodeDecodeError):
            raise Fallo(T("No pude abrir ese archivo.")) from None
        return de_build(e, os.path.splitext(os.path.basename(ruta))[0])
    if e.startswith("{"):
        return de_build(e)
    if not re.match(r"https?://", e) and re.match(r"(?:www\.)?[\w-]+(?:\.[\w-]+)+/", e):
        e = "https://" + e
    if not e.startswith("http"):
        x = xml_de_codigo(e)
        if not x:
            raise Fallo(T("Eso no parece un enlace ni un código de Path of Building."))
        return de_pob(x, None, "pob-" + f"{zlib.crc32(x.encode()):08x}")
    if re.match(r"https?://(?:www\.)?poe2?\.ninja/", e):
        raise Fallo(T("poe.ninja no deja que otros programas lean sus builds. Abre el personaje, copia su código de Path of Building y pégalo aquí."))
    directo = enlace_pob(e)
    if not directo:
        avance(T("Leyendo la página"))
        pag = bajar(e)
        g = de_maxroll(pag) if "maxroll.gg" in urllib.parse.urlsplit(e).hostname else None
        if g:
            g["fuente"] = e
            return g
        directo = enlace_pob(html.unescape(pag).replace("\\/", "/"))
        if not directo:
            raise Fallo(T("No encontré una guía legible en esa página. Si tiene un botón de Path of Building, copia ese enlace o código y pégalo aquí."))
        t = re.search(r"<title>([^<]+)", pag)
        nombre = html.unescape(t[1]).split("|")[0].strip()[:70] if t else None
    else:
        nombre = None
    avance(T("Leyendo el código de Path of Building"))
    x = xml_de_codigo(bajar(directo[1]))
    if not x:
        raise Fallo(T("El enlace de Path of Building no funciona o ya no existe."))
    g = de_pob(x, nombre, "pob-" + re.sub(r"\W+", "-", directo[0])[-40:])
    g["fuente"] = e
    return g


# ---------------------------------------------------------------- Perfil, nombres y guardado
def completar(g, guardar=True, motor=None):
    """Calcula que usa la build y trae los nombres oficiales en espanol que falten."""
    import nucleo
    m = motor or nucleo.Motor()
    try:
        info = m.pedir("info_guia", guia=g)
    finally:
        if m.proc and not motor:
            m.proc.kill()
    if info.get("error"):
        raise Fallo(info["error"])
    g.setdefault("clase", info["clase"])
    g.setdefault("ascendencia", info["ascendencia"])
    if info["validos"] < 10:
        raise Fallo(T("El árbol de esa guía no sirve para la versión actual del juego."))
    if info["total"] - info["validos"] > 5 and not g.get("aviso"):
        g["aviso"] = T("{} puntos del árbol ya no existen: la guía puede ser antigua.", info["total"] - info["validos"])
    g["principales"], g["dano"] = info["principales"], info["dano"]
    obj = g.get("objetos") or []
    armas = sorted({o["clase"] for o in obj if re.match(r"Weapon|Offhand", o["hueco"])})
    cuenta = {}
    for o in obj:
        if o["defensa"]:
            cuenta[o["defensa"]] = cuenta.get(o["defensa"], 0) + 1
    total = sum(cuenta.values()) or 1
    g["perfil"] = {"armas": armas, "defensas": [d for d, n in sorted(cuenta.items(), key=lambda x: -x[1]) if n / total >= 0.15],
                   "unicos": sorted({o["unico"] for o in obj if o.get("unico")}), "bases_unicas": sorted({o["base"] for o in obj if o.get("unico")}),
                   "bases": sorted({o["base"] for o in obj if not o.get("unico") and o["clase"] not in ("Life Flasks", "Mana Flasks")}),
                   "runas": sorted({r for o in obj for r in o["runas"]})}
    if not idioma.JUEGO.ingles("language"):
        traducir(info["nombres"], lambda i, n: avance(T("Nombres en español {} de {}", i, n)))
    g["guardada"] = time.strftime("%Y-%m-%d")
    if guardar:
        escribir(os.path.join(GUIAS, g["id"] + ".json"), g)
    return g


# ---------------------------------------------------------------- Guias incompletas
LISTA_MAXROLL = "https://maxroll.gg/poe2/build-guides"
CAMPANA = re.compile(r"camp|level|early|act\b|acts|\bact \d", re.I)


BUSQUEDA = 2  # como se busca con que completarla: si mejora, las que quedaron sin completar se buscan otra vez


def incompleta(g):
    """Solo trae la build terminada (lo tipico de un codigo de Path of Building): no dice como subir de nivel."""
    et = g.get("etapas") or []
    if not et or g.get("complemento"):
        return False
    campana = any(CAMPANA.search(e.get("nombre") or "") or any(CAMPANA.search(h.get("nombre") or "") for h in e.get("habilidades") or []) for e in et)
    return not campana and sum(len(e.get("habilidades") or []) for e in et) <= 2


def buscar_complemento(g):
    """Busca en Maxroll con que subir de nivel hasta una build que solo trae el final: otra guia de la MISMA build (misma ascendencia, y hace dano con lo mismo)
    o, si no hay, la campana de su clase que haga dano de forma mas parecida. -> (guia leida, si es la misma build, el arma que usa) o None. Nunca cambia la build."""
    import nucleo
    avance(T("Buscando una guía que complete la tuya"))
    paginas = sorted(set(re.findall(r"/poe2/build-guides/([\w-]+)", bajar(LISTA_MAXROLL))))
    m, mejor, leidas = nucleo.Motor(), None, set()
    try:
        if "dano" not in g:  # guardada por una version anterior
            completar(g, guardar=False, motor=m)
        cuales = m.pedir("candidatas", guia=g, paginas=paginas)
        for grupo in "misma", "clase":
            for s in cuales[grupo] or []:
                if s in leidas:
                    continue
                leidas.add(s)
                try:
                    h = cargar(f"https://maxroll.gg/poe2/build-guides/{s}")
                    completar(h, guardar=False, motor=m)
                except Fallo:
                    continue
                if not any(CAMPANA.search(e["nombre"]) for e in h["etapas"]) or not any(e["desde"] < 60 for e in h["etapas"]):
                    continue  # no dice como subir de nivel
                c = m.pedir("comparar", guia=g, otra=h)
                orden = bool(c.get("misma")), c["nota"]
                if c["nota"] and (not mejor or orden > mejor[0]):
                    mejor = orden, h, c.get("arma") or ""
            if mejor and mejor[0][0]:
                break  # la misma build: no hace falta mirar las otras de su clase
    finally:
        if m.proc:
            m.proc.kill()
    return mejor and (mejor[1], mejor[0][0], mejor[2])


def unir(g, h, misma=True):
    """Tu guia, con la parte de subir de nivel de otra. Desde el nivel en que esa deja la campana, manda la tuya.
    Si no es de la misma build, de ella se toman solo las gemas: el arbol es siempre el tuyo, y no hay que reasignar nada."""
    subir = [e for e in h["etapas"] if e["desde"] < 60]
    luego = [e["desde"] for e in h["etapas"] if e["desde"] >= 60]
    if not subir:
        return g
    hasta = max(55, min(80, luego[0] if luego else 65))
    for e in subir:
        e["nombre"] = T("Para subir: {}", e["nombre"])
        if not misma:
            e["pasivos"], e["atributos"] = g["etapas"][0]["pasivos"], g["etapas"][0]["atributos"]
    g["etapas"] = subir + [dict(e, desde=max(e.get("desde") or 1, hasta)) for e in g["etapas"]]
    g["complemento"] = {"nombre": h["nombre"], "fuente": h.get("fuente"), "hasta": hasta, "misma": misma}
    g["elecciones"] = g.get("elecciones") or misma and h.get("elecciones") or {}
    return g


def complementar(ident=None):
    """Si la guia (la activa, si no se dice) esta incompleta, la completa y la guarda. -> None: no le faltaba o ya se busco; "": no hay con que;
    o el nombre de la otra, hasta que nivel, si es de la misma build y el arma que usa."""
    ruta = os.path.join(GUIAS, re.sub(r"[^\w-]", "", ident) + ".json") if ident else ACTIVA
    g = leer(ruta)
    hasta = (g.get("complemento") or {}).get("hasta") or 0
    otra = [e["desde"] for e in g.get("etapas") or [] if e["desde"] < hasta]
    if "dano" not in g and len(set(otra)) < len(otra):  # la 1.0.5 le sumo una guia con el nivel 1 de relleno en todas sus etapas: se busca otra vez
        g["etapas"] = [e for e in g["etapas"] if e["desde"] >= hasta]
        g["etapas"][0]["desde"] = 1
        for k in "complemento", "complemento_buscado", "aviso":
            g.pop(k, None)
    if not incompleta(g) or g.get("complemento_buscado") and g.get("busqueda") == BUSQUEDA:
        return None
    g["complemento_buscado"], g["busqueda"] = time.strftime("%Y-%m-%d"), BUSQUEDA
    r = buscar_complemento(g)
    if r:
        h, misma, arma = r
        unir(g, h, misma)
        que = T("Le agregué la campaña de «{}» (Maxroll, misma build) hasta nivel {}.", h["nombre"], g["complemento"]["hasta"]) if misma else \
            T("Le agregué gemas para subir hasta el nivel {}, de «{}» (Maxroll): es de tu misma clase. El árbol sigue siendo el de tu build.", g["complemento"]["hasta"], h["nombre"])
        g["aviso"] = (g.get("aviso", "") + " " if g.get("aviso") else "") + que
    escribir(os.path.join(GUIAS, g["id"] + ".json"), g)
    if leer(ACTIVA).get("id") == g["id"]:
        escribir(ACTIVA, g)
    return f"{h['nombre']}\t{g['complemento']['hasta']}\t{'1' if misma else ''}\t{arma}" if r else ""


def slug(n):
    return re.sub(r"['’,]", "", n.replace(" ", "_"))


def clase(n):
    """Una clase o ascendencia como se llama en tu juego: Deadeye -> Tiradora"""
    return n if not n or idioma.JUEGO.ingles("language") else leer(os.path.join(DATOS, "es.json")).get("clases", {}).get(n, n)


def traducir(nombres, avisar=lambda i, n: None, donde="nodos"):
    """Nombres oficiales en espanol que es.json aun no trae (los de un parche nuevo), sacados de poe2db. donde: "nodos" o "gemas". {slug: nombre}"""
    ruta = os.path.join(DATOS, "es.json")
    es = leer(ruta)
    falta = [n for n in dict.fromkeys(nombres) if n and n != "Attribute" and slug(n) not in es[donde]]
    nuevos = {}
    for i, n in enumerate(falta):
        avisar(i + 1, len(falta))
        try:
            p = bajar("https://poe2db.tw/sp/" + urllib.parse.quote(slug(n)))
            # en las habilidades vale el nombre de la ficha: el titulo a veces es uno interno (Mana Battery se titula Tempestad de mana eterna)
            t = (re.search(r'class="lc">\s*([^<\s][^<]*)', p) if donde == "gemas" else None) or re.search(r'property="og:title" content="([^"]*)"', p)
            if t and html.unescape(t[1]).strip():
                nuevos[slug(n)] = html.unescape(t[1]).strip()
        except Fallo:
            pass  # queda en ingles: nunca se inventa
        time.sleep(0.6)
    if nuevos:
        es = leer(ruta)  # por si otro lo cambio mientras tanto
        for k, v in nuevos.items():
            if donde == "gemas":
                es["gemas"][k] = v
            else:
                es["nodos"].setdefault(k, {"stats": []})["nombre"] = v
        escribir(ruta, es)
    return nuevos


def guardadas():
    """[{id, nombre, clase, ascendencia}] de las guias guardadas, la mas nueva primero."""
    r = []
    for f in os.listdir(GUIAS) if os.path.isdir(GUIAS) else []:
        if f.endswith(".json"):
            try:
                g = leer(os.path.join(GUIAS, f))
                r.append({"id": g["id"], "nombre": g["nombre"], "clase": g.get("clase"), "ascendencia": g.get("ascendencia"), "guardada": g.get("guardada") or ""})
            except (OSError, ValueError, KeyError):
                pass
    return sorted(r, key=lambda x: x["guardada"], reverse=True)


def usar(ident):
    ruta = os.path.join(GUIAS, re.sub(r"[^\w-]", "", ident) + ".json")
    if not os.path.exists(ruta):
        raise Fallo(T("Esa guía ya no está guardada."))
    g = leer(ruta)
    escribir(ACTIVA, g)
    return g


def lista():
    act = leer(ACTIVA).get("id") if os.path.exists(ACTIVA) else None
    r = []
    for f in sorted(os.listdir(GUIAS)) if os.path.isdir(GUIAS) else []:
        if f.endswith(".json"):
            g = leer(os.path.join(GUIAS, f))
            r.append((g["id"], g["nombre"], g.get("ascendencia", ""), g["id"] == act, g.get("guardada", "")))
    return r


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        idioma.empezar(leer(os.path.join(RAIZ, "config.json")))
    except (OSError, ValueError):
        idioma.empezar({})
    orden, *a = sys.argv[1:] or ["lista"]
    if orden == "cargar" and a == ["-"]:
        sys.stdin.reconfigure(encoding="utf-8-sig")
        a = [sys.stdin.read()]
    try:
        if orden == "cargar":
            g = completar(cargar(a[0]))
            if incompleta(g):  # solo la build final: busca como subir de nivel con ella
                try:
                    complementar(g["id"])
                    g = leer(os.path.join(GUIAS, g["id"] + ".json"))  # con lo que se le agrego: se cuenta ahora mismo
                except Fallo:
                    pass
            usar(g["id"])
            print(f"LISTO {g['id']}\t{g['nombre']}\t{clase(g['ascendencia'])}\t{g.get('aviso', '')}")
        elif orden == "completar":
            print("LISTO " + (complementar(a[0] if a else None) or ""))
        elif orden == "usar":
            g = usar(a[0])
            print(f"LISTO {g['id']}\t{g['nombre']}\t{clase(g.get('ascendencia', ''))}\t")
        elif orden == "borrar":
            if leer(ACTIVA).get("id") == a[0]:
                raise Fallo(T("Estás usando esa guía. Cambia a otra antes de borrarla."))
            os.remove(os.path.join(GUIAS, re.sub(r"[^\w-]", "", a[0]) + ".json"))
            print("LISTO")
        elif orden == "filtro":
            import filtro
            g = leer(os.path.join(GUIAS, re.sub(r"[^\w-]", "", a[0]) + ".json")) if a else leer(ACTIVA)
            print("LISTO " + filtro.crear(g))
        elif orden == "personaje":
            ruta = os.path.join(RAIZ, "config.json")
            c = leer(ruta)
            c["personaje"] = sys.stdin.read().strip()[:40] or c.get("personaje", "")
            with open(ruta, "w", encoding="utf-8") as f:
                json.dump(c, f, ensure_ascii=False, indent=2)
            print("LISTO")
        else:
            for x in lista():
                print("GUIA " + "\t".join([x[0], x[1], clase(x[2]), "1" if x[3] else "0", x[4]]))
            print("LISTO")
    except Fallo as e:
        print("ERROR " + str(e))
    except Exception as e:
        print("ERROR " + T("Algo falló") + ": " + str(e)[:200])
        raise


if __name__ == "__main__":
    main()
