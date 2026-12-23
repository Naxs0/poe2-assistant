"""Lee los precios de poe.ninja una sola vez para todos y los deja en un archivo, que es el que baja la app.

poe.ninja pide que los programas no le pregunten desde el PC de cada jugador (https://poe.ninja/docs/api).
GitHub ejecuta esto una vez por hora (.github/workflows/prices.yml).   Uso: precios.py <archivo nuevo> <direccion del ya publicado>
"""
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "https://poe.ninja/poe2/api/economy/"
CAMBIO = ["Currency", "Fragments", "Essences", "Runes", "SoulCores", "Idols", "UncutGems", "LineageSupportGems", "Ritual", "Breach", "Delirium", "Expedition", "Abyss", "Verisium", "Forgemarks"]
UNICOS = ["UniqueWeapons", "UniqueArmours", "UniqueAccessories", "UniqueJewels", "UniqueCharms"]


def leer(url, veces=3):
    p = urllib.request.Request(url, headers={"User-Agent": "poe2-assistant (+https://github.com/Naxs0/poe2-assistant)"})
    for i in range(1, veces + 1):
        try:
            with urllib.request.urlopen(p, timeout=30) as r:
                return json.load(r)
        except OSError as e:
            if i == veces or getattr(e, "code", 500) in (400, 404):
                raise
            time.sleep(20)


def precios():
    liga = leer(BASE + "leagues")[0]["id"]  # la primera es la temporada actual
    n = {"hora": time.time(), "liga": liga, "cosas": {}, "unicos": [], "divino": 0}
    for ruta, tipos in (("exchange/current/overview", CAMBIO), ("stash/current/item/overview", UNICOS)):
        for t in tipos:
            time.sleep(1)
            try:
                j = leer(f"{BASE}{ruta}?{urllib.parse.urlencode({'league': liga, 'type': t})}")
            except urllib.error.HTTPError as e:
                if e.code not in (400, 404):
                    raise
                print(f"{t}: esta temporada no lo tiene")
                continue
            ex = j["core"]["rates"].get("exalted")  # los valores vienen en divinos
            if not ex:  # temporada recien empezada: todavia no hay precios
                continue
            n["divino"] = ex
            nombres = {i["id"]: i["name"] for i in j.get("items", []) + j["core"]["items"]}
            for x in j["lines"]:
                if x.get("primaryValue") and not x.get("corrupted"):
                    if tipos is UNICOS:
                        n["unicos"].append([x["name"], x.get("baseType", ""), x["primaryValue"] * ex])
                    elif x["id"] in nombres:
                        n["cosas"][nombres[x["id"]]] = x["primaryValue"] * ex
    return n


def main():
    nuevo, publicado = sys.argv[1:3]
    try:
        antes = leer(publicado, 1)
    except (OSError, ValueError):
        antes = {"hora": 0, "liga": None}
    if time.time() - antes["hora"] < 55 * 60:
        print("Los precios publicados tienen menos de una hora: a poe.ninja se le pregunta una sola vez por hora")
        return 0
    try:
        n = precios()
        if not n["cosas"] and n["liga"] == antes["liga"]:  # si la temporada es nueva si vale: sin precios es mejor que los de la anterior
            raise ValueError("no trae ningun precio")
    except (OSError, ValueError, LookupError, TypeError) as e:
        # Un fallo suelto da igual: sigue lo publicado. Si lleva mas de un dia asi, falla una vez al dia para que GitHub avise por correo.
        print("::warning::No pude leer los precios:", type(e).__name__, e)
        return 1 if time.time() - antes["hora"] > 86400 and time.gmtime().tm_hour == 15 else 0
    with open(nuevo, "w", encoding="utf-8") as f:
        json.dump(n, f, ensure_ascii=False)
    print(f"{n['liga']}: {len(n['cosas'])} objetos y {len(n['unicos'])} unicos, un divino son {n['divino']:.0f} exaltados")
    return 0


if __name__ == "__main__":
    sys.exit(main())
