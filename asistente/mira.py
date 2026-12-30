"""Marcas doradas sobre el juego: que gema tallar y donde esta el proximo punto del arbol.

UNA FOTO POR TECLA. Mira la pantalla solo cuando aprietas el atajo, una vez, y de esa foto sale todo. No hay nada que la mire
por su cuenta, y tiene que seguir asi: es la regla del juego para aplicaciones (pathofexile.com/developer/docs#policy).
No toca el juego: ni clics, ni teclas, ni memoria. Las imagenes no se guardan ni salen del PC.
"""
import ctypes
import difflib
import json
import os
import re
import subprocess
import tempfile
import threading
import time
import tkinter as tk
import unicodedata
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes

import numpy as np
from PIL import Image, ImageOps
from scipy import ndimage
from scipy.fft import irfft2, next_fast_len, rfft2

import consejos
from idioma import T

AQUI = os.path.dirname(os.path.abspath(__file__))
HILOS = ThreadPoolExecutor(4)  # trabajan solo un instante, al apretar el atajo
u, g32 = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
H_, I_, B_ = wintypes.HANDLE, ctypes.c_int, wintypes.BOOL
for _f, _a, _r in [(u.GetDC, [H_], H_), (u.ReleaseDC, [H_, H_], I_), (u.GetForegroundWindow, [], H_), (u.GetParent, [H_], H_),
                   (u.GetWindowLongW, [H_, I_], ctypes.c_long), (u.SetWindowLongW, [H_, I_, ctypes.c_long], ctypes.c_long),
                   (u.SetWindowDisplayAffinity, [H_, wintypes.DWORD], B_), (u.GetClientRect, [H_, ctypes.c_void_p], B_),
                   (u.ClientToScreen, [H_, ctypes.c_void_p], B_), (u.GetCursorPos, [ctypes.c_void_p], B_), (u.GetWindowTextW, [H_, wintypes.LPWSTR, I_], I_),
                   (g32.CreateCompatibleDC, [H_], H_), (g32.DeleteDC, [H_], B_), (g32.DeleteObject, [H_], B_), (g32.SelectObject, [H_, H_], H_),
                   (g32.CreateDIBSection, [H_, ctypes.c_void_p, wintypes.UINT, ctypes.c_void_p, H_, wintypes.DWORD], H_),
                   (g32.BitBlt, [H_, I_, I_, I_, I_, H_, I_, I_, wintypes.DWORD], B_)]:
    _f.argtypes, _f.restype = _a, _r


def foto(x, y, w, h):
    """Un trozo de la pantalla, como matriz RGB."""
    cab = (ctypes.c_uint32 * 10)(40, w, ctypes.c_uint32(-h).value, 1 | 32 << 16)
    dc = u.GetDC(None)
    m, p = g32.CreateCompatibleDC(dc), ctypes.c_void_p()
    b = g32.CreateDIBSection(dc, cab, 0, ctypes.byref(p), None, 0)
    try:
        v = g32.SelectObject(m, b)
        g32.BitBlt(m, 0, 0, w, h, dc, x, y, 0x00CC0020)
        a = np.frombuffer(ctypes.string_at(p, w * h * 4), np.uint8).reshape(h, w, 4)[:, :, 2::-1]
        g32.SelectObject(m, v)
        return np.ascontiguousarray(a)
    finally:
        g32.DeleteObject(b)
        g32.DeleteDC(m)
        u.ReleaseDC(None, dc)


def juego_delante():
    """La ventana del juego, si esta delante; si no, None."""
    h, t = u.GetForegroundWindow(), ctypes.create_unicode_buffer(64)
    u.GetWindowTextW(h, t, 64)
    return h if t.value == "Path of Exile 2" else None


def ventana_juego():
    """(x, y, ancho, alto) del juego si esta delante; si no, None."""
    h = juego_delante()
    if not h:
        return None
    r, p = wintypes.RECT(), wintypes.POINT(0, 0)
    u.GetClientRect(h, ctypes.byref(r))
    u.ClientToScreen(h, ctypes.byref(p))
    return (p.x, p.y, r.right, r.bottom) if r.bottom >= 600 and r.right >= r.bottom else None


def tomar():
    """La foto de la tecla que acabas de apretar: (imagen del juego, su lugar en la pantalla), o None si el juego no esta delante.
    Es el unico sitio que lee la pantalla: llamarla una sola vez por tecla, y nunca desde un reloj o un bucle."""
    j = ventana_juego()
    return (foto(*j), j) if j else None


def cual_ventana(rgb):
    """Que ventana del juego se ve en la foto: "arbol", "gemas" o None."""
    return abierta(lambda x, y, w, h: rgb[y:y + h, x:x + w], rgb.shape[1], rgb.shape[0])


# ---- que ventana del juego esta abierta (medidas para 1080 de alto; todo crece con el alto)
def _aspa(tomar, W, k, dx, y):
    """El boton rojo de cerrar, en su sitio exacto."""
    n = int(19 * k)
    p = tomar(int(W / 2 + dx * k - n / 2), int(y * k - n / 2), n, n).astype(float)
    r, g, b = p[..., 0], p[..., 1], p[..., 2]
    return 0.15 < ((r > 90) & (r > 1.8 * g) & (r > 1.8 * b)).mean() < 0.5


def abierta(tomar, W, H):
    """tomar(x, y, w, h) da un trozo de la imagen del juego."""
    k = H / 1080
    if _aspa(tomar, W, k, 256, 30):
        return "arbol"
    if _aspa(tomar, W, k, 336, 81):
        return "gemas"
    p = tomar(int(W / 2 - 358 * k), int(300 * k), max(4, int(10 * k)), int(560 * k)).astype(float)  # borde dorado: el aspa puede estar tapada
    r, g, b = p[..., 0], p[..., 1], p[..., 2]
    return "gemas" if ((r > 110) & (r > 1.25 * b) & (g > 70)).any(1).mean() > 0.98 else None


