"""Asistente de PoE2: te habla, muestra tarjetas y marca en pantalla que gema tallar o que punto del arbol poner.

Solo lee: el registro de texto del juego, los objetos que tu copias y tu personaje (importador de Path of Building).
Al apretar un atajo, y solo entonces, toma una foto del juego para marcarte donde (mira.py). No pulsa teclas ni lee la memoria del juego.
"""
import array
import base64
import ctypes
import json
import math
import os
import queue
import re
import subprocess
import sys
import threading
import time
import tkinter as tk
import wave
import winsound
from ctypes import wintypes

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")  # numpy apartaria 700 MB para unas cuentas que aqui no se hacen
AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [AQUI, os.path.dirname(AQUI)]
import consejos  # noqa: E402
import guias  # noqa: E402
import idioma  # noqa: E402
import objetos  # noqa: E402
import precios  # noqa: E402
import nucleo  # noqa: E402  (los ajustes, el motor de calculo y la lectura del registro)
from idioma import T, plural  # noqa: E402
try:
    import mira  # noqa: E402
except ImportError as _ex:  # sin numpy, scipy o pillow todo lo demas funciona igual
    mira = None
    print("  Sin marcas en pantalla:", _ex, flush=True)

u = ctypes.windll.user32
FONDO, TINTA, SUAVE = "#0d2027", "#eaf4f3", "#a5c2c6"


w32u, w32k = ctypes.WinDLL("user32"), ctypes.WinDLL("kernel32")
w32u.OpenClipboard.argtypes = [wintypes.HWND]
w32u.GetClipboardData.argtypes, w32u.GetClipboardData.restype = [wintypes.UINT], wintypes.HANDLE
w32k.GlobalLock.argtypes, w32k.GlobalLock.restype = [wintypes.HANDLE], ctypes.c_void_p
w32k.GlobalUnlock.argtypes = [wintypes.HANDLE]
w32k.GlobalSize.argtypes, w32k.GlobalSize.restype = [wintypes.HANDLE], ctypes.c_size_t
w32k.SetProcessWorkingSetSize.argtypes = [wintypes.HANDLE, ctypes.c_size_t, ctypes.c_size_t]


def portapapeles():
    """Texto copiado, "" si no es texto, o None si otro programa lo tiene ocupado."""
    if not w32u.OpenClipboard(None):
        return None
    try:
        h = w32u.GetClipboardData(13)  # texto unicode
        p = w32k.GlobalLock(h) if h else None
        if not p:
            return ""
        try:
            return ctypes.string_at(p, min(w32k.GlobalSize(h), 40000)).decode("utf-16-le", "ignore").split("\0")[0]
        finally:
            w32k.GlobalUnlock(h)
    finally:
        w32u.CloseClipboard()


def volumen():
    return min(1.0, max(0.0, float(nucleo.CFG.get("volumen", 0.4))))


def suavizar(ruta):
    """Baja el volumen, antepone un toque suave y hace entrar la voz de a poco, para que no asuste."""
    with wave.open(ruta, "rb") as w:
        p, d = w.getparams(), array.array("h", w.readframes(w.getnframes()))
    hz, v, entra = p.framerate, volumen() ** 1.5, int(p.framerate * 0.12)  # el oido no es lineal
    for i, x in enumerate(d):
        d[i] = int(x * v * min(1.0, (i + 1) / entra))
    toque, n = array.array("h", [0] * int(hz * 0.05)), int(hz * 0.28)
    for i in range(n):
        t = i / hz
        toque.append(int(5500 * v * math.sin(math.pi * min(1, i / (n * 0.3)) / 2) * math.exp(-t * 11) * (math.sin(2 * math.pi * 523 * t) + 0.5 * math.sin(2 * math.pi * 784 * t))))
    with wave.open(ruta, "wb") as w:
        w.setparams(p)
        w.writeframes((toque + d).tobytes())


def copiar(texto):
    """Deja un texto en el portapapeles, para pegarlo en el buscador del arbol."""
    w32k.GlobalAlloc.argtypes, w32k.GlobalAlloc.restype = [wintypes.UINT, ctypes.c_size_t], wintypes.HANDLE
    w32u.SetClipboardData.argtypes, w32u.SetClipboardData.restype = [wintypes.UINT, wintypes.HANDLE], wintypes.HANDLE
    b = texto.encode("utf-16-le") + b"\0\0"
    for _ in range(10):
        if w32u.OpenClipboard(None):
            break
        time.sleep(0.03)
    else:
        return False
    try:
        h = w32k.GlobalAlloc(2, len(b))
        p = w32k.GlobalLock(h)
        ctypes.memmove(p, b, len(b))
        w32k.GlobalUnlock(h)
        w32u.EmptyClipboard()
        return bool(w32u.SetClipboardData(13, h))
    finally:
        w32u.CloseClipboard()


class VozWindows:
    GUION = r"""
Add-Type -AssemblyName System.Speech
$v = New-Object System.Speech.Synthesis.SpeechSynthesizer
$una = $v.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq 'IDIOMA' } | Select-Object -First 1
if ($una) { $v.SelectVoice($una.VoiceInfo.Name) }
$v.Rate = 1
while ($null -ne ($l = [Console]::In.ReadLine())) {
  $v.SpeakAsyncCancelAll()
  $n, $l = $l -split ' ', 2
  $v.Volume = [int]$n
  $v.SpeakAsync([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($l))) | Out-Null
}
"""

    def __init__(self):
        c = base64.b64encode(self.GUION.replace("IDIOMA", idioma.actual).encode("utf-16-le")).decode()
        self.p = subprocess.Popen(["powershell", "-NoProfile", "-NonInteractive", "-EncodedCommand", c], stdin=subprocess.PIPE,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)

    def di(self, texto):
        try:
            self.p.stdin.write(f"{int(volumen() * 100)} ".encode() + base64.b64encode(texto.encode("utf-8")) + b"\n")
            self.p.stdin.flush()
        except OSError:
            pass

    def cerrar(self):
        self.p.kill()


