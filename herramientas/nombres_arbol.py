"""Nombres oficiales en espanol de todo el arbol de pasivas, para datos/es.json. Se usa cuando sale un parche con arbol nuevo.
   python herramientas/nombres_arbol.py [version]     (la version es la carpeta mas nueva de pob/TreeData: 1_0)
Salen de los datos de https://poe2db.tw/sp/passive-skill-tree/ . Guarda dos tablas:
   arbol: {punto: [nombre en ingles, nombre en espanol]}, porque varios puntos se llaman igual en ingles y distinto en espanol
   nodos: {nombre en ingles: {nombre}}, para los que cambian de nombre segun la clase (Flow Like Water es Nimble Hands para la Sombra)
   clases: {clase o ascendencia en ingles: en espanol}
   gemas: las habilidades que dan ascendencias y objetos y aun no tienen nombre (las gemas salen de diccionario.js)"""
import collections
import json
import os
import re
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path[:0] = [os.path.join(RAIZ, "asistente"), RAIZ]
import guias  # noqa: E402

limpio = lambda t: re.sub(r"\[([^\]|]+)\]", r"\1", re.sub(r"\[[^\]|]+\|([^\]]+)\]", r"\1", t or "")).strip()


def variantes(version):
    """Los nombres que solo ve alguna clase, sacados del arbol de Path of Building."""
    with open(os.path.join(RAIZ, "pob", "TreeData", version, "tree.lua"), encoding="utf-8") as f:
        t = f.read()
    r = set()
    for m in re.finditer(r'\n(\t+)options=\{\n', t):
        bloque = t[m.end():t.index("\n" + m[1] + "}", m.end())]
        r |= set(re.findall(r'\n' + m[1] + r'\t\tname="([^"]+)"', "\n" + bloque))
    return sorted(r)


def main():
    version = sys.argv[1] if len(sys.argv) > 1 else max((d for d in os.listdir(os.path.join(RAIZ, "pob", "TreeData")) if re.fullmatch(r"\d+_\d+", d)), key=lambda d: [int(x) for x in d.split("_")])
    a, b = (json.loads(guias.bajar(f"https://poe2db.tw/data/passive-skill-tree/{version.replace('_', '.')}/data_{l}.json")) for l in ("us", "sp"))
    en, es = ({k: limpio(v.get("name")) for k, v in x["nodes"].items()} for x in (a, b))
    ruta = os.path.join(guias.DATOS, "es.json")
    d = guias.leer(ruta)
    d["clases"] = {x["name"]: y["name"] for p, q in zip(a["classes"], b["classes"]) for x, y in [(p, q), *zip(p.get("ascendancies") or [], q.get("ascendancies") or [])] if x.get("name")}
    d["arbol"] = {k: [n, es[k]] for k, n in en.items() if n and es.get(k)}
    cuenta = collections.defaultdict(collections.Counter)
    for n, e in d["arbol"].values():
        cuenta[n][e] += 1
    for n, c in cuenta.items():
        d["nodos"].setdefault(guias.slug(n), {"stats": []})["nombre"] = c.most_common(1)[0][0]
    guias.escribir(ruta, d)
    falta = variantes(version)
    guias.traducir(falta, lambda i, n: print(f"  {i} de {n}", end="\r", flush=True))
    d = guias.leer(ruta)["nodos"]
    import servidor
    guias.traducir([n for n in servidor.Motor().pedir("catalogo") if "{" not in n], lambda i, n: print(f"  habilidad {i} de {n}   ", end="\r", flush=True), "gemas")
    print(f"{version}: {len(en)} puntos, {len(falta)} nombres de clase; sin nombre en espanol:", [n for n in falta if not d.get(guias.slug(n), {}).get("nombre")])


main()
