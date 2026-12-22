"""Lo comun del modo Normal: los ajustes, el motor de Path of Building y el registro del juego.

Solo lee: el registro de texto del juego (Client.txt) y, cuando hace falta, tu personaje
mediante el importador oficial de Path of Building. No envia nada al juego.
"""
import json
import os
import queue
import re
import subprocess
import sys
import threading
import time

from idioma import T

AQUI = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # la carpeta de la aplicacion
CFG = json.load(open(os.path.join(AQUI, "config.json"), encoding="utf-8"))
CFG.setdefault("personaje", "")
if not os.path.exists(CFG.get("registro") or "") and os.environ.get("POE2_REGISTRO"):
    CFG["registro"] = os.environ["POE2_REGISTRO"]  # lo encuentra la aplicacion a partir del juego abierto
SIN_VENTANA = getattr(subprocess, "CREATE_NO_WINDOW", 0)


class Motor:
    def __init__(self):
        self.candado = threading.Lock()
        self.proc = None

    def _arrancar(self):
        registro = open(os.path.join(AQUI, "datos", "motor.log"), "w", encoding="utf-8")
        self.proc = subprocess.Popen(
            [sys.executable.replace("pythonw", "python"), "-u", os.path.join(AQUI, "motor", "motor.py")],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=registro,
            encoding="utf-8", errors="replace", creationflags=SIN_VENTANA)
        registro.close()
        self._leer("@@LISTO")

    def _leer(self, prefijo):
        for linea in self.proc.stdout:
            if linea.startswith(prefijo):
                return linea[2:].strip()
        raise RuntimeError(T("El motor se cerró. Mira datos/motor.log"))

    def pedir(self, orden, limite=90, **datos):
        with self.candado:
            if not self.proc or self.proc.poll() is not None:
                self._arrancar()
            guardia = threading.Timer(limite, self.proc.kill)
            guardia.start()
            try:
                self.proc.stdin.write(json.dumps({"orden": orden, **datos}) + "\n")
                self.proc.stdin.flush()
                return json.loads(self._leer("@@{"[:2]))
            finally:
                guardia.cancel()


MIOS = os.path.join(AQUI, "datos", "personajes.json")  # los nombres de tu cuenta: los demas que salen en el registro son de tu grupo