class VozNatural:
    """Piper: voz neuronal que corre en este PC, sin internet."""
    CARPETA = os.path.join(nucleo.AQUI, "voz")
    RITMO = ["--noise_scale", "0.5", "--noise_w", "0.55", "--length_scale", "1.04", "--sentence_silence", "0.28"]  # ritmo mas parejo que el de fabrica
    ARCHIVOS = [os.path.join(nucleo.AQUI, "voz", f"dicho-{i}.wav") for i in (0, 1)]

    @classmethod
    def modelo(cls, nombre):
        """El archivo de esa voz, si habla el idioma de la aplicacion; si no, otra que lo hable. Se llaman es_MX-claude-high.onnx."""
        d = os.path.join(cls.CARPETA, "voces")
        l = [x for x in sorted(os.listdir(d) if os.path.isdir(d) else []) if x.endswith(".onnx") and x.startswith(idioma.actual + "_")]
        x = next((x for x in l if f"-{nombre}-" in x), l[0] if l else None)
        return x and os.path.join(d, x)

    def __init__(self, modelo):
        exe = os.path.join(self.CARPETA, "piper", "piper.exe")
        # Piper no abre carpetas con tildes u otras letras (C:\Users\José): todo se le da contado desde la suya
        self.p = subprocess.Popen([exe, "-q", "--espeak_data", "espeak-ng-data", "-m", "../voces/" + os.path.basename(modelo), "--json-input", *self.RITMO],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=os.path.dirname(exe), creationflags=subprocess.CREATE_NO_WINDOW)
        self.n, self.cola, self.cerrada = 0, queue.Queue(), False
        threading.Thread(target=self._hablar, daemon=True).start()

    def di(self, texto):
        self.cola.put(texto)

    def cerrar(self):
        self.cerrada = True
        self.p.kill()

    def _hablar(self):
        while True:
            t = self.cola.get()
            while not self.cola.empty():  # si se juntan avisos, solo el ultimo
                t = self.cola.get()
            self.n = (self.n + 1) % 2  # dos archivos alternados: uno puede estar sonando
            f = self.ARCHIVOS[self.n]
            try:
                winsound.PlaySound(None, 0)
                self.p.stdin.write((json.dumps({"text": t, "output_file": "../" + os.path.basename(f)}, ensure_ascii=False) + "\n").encode("utf-8"))
                self.p.stdin.flush()
                if not self.p.stdout.readline():
                    raise OSError("Piper se cerro")
                suavizar(f)
                winsound.PlaySound(f, winsound.SND_FILENAME | winsound.SND_ASYNC)
            except (OSError, RuntimeError) as ex:
                if self.cerrada:  # cambiaste de voz
                    return
                print("  Voz natural no disponible:", ex, flush=True)
                v = VozWindows()
                self.di = v.di
                v.di(t)
                return


def crear_voz():
    elegida = (nucleo.CFG.get("voces") or {}).get(idioma.actual) or (nucleo.CFG.get("voz", "claude") if idioma.actual == "es" else None)
    m = None if elegida == "windows" else VozNatural.modelo(elegida)
    return VozNatural(m) if m else VozWindows()


def descansar(*programas):
    """Devuelve a Windows la memoria que este programa y los que abrio no estan usando. Vuelve sola cuando hace falta: despertar cuesta 15-25 ms."""
    todo = ctypes.c_size_t(-1)
    for h in [int(p._handle) for p in programas if p and p.poll() is None] + [-1]:  # -1: este mismo
        w32k.SetProcessWorkingSetSize(h, todo, todo)


RUTA_CFG = os.path.join(nucleo.AQUI, "config.json")


def ajustar(clave, valor):
    nucleo.CFG[clave] = valor
    with open(RUTA_CFG, "w", encoding="utf-8") as f:
        json.dump(nucleo.CFG, f, ensure_ascii=False, indent=2)


