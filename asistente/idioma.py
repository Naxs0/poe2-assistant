"""Los textos de la aplicacion en el idioma del jugador.

El original es el espanol escrito en el codigo: T("Te falta {}", x). Cada otro idioma es un archivo datos/idiomas/xx.json con
{texto en espanol: traduccion}; para agregar uno, basta con traducir ese archivo. Lo que falte sale en espanol.
Los nombres de gemas, objetos y pasivas no pasan por aqui: salen como los muestra el juego (ver Juego)."""
import ctypes
import json
import os
import re

CARPETA = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "datos", "idiomas")
actual, _tabla = "es", {}
WINDOWS = "es" if ctypes.windll.kernel32.GetUserDefaultUILanguage() & 0x3FF == 0x0A else "en"  # por si no se encuentran los ajustes del juego


def poner(cual):
    """cual: "es", "en"... Cambia el idioma de todo lo que se diga desde ahora."""
    global actual, _tabla
    tabla = {}
    if cual != "es":
        try:
            with open(os.path.join(CARPETA, cual + ".json"), encoding="utf-8") as f:
                tabla = json.load(f)
        except (OSError, ValueError):
            cual = "es"
    actual, _tabla = cual, tabla


def elegir(preferido, del_juego):
    """preferido: lo que eligio el jugador, o "auto" para seguir al juego. Un idioma que no tenemos se ve en ingles."""
    c = preferido if preferido and preferido != "auto" else (del_juego or WINDOWS)
    poner(c if c == "es" or os.path.exists(os.path.join(CARPETA, c + ".json")) else "en")


def T(texto, *a):
    """El texto en el idioma elegido. Cada {} se llena con lo que sigue, en orden; la traduccion puede reordenarlos con {0}, {1}.
    Si una palabra se traduce distinto segun donde va, se le pone una pista que no se ve: T("rayo||resistencia")."""
    t = _tabla.get(texto) or texto.split("||")[0]
    t = t.format(*a) if a else t
    return re.sub(r"\b(a|de) el\b", lambda m: m[1] + "l", t) if a and actual == "es" else t  # "ve a el acto 5" -> "ve al acto 5"


def plural(n, uno, varios):
    """plural(2, "un punto", "{} puntos") -> "2 puntos" """
    return T(uno) if n == 1 else T(varios, n)


def coma(numero):
    """Un numero ya escrito, con el decimal del idioma: 3.5 -> 3,5 en espanol."""
    return numero.replace(".", ",") if actual == "es" else numero


class Juego:
    """Como muestra el juego los nombres: cada jugador puede tener gemas u objetos en ingles aunque juegue en espanol."""

    def __init__(self):
        b = ctypes.create_unicode_buffer(260)
        ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, b)  # carpeta Documentos
        self.ruta = os.path.join(b.value, "My Games", "Path of Exile 2", "poe2_production_Config.ini")
        self.fecha, self.op = None, {}

    def forzar(self, leng):
        """Para las pruebas: como si el juego estuviera en ese idioma."""
        self.fecha, self.op = "fija", {"language": leng}

    def del_juego(self):
        """El idioma del juego: "es", "en"..., o None si no se sabe."""
        self.ingles("language")
        return self.op.get("language")

    def ingles(self, que):
        """Si eso se ve en ingles. En los idiomas que no tenemos, los nombres tambien salen en ingles."""
        if self.fecha == "fija":
            return not self.op["language"].startswith("es") or self.op.get(que) == "true"
        try:
            f = os.path.getmtime(self.ruta)
            if f != self.fecha:  # si cambias la opcion, se entera sin reiniciar
                with open(self.ruta, encoding="utf-8-sig", errors="replace") as a:
                    self.op = dict(re.findall(r"^(show_english_\w+|language)=(\w+)", a.read(), re.M))
                self.fecha = f
        except OSError:
            pass
        return self.op.get(que) == "true" or not (self.op.get("language") or WINDOWS).startswith("es")


JUEGO = Juego()


def empezar(cfg):
    """El idioma que eligio el jugador en la aplicacion o, si no eligio, el de su juego."""
    elegir(cfg.get("idioma"), JUEGO.del_juego())