# ---- arbol: en que lugar y con que zoom se esta viendo
class Arbol:

    def __init__(self, nodos, inicio=None):
        self.ids = {n[0]: (n[1], n[2]) for n in nodos if not n[6]}
        # el juego dibuja la ascendencia en el borde del retrato, al mismo tamano pero en otro lugar que Path of Building
        base = next((n for n in nodos if n[6] and n[3] == "AscendClassStart"), None)
        if base and inicio and any(inicio):
            c = np.array(inicio, float)
            d = c * (1 - 138 / np.hypot(*c)) - (base[1], base[2])
            self.ids.update({n[0]: (n[1] + d[0], n[2] + d[1]) for n in nodos if n[6]})
        self.p = np.array([[n[1], n[2]] for n in nodos if not n[6] and n[3] != "ClassStart"], float)
        # el retrato del centro: las casillas de alrededor y su marco, dos circulos iguales para todos
        a = np.linspace(0, 2 * np.pi, 120, endpoint=False)
        self.marco = np.vstack([np.stack([np.cos(a), np.sin(a)], 1) * r + (0, 9) for r in (1518, 1572)])
        self.centro = np.vstack([self.p[np.hypot(*self.p.T) < 4500], self.marco])
        self.asc = np.array([self.ids[n[0]] for n in nodos if n[6] and n[0] in self.ids], float).reshape(-1, 2)

    @staticmethod
    def zona(H, W):
        """Donde se ve el arbol: sin las barras, los orbes ni el panel de puntos."""
        k, m = H / 1080, np.ones((H, W), bool)
        m[:int(56 * k)] = m[int(1048 * k):] = False
        m[int(800 * k):, :int(557 * k)] = m[int(800 * k):, W - int(580 * k):] = m[:int(270 * k), W - int(290 * k):] = False
        m[int(965 * k):, :int(615 * k)] = False
        return m

    NIVELES = (0.108, 0.135, 0.1755, 0.2021, 0.2431, 0.3105, 0.3775, 0.444, 0.537)  # zooms del juego, en pantalla de 1080
    FILA = 126  # alto de cada contador del panel de la derecha ("Puntos de habilidad", "de ascendencia"...)

    def zoom(self, gris, k):
        """Escala segun la barrita de zoom del juego, o None. La barrita baja una fila por cada contador que muestra el panel:
        un personaje sin ascendencia tiene uno, con ascendencia dos. Deja en self.filas cuantos contadores hay."""
        W, mejor = gris.shape[1], None
        n = max(3, int(17 * k))
        for filas in (1, 2, 3, 4):
            for dy in range(-6, 7, 2):
                y = 121 + (filas - 1) * self.FILA + dy
                a = gris[int((y - 7) * k):int((y + 7) * k), W - int(230 * k):W - int(25 * k)].mean(0)
                if a.size == 0:
                    continue
                a = np.convolve(a, np.ones(n) / n, "same")
                med = np.median(a)
                # la barra: un riel oscuro y parejo con una perilla clara
                if a.max() < 25 or a.max() < 2 * med or med > 30:
                    continue
                nota = a.max() / max(med, 1)
                if not mejor or nota > mejor[0]:
                    mejor = (nota, filas, a.argmax())
        if not mejor:
            self.filas = None
            return None
        self.filas = mejor[1]
        return (0.107 + (mejor[2] / k - 17) * 0.00266) * k

    def _buscar(self, chicos, s, k, puntos):
        q = 4 if s < 0.17 * k else 8  # se busca en una imagen menor, y despues se afina
        v, p = chicos[q], puntos * s / q
        o = p.min(0)
        p = np.rint(p - o).astype(int)
        h, w = v.shape
        S = (next_fast_len(int(p[:, 1].max()) + h + 8, True), next_fast_len(int(p[:, 0].max()) + w + 8, True))
        r = np.zeros(S, np.float32)
        np.add.at(r, (p[:, 1], p[:, 0]), 1)
        c = irfft2(rfft2(r) * np.conj(rfft2(v, S)), S)
        y, x = np.unravel_index(c.argmax(), S)
        y, x = (y if y < S[0] - h else y - S[0]), (x if x < S[1] - w else x - S[1])
        return c.max() / c.std(), s, -(np.array([x, y]) + o) * q

    def _retrato(self, chicos, m, k):
        """De cerca, en el retrato casi no hay casillas: se busca solo ahi, con su marco. El lugar, o None si no esta claro."""
        buscar = lambda puntos, escalas: max(HILOS.map(lambda s: self._buscar(chicos, s, k, puntos), escalas), key=lambda t: t[0])
        r, medio = buscar(self.centro, [n * k for n in self.NIVELES[-4:]]), buscar(self.centro, np.geomspace(0.31, 0.54, 22) * k)
        if r[0] < 11.5 or r[0] < 0.95 * medio[0]:  # calza mejor con un zoom que el juego no tiene: no es ahi
            return None
        fino = [r[1] * f for f in (0.99, 1, 1.01)]
        r, otro = buscar(self.centro, fino), buscar(np.vstack([self.asc, self.centro]), fino)
        if otro[0] > 1.05 * r[0]:  # tu ascendencia se dibuja adentro: si esta ahi, ubica mejor
            r = otro
        v, m, q = chicos[8], m[::8, ::8], np.rint((self.marco * r[1] + r[2]) / 8).astype(int)
        q = q[(q >= 0).all(1) & (q[:, 0] < v.shape[1]) & (q[:, 1] < v.shape[0])]
        q = q[m[q[:, 1], q[:, 0]]]
        return r if len(q) and v[q[:, 1], q[:, 0]].mean() >= 1 else None  # el marco tiene que verse de verdad

    def ubicar(self, rgb):
        """(escala, dx, dy) para pasar del mapa a la pantalla, o None si no esta claro."""
        gris = np.asarray(Image.fromarray(rgb).convert("L"), np.float32)
        H, W = gris.shape
        k, m = H / 1080, self.zona(H, W)
        g = np.sqrt(gris)
        # solo lo que resalta de su alrededor: casillas y lineas, no las manchas de color
        v = np.sqrt(ndimage.uniform_filter((g - ndimage.uniform_filter(g, int(15 * k) | 1)) ** 2, 3))
        chicos = {}
        for q in (4, 8):
            c, mm = ndimage.uniform_filter(v, q + 1)[::q, ::q].copy(), m[::q, ::q]
            c = np.minimum(c, np.percentile(c[mm], 97))
            c = ((c - c[mm].mean()) / max(1e-3, c[mm].std())).astype(np.float32)
            c[~mm] = 0
            chicos[q] = c
        z, mejor = self.zoom(gris, k), (0, 0, None)
        buscar = lambda escalas: list(HILOS.map(lambda s: self._buscar(chicos, s, k, self.p), escalas))  # varios zooms a la vez
        probar = lambda escalas: max([mejor] + buscar(escalas), key=lambda t: t[0])
        # el juego tiene niveles fijos de zoom (cada vuelta de la rueda salta al siguiente): primero el de recien, despues sus vecinos
        ultima = getattr(self, "ultima", None)
        if ultima:
            mejor = probar([ultima * f for f in (0.99, 1, 1.01)])
        if mejor[0] < 30:  # cambiaste el zoom (o es la primera vez): una prueba por nivel y se afina el mejor
            cerca = (lambda n: abs(np.log(n * k / z))) if z else (lambda n: 0)
            mejor = probar(sorted((n * k for n in self.NIVELES), key=lambda s: cerca(s / k)))
            mejor = probar([mejor[1] * 0.99, mejor[1] * 1.01])
        if mejor[0] < 15:
            r = self._retrato(chicos, m, k)
            if r:
                self.seguro = r[0]
                return float(r[1]), float(r[2][0]), float(r[2][1])
            # ultimo recurso: todos los zooms, primero a grandes saltos y despues fino alrededor de los mejores
            gruesa = sorted(buscar([s * k for s in np.geomspace(0.09, 0.62, 28)]), key=lambda t: -t[0])[:2]
            mejor = probar([g[1] * f for g in gruesa for f in (0.97, 0.985, 1.015, 1.03)] + [g[1] for g in gruesa])
        self.seguro = mejor[0]
        if mejor[0] < 15:
            return None
        self.ultima = mejor[1]
        # afina: mueve escala y posicion hasta que las casillas calcen mejor
        _, s, t = mejor
        v = ndimage.uniform_filter(np.minimum(v, np.percentile(v, 97)), max(3, int(90 * s)) | 1)
        v[~m] = 0
        centro = (np.array([W / 2, H / 2]) - t) / s

        def nota(s, c):
            q = np.rint((self.p - c) * s + (W / 2, H / 2)).astype(int)
            q = q[(q[:, 0] >= 0) & (q[:, 0] < W) & (q[:, 1] >= 0) & (q[:, 1] < H)]
            return v[q[:, 1], q[:, 0]].sum()
        actual = nota(s, centro)
        for paso in (4, 2, 1):
            sigue = True
            while sigue:
                sigue = False
                for ds, dx, dy in [(0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1), (1, 0, 0), (-1, 0, 0)]:
                    s2, c2 = s * (1 + ds * paso * 0.001), centro + np.array([dx, dy]) * paso / s
                    n = nota(s2, c2)
                    if n > actual:
                        actual, s, centro, sigue = n, s2, c2, True
        t = np.array([W / 2, H / 2]) - centro * s
        return float(s), float(t[0]), float(t[1])