class Tarjeta:
    """Aviso chico sobre el juego: semitransparente, no roba el foco y los clics lo atraviesan."""
    ANCHO = 340

    def __init__(self, raiz):
        self.v = tk.Toplevel(raiz, bg=FONDO)
        self.v.withdraw()
        self.v.overrideredirect(True)
        self.v.attributes("-topmost", True)
        self.v.attributes("-alpha", 0.0)
        u.LockSetForegroundWindow(1)  # Tk activa la primera ventana que crea: sin esto, el juego pierde el foco
        self.v.update_idletasks()
        u.LockSetForegroundWindow(2)
        h = u.GetParent(self.v.winfo_id()) or self.v.winfo_id()
        # sin foco, fuera de alt-tab, con transparencia y transparente a los clics
        u.SetWindowLongW(h, -20, u.GetWindowLongW(h, -20) | 0x08000000 | 0x80 | 0x80000 | 0x20)
        self.turno, self.sitio = 0, None

    def mostrar(self, c, seg=8):
        for w in self.v.winfo_children():
            w.destroy()
        W, H = u.GetSystemMetrics(0), u.GetSystemMetrics(1)  # pantalla principal
        k = max(0.8, H / 1080)
        ancho = int(self.ANCHO * k)
        tk.Frame(self.v, bg=c["color"], width=int(4 * k)).pack(side="left", fill="y")
        f = tk.Frame(self.v, bg=FONDO, padx=int(13 * k), pady=int(9 * k))
        f.pack(side="left", fill="both", expand=True)

        def linea(t, tam, color, peso="normal", arriba=0):
            tk.Label(f, text=t, font=("Segoe UI", -int(tam * k), peso), fg=color, bg=FONDO, justify="left", anchor="w", bd=0, pady=0,
                     wraplength=ancho - int(40 * k)).pack(fill="x", pady=(arriba, 0))
        linea(c["titulo"], 20, c["color"], "bold")
        for t, bien in c["lineas"][:12]:
            linea(t, 14, TINTA if bien is None else consejos.BIEN if bien else consejos.MAL, arriba=1)
        if c["pie"]:
            linea(c["pie"], 12, SUAVE, arriba=4)
        self.v.update_idletasks()
        alto, pos = f.winfo_reqheight(), nucleo.CFG.get("posicion", "izquierda")
        x = {"derecha": W - ancho - int(18 * k), "centro": (W - ancho) // 2}.get(pos, int(18 * k))
        y = int(H * (0.11 if pos == "centro" else 0.30))
        self.v.geometry(f"{ancho}x{alto}+{x}+{y}")
        self.sitio = (x, y, ancho, alto)
        self.turno += 1
        self.v.attributes("-alpha", 0.0)
        self.v.deiconify()
        self.v.attributes("-topmost", True)
        fin = min(1.0, max(0.3, nucleo.CFG.get("opacidad", 0.75)))
        self._mover(self.turno, 0.0, fin, lambda t=self.turno: self.v.after(seg * 1000, lambda: self._mover(t, fin, 0.0, self._guardar)))

    def _guardar(self):
        self.v.withdraw()
        self.sitio = None

    def _mover(self, turno, a, b, luego, paso=1):
        if turno != self.turno:  # ya salio otro aviso
            return
        self.v.attributes("-alpha", a + (b - a) * paso / 8)
        if paso < 8:
            self.v.after(25, lambda: self._mover(turno, a, b, luego, paso + 1))
        else:
            luego()


AVISOS = ("nivel", "puntos", "recordar", "gemas", "zonas", "objetos", "inicio", "premios")


def modo(tipo):
    """todo = voz y tarjeta, tarjeta = sin voz, nada = apagado."""
    return nucleo.CFG.get("aviso_" + tipo, "tarjeta" if tipo == "premios" else "todo") if tipo in AVISOS else "todo"  # los premios, sin voz


def marca(que):
    """Marcas doradas al apretar el atajo: "gemas" (que tallar) y "arbol" (proximo punto). Apagadas, no se mira la pantalla."""
    return bool(nucleo.CFG.get("marca_" + que, True))


def con(tipo, c):
    if c:
        c["tipo"] = tipo
    return c


FRENO = os.path.join(nucleo.AQUI, "datos", "frenado.txt")
SESION = os.path.join(nucleo.AQUI, "pob", "Settings.xml")  # aqui guarda Path of Building la sesion de tu cuenta


def fecha_sesion():
    try:
        return os.path.getmtime(SESION)
    except OSError:
        return 1.0


class Asistente:
    def __init__(self, tarjeta=None, voz=None):
        self.dic, self.motor, self.reg = objetos.Diccionario(), nucleo.Motor(), nucleo.registro
        self.e, self.nombres, self.textos, self.leido = None, {}, {}, 0.0
        self.hechas, self.frenado, self.pendiente = [], 0.0, False  # lo recien tallado; hasta cuando frena la cuenta
        self.tallando = 0.0  # la ultima vez que preguntaste por una gema sin tallar: mientras tanto, tu cuenta se lee mas seguido
        self.sin_cuenta = 0.0  # tu cuenta no esta conectada: la fecha del archivo de la sesion, para notar cuando la conectas
        self.vueltas = set()  # las zonas donde ya te recorde el premio que dejaste
        self.puestos = {}  # hueco -> (hora, objeto) que te recomende ponerte y tu cuenta quiza aun no muestra
        self.vista, self.calculo, self.intento = None, (None, None), 0.0  # marcas en pantalla; tus gemas ya calculadas; ultima lectura de la cuenta
        try:  # la ultima lectura sigue contando aunque el asistente se reinicie (al actualizarse): no se gasta otra al arrancar
            with open(os.path.join(nucleo.AQUI, "datos", "personaje.json"), encoding="utf-8") as f:
                self.intento = self.leido = min(time.time(), float(json.load(f).get("importado") or 0))
        except (OSError, ValueError):
            pass
        try:  # el freno de la cuenta sigue aunque el asistente se reinicie (por ejemplo, al actualizarse)
            with open(FRENO, encoding="utf-8") as f:
                self.frenado = float(f.read() or 0)
            self.pendiente = self.frenado > time.time()
        except (OSError, ValueError):
            pass
        self.precios = consejos.PRECIOS = precios.Precios()
        self.tareas, self.avisos = queue.Queue(), queue.Queue()
        self.pedidos, self.respuestas = queue.Queue(), queue.Queue()  # lo que pides con un atajo: va primero
        self.tarjeta, self.voz = tarjeta, voz
        self.uso = 0.0  # la ultima vez que hizo algo; 0 = descansando
        self.listo = threading.Event()  # ya leyo lo guardado: puede contestar

    @property
    def e(self):
        """Tu personaje segun el motor. Cada cambio sube la version, para saber si lo ya calculado sigue valiendo."""
        return self._e

    @e.setter
    def e(self, nuevo):
        self._e, self.version = nuevo, getattr(self, "version", 0) + 1

    def falta_leer(self):
        """Lo que hay que contestar si tu cuenta no se leyo nunca, o None. Hasta entonces el motor tiene un personaje de muestra: nada de el es tuyo."""
        if (self.e or {}).get("origen") != "ejemplo":
            return None
        return consejos.sin_cuenta(0) if self.sin_cuenta else consejos.sin_leer()

    def importar(self, prisa=False):
        # la cuenta pidio esperar, o se leyo hace poco: insistir la frena. Con prisa (miras un objeto o tallas) basta con 20 segundos
        if time.time() < self.frenado or time.time() - self.intento < (20 if prisa else 60):
            self.pendiente = True
            return "frenado"
        self.intento = time.time()
        r = self.motor.pedir("importar", nombre=nucleo.CFG["personaje"], acto=self.reg.d["acto"])
        espera = re.search(r"try again in (\d+) seconds", str(r.get("error", "")))
        if espera:
            self.frenado, self.pendiente = time.time() + int(espera[1]) + 5, True
            try:
                with open(FRENO, "w", encoding="utf-8") as f:
                    f.write(str(self.frenado))
            except OSError:
                pass
        if r.get("error") == "sin_sesion":
            if not self.sin_cuenta:  # se dice una vez
                self.avisos.put(consejos.sin_cuenta(self.leido))
            self.sin_cuenta, self.intento = fecha_sesion(), 0.0  # no se le pregunto nada a tu cuenta: apenas la conectes, se lee
        if "error" not in r:
            if self.sin_cuenta:
                self.sin_cuenta = 0.0
                self.avisos.put(consejos.con_cuenta())
            self.e, self.pendiente, self.leido = r, False, time.time()  # solo cuenta si de verdad se leyo
            # los datos de la cuenta pueden llegar atrasados: lo que tallaste se recuerda media hora
            self.hechas = [h for h in self.hechas if time.time() - h[0] < 1800]
            # lo que pusiste hace poco puede no estar aun en los datos de tu cuenta
            hace_poco = [[x, True] for h, x in self.reg.d["asignados"] if time.time() - h < 3600]
            if hace_poco:
                self.aplicar(hace_poco)
            self.tareas.put((lambda: self.mis_gemas() and None, ()))  # calculado de antemano: el atajo contesta al instante
            self.apuntar(r.get("personajes"))
            if getattr(self, "revisar", None):  # un objeto que miraste mientras la cuenta no dejaba leer
                self.tareas.put((self.recomprobar, self.revisar + (False,)))  # ya leida: no hace falta leer otra vez
                self.revisar = None
            return None
        print("  Importar:", r["error"], flush=True)
        return r["error"]

    def releer(self):
        """Lo que pide la vigilancia. Si se leyo mientras esperaba su turno, ya no hace falta."""
        if time.time() > max(self.frenado, self.intento + 20):
            self.importar(prisa=True)

    def apuntar(self, personajes):
        """Los nombres de tu cuenta, para no confundirlos con los de tu grupo que salen en el registro."""
        n = {p["nombre"] for p in personajes or []}
        if n and {x.lower() for x in n} != self.reg.mios:
            self.reg.mios = {x.lower() for x in n}
            with open(nucleo.MIOS, "w", encoding="utf-8") as f:
                json.dump(sorted(n), f, ensure_ascii=False)

    def acto(self, antes):
        """Entraste a otro acto: si dejaste premios permanentes atras, es el mejor momento para volver."""
        if self.importar(prisa=True) not in (None, "frenado") or self.falta_leer():
            return None  # sin datos frescos no se afirma nada
        l = [x for x in consejos.premios_faltan(self.reg.d, self.e) if x[1]]
        return con("premios", consejos.de_premios(l, self.reg.d["zona"])) if l else None

    def de_vuelta(self, zona):
        """Volviste a una zona que ya habias dejado atras: si te falta su premio, se muestra una vez."""
        f = self.reg.d
        falta = lambda: consejos.falta_en(zona, f, self.e)
        if (f["nombre"], zona) in self.vueltas or self.falta_leer() or not consejos.pasada(zona, f["visitadas"]) or not falta():
            return None
        if self.importar(prisa=True) not in (None, "frenado") or not falta():
            return None  # sin datos frescos no se afirma nada
        self.vueltas.add((f["nombre"], zona))
        return con("premios", consejos.de_zona(zona, f["visitadas"], True))

    def aplicar(self, lista):
        r = self.motor.pedir("asignar", lista=lista)
        if "error" not in r:
            self.e = r

    def cambiar_guia(self):
        consejos.GUIA.leer()
        consejos.ES.update(json.load(open(os.path.join(nucleo.AQUI, "datos", "es.json"), encoding="utf-8")))
        consejos._gemas_nuevas()
        r = self.motor.pedir("cambiar_guia")
        if "error" not in r:
            self.e = r
        self.leer_arbol()
        self.recordar_guia()
        g, c = consejos.GUIA.d, None
        if getattr(self, "callar_cambio", False):
            self.callar_cambio = False
            return None
        c, tuyo = consejos.consejo(T("Guía cambiada"), consejos.BIEN, [(g["nombre"], None)], T("Guía cambiada. Ya sigo la nueva.")), not self.falta_leer()
        if tuyo:
            c["lineas"].append((T("Llevas {} de {} puntos", self.e["guia"]["hechos"], self.e["guia"]["total"]), None))
        if tuyo and g.get("ascendencia") and self.e.get("clase") != g.get("clase"):
            c["lineas"].append((T("Ojo: es para {} y tu personaje es {}", guias.clase(g["clase"]), guias.clase(self.e.get("clase"))), False))
            c["voz"] = T("Guía cambiada. Ojo: es para otra clase de personaje.")
        if g.get("aviso"):
            c["lineas"].append((g["aviso"], False))
        return c

    def donde(self, vista=None):
        """Lo pides tu: el proximo punto. Deja copiado lo que hay que buscar en el arbol y, si esta abierto, te lo marca."""
        falta = self.falta_leer()
        if falta:
            return falta
        v = self.vista.en_arbol(vista) if self.vista else None
        if v and v["hab"] is not None:
            self.reg.d["libres"] = v["hab"]  # lo que dice el juego manda sobre lo que se conto en el registro
        n, asc, w = self.reg.d["libres"], v and v["asc"] or 0, consejos.tecla("puntos")
        if asc and not n:
            c = consejos.de_ascendencia(asc, self.e)
        else:
            c = consejos.de_puntos(n or 1, self.e, self.nombres, T("Tienes {} sin usar", consejos.puntos(n)) if n else T("Tu próximo punto"), T("Tienes {}", consejos.puntos(n)) + "." if n else "")
            if asc:
                c["lineas"] += [(plural(asc, "También tienes 1 punto de ascendencia", "También tienes {} puntos de ascendencia"), True)]
        b = None if asc and not n else consejos.para_buscar(self.e, self.nombres)
        copiado = T("Copiado: {}. Pégalo con Ctrl+V en el buscador del árbol", b) if b and copiar(b) else ""
        if v and copiado:
            c["lineas"] += [(copiado, None)]
        if v and v["marcado"] == "aqui":
            c["pie"], c["voz"] = T("Marcado en dorado"), c["voz"] + " " + (T("Te los marqué.") if v["cuantas"] > 1 else T("Te lo marqué."))
        elif v and v["marcado"]:
            c["pie"], c["voz"] = T("No se ve desde aquí: sigue la flecha y aprieta {} otra vez", w), c["voz"] + " " + T("Sigue la flecha.")
        elif v:
            c["pie"], c["voz"] = T("No pude ubicar el árbol. Aléjalo un poco y aprieta {} otra vez", w), c["voz"] + " " + T("Pero no pude ubicar el árbol. Aléjalo un poco y aprieta otra vez.")
        elif copiado:
            c["pie"], c["voz"] = copiado, c["voz"] + " " + T("Ya lo copié: pégalo en el buscador del árbol.")
        return c

    def mis_gemas(self):
        """Tus gemas frente a la guia, con lo que ya se vio. El calculo se guarda mientras nada cambie: el atajo no espera al motor."""
        clave = (self.version, self.reg.d["nivel"])
        if self.calculo[0] != clave:
            self.calculo = (clave, self.motor.pedir("gemas", nivel=self.reg.d["nivel"] or 1))
        return consejos.con_hechas(self.calculo[1], self.hechas)

    def gemas(self, vista=None):
        """Lo pides tu. En la ventana de tallado, te marca que gema elegir. Fuera de ella: primero las habilidades; si repites
        antes de 90 segundos, sus niveles y luego los soportes."""
        falta = self.falta_leer()
        if falta:
            return falta
        c = self.vista.en_tallado(vista) if self.vista else None
        if c:
            self.tallando = time.time()
            if time.time() - self.leido > 20:  # contesta ya; si en tu cuenta hay algo nuevo, lo corrige
                self.tareas.put((self.retallar, (c, self.vista.visto, self.vista.turno, time.time())))
            return c
        pagina, hora = getattr(self, "pagina", (0, 0))
        if pagina and time.time() - hora < 90:
            self.pagina = ((pagina + 1) % 3, time.time())
            return (consejos.mis_niveles if pagina == 1 else consejos.mis_soportes)(self.mis_gemas())
        self.pagina = (1, time.time())
        c = consejos.mis_habilidades(self.mis_gemas())
        if time.time() - self.leido > 20:  # contesta ya; despues lee tu personaje y, si cambio algo, lo corrige
            self.tareas.put((self.refrescar, (c, self.pagina)))
        return c

    def refrescar(self, antes, pagina):
        if self.importar(prisa=True) is None and self.pagina == pagina and time.time() - pagina[1] < 20:
            c = consejos.mis_habilidades(self.mis_gemas(), T("Al día con lo que llevas ahora"))
            if c["lineas"] != antes["lineas"]:
                self.respuestas.put(c)
        return None

    def retallar(self, antes, visto, turno, hora):
        """En la ventana de tallado: lo que cambiaste a mano solo se sabe leyendo tu cuenta."""
        if self.importar(prisa=True) is None and self.vista.turno == turno and time.time() - hora < 10:
            c = self.vista.corregir(visto, antes, turno)
            if c:
                self.respuestas.put(c)
        return None

    def pasiva(self, cual, pone):
        if pone and self.vista:
            self.vista.puesto(self.textos.get(cual))  # ese ya esta: se quita su marca
        self.aplicar([[cual, pone]])

    def como_voy(self):
        return self.falta_leer() or consejos.como_voy(dict(self.e, nivel=max(self.e["nivel"], self.reg.d["nivel"] or 0)), self.reg.d["libres"], self.reg.d)

    def que_hago(self):
        return consejos.que_hago(self.reg.d["zona"], self.reg.d["visitadas"], self.e, self.nombres, None if self.falta_leer() else self.reg.d)

    def ganados(self, n):
        if self.falta_leer():
            return None
        libres = max(n, self.reg.d["libres"])
        t = T("Ganaste {}, tienes {}", consejos.puntos(n), libres) if libres > n else T("Ganaste {}", consejos.puntos(n))
        return con("puntos", consejos.de_puntos(libres, self.e, self.nombres, t, t + "."))

    def recordar(self):
        n = self.reg.d["libres"]
        if n and not self.falta_leer():
            return con("recordar", consejos.de_puntos(n, self.e, self.nombres, T("Tienes {} sin usar", consejos.puntos(n)), T("Tienes {} sin usar", consejos.puntos(n)) + "."))

    def leer_arbol(self):
        """El arbol tal como lo ve tu clase: como se llama cada nodo (algunos cambian segun la clase) y donde esta, para marcarlo."""
        t = self.motor.pedir("arbol")
        self.nombres, self.textos = {n[0]: n[4] for n in t["nodos"]}, {n[7]: n[0] for n in t["nodos"] if n[7]}
        if self.vista:
            self.vista.arbol = mira.Arbol(t["nodos"], t.get("inicio"))

    def leer_nombres(self):
        self.leer_arbol()
        if self.e:  # los de tu guia, en espanol
            consejos.completar(self.nombres.get(i) for i in list(self.e.get("guiaIds") or []) + [x["id"] for x in self.e["guia"].get("ascendencia", [])])

    def otro(self, nombre, avisar=True):
        """Parece que juegas con otro personaje: si es tuyo, ahora sigo a ese, con su guia."""
        if nombre.lower() == nucleo.CFG["personaje"].lower() or nombre.lower() in getattr(self, "ajenos", set()):
            return None
        r = self.motor.pedir("importar", nombre=nombre, acto=self.reg.fichas.get(nombre.lower(), {}).get("acto", 1))
        lista = [p["nombre"].lower() for p in r.get("personajes") or []]
        if lista and nombre.lower() not in lista:  # no es de tu cuenta (alguien de tu grupo)
            self.ajenos = getattr(self, "ajenos", set()) | {nombre.lower()}
            self.reg.ajeno(nombre)
            self.motor.pedir("importar", nombre=nucleo.CFG["personaje"], acto=self.reg.d["acto"])
            return None
        if not lista and self.reg.mios and nombre.lower() not in self.reg.mios:
            return None  # sin leer tu cuenta no se si es tuyo o de tu grupo: se vera la proxima vez que suba de nivel
        antes = nucleo.CFG["personaje"]
        self.reg.seguir(nombre)
        ajustar("personaje", nombre)
        self.apuntar(r.get("personajes"))
        if "error" not in r:
            self.e, self.leido = r, time.time()
        self.leer_nombres()
        guia = self.su_guia(nombre)
        print(f"  Personaje: {antes} -> {nombre}", flush=True)
        if not avisar or not antes:  # el primero que veo no es un cambio
            return None
        nivel = self.reg.d["nivel"] or (self.e or {}).get("nivel")
        lineas = [(T("Antes seguía a {}. Ahora sigo a {}, nivel {}", antes, nombre, nivel) if nivel else T("Antes seguía a {}. Ahora sigo a {}", antes, nombre), True)]
        g = consejos.GUIA.d
        clase = (self.e or {}).get("clase")
        if guia:
            lineas.append((T("Con su guía: {}", guia), True))
        elif g.get("clase") and clase and g["clase"] != clase:
            lineas.append((T("No tengo una guía guardada para {}, y la de ahora es de {}: ponle una en «Mi guía y filtro»", nombre, guias.clase(g.get("ascendencia") or g["clase"])), False))
        if "error" in r:
            lineas.append((T("No pude leerlo de tu cuenta todavía: lo intento en el pueblo"), False))
        else:
            l = [x for x in consejos.premios_faltan(self.reg.d, self.e) if x[1]]
            lineas += [(T("Te falta en {}", consejos.premio(k, self.reg.d["zona"])), None) for k, _ in l[:2]]
        return con("inicio", consejos.consejo(T("Cambiaste de personaje"), consejos.INFO, lineas, T("Cambiaste de personaje. Ahora sigo a {}, con su guía.", nombre) if guia else T("Cambiaste de personaje. Ahora sigo a {}.", nombre)))

    def recordar_guia(self):
        """La guia activa es la de este personaje, si es de su clase (puede que la estes viendo para otro que aun no creas)."""
        g, n = consejos.GUIA.d, nucleo.CFG["personaje"].lower()
        d = nucleo.CFG.get("guias") or {}
        if g.get("id") and g.get("clase") == (self.e or {}).get("clase") and d.get(n) != g["id"]:
            ajustar("guias", dict(d, **{n: g["id"]}))

    def su_guia(self, nombre):
        """Pone la guia de ese personaje: la que uso la ultima vez o, si no, una guardada de su clase. -> su nombre, o None si no hay."""
        e, activa = self.e or {}, consejos.GUIA.d.get("id")
        de_clase = [x for x in guias.guardadas() if x["clase"] == e.get("clase")]
        suya = (nucleo.CFG.get("guias") or {}).get(nombre.lower())
        g = next((x for x in de_clase if x["id"] == suya), None) or next((x for x in de_clase if x["ascendencia"] == e.get("ascendencia")), None) or (de_clase[0] if de_clase else None)
        if not g:
            return None
        if g["id"] != activa:
            self.callar_cambio = True  # al cambiar el archivo se recarga sola; el aviso ya va en el de personaje
            guias.usar(g["id"])
        ajustar("guias", dict(nucleo.CFG.get("guias") or {}, **{nombre.lower(): g["id"]}))
        return g["nombre"]

    def completar_guia(self):
        """Tu guia solo trae la build final: busco (una vez) otra que diga como subir de nivel hasta ella."""
        try:
            r = guias.complementar()
        except Exception as ex:  # sin internet o la pagina cambio: se sigue con lo que hay
            print("  Completar guia:", ex, flush=True)
            return None
        if r is None:
            return None
        self.callar_cambio = True  # la vigilancia de la guia la recarga sola: su aviso sobra, ya va este
        if not r:
            return con("inicio", consejos.consejo(T("Tu guía no trae la campaña"), consejos.DUDA, [(T("No encontré otra guía que sirva para completarla"), None),
                       (T("Te ayudo igual: gemas con tu arma y el árbol en orden"), None)], T("Tu guía no trae la campaña. Te ayudo igual con gemas y el árbol.")))
        nombre, hasta, misma, arma = r.split("\t")
        if not misma:
            arma = consejos.con_arma(arma)
            return con("inicio", consejos.consejo(T("Completé tu guía"), consejos.BIEN, [
                (T("Hasta nivel {}: gemas para subir, de «{}» (Maxroll)", hasta, nombre), True),
                *([(T("Para usarlas, lleva {}", arma), None)] if arma else []),
                (T("Desde nivel {}: tu guía, tal cual", hasta), True),
                (T("El árbol es siempre el de tu build: no tendrás que reasignar puntos"), True)],
                T("Tu guía no decía cómo subir de nivel, así que la completé con gemas de otra de tu misma clase. Desde el nivel {} sigue la tuya.", hasta)))
        return con("inicio", consejos.consejo(T("Completé tu guía"), consejos.BIEN, [
            (T("Hasta nivel {}: la campaña de «{}» (Maxroll), misma build", hasta, nombre), True),
            (T("Desde nivel {}: tu guía, tal cual", hasta), True),
            (T("Al pasar a tu guía, quizá tengas que reasignar algunos puntos"), None)],
            T("Completé tu guía con la campaña de otra de tu misma build. Desde el nivel {} sigue la tuya.", hasta)))

    def leer_guardado(self):
        for _ in range(100):  # que termine de leer el registro: dice con quien juegas
            if self.reg.en_vivo:
                break
            time.sleep(0.1)
        self.e = self.motor.pedir("restaurar", acto=self.reg.d["acto"], nivel=self.reg.d["nivel"] or 1)
        n = self.reg.d["nombre"]  # con quien juegas, segun el registro
        if n and n.lower() != nucleo.CFG["personaje"].lower():
            self.otro(n, avisar=False)
        self.leer_nombres()

    def arrancar(self):
        try:
            self.leer_guardado()
        finally:
            self.listo.set()
        err = self.importar()
        self.leer_nombres()
        self.recordar_guia()
        c = consejos.de_inicio(self.e)
        try:  # guia de nivel alto, sin etapa para subir: avisa que la completo
            self.cat = getattr(self, "cat", None) or self.motor.pedir("catalogo")
            ini = consejos.para_empezar(self.motor.pedir("gemas", nivel=self.reg.d["nivel"] or 1), self.cat, lambda n: True)
            if ini:
                c["lineas"].append((T("Tu guía no trae cómo empezar: te sugiero habilidades con tu arma, como {}", consejos.gema(ini[0][0])), None))
        except Exception as ex:
            print("  Guia incompleta:", ex, flush=True)
        if self.vista:
            self.tareas.put((lambda: self.vista.preparar(), ()))  # para que el primer atajo ya responda rapido
        self.tareas.put((self.completar_guia, ()))
        if err == "sin_sesion":  # ya lo dice su propio aviso
            return None
        if self.falta_leer():
            return con("inicio", self.falta_leer())
        if err and err != "frenado":  # frenado: se leyo hace poco, los datos guardados estan al dia
            c["lineas"].append((T("No pude leer tu personaje ahora: uso los últimos datos guardados."), False))
        return con("inicio", c)

    def objeto(self, texto):
        o = objetos.leer(texto, self.dic)
        c = consejos.de_mision(o, self.reg.d["zona"], self.reg.d["visitadas"])
        if c:
            return con("objetos", c)
        c = self.evaluar(o)
        if c and o.get("base") and time.time() < self.frenado:  # sin poder leer la cuenta: que se sepa
            c["lineas"].append((T("Tu cuenta pide esperar {} s: si te cambiaste algo, quizá aún no lo veo", int(self.frenado - time.time())), None))
        elif c and o.get("base") and self.sin_cuenta:
            c["lineas"].append((T("Sin tu cuenta conectada: comparo con tu equipo {}", consejos.hace(self.leido)) if self.leido else T("Sin tu cuenta conectada no sé qué llevas puesto"), None))
        # lo que llevas puesto solo se sabe leyendo tu cuenta: si hace rato que no se lee, se lee ahora y, si cambia, se corrige
        if c and o.get("crudo") and o.get("base") and time.time() - self.leido > 20:
            self.tareas.put((self.recomprobar, (o, c)))
        return c

    def recomprobar(self, o, antes, leer=True):
        """Relee tu equipo y vuelve a mirar el objeto: si te cambiaste algo, la respuesta puede ser otra."""
        err = self.importar(prisa=True) if leer else None
        if err == "frenado":
            self.revisar = (o, antes)
            return None
        if err:
            return None
        c = self.evaluar(o)
        if c and (c["titulo"], c.get("hueco")) != (antes["titulo"], antes.get("hueco")):  # otro veredicto u otro hueco; las notas no cuentan
            c["pie"] = T("Corregido con el equipo que llevas ahora")
            self.respuestas.put(c)
        return None

    def evaluar(self, o):
        en_bruto, falta = consejos.BRUTO.match(o.get("cosa") or o["nombre"]), self.falta_leer()  # en espanol o, si el jugador lo prefiere, en ingles
        if falta and (en_bruto or o.get("gema")):
            return con("objetos", falta)
        if en_bruto:
            self.tallando = time.time()  # vas a tallarla: que al abrir la ventana ya se sepa lo que llevas
            self.cat = getattr(self, "cat", None) or self.motor.pedir("catalogo")
            return con("objetos", consejos.de_bruto(en_bruto, self.mis_gemas(), self.cat))
        supuestos = self.suponer()
        if "Essence of" in (o.get("cosa") or "") and not falta:
            r = self.motor.pedir("esencia", nombre=o["cosa"])
            if "error" not in r:
                return con("objetos", consejos.de_esencia(o, r, max(r.get("nivel") or 0, self.reg.d["nivel"] or 0)))
        r = self.motor.pedir("objeto", crudo=o["crudo"]) if o.get("crudo") and o["identificado"] and consejos.GUIA.sirve(o["categoria"]) and not falta else None
        if r and not r.get("error"):
            r["nivel"] = max(r.get("nivel") or 0, self.reg.d["nivel"] or 0)  # tu nivel de ahora, segun el juego (la cuenta puede ir atrasada)
        frasco = self.motor.pedir("frasco", crudo=o["crudo"]) if o.get("crudo") and o.get("categoria") == "Flask" and not falta else None
        if frasco and not frasco.get("error"):
            frasco["nivel"] = max(frasco.get("nivel") or 0, self.reg.d["nivel"] or 0)  # tu nivel de ahora, segun el juego
        c = consejos.de_objeto(o, r, dict(self.e, equipo=[]) if falta else self.e, frasco)
        if c and c.get("caso") in ("ponte", "poco"):
            self.puestos[c["hueco"]] = (time.time(), o)  # si te lo pones, lo sabre aunque tu cuenta tarde en mostrarlo
        if c and supuestos:
            c["lineas"].append((T("Cuento con que ya te pusiste {}", consejos.enlazar(supuestos)), None))
        return con("objetos", c)

    def suponer(self):
        """Lo que te recomende ponerte despues de la ultima lectura de tu cuenta: se da por puesto. -> nombres"""
        self.puestos = {h: x for h, x in self.puestos.items() if x[0] > self.leido and time.time() - x[0] < 1800}
        if not self.puestos:
            return []
        if getattr(self, "supuesto", None) != (self.leido, tuple(sorted((h, x[0]) for h, x in self.puestos.items()))):
            for h, (_, o) in self.puestos.items():
                r = self.motor.pedir("equipar", crudo=o["crudo"], hueco=h)
                if "error" not in r:
                    self.e = r
            self.supuesto = (self.leido, tuple(sorted((h, x[0]) for h, x in self.puestos.items())))
        return [consejos.nombre_objeto(o) for _, o in self.puestos.values()]

    def nivel(self, n):
        antes = self.e["objetivoGemas"]["paso"]
        time.sleep(3)
        self.importar()
        if self.falta_leer():
            return None
        self.e["nivel"] = max(self.e["nivel"], n)
        libres = max(1, self.reg.d["libres"])
        c = consejos.de_puntos(libres, self.e, self.nombres, T("Nivel {}: tienes {}", n, consejos.puntos(libres)), T("Nivel {}. Tienes {}.", n, consejos.puntos(libres)))
        d = self.motor.pedir("gemas", nivel=n)
        if d.get("recien"):  # este nivel abre un nivel de gema
            c["lineas"].append((T("Ya puedes usar gemas nivel {}", d["gema"]), True))
            c["voz"] += " " + T("Y ya puedes usar gemas nivel {}.", d["gema"])
        self.avisos.put(con("nivel", c))
        if self.e["objetivoGemas"]["paso"] != antes:
            return con("gemas", consejos.de_gemas(d))
        return None

    def atender(self):
        """Los atajos: se responden en su propio hilo, sin esperar detras de otras tareas."""
        while True:
            f, a = self.pedidos.get()
            hora, self.uso = time.monotonic(), time.time()
            while f != self.objeto and not self.pedidos.empty() and self.pedidos.queue[0][0] == f:
                f, a = self.pedidos.get()  # lo apretaste varias veces seguidas: vale la ultima
            if f != consejos.ayuda:
                self.listo.wait(30)  # recien encendido: contesta en cuanto termina de leer lo guardado
            try:
                c = f(*a)
                if c:
                    self.respuestas.put(dict(c, pedido=hora))  # queda en el registro cuanto tardo
            except Exception as ex:
                print("  Error:", ex, flush=True)
                self.respuestas.put(consejos.consejo(T("Algo falló"), consejos.MAL, [(str(ex)[:120], None)], T("Algo falló. Intenta de nuevo.")))

    def trabajar(self):
        while True:
            f, a = self.tareas.get()
            self.uso = time.time()
            try:
                c = f(*a)
                if c:
                    self.avisos.put(c)
            except Exception as ex:
                print("  Error:", ex, flush=True)
                self.avisos.put(consejos.consejo(T("Algo falló"), consejos.MAL, [(str(ex)[:120], None)], T("Algo falló. Intenta de nuevo.")))

    def vigilar(self):
        """Nivel y zona, leidos del registro del juego."""
        while self.reg.d["nivel"] is None and not self.e:
            time.sleep(1)
        zona, recordado = self.reg.d["zona"], 0.0  # 0 = al abrir, recuerda lo pendiente
        libres = self.reg.d["libres"]
        while True:
            time.sleep(1)
            if self.uso and time.time() - self.uso > 10:
                self.uso = 0.0
                descansar(self.motor.proc, self.voz and self.voz.p, self.vista and self.vista.gemas and self.vista.gemas.lector.p)
            d = self.reg.d
            while not self.reg.eventos.empty():
                que, *a = self.reg.eventos.get()
                if que not in ("pasiva", "otro", "acto"):
                    recordado = time.time()  # ese aviso ya dice donde ponerlos
                self.tareas.put(({"nivel": self.nivel, "puntos": self.ganados, "pasiva": self.pasiva, "otro": self.otro, "acto": self.acto}[que], a))
            if self.sin_cuenta and fecha_sesion() != self.sin_cuenta:  # conectaste tu cuenta en Path of Building
                self.sin_cuenta = fecha_sesion()
                self.tareas.put((lambda: self.importar() and None, ()))
            # puntos sin usar: cada 5 minutos. Si acaban de cambiar, ya hay un aviso de nivel o de libro en camino
            # se acabo la espera: ahora si. Y mientras tallas, seguido: lo que cambias en esa ventana solo se sabe por tu cuenta
            tallando = time.time() - self.tallando < 120 and not self.sin_cuenta
            if (self.pendiente or tallando) and time.time() > max(self.frenado, self.intento + (20 if tallando else 60)):
                self.pendiente = False
                self.tareas.put((self.releer, ()))
            if d["libres"] != libres:
                libres, recordado = d["libres"], time.time()
            elif libres and self.e and time.time() - recordado > 300:
                recordado = time.time()
                self.tareas.put((self.recordar, ()))
            if d["zona"] != zona:
                zona = d["zona"]
                if d["nueva"]:  # solo la primera vez que este personaje pisa la zona
                    self.tareas.put((lambda z=zona, v=list(d["visitadas"]): con("zonas", consejos.de_zona(z, v)), ()))
                else:
                    self.tareas.put((self.de_vuelta, (zona,)))
                if recordado and time.time() - recordado > 60:
                    recordado = min(recordado, time.time() - 301)  # cambiar de zona adelanta el recordatorio
                if zona and zona.endswith("_town") and time.time() - self.leido > 300:  # al volver al pueblo, refresca el equipo
                    self.tareas.put((lambda: self.importar() and None, ()))


def main():
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except OSError:
        pass
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateMutexW(None, False, "AsistentePoE2")
    if ctypes.get_last_error() == 183:
        sys.exit("  El asistente ya está abierto.")
    print("\n  ASISTENTE POE2\n\n  Ctrl+C sobre un objeto: te dice si te sirve.\n  Al subir de nivel: te dice qué poner.\n\n  Deja esta ventana abierta. Ciérrala para apagarlo.\n", flush=True)
    idioma.empezar(nucleo.CFG)
    raiz = tk.Tk()
    raiz.withdraw()
    a = Asistente(Tarjeta(raiz), crear_voz())
    vista = a.vista = mira.Vista(a, lambda: [a.tarjeta.sitio] if a.tarjeta.sitio else [], "--toques" in sys.argv) if mira else None
    a.reg.start()
    a.precios.vigilar()
    a.tareas.put((a.arrancar, ()))
    for f in (a.trabajar, a.atender, a.vigilar):
        threading.Thread(target=f, daemon=True).start()
    sec, libre, ultimo = u.GetClipboardSequenceNumber(), 0.0, None
    cambio = (sec, 0.0)
    ruta_guia = os.path.join(nucleo.AQUI, "datos", "guia.json")
    guia_de = os.path.getmtime(ruta_guia)

    if vista:
        dibujo, turno = mira.Marcas(raiz), [a.tarjeta.turno]

        def marcar():
            """Dibuja lo que dejo el ultimo atajo. Aqui no se mira la pantalla."""
            dibujo.poner(vista.vigentes(), *vista.marco)
            if a.tarjeta.turno != turno[0]:  # la tarjeta nueva no puede tapar las marcas
                turno[0] = a.tarjeta.turno
                raiz.after(40, dibujo.subir)
            raiz.after(40, marcar)
        marcar()

    def paso():
        nonlocal sec, libre, ultimo, guia_de, cambio
        try:
            if os.path.getmtime(ruta_guia) != guia_de:  # cambiaste la guia en la aplicacion
                guia_de, libre = os.path.getmtime(ruta_guia), 0.0
                a.tareas.put((a.cambiar_guia, ()))
        except OSError:
            pass
        n = u.GetClipboardSequenceNumber()
        if n != cambio[0]:
            cambio = (n, time.monotonic())
        # el juego deja su texto de una vez; otro programa puede estar escribiendo el suyo todavia, y leerlo en ese momento lo haria fallar
        if n != sec and (mira and mira.juego_delante() or time.monotonic() - cambio[1] > 0.15):
            t = portapapeles()
            if t is not None:  # si estaba ocupado, reintenta en la proxima vuelta
                sec = n
                if objetos.es_objeto(t):
                    libre = 0.0  # lo que tu pides va primero
                    a.pedidos.put((a.objeto, (t,)))
        try:
            try:  # lo que pediste sale ya, aunque haya otro aviso hablando
                c = a.respuestas.get_nowait()
            except queue.Empty:
                if time.monotonic() < libre:  # deja terminar el aviso anterior
                    raise
                c = a.avisos.get_nowait()
            m = modo(c.get("tipo"))
            if m == "nada":
                raise queue.Empty
            if m == "tarjeta":
                c["voz"] = ""
            print("  >", c["titulo"], "|", c["voz"], f"| {time.monotonic() - c['pedido']:.2f} s" if "pedido" in c else "", flush=True)
            dura = c.get("dura") or max(8, 3 + len(c["voz"]) // 13)
            ultimo = {k: x for k, x in dict(c, voz=c["voz"] or c["titulo"], tipo=None).items() if k != "pedido"}
            a.tarjeta.mostrar(c, dura)
            if c["voz"] and volumen() > 0:
                a.voz.di(consejos.pronunciar(c["voz"]))
            libre = time.monotonic() + (1 + len(c["voz"]) / 13)
        except queue.Empty:
            pass
        raiz.after(50, paso)
    paso()

    def ordenes():
        """Ordenes de la aplicacion (menu junto al reloj y atajos), una por linea."""
        nonlocal libre, ultimo
        mirar = {"puntos": "arbol", "gemas": "gemas"}  # los unicos atajos que usan la pantalla, si esas marcas estan encendidas
        pedidos = {"puntos": a.donde,
                   "gemas": a.gemas, "resumen": a.como_voy, "ahora": a.que_hago, "ayuda": consejos.ayuda}
        for linea in sys.stdin:
            p = linea.split()
            if p == ["salir"]:
                break
            if p[:1] == ["prueba"]:
                a.avisos.put(consejos.consejo(T("Póntelo"), consejos.BIEN, [(f"+25% {T('aguante')}", True), (T("+45% resistencia a {}", T("fuego")), True), (f"−5% {T('daño')}", False)],
                                              T("Así se ven y se oyen los avisos."), T("Aviso de prueba")))
            elif len(p) == 1 and p[0] in pedidos:
                libre = 0.0
                q = vista and mirar.get(p[0])  # una foto por tecla, en el momento en que la aprietas; y ninguna mas
                a.pedidos.put((pedidos[p[0]], (mira.tomar() if marca(q) else None,) if q else ()))
            elif len(p) == 2 and p[0] == "toque":  # hiciste clic, arrastraste, moviste la rueda o apretaste una tecla
                if vista:
                    vista.toque(p[1])
            elif p == ["repetir"]:
                libre = 0.0
                if ultimo:
                    a.avisos.put(dict(ultimo))
            elif p == ["silencio"]:
                libre = 0.0
                if volumen() > 0:
                    ajustar("volumen_antes", volumen())
                    a.avisos.put(consejos.consejo(T("Voz apagada"), consejos.DUDA, [(T("{} para volver a oírme.", consejos.atajos().get("silencio") or T("El menú")), None)], T("Me callo.")))
                    threading.Timer(1.5, ajustar, ("volumen", 0.0)).start()
                else:
                    ajustar("volumen", float(nucleo.CFG.get("volumen_antes") or 0.4))
                    a.avisos.put(consejos.consejo(T("Voz activada"), consejos.BIEN, [], T("Ya me oyes de nuevo.")))
            elif len(p) == 3 and p[0] == "aviso" and p[1] in AVISOS and p[2] in ("todo", "tarjeta", "nada"):
                ajustar("aviso_" + p[1], p[2])
            elif len(p) == 3 and p[0] == "marca" and p[1] in ("gemas", "arbol") and p[2] in ("0", "1"):
                ajustar("marca_" + p[1], p[2] == "1")
            elif len(p) == 2 and p[0] in ("posicion", "opacidad", "voz", "volumen", "idioma"):
                if p[0] == "voz":  # cada idioma recuerda la suya
                    ajustar("voces", dict(nucleo.CFG.get("voces") or {}, **{idioma.actual: p[1]}))
                else:
                    ajustar(p[0], float(p[1]) if p[0] in ("opacidad", "volumen") else p[1])
                if p[0] == "idioma":
                    idioma.empezar(nucleo.CFG)
                    ultimo = None  # estaba en el otro idioma
                if p[0] in ("voz", "idioma"):
                    vieja, a.voz = a.voz, crear_voz()
                    vieja.cerrar()
                a.avisos.put(consejos.consejo(T("Listo, cambiado"), consejos.INFO, [(T("Volumen al {}%", f"{volumen() * 100:.0f}") if p[0] == "volumen" else T("Así se ven los avisos ahora."), None)], T("Listo. Así me escucho ahora.")))
        raiz.after(0, raiz.quit)
    if "--app" in sys.argv:
        threading.Thread(target=ordenes, daemon=True).start()
    try:
        raiz.mainloop()
    except KeyboardInterrupt:
        pass
    finally:
        for p in (a.motor.proc, a.voz.p, vista and vista.gemas and vista.gemas.lector.p):
            if p:
                p.kill()
        winsound.PlaySound(None, 0)
        for f in VozNatural.ARCHIVOS:
            try:
                if a.voz.p:
                    a.voz.p.wait(2)  # hasta que suelte el archivo
                os.remove(f)
            except (OSError, subprocess.TimeoutExpired):
                pass


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    main()