class Registro(threading.Thread):
    """Sigue Client.txt para saber en vivo con quien juegas y como va. El registro es uno para todos: aqui cada personaje lleva su ficha."""
    NIVEL = re.compile(r"\] : (.+?) \((.+?)\) (?:es ahora nivel|is now level) (\d+)")
    MUERTE = re.compile(r"\] : (\S+) (?:ha muerto|has been slain)\.")
    PUNTOS = re.compile(r"\] : (?:Has recibido|You have received) (\d+) (?:puntos? de habilidad(?:es)? pasivas?|Passive Skill Points?)\.", re.I)
    PASIVA = re.compile(r"Successfully (allocated|unallocated|deallocated|refunded) passive skill id: (\S+?), name: (.+)")
    ZONA = re.compile(r'Generating level (\d+) area "([^"]+)"')
    INGRESO = re.compile(r"Connected to \S*login\.pathofexile2\.com")

    def __init__(self):
        super().__init__(daemon=True)
        self.fichas, self.quien, self.entra, self.suelta = {}, None, False, self._ficha()
        self.eventos, self.en_vivo = queue.Queue(), False
        try:
            with open(MIOS, encoding="utf-8") as f:
                self.mios = {n.lower() for n in json.load(f)}
        except (OSError, ValueError):
            self.mios = None

    def _ficha(self, nombre=None):
        return {"nombre": nombre, "nivel": None, "clase": None, "zona": None, "zonaNivel": None, "nueva": False, "acto": 1, "visitadas": [], "entradas": 0,
                "libres": 0, "libros": [], "asignados": []}

    @property
    def d(self):
        """La ficha de con quien juegas ahora; mientras no se sepa, una suelta."""
        return self.fichas.get(self.quien) or self.suelta

    def seguir(self, nombre, clase=None, nivel=None):
        """Es tuyo y juegas con el: lo que paso sin saber de quien era, era suyo."""
        k = nombre.lower()
        f = self.fichas.get(k)
        if self.quien is None:
            s, self.suelta = self.suelta, self._ficha()
            if f:  # ya lo conocia: se le suma lo nuevo
                s["visitadas"], s["libros"] = f["visitadas"] + [z for z in s["visitadas"] if z not in f["visitadas"]], f["libros"] + s["libros"]
                s["acto"], s["libres"], s["nivel"], s["clase"] = max(f["acto"], s["acto"]), f["libres"] + s["libres"], f["nivel"] or s["nivel"], f["clase"]
            f = s
        f = self.fichas[k] = f or self._ficha()
        f["nombre"], self.quien = nombre, k
        f["clase"], f["nivel"] = clase or f["clase"], nivel or f["nivel"]

    def ajeno(self, nombre):
        """No es de tu cuenta: alguien de tu grupo."""
        self.fichas.pop(nombre.lower(), None)
        if self.quien == nombre.lower():
            self.quien = None

    def evento(self, *e):
        if self.en_vivo:  # lo que ya estaba en el registro al abrir no es novedad
            self.eventos.put(e)

    def _nombrado(self, nombre):
        """El registro nombra a alguien. -> True si es con quien juegas."""
        k = nombre.lower()
        if k != self.quien and (self.quien is None or self.mios is None or k in self.mios):
            self.seguir(nombre)
        if k != CFG["personaje"].lower() and (k == self.quien or k not in (self.mios or ())):
            self.evento("otro", nombre)  # el asistente comprueba en tu cuenta si es tuyo
        return k == self.quien

    def _al_entrar(self, z):
        """Al ingresar, el juego te deja en la zona donde saliste con ese personaje: asi se sabe quien es sin que lo nombre."""
        self.entra = False
        f = self.fichas.get(self.quien)
        c = [self.quien] if f and f["zona"] == z else [k for k, x in self.fichas.items() if x["zona"] == z]
        if not c and z != "G1_1":  # nadie salio de ahi (cambio la temporada, por ejemplo): alguien que ya la piso
            c = [self.quien] if f and z in f["visitadas"] else [k for k, x in self.fichas.items() if z in x["visitadas"]]
        self.quien = c[0] if len(c) == 1 else None
        if self.quien is None:
            self.suelta = self._ficha()
            if z == "G1_1":
                self.suelta["nivel"] = 1  # personaje nuevo: se sabra su nombre al subir a nivel 2
        elif self.quien != CFG["personaje"].lower():
            self.evento("otro", self.fichas[self.quien]["nombre"])

    def linea(self, t):
        if self.INGRESO.search(t):
            self.entra = True
            return
        d = self.d
        m = self.PUNTOS.search(t)
        if m and "set de armas" not in t:
            d["libres"] += int(m[1])
            d["libros"].append((d["zona"], len(d["visitadas"])))
            return self.evento("puntos", int(m[1]))
        m = self.PASIVA.search(t)
        if m:
            pone, cual = m[1] == "allocated", m[2]
            d["asignados"] = [x for x in d["asignados"] if x[1] != cual][-40:]
            if pone:
                try:
                    hora = time.mktime(time.strptime(t[:19], "%Y/%m/%d %H:%M:%S"))
                except ValueError:
                    hora = time.time()
                d["asignados"].append((hora, cual))
            if not cual.startswith("Ascendancy"):
                d["libres"] = max(0, d["libres"] + (-1 if pone else 1))
            return self.evento("pasiva", cual, pone)
        m = self.NIVEL.search(t)
        if m:
            if self._nombrado(m[1].strip()):
                d, n = self.d, int(m[3])
                if d["nivel"] and n > d["nivel"]:
                    d["libres"] += n - d["nivel"]
                    if self.quien == CFG["personaje"].lower():
                        self.evento("nivel", n)
                d["nivel"], d["clase"] = n, m[2]
            return
        m = self.MUERTE.search(t)
        if m:
            self._nombrado(m[1])
            return
        m = self.ZONA.search(t)
        if m:
            z = m[2]
            if self.entra:
                self._al_entrar(z)
            d = self.d
            d["zonaNivel"], d["zona"], d["nueva"] = int(m[1]), z, z not in d["visitadas"]
            d["entradas"] += 1
            if d["nueva"]:
                d["visitadas"].append(z)
            a = re.match(r"G(\d+)_", z)
            if a and int(a[1]) > d["acto"]:
                antes, d["acto"] = d["acto"], int(a[1])
                self.evento("acto", antes)

    def run(self):
        pos = 0
        while True:
            try:
                if os.path.getsize(CFG["registro"]) < pos:
                    pos = 0
                with open(CFG["registro"], "rb") as f:
                    f.seek(pos)
                    datos = f.read()
                corte = datos.rfind(b"\n") + 1
                for t in datos[:corte].decode("utf-8", "replace").splitlines():
                    self.linea(t)
                pos += corte
                self.en_vivo = True
            except OSError:
                pass
            time.sleep(2)


registro = Registro()