# ---- gemas: leer los nombres de la ventana de tallado
class Lector:
    """El reconocimiento de texto que trae Windows."""

    def __init__(self):
        self.p, self.f = None, os.path.join(tempfile.gettempdir(), f"asistente-poe2-{os.getpid()}.bmp")

    def leer(self, gris):
        """[[(palabra, x, y, ancho, alto), ...], ...] una lista por linea."""
        if not self.p or self.p.poll() is not None:
            self.p = subprocess.Popen(["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", os.path.join(AQUI, "leer.ps1")],
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, encoding="utf-8", creationflags=subprocess.CREATE_NO_WINDOW)
            if self.p.stdout.readline().strip() != "LISTO":
                raise OSError("Windows no tiene un lector de texto instalado")
        try:
            gris.save(self.f)
            self.p.stdin.write(self.f + "\n")
            self.p.stdin.flush()
            return json.loads(self.p.stdout.readline() or "{}").get("lineas") or []
        finally:
            if os.path.exists(self.f):
                os.remove(self.f)


def llano(t):
    """Sin tildes ni signos, y con los numeros romanos parejos: asi se comparan dos textos leidos."""
    t = re.sub(r"[^A-Z0-9| ]", "", unicodedata.normalize("NFD", t.upper())).split()
    if len(t) > 1 and re.fullmatch(r"[IL1|]{1,3}", t[-1]):
        t[-1] = "I" * len(t[-1])
    return " ".join(t).replace("|", "I")


