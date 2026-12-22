"""Precios aproximados de poe.ninja (en orbes exaltados). Se guardan y se renuevan cada 2 horas.

GitHub los lee una vez por hora para todos (herramientas/precios.py): aqui solo se baja ese archivo.
"""
import json
import os
import threading
import time

import guias
from idioma import T, coma
from objetos import RAIZ

WEB = "https://raw.githubusercontent.com/Naxs0/poe2-assistant/data/prices.json"
RUTA = os.path.join(RAIZ, "datos", "precios.json")


class Precios:
    def __init__(self):
        self.d = {"hora": 0, "cosas": {}, "unicos": [], "divino": 0}
        try:
            with open(RUTA, encoding="utf-8") as f:
                self.d = json.load(f)
        except (OSError, ValueError):
            pass

    def renovar(self):
        if time.time() - self.d["hora"] < 7200:
            return
        n = json.loads(guias.bajar(WEB))
        if n["hora"] <= self.d["hora"]:
            return
        texto = f"  Precios: {len(n['cosas'])} objetos y {len(n['unicos'])} unicos"
        self.d = n
        with open(RUTA, "w", encoding="utf-8") as f:
            json.dump(n, f, ensure_ascii=False)
        print(texto, flush=True)

    def vigilar(self):
        def bucle():
            while True:
                try:
                    self.renovar()
                except Exception as e:  # sin internet o cambio en la web: sigue con lo guardado
                    print("  Precios no disponibles:", e, flush=True)
                time.sleep(900)
        threading.Thread(target=bucle, daemon=True).start()

    def cosa(self, nombre):
        return self.d["cosas"].get(nombre)

    def unico(self, nombre):
        v = [p for n, _, p in self.d["unicos"] if n == nombre]
        return min(v) if v else None

    def unicos_de(self, base):
        m = {}
        for n, b, p in self.d["unicos"]:
            if b == base:
                m[n] = min(p, m.get(n, p))
        return sorted(m.items(), key=lambda x: -x[1])

    def texto(self, ex):
        """(escrito, hablado)"""
        d = self.d["divino"]
        if d and ex >= d * 0.8:
            v = f"{ex / d:.0f}" if ex >= d * 9.5 else coma(f"{ex / d:.1f}".removesuffix(".0"))
            return (T("~1 divino"), T("cerca de un divino")) if v == "1" else (T("~{} divinos", v), T("cerca de {} divinos", v))
        if ex >= 1:
            v = f"{ex:.0f}"
            return (T("~1 exaltado"), T("cerca de un exaltado")) if v == "1" else (T("~{} exaltados", v), T("cerca de {} exaltados", v))
        return T("menos de 1 exaltado"), T("menos de un exaltado")
