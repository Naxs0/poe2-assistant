"""Crea datos/suena.json: como escribir en espanol cada palabra inglesa del juego para que la voz la diga bien.

Usa el diccionario ingles de espeak-ng, que viene con Piper. Se rehace tras un parche:  python herramientas/suena.py
"""
import ctypes
import json
import os
import re
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PIPER = os.path.join(RAIZ, "voz", "piper")
os.add_dll_directory(PIPER)
_e = ctypes.CDLL(os.path.join(PIPER, "espeak-ng.dll"))
_e.espeak_TextToPhonemes.restype = ctypes.c_char_p
_e.espeak_Initialize(2, 0, PIPER.encode("mbcs"), 0)


def ipa(texto, idioma="en-us"):
    _e.espeak_SetVoiceByName(idioma.encode())
    p = ctypes.c_char_p(texto.encode("utf-8"))
    r = []
    while p.value:
        r.append((_e.espeak_TextToPhonemes(ctypes.byref(p), 1, 2) or b"").decode("utf-8"))
    return " ".join(r).strip()


# del mas largo al mas corto; las vocales llevan luego la tilde si son las fuertes
SONIDOS = [("aɪɚ", "aier"), ("aɪə", "aia"), ("eɪ", "ei"), ("aɪ", "ai"), ("ɔɪ", "oi"), ("aʊ", "au"), ("oʊ", "ou"), ("əʊ", "ou"), ("ɪɹ", "ir"), ("ɛɹ", "er"), ("ʊɹ", "ur"), ("ɔːɹ", "or"), ("oːɹ", "or"), ("ɑːɹ", "ar"),
           ("tʃ", "ch"), ("dʒ", "Y"), ("juː", "iu"), ("ju", "iu"), ("iː", "i"), ("uː", "u"), ("ɑː", "o"), ("ɔː", "o"), ("ɜː", "er"), ("æ", "a"), ("ʌ", "a"), ("ɐ", "a"), ("ɛ", "e"), ("ɪ", "i"), ("ᵻ", "i"), ("i", "i"), ("ʊ", "u"), ("ɔ", "o"),
           ("ɑ", "o"), ("ɚ", "er"), ("ə", "e"), ("ɒ", "o"), ("a", "a"), ("e", "e"), ("o", "o"), ("u", "u"),
           ("θ", "z"), ("ð", "d"), ("ʃ", "sh"), ("ʒ", "Y"), ("ŋk", "nk"), ("ŋɡ", "ng"), ("ŋ", "ng"), ("ɹ", "r"), ("ɾ", "t"), ("ɡ", "g"), ("g", "g"), ("j", "i"), ("w", "u"), ("h", "j"), ("k", "k"), ("z", "s"), ("v", "v"),
           ("n̩", "en"), ("l̩", "el"), ("əl", "el"), ("ʔ", "t"), ("p", "p"), ("b", "b"), ("t", "t"), ("d", "d"), ("f", "f"), ("s", "s"), ("m", "m"), ("n", "n"), ("l", "l")]
TILDE = dict(zip("aeiou", "áéíóú"))


def escribir(fonemas):
    """"snˈaɪp" -> "snáip" """
    salida, i, fuerte = [], 0, False
    while i < len(fonemas):
        if fonemas[i] in "ˈˌː ":
            fuerte = fuerte or fonemas[i] == "ˈ"
            i += 1
            continue
        for s, l in SONIDOS:
            if fonemas.startswith(s, i):
                if fuerte and s not in ("w", "j") and re.match(r"[aeiou]", l):
                    k = 1 if l == "iu" else 0
                    l, fuerte = l[:k] + TILDE[l[k]] + l[k + 1:], False
                # "ge, gi" sonarian a jota
                if l[0] in "eiéí" and salida and salida[-1] == "g":
                    salida[-1] = "gu"
                salida.append(l)
                i += len(s)
                break
        else:
            i += 1
    t = "".join(salida)
    t = re.sub(r"Y(?=[^aeiouáéíóú]|$)", "ch", t).replace("Y", "y")
    t = re.sub(r"^([uú])(?=[aeiouáéíóú])", "w", t)  # wind, warrior
    t = re.sub(r"rr+", "r", re.sub(r"ng$", "n", t))
    return re.sub(r"(.)\1(?=\1)", r"\1", t)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    leer = lambda f: json.load(open(os.path.join(RAIZ, "datos", f), encoding="utf-8"))
    o, b = leer("objetos-es.json"), leer("bases.json")
    nombres = set(o["gemas"].values()) | set(o["otros"].values()) | {v[0] for v in b["bases"].values()} | set(b["unicos"].values()) | {k.replace("_", " ") for k in leer("es.json")["gemas"]}
    zonas, misiones = leer("campana.json").values(), leer("misiones.json")
    pares = leer("nombres.json") + [(z["nombre"], z["en"]) for z in zonas] + [n for g in misiones for n in g["objetos"]]
    pares += [d[q] for d in (*zonas, *misiones) for q in ("mapa", "mapa_extra") if q in d]
    pares = [(es, en) for es, en in pares if es != en]
    nombres |= {en for es, en in pares}
    nombres |= set(leer("precios.json")["cosas"]) | {"Uncut Skill Gem", "Uncut Support Gem", "Uncut Spirit Gem"}
    separar = lambda n: re.findall(r"[^\W\d_][\w'’-]*", n.lower())
    d = {}
    for p in sorted({p for n in nombres for p in separar(n)}):
        if not re.fullmatch(r"i{1,3}|iv|v", p):
            d[p] = escribir(ipa(p.replace("’", "'")))
    for es, en in pares:  # los nombres propios que estan igual en los dos idiomas se leen como en espanol: Halani, y Asala's como Asalas
        for p in separar(en):
            suyo = re.sub("['’]s$", "", p)
            if suyo in separar(es) and "ll" not in suyo:
                d[p] = suyo + "s" * (suyo != p)
    with open(os.path.join(RAIZ, "datos", "suena.json"), "w", encoding="utf-8") as f:
        json.dump({k: v for k, v in d.items() if v}, f, ensure_ascii=False, indent=0)
    print(len(d), "palabras")


if __name__ == "__main__":
    main()