class Gemas:
    def __init__(self, catalogo, lector=None):
        """catalogo: {nombre en ingles: [grado, es soporte, usa espiritu]}"""
        self.cat, self.lector, self.nombres = catalogo, lector or Lector(), {}
        for n in catalogo:
            for t in (n, consejos.ES["gemas"].get(consejos.slug(n), n)):
                self.nombres.setdefault(llano(t), n)
        self.claves = list(self.nombres)

    def cual(self, texto):
        t = llano(texto)
        if t in self.nombres or len(t) < 4:
            return self.nombres.get(t)
        rom = re.search(r" (I+)$", t)
        for c in difflib.get_close_matches(t, self.claves, 3, 0.86):
            m = re.search(r" (I+)$", c)
            if (m and m[1]) == (rom and rom[1]):  # I y II no son la misma gema
                return self.nombres[c]
        return None

    def leer(self, rgb, tapado=()):
        """Lo que se ve en la ventana de tallado, en pixeles del juego."""
        H, W = rgb.shape[:2]
        k = H / 1080
        x0, y0, x1, y1 = int(W / 2 - 600 * k), int(44 * k), int(W / 2 + 352 * k), int(925 * k)
        im = np.array(Image.fromarray(rgb).convert("L"))
        for x, y, w, h in tapado:  # la tarjeta del asistente no es parte del juego
            im[max(0, y):max(0, y + h), max(0, x):max(0, x + w)] = 0
        f = min(2.0, max(1.0, 1.6 / k))  # letra de un tamano comodo para el lector
        im = Image.fromarray(im[y0:y1, x0:x1])
        lineas = []
        for l in self.lector.leer(im.resize((int(im.width * f), int(im.height * f)), Image.BICUBIC)):
            a, b = min(w[1] for w in l) / f + x0, min(w[2] for w in l) / f + y0
            lineas.append((" ".join(w[0] for w in l), a, b, max(w[1] + w[3] for w in l) / f + x0 - a, max(w[2] + w[4] for w in l) / f + y0 - b))
        corte = W / 2 - 365 * k
        izq = sorted((l for l in lineas if l[1] < corte and l[2] > 130 * k), key=lambda l: l[2])
        der = [l for l in lineas if l[1] >= corte and l[2] > 125 * k]
        color = rgb.astype(np.int16)

        def unir(l, otras, centrado):
            """El nombre puede ocupar dos lineas."""
            for o in otras:
                if 0 < o[2] - l[2] < 27 * k and (abs((o[1] + o[3] / 2) - (l[1] + l[3] / 2)) < 12 * k if centrado else abs(o[1] - l[1]) < 8 * k):
                    a = min(l[1], o[1])
                    return (l[0] + " " + o[0], a, l[2], max(l[1] + l[3], o[1] + o[3]) - a, o[2] + o[4] - l[2])
            return None
        r = {"gemas": {}, "lista": [], "elegida": None, "k": k, "W": W, "ultima": None}
        for l in der:
            for c in (unir(l, der, True), l):
                n = c and self.cual(c[0])
                if not n:
                    continue
                x, y = int(c[1] + c[3] / 2), int(c[2] - 38 * k)
                icono = color[max(0, y - int(16 * k)):y + int(16 * k), x - int(16 * k):x + int(16 * k)]
                if not icono.size or icono.max(2).mean() < 38:  # sin dibujo encima: es texto de una descripcion
                    break
                letra = np.percentile(color[int(c[2]):int(c[2] + c[4]) + 1, int(c[1]):int(c[1] + c[3]) + 1].max(2), 96)
                g = r["gemas"][n] = {"x": x, "y": int(c[2] - 70 * k), "h": int(c[4] + 76 * k), "activa": bool(letra > 150), "nivel": None, "tiene": None}
                # dibujo en gris y un "!" en la esquina, con el nombre encendido: ya la tiene puesta la habilidad elegida
                mx, signo = icono.max(2), color[max(0, y - int(26 * k)):y - int(8 * k), x + int(58 * k):x + int(76 * k)]
                tinte = np.median((mx - icono.min(2))[mx > 40]) if (mx > 40).any() else 0
                g["puesta"] = bool(g["activa"] and tinte < 12 and signo.size and np.percentile(signo.min(2), 98) > 110)
                for o in der:  # debajo: "Nivel 10", o "Nivel 6 > nivel 10" si ya la tienes: el ultimo numero es el que quedaria
                    if 0 < o[2] - (c[2] + c[4]) < 14 * k and abs((o[1] + o[3] / 2) - x) < 30 * k and re.search(r"\d", o[0]):
                        num = [int(q) for q in re.findall(r"\d+", o[0])]
                        g["nivel"], g["tiene"] = num[-1], num[0] if len(num) > 1 else None
                break
        # el nivel que daria la gema es el mismo para todas: un numero mas bajo es el que ya tienes (lo demas lo tapa algo)
        tope = max((g["nivel"] or 0 for g in r["gemas"].values()), default=0)
        for g in r["gemas"].values():
            if g["nivel"] and g["nivel"] < tope:
                g["tiene"], g["nivel"] = g["tiene"] or g["nivel"], tope
        # etiquetas doradas de grado, a la izquierda: "Recomendadas" las muestra casi todas; "Todas", una o dos por pantalla
        q = color[int(125 * k):int(925 * k), int(W / 2 - 334 * k):int(W / 2 - 304 * k)]
        oro = ((q[..., 0] > 90) & (q[..., 0] > 1.35 * q[..., 2]) & (q[..., 1] > 60)).mean(1) > 0.55
        r["recomendadas"] = sum(len(s) >= 12 * k for s in "".join("x" if o else " " for o in oro).split()) >= 3 and len(r["gemas"]) <= 14
        # palabras que solo salen en la descripcion de una gema (en espanol o en ingles): hay una abierta y tapa parte de la lista
        r["tapada"] = any(re.search(r"REQUI(ERE|SITO|RES)|CATEGOR|MULTIPLI|\bRESERVA", llano(l[0])) for l in der)
        saltar = 0
        for l in izq:
            if l[2] < saltar or len(llano(l[0])) < 4:
                continue
            c = unir(l, izq, False) or l
            saltar = c[2] + c[4] - 2
            r["lista"].append({"nombre": self.cual(c[0]), "x": c[1], "y": c[2] + c[4] / 2})
        if len(r["lista"]) > 2:
            medio = sorted(i["x"] for i in r["lista"])[len(r["lista"]) // 2]
            r["elegida"] = next((i for i in r["lista"] if 4 * k < medio - i["x"] < 12 * k), None)  # la elegida sobresale
            r["ultima"] = r["lista"][-1]  # "Todas las gemas"
        if r["elegida"]:
            r["huecos"] = []  # lleno, libre o cerrado
            for n in range(5):
                x, y, b = int(r["elegida"]["x"] + (-20 + 36.4 * n) * k), int(r["elegida"]["y"] + 40 * k), int(6 * k)
                centro, aro = color[y - b:y + b, x - b:x + b], color[y - 16 * b // 6:y + 16 * b // 6, x - 16 * b // 6:x + 16 * b // 6]
                r["huecos"].append("lleno" if centro.max(2).mean() > 75 else "libre" if np.percentile(aro.max(2), 95) > 120 else "cerrado")
        return r


def en_panel(n):
    """El nombre como sale en la ventana de tallado, que sigue el idioma del juego."""
    return n if consejos.IDIOMA.ingles("language") else consejos.ES["gemas"].get(consejos.slug(n), n)


def ambos(n):
    """Nombre de la ventana y, si el jugador ve las gemas en ingles, tambien ese."""
    return en_panel(n) + (f" ({consejos.gema(n)})" if consejos.gema(n) != en_panel(n) else "")


def _marco(x, y, w, h, fuerte=True, texto=""):
    return {"forma": "marco", "x": int(x), "y": int(y), "w": int(w), "h": int(h), "fuerte": fuerte, "texto": texto}


def faltan_voz(gemas, a=None):
    """Para la voz, todas las que faltan (hasta 3), no solo la primera. a: a quien le faltan."""
    l = [en_panel(x) for x in gemas[:3]]
    if a:
        return T("A {} le falta {}.", en_panel(a), l[0]) if len(l) == 1 else T("A {} le faltan {}.", en_panel(a), consejos.enlazar(l))
    return T("Le falta {}.", l[0]) if len(l) == 1 else T("Le faltan {}.", consejos.enlazar(l))


def es_de_soportes(v, cat):
    return sum(cat[n][1] for n in v["gemas"]) * 2 > len(v["gemas"])


def lo_que_se_ve(v, cat, hechas):
    """Lo que la propia ventana dice que ya tienes. Manda sobre tu cuenta, que puede ir atrasada, y sobre lo que se dio por hecho.
    hechas: [(hora, ("sop", habilidad, soporte) | ("hab", habilidad, nivel))] -> la lista al dia."""
    ahora, r = time.time(), [x for x in hechas if time.time() - x[0] < 1800]
    h = v["elegida"] and v["elegida"]["nombre"]
    if h and es_de_soportes(v, cat) and not v["recomendadas"]:  # en "Recomendadas" el juego no las pone en gris
        for n, g in v["gemas"].items():
            if g["puesta"] or g["activa"]:
                r = [x for x in r if x[1] != ("sop", h, n)] + ([(ahora, ("sop", h, n))] if g["puesta"] else [])
    for n, g in v["gemas"].items():
        if g["tiene"]:
            r = [x for x in r if x[1][:2] != ("hab", n)] + [(ahora, ("hab", n, g["tiene"]))]
    return r


def que_tallar(v, d, cat, recordado=0):
    """v: lo que se ve; d: tus gemas frente a la guia; recordado: el grado de esta gema, si se vio en "Recomendadas".
    -> (marcas, consejo). Siempre contesta algo: lo pediste tu. Cada marca lleva en "hecho" lo que consigues al tocarla."""
    consejo, BIEN, DUDA, INFO = consejos.consejo, consejos.BIEN, consejos.DUDA, consejos.INFO
    k, W, tecla = v["k"], v["W"], consejos.tecla("gemas")
    if not v["gemas"]:
        return [], consejo(T("No pude leer la ventana"), DUDA, [(T("Aparta el ratón de la lista y vuelve a apretar {}", tecla), None)], T("No pude leerla. Aparta el ratón y aprieta otra vez."))
    soportes, final = es_de_soportes(v, cat), T("La marca dorada te muestra cuál")
    sigue = T("Haz clic en la marca y aprieta {} otra vez", tecla)

    def en_lista(i, texto=""):
        return _marco(W / 2 - 567 * k, i["y"] - 23 * k, 194 * k, 46 * k, True, texto)

    def rumbo(n):
        """Si no se ve: hacia donde mover la lista, que va por grado y por nombre."""
        clave = lambda x: (cat[x][0], llano(en_panel(x)))
        vistas = sorted(map(clave, v["gemas"]))
        baja = clave(n) > vistas[-1]
        if not baja and clave(n) > vistas[0]:
            return []
        return [{"forma": "flecha", "x": int(W / 2), "y": int((840 if baja else 190) * k), "dx": 0, "dy": 1 if baja else -1, "fuerte": True, "texto": T("{}: más abajo", en_panel(n)) if baja else T("{}: más arriba", en_panel(n))}]
    if soportes:
        grado = max([recordado] + [cat[n][0] for n, g in v["gemas"].items() if g["activa"] and cat[n][1]])
        # hasta que grado llega se sabe si se vio alguna apagada; si no, puede haber mas abajo
        sabido = recordado or v["recomendadas"] or any(not g["activa"] for g in v["gemas"].values())
        todo = {x["nombre"]: [n for n in x["faltan"] + [c[1] for c in x["cambia"]] if n in cat and cat[n][1]] for x in d["guia"] if x.get("tengo")}
        pide = {h: [n for n in l if cat[n][0] <= grado or not sabido] for h, l in todo.items()}
        pide = {h: sorted(l, key=lambda n: cat[n][0] > grado) for h, l in pide.items() if l}
        if not pide:
            otra = min((n for l in todo.values() for n in l), key=lambda n: cat[n][0], default=None)
            return [], consejo(T("No te falta ninguna"), INFO, [(T("A tus habilidades no les falta nada que puedas tallar con esta gema"), None)] +
                               ([(T("Más adelante: {}, con una gema de grado {}", ambos(otra), cat[otra][0]), None)] if otra else []), T("Con esta gema no te falta nada por ahora."))
        h, ficha = v["elegida"] and v["elegida"]["nombre"], {x["nombre"]: x for x in d["guia"]}
        if h in pide and v["recomendadas"] and v.get("huecos", []).count("lleno") > ficha[h].get("puestos", 9):
            # tiene mas gemas puestas que las que conozco: puede que ya sea esa. Solo "Todas" lo dice, asi que no se afirma nada
            return [_marco(W / 2 + 6 * k, 111 * k, 174 * k, 28 * k, True)], consejo(T("Pasa a «Todas»"), INFO,
                    [(T("{} lleva una gema que aún no conozco, y ahí se ve cuál es", en_panel(h)), None)], T("Pasa a la pestaña Todas y aprieta otra vez. Así veo cuáles ya tiene."), sigue)
        # los huecos de la elegida se ven aqui; los de las otras los dice tu cuenta
        llena = {n: "libre" not in v["huecos"] if n == h and v.get("huecos") else ficha[n].get("sitio") == 0 for n in pide}
        cabe = {n: consejos.reparto(ficha[n], l, llena[n]) for n, l in pide.items()}  # lo que le puedes poner ya y lo que pide otro hueco
        con_sitio = [n for n in pide if cabe[n][0]]
        abre = lambda n: [(T("Para {}, si le abres un hueco: {}", en_panel(n), ", ".join(ambos(x) for x in cabe[n][1])), None)] if cabe[n][1] else []
        antes, pero = [(T("No le quedan huecos libres: ábrele otro antes"), False)], " " + T("Pero no le quedan huecos libres.")
        if h not in pide or con_sitio and h not in con_sitio:  # la que elegiste no necesita nada, o no le cabe y a otra si
            van = con_sitio or list(pide)
            i = next((i for n in van for i in v["lista"] if i["nombre"] == n), None)
            n = i["nombre"] if i else van[0]
            pon = cabe[n][0] or pide[n]
            falta = [(T("Le falta: {}", ", ".join(ambos(x) for x in pon)), True)] + (abre(n) if con_sitio else antes) + (abre(h) if h in pide else [])
            if i:
                return [en_lista(i)], consejo(T("Elige {}", en_panel(n)), BIEN, falta, T("Elige {}", en_panel(n)) + ". " + faltan_voz(pon) + ("" if con_sitio else pero), sigue)
            return [], consejo(T("Busca {}", en_panel(n)), BIEN, [(T("Está en la lista de la izquierda, más abajo"), None)] + falta, T("Busca {} en la lista de la izquierda.", en_panel(n)), T("Al elegirla, aprieta {} otra vez", tecla))
        quiere, mia = cabe[h][0] or pide[h], ficha[h]
        hecho = lambda n: ("sop", h, n)
        c = consejo(T("Talla {}", en_panel(quiere[0])), BIEN,
                    [(T("Para {}: {}", en_panel(h), ", ".join(ambos(x) for x in quiere)), True)] + [(T("{} reemplaza a {}", ambos(b), ambos(a)), None) for a, b in mia["cambia"] if b in quiere],
                    faltan_voz(quiere, h), final)
        if llena[h] and not any(b == quiere[0] for _, b in mia["cambia"]):
            c["lineas"] += [(T("No le quedan huecos libres: quita {}", ambos(mia["quita"][0])), False)] if mia["quita"] else antes
            c["voz"] += pero
        if h in con_sitio:
            c["lineas"] += abre(h)
    else:
        espiritu = sum(cat[n][2] for n in v["gemas"]) * 2 > len(v["gemas"])
        mias = [x for x in d["guia"] if x["nombre"] in cat and bool(cat[x["nombre"]][2]) == espiritu and not x.get("dada")]
        # el nivel de esta gema en bruto: lo que se ve encendido en la ventana
        grado = max((cat[n][0] for n, g in v["gemas"].items() if g["activa"] and not cat[n][1]), default=0)

        def alcanza(n):
            g = v["gemas"].get(n)
            return g["activa"] if g else cat[n][0] <= grado
        faltan = [x for x in mias if not x.get("tengo")]
        # el nivel que daria esta gema en bruto: se lee debajo de cada nombre, y es el mismo para todas
        bruto = max((g["nivel"] or 0 for g in v["gemas"].values()), default=0)
        nuevas = [x for x in faltan if not consejos.por_que_no(x, d) and alcanza(x["nombre"])]
        sube = [x for x in mias if x.get("sube") and min(x["sube"], v["gemas"].get(x["nombre"], {}).get("nivel") or bruto) > x["nivel"]]
        quiere = [x["nombre"] for x in nuevas + sube]
        hecho = lambda n: ("hab", n, bruto or 1)
        if not quiere:
            # guardarla solo tiene sentido si es cosa de esperar (nivel, atributos), no si tu arma no la usa
            luego = [(x, consejos.por_que_no(x, d)) for x in faltan if alcanza(x["nombre"]) and not x.get("arma")]
            # guia de nivel alto: una habilidad para ir subiendo, con tu arma y parecida a la build
            ini = consejos.para_empezar(d, cat, lambda n: n in cat and alcanza(n)) if not espiritu else []
            if luego and not ini:
                return [], consejo(T("Guarda esta gema"), DUDA, [(f"{ambos(x['nombre'])}: {p}", None) for x, p in luego[:3]], T("Guarda esta gema para {}.", en_panel(luego[0][0]["nombre"])))
            if not ini:
                otra = min((x["nombre"] for x in faltan if not alcanza(x["nombre"])), key=lambda n: cat[n][0], default=None)
                return [], consejo(T("No te hace falta"), INFO, [(T("Tu guía no necesita nada de esta gema ahora"), None)] +
                                   ([(T("Lo siguiente es {}, desde una gema de nivel {}", ambos(otra), cat[otra][0]), None)] if otra else []), T("Tu guía no necesita nada de esta gema ahora") + ".")
            ini.sort(key=lambda x: not v["gemas"].get(x[0], {}).get("activa"))  # primero las que se ven
            quiere = [n for n, _ in ini[:3]]
            c = consejo(T("Talla {}", en_panel(quiere[0])), BIEN, [(T("Para empezar: tu guía pide habilidades de más nivel"), None)] +
                        [(f"{i}. {ambos(n)}: {p}", True) for i, (n, p) in enumerate(ini[:3], 1)] +
                        [(T("Más adelante: {}, {}", ambos(x["nombre"]), p), None) for x, p in luego[:1]], T("Para empezar, talla {}.", consejos.enlazar([en_panel(n) for n in quiere[:3]], T(" o "))), final)
        else:
            que = T("Talla {}", en_panel(quiere[0])) if nuevas else T("Sube {}", en_panel(quiere[0]))
            lineas = [T("Nueva: {}", ambos(x["nombre"])) for x in nuevas] + [T("Sube: {}, de {} a {}", ambos(x["nombre"]), x["nivel"], min(x["sube"], v["gemas"].get(x["nombre"], {}).get("nivel") or bruto)) for x in sube]
            otras = [en_panel(n) for n in quiere[1:3]]  # la voz las nombra todas, no solo la primera
            c = consejo(que, BIEN, [(f"{i}. {t}", True) for i, t in enumerate(lineas[:5], 1)], que + "." + (" " + T("También: {}.", consejos.enlazar(otras)) if otras else ""), final)
    c["lineas"] += consejos.para_subir(d)
    vistas = [n for n in quiere if v["gemas"].get(n, {}).get("activa")]
    if vistas:
        g = v["gemas"]
        return [dict(_marco(g[n]["x"] - 78 * k, g[n]["y"], 156 * k, g[n]["h"], i == 1, ""), hecho=hecho(n)) for i, n in enumerate(vistas[:3], 1)], c
    apagada = next((n for n in quiere if n in v["gemas"]), None)
    if apagada:  # se ve, pero esta gema en bruto no alcanza
        return [], consejo(T("Esta gema no alcanza"), DUDA, [(T("{} pide una gema sin tallar de más nivel.", ambos(apagada)), None)], T("Esta gema no alcanza para {}.", en_panel(apagada)))
    if v["tapada"]:
        return [], dict(c, pie=T("Una descripción tapa la lista: aparta el ratón y aprieta {} otra vez", tecla))
    if soportes and v["recomendadas"]:
        return [_marco(W / 2 + 6 * k, 111 * k, 174 * k, 28 * k, True)], dict(c, pie=T("Está en «Todas»") + ". " + sigue)
    if not soportes and v["ultima"] and v["elegida"] is not v["ultima"]:
        return [en_lista(v["ultima"])], dict(c, pie=T("Está en «Todas las gemas»") + ". " + sigue)
    r = rumbo(quiere[0])
    return r, dict(c, pie=T("Mueve la lista y aprieta {} otra vez", tecla) if r else T("Algo la tapa: aparta el ratón y aprieta {} otra vez", tecla))


def contar(rgb, lector, filas=None):
    """Los contadores del arbol, arriba a la derecha: (puntos de habilidad, puntos de ascendencia), o None si no se leen.
    Cuantos hay depende del personaje (sin ascendencia, solo el primero): se leen todos y se reconocen por su texto."""
    H, W = rgb.shape[:2]
    k, tiras = H / 1080, []
    for i in range(filas or 2):
        y = 31 + i * Arbol.FILA
        t = Image.fromarray(rgb[int((y - 12) * k):int((y + 12) * k), W - int(220 * k):W - int(20 * k)]).convert("L")
        t = ImageOps.autocontrast(t)
        tiras.append(t.resize((int(t.width * 3 / k), int(t.height * 3 / k)), Image.LANCZOS))
    alto = tiras[0].height + 60
    hoja = Image.new("L", (tiras[0].width + 80, alto * len(tiras) + 60))
    for i, t in enumerate(tiras):
        hoja.paste(t, (40, 30 + i * alto))
    hab = asc = None
    for l in lector.leer(hoja):
        texto = llano(" ".join(w[0] for w in l))
        n = re.findall(r"\d+", re.sub(r"(?<=\s)O(?=\s|$)", "0", texto))
        if not n:
            continue
        if "ASCEND" in texto:
            asc = int(n[-1])
        elif "HABIL" in texto or "SKILL" in texto or "PASSIVE" in texto:
            hab = int(n[-1])
    if hab is None:
        return None
    return hab, asc or 0


def que_marcar(e, nombres, hab, asc):
    """[(id, que poner)] para el arbol: con puntos normales, la ruta de la guia; si solo hay de ascendencia, esos."""
    if hab:
        return [(i, consejos.decir(i, e, nombres)) for i, _ in consejos.proximos(e, min(hab, 3))]
    if asc:
        return [(x["id"], consejos.nodo(x["nombre"], x["id"])) for x in e["guia"]["ascendencia"][:min(asc, 2)]]
    return []


def del_arbol(donde, arbol, objetivos, W, H, tapado=()):
    """Marcas de los puntos que tocan. Si el primero no se ve, una flecha hacia donde esta.
    tapado: lo que tapa la pantalla (la tarjeta del aviso): la flecha no se pone debajo."""
    s, tx, ty = donde
    k, marcas, zona = H / 1080, [], Arbol.zona(H, W)
    for n, (i, nombre) in enumerate(objetivos):
        if i not in arbol.ids:
            continue
        x, y = arbol.ids[i][0] * s + tx, arbol.ids[i][1] * s + ty
        nombre = nombre[:1].upper() + nombre[1:]
        if 0 <= x < W and 0 <= y < H and zona[int(y), int(x)]:
            r = int(max(17 * k, 85 * s))
            marcas.append({"forma": "circulo", "id": i, "x": int(x - r), "y": int(y - r), "w": 2 * r, "h": 2 * r, "fuerte": n == 0, "nombre": nombre,
                           "texto": (f"1. {nombre}" if len(objetivos) > 1 else nombre) if n == 0 else str(n + 1)})
        elif n == 0:
            cx, cy = W / 2, 520 * k
            d = np.array([x - cx, y - cy])
            f = min((W / 2 - 130 * k) / max(1, abs(d[0])), 250 * k / max(1, abs(d[1])))
            d1 = d / max(1, np.hypot(*d))
            fx, fy = cx + d[0] * f, cy + d[1] * f
            for x0, y0, w0, h0 in tapado:  # debajo de la tarjeta no se veria: al lado
                if x0 - 40 * k <= fx <= x0 + w0 + 40 * k and y0 - 40 * k <= fy <= y0 + h0 + 40 * k:
                    fx = x0 + w0 + 50 * k if x0 + w0 / 2 < W / 2 else x0 - 50 * k
            return [{"forma": "flecha", "x": int(fx), "y": int(fy), "dx": float(d1[0]), "dy": float(d1[1]), "fuerte": True, "texto": T("{}: por aquí", nombre)}]
    return marcas


# ---- dibujo
class Marcas:
    """Ventanitas transparentes sobre el juego; los clics las atraviesan. Se usa solo desde el hilo de la interfaz."""
    CLAVE, ORO, SUAVE = "#010203", "#ffcf4a", "#c9a24a"
    OCULTA = True  # fuera de las capturas: el asistente no se confunde con sus propias marcas

    def __init__(self, raiz):
        self.raiz, self.libres, self.puestas, self.luz, self.fase = raiz, [], [], [], 0
        self._latir()

    def _ventana(self):
        if self.libres:
            return self.libres.pop()
        v = tk.Toplevel(self.raiz, bg=self.CLAVE)
        v.withdraw()
        v.overrideredirect(True)
        v.attributes("-topmost", True, "-transparentcolor", self.CLAVE)
        v.c = tk.Canvas(v, bg=self.CLAVE, highlightthickness=0, bd=0)
        v.c.pack(fill="both", expand=True)
        v.update_idletasks()
        h = u.GetParent(v.winfo_id()) or v.winfo_id()
        u.SetWindowLongW(h, -20, u.GetWindowLongW(h, -20) | 0x08000000 | 0x80 | 0x80000 | 0x20)
        if self.OCULTA:
            u.SetWindowDisplayAffinity(h, 0x11)
        return v

    def subir(self):
        """Salio una tarjeta (que se pone encima de todo): las marcas vuelven arriba."""
        for v in self.luz:
            v.attributes("-topmost", True)
            v.lift()

    def poner(self, marcas, ox=0, oy=0, k=1.0):
        if marcas == self.puestas:
            return
        for v in self.luz:
            v.withdraw()
            self.libres.append(v)
        self.luz, self.puestas = [], marcas
        for m in marcas:
            v = self._ventana()
            self._dibujar(v, m, ox, oy, k)
            self.luz.append(v)

    def _dibujar(self, v, m, ox, oy, k):
        c, g = v.c, max(2, int((4 if m["fuerte"] else 2) * k))
        c.delete("all")
        oro, margen, pie = self.ORO if m["fuerte"] else self.SUAVE, int(8 * k), int(26 * k) if m["texto"] else 0
        w, h, x, y = (m["w"], m["h"], m["x"], m["y"]) if m["forma"] != "flecha" else (int(64 * k), int(64 * k), m["x"] - int(32 * k), m["y"] - int(32 * k))
        letra = ("Segoe UI", -int(15 * k), "bold")
        ancho, X0, Y0 = w, margen, margen
        if m["texto"]:
            t = c.create_text(0, 0, text=m["texto"], font=letra, fill=oro)
            a = c.bbox(t)
            ancho = max(w, a[2] - a[0] + 12)
            X0 += (ancho - w) // 2
            cx, cy = margen + ancho / 2, margen + h + margen / 2 + pie / 2
            c.coords(t, cx, cy)
            a = c.bbox(t)
            c.tag_lower(c.create_rectangle(a[0] - 5, a[1] - 1, a[2] + 5, a[3] + 1, fill="#0d1418", outline=""), t)
        if m["forma"] == "flecha":
            a, b = np.array([m["dx"], m["dy"]]), np.array([-m["dy"], m["dx"]])
            p = [np.array([X0 + w / 2, Y0 + h / 2]) + q * w / 2 for q in (a, b * 0.75 - a * 0.1, b * 0.3 - a * 0.1, b * 0.3 - a * 0.95, -b * 0.3 - a * 0.95, -b * 0.3 - a * 0.1, -b * 0.75 - a * 0.1)]
            c.create_polygon([float(z) for q in p for z in q], fill=oro, outline="#2a1c00", width=2)
        else:
            f = c.create_oval if m["forma"] == "circulo" else c.create_rectangle
            f(X0, Y0, X0 + w, Y0 + h, outline="#2a1c00", width=g + 3)
            f(X0, Y0, X0 + w, Y0 + h, outline=oro, width=g)
        v.geometry(f"{ancho + 2 * margen}x{h + 2 * margen + pie}+{ox + x - X0}+{oy + y - Y0}")
        v.deiconify()
        v.attributes("-topmost", True)  # encima de la tarjeta del aviso, si hay una

    def _latir(self):
        """Un brillo suave, para que se encuentre de un vistazo."""
        self.fase = (self.fase + 1) % 16
        for v in self.luz:
            v.attributes("-alpha", 0.3 + 0.7 * abs(self.fase - 8) / 8)
        self.raiz.after(70, self._latir)


# ---- una mirada por tecla
class Vista:
    """Lo que se marca cuando aprietas un atajo. Recibe la foto ya tomada (ver tomar): aqui no se vuelve a leer la pantalla."""
    DURA, SIN_AVISO = 45.0, 10.0  # segundos que queda una marca; menos si la aplicacion no puede avisar cuando tocas algo

    def __init__(self, a, tapado=lambda: [], avisa=False):
        """avisa: la aplicacion dice cuando haces clic, arrastras, mueves la rueda o aprietas una tecla (solo con una marca puesta)."""
        self.a, self.tapado, self.avisa = a, tapado, avisa
        self.arbol = self.gemas = self.clase = None
        self.marcas, self.marco, self.hasta, self.grado, self.oye = [], (0, 0, 1.0), 0.0, (0, 0.0), False
        self.visto, self.turno = None, 0  # la ultima ventana de tallado que se leyo; cambia cada vez que se ponen o se quitan marcas

    def preparar(self):
        """Lo lento, antes de que haga falta: asi la primera vez responde igual de rapido."""
        if not self.gemas:
            g = Gemas(self.a.motor.pedir("catalogo"))
            g.lector.leer(Image.new("L", (80, 40)))  # enciende el lector de texto de Windows
            self.gemas = g

    # ---- cuanto dura una marca
    def _poner(self, marcas, j, clase):
        self.marco, self.clase, self.hasta = (j[0], j[1], j[3] / 1080), clase, time.monotonic() + (self.DURA if self.avisa else self.SIN_AVISO)
        self.marcas, self.turno = marcas, self.turno + 1
        self._oir()

    def _oir(self):
        """Pide a la aplicacion que avise si tocas algo, o que deje de hacerlo."""
        if self.avisa and self.oye != bool(self.marcas):
            self.oye = bool(self.marcas)
            print("@@toques", int(self.oye), flush=True)

    def quitar(self):
        self.marcas, self.turno = [], self.turno + 1
        self._oir()

    def vigentes(self):
        """Lo que hay que dibujar ahora. No lee la pantalla: solo pregunta que ventana esta delante."""
        if self.marcas and (time.monotonic() > self.hasta or not ventana_juego()):
            self.quitar()
        return self.marcas

    def toque(self, que):
        """Tocaste algo con una marca puesta. Un clic en un punto del arbol no mueve nada: quedan las demas. Lo otro puede cambiar la vista."""
        if not self.marcas:
            return
        dada = None
        if que == "clic":
            p = wintypes.POINT()
            u.GetCursorPos(ctypes.byref(p))
            x, y = p.x - self.marco[0], p.y - self.marco[1]
            dada = next((m for m in self.marcas if m["forma"] != "flecha" and m["x"] <= x <= m["x"] + m["w"] and m["y"] <= y <= m["y"] + m["h"]), None)
        if dada and dada.get("hecho"):  # tocaste la gema marcada: se da por tallada, hasta que la ventana o tu cuenta digan otra cosa
            self.a.hechas = [h for h in self.a.hechas if h[1] != dada["hecho"]] + [(time.time(), dada["hecho"])]
        if dada and self.clase == "arbol":
            return self._sin(dada)
        self.quitar()

    def _sin(self, m):
        """Un punto ya puesto: se quita el suyo y resalta el siguiente."""
        l = [x for x in self.marcas if x is not m]
        if l and m["fuerte"]:
            l[0] = dict(l[0], fuerte=True, texto=l[0].get("nombre", ""))
        self.marcas = l
        self._oir()

    def puesto(self, ident):
        """El registro del juego dice que pusiste ese punto."""
        m = next((x for x in self.marcas if x.get("id") == ident), None)
        if m:
            self._sin(m)

    # ---- las dos ventanas
    def en_arbol(self, vista):
        """vista: lo que dio tomar(). -> None si el arbol no esta abierto; si no, {"hab", "asc": puntos libres, o None si no se leen,
        "marcado": "aqui", "flecha" (el punto queda fuera de la vista) o None (no pude ubicar el arbol)}"""
        self.quitar()  # lo de antes ya no vale: acabas de pedir otra cosa
        if not vista or not self.arbol or cual_ventana(vista[0]) != "arbol":
            return None
        rgb, j = vista
        H, W = rgb.shape[:2]
        self.arbol.zoom(np.asarray(Image.fromarray(rgb).convert("L"), np.float32), H / 1080)  # deja en filas cuantos contadores hay
        filas, cuenta = self.arbol.filas, [None]

        def contadores():
            try:
                self.preparar()
                cuenta[0] = contar(rgb, self.gemas.lector, filas)
            except (OSError, ValueError) as ex:
                print("  Contadores:", ex, flush=True)
        hilo = threading.Thread(target=contadores, daemon=True)  # leer los numeros y ubicar el arbol, a la vez
        hilo.start()
        donde = self.arbol.ubicar(rgb)
        hilo.join(3)
        hab, asc = cuenta[0] or (None, None)
        libres = self.a.reg.d["libres"] if hab is None else hab
        marcas = []
        if donde:
            objetivos = que_marcar(self.a.e, self.a.nombres, libres, asc or 0) or que_marcar(self.a.e, self.a.nombres, 1, 0)  # sin puntos: el que viene
            marcas = del_arbol(donde, self.arbol, objetivos, W, H, [(x - j[0], y - j[1], w, h) for x, y, w, h in self.tapado()])
        self._poner(marcas, j, "arbol")
        return {"hab": hab, "asc": asc, "marcado": None if not marcas else "flecha" if marcas[0]["forma"] == "flecha" else "aqui", "cuantas": len(marcas)}

    def en_tallado(self, vista):
        """vista: lo que dio tomar(). -> el consejo, con su marca puesta, o None si la ventana de tallado no esta abierta."""
        self.quitar()
        if not vista or cual_ventana(vista[0]) != "gemas":
            return None
        self.preparar()
        rgb, j = vista
        v, cat = self.gemas.leer(rgb, [(x - j[0], y - j[1], w, h) for x, y, w, h in self.tapado()]), self.gemas.cat
        self.a.hechas = lo_que_se_ve(v, cat, self.a.hechas)
        if v["gemas"] and es_de_soportes(v, cat):
            if v["recomendadas"]:  # aqui se ven todos los grados: se sabe hasta donde llega esta gema
                self.grado = (max((cat[n][0] for n, g in v["gemas"].items() if g["activa"]), default=0), time.time())
        else:
            self.grado = (0, 0.0)
        self.visto = (v, j)
        marcas, c = self.decidir(v)
        self._poner(marcas, j, "gemas")
        return c

    def decidir(self, v):
        """Que tallar, con lo que se vio en la ventana y lo que se sabe ahora de tus gemas."""
        return que_tallar(v, self.a.mis_gemas(), self.gemas.cat, self.grado[0] if time.time() - self.grado[1] < 180 else 0)

    def corregir(self, visto, antes, turno):
        """Tu cuenta trajo algo nuevo: si con eso el consejo es otro, cambia tambien la marca. -> el consejo nuevo, o None."""
        marcas, c = self.decidir(visto[0])
        if (c["titulo"], c["lineas"]) == (antes["titulo"], antes["lineas"]) or self.turno != turno:  # sigue igual, o ya tocaste algo
            return None
        self._poner(marcas, visto[1], "gemas")
        return c
