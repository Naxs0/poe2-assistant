"""Prepara y publica una version de la aplicacion.

  python herramientas/publicar.py            arma los paquetes y la lista firmada en salida/
  python herramientas/publicar.py --subir    ademas los publica en GitHub (hace falta `gh`, con la cuenta puesta)

Antes: subir el numero de version.txt, compilar imfast, subir el codigo y, solo si trae algo grande que contar, agregarlo a novedades.json.

Al subirla, primero queda como version previa: nadie la recibe. GitHub la instala en un Windows limpio y la prueba (.github/workflows/check.yml), y solo si
todo anda bien pasa a ser la ultima, que es la que bajan las aplicaciones instaladas.

La aplicacion baja update.txt de la ultima version publicada. La primera linea es la firma de todo lo demas: sin la clave privada nadie puede hacer que las
aplicaciones instaladas se actualicen, ni siquiera entrando a la cuenta de GitHub. La clave vive fuera de esta carpeta (~/.poe2-assistant); si se pierde,
las que ya estan instaladas no aceptan mas versiones, asi que conviene tener una copia en otro lado.

Lo que pesa y casi no cambia (Path of Building) va aparte, en la version "parts": solo se vuelve a subir, y a bajar, cuando cambia. No borrarla.
"""
import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET
import zipfile

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PESADO = os.environ.get("POE2_PESADO", RAIZ)  # donde estan pob/ y voz/
CASA = "https://github.com/Naxs0/poe2-assistant"
CLAVES = os.path.join(os.path.expanduser("~"), ".poe2-assistant")
PROGRAMA = "PoE2-Assistant.zip"
# lo que lleva la aplicacion: carpeta, y que archivos de ella
CONTENIDO = [("", r"version\.txt|LICENSE|README(\.es)?\.md|CREDITS\.md"), ("asistente", r".+\.(py|ps1)"), ("motor", r"motor\.(lua|py)"), ("imfast", r"imfast\.exe|licenses\.txt"),
             ("datos", r"(bases|campana|es|misiones|nombres|objetos-es|suena)\.json|licenses\.txt"), ("datos/idiomas", r"\w+\.json")]
HF = "https://huggingface.co/rhasspy/piper-voices/resolve/main/"
VOCES = [("es", "es_MX", "claude", "high", True), ("es", "es_AR", "daniela", "high", False), ("en", "en_GB", "cori", "high", True)]
PIPER = ("https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip", "f3c58906402b24f3a96d92145f58acba6d86c9b5db896d207f78dc80811efcea", 22477236)
SIN_ACTUALIZARSE = b"-- PoE2 Assistant keeps this copy of Path of Building up to date, together with the engine that uses it.\nreturn \"none\"\n"


def huella(d):
    h = hashlib.sha256()
    if isinstance(d, bytes):
        h.update(d)
    else:
        with open(d, "rb") as f:
            while b := f.read(1 << 20):
                h.update(b)
    return h.hexdigest()


def leer(ruta):
    with open(os.path.join(PESADO if ruta.startswith(("pob/", "voz/")) else RAIZ, ruta), "rb") as f:
        return f.read()


def comprimir(ruta, archivos):
    """Siempre igual si el contenido es igual: asi se sabe si una parte cambio."""
    with zipfile.ZipFile(ruta, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for nombre in sorted(archivos):
            i = zipfile.ZipInfo(nombre, (2026, 1, 1, 0, 0, 0))
            i.compress_type = zipfile.ZIP_STORED if nombre.endswith((".zst", ".png", ".jpg")) else zipfile.ZIP_DEFLATED
            i.external_attr = 0o644 << 16
            z.writestr(i, archivos[nombre], compresslevel=9)


def firmar(texto, clave):
    """RSA con SHA-256 (PKCS #1 v1.5), con la clave en el formato de .NET."""
    k = {x.tag: int.from_bytes(base64.b64decode(x.text), "big") for x in ET.parse(clave).getroot()}
    largo = (k["Modulus"].bit_length() + 7) // 8
    d = bytes.fromhex("3031300d060960864801650304020105000420") + hashlib.sha256(texto).digest()
    m = int.from_bytes(b"\x00\x01" + b"\xff" * (largo - len(d) - 3) + b"\x00" + d, "big")
    f = pow(m, k["D"], k["Modulus"])
    assert pow(f, k["Exponent"], k["Modulus"]) == m
    return base64.b64encode(f.to_bytes(largo, "big"))


def anterior(url):
    """La lista de la ultima version publicada, o vacia si no hay ninguna."""
    try:
        with urllib.request.urlopen(url + "/releases/latest/download/update.txt", timeout=30) as r:
            return json.loads(r.read().split(b"\n", 1)[1])
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return {}
        raise


def git(*orden):
    return subprocess.run(["git", "-C", RAIZ, *orden], capture_output=True, text=True, check=True).stdout.strip()


def pruebas(etiqueta):
    """Las pruebas de esa version que hay en GitHub: {numero: como termino, o nada si sigue}."""
    r = subprocess.run(["gh", "run", "list", "-R", CASA, "--workflow", "check", "--event", "release", "--branch", etiqueta, "--json", "databaseId,conclusion"], capture_output=True, text=True, check=True)
    return {x["databaseId"]: x["conclusion"] for x in json.loads(r.stdout)}


def probada(etiqueta, antes):
    """Espera a que GitHub la pruebe en un Windows limpio. `antes`: las pruebas que ya tenia, si no es la primera vez que se publica."""
    print("  GitHub la esta probando en un Windows limpio...", flush=True)
    for _ in range(200):
        nueva = [como for n, como in pruebas(etiqueta).items() if n not in antes]
        if nueva and nueva[0]:
            return nueva[0] == "success"
        time.sleep(6)
    return False


def programa(salida):
    d = {}
    for carpeta, cuales in CONTENIDO:
        for f in os.listdir(os.path.join(RAIZ, carpeta)):
            if re.fullmatch(cuales, f):
                r = f"{carpeta}/{f}".lstrip("/")
                d[r] = leer(r)
    exe = os.path.join(salida, "PoE2 Assistant.exe")
    subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(RAIZ, "app", "compilar.ps1"), "-Salida", exe], check=True)
    d["PoE2 Assistant.exe"] = leer(exe)
    return d


def pob():
    """Path of Building, como lo publican ellos, menos los dibujos: aqui solo hace las cuentas, y conecta la cuenta. Sin ellos pesa 20 MB en vez de 500.
    Solo entra lo que esta en su propia lista, y sin cambios. -> (version, archivos)"""
    lista, d = ET.fromstring(leer("pob/manifest.xml")), {}
    version = lista.find("Version").get("number")
    for f in lista.iter("File"):
        n = f.get("name").replace("{space}", " ")
        if n.startswith(("TreeData/", "Data/")) and n.endswith((".zst", ".png", ".jpg")):
            continue
        d[n] = leer("pob/" + n)
        if n != "UpdateCheck.lua" and f.get("sha1") not in (hashlib.sha1(d[n]).hexdigest(), hashlib.sha1(d[n].replace(b"\r\n", b"\n")).hexdigest()):
            sys.exit(f"pob/{n} no es el original de Path of Building {version}")
    d["UpdateCheck.lua"], d["manifest.xml"] = SIN_ACTUALIZARSE, leer("pob/manifest.xml")
    return version, d


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--subir", action="store_true")
    a.add_argument("--salida", default=os.path.join(RAIZ, "salida"))
    a.add_argument("--clave", default=os.path.join(CLAVES, "clave-para-publicar.xml"))
    a.add_argument("--desde", help="para las pruebas: la direccion donde estaran los paquetes")
    a.add_argument("--chico", action="store_true", help="para las pruebas: sin las partes que pesan")
    a = a.parse_args()
    version = leer("version.txt").decode().strip()
    if a.subir and (git("status", "--porcelain") or git("rev-parse", "HEAD") != git("ls-remote", "origin", "main").split("\t")[0]):
        sys.exit("Falta subir el codigo: lo publicado tiene que salir de lo que esta en GitHub")
    antes = {} if a.desde else anterior(CASA)
    shutil.rmtree(a.salida, ignore_errors=True)
    os.makedirs(a.salida)
    d = programa(a.salida)
    comprimir(os.path.join(a.salida, PROGRAMA), d)

    def bajada(archivo, etiqueta, en):
        """Un paquete nuestro: si es igual al ya publicado, se usa ese."""
        f = os.path.join(a.salida, archivo)
        h = huella(f)
        for p in antes.get("partes", []):
            for b in p["bajar"]:
                if b["sha256"] == h:
                    os.remove(f)
                    return b
        return {"url": f"{a.desde}/{archivo}" if a.desde else f"{CASA}/releases/download/{etiqueta}/{archivo}", "sha256": h, "largo": os.path.getsize(f), "en": en}

    partes = [{"siempre": True, "muestra": {"version.txt": huella(d["version.txt"])}, "bajar": [bajada(PROGRAMA, "v" + version, "")]}]
    if not a.chico:
        v, d2 = pob()
        z = f"path-of-building-{v}.zip"
        comprimir(os.path.join(a.salida, z), d2)
        partes.append({"nombre": "Path of Building", "siempre": True, "muestra": {"pob/" + f: huella(d2[f]) for f in ("manifest.xml", "UpdateCheck.lua")}, "bajar": [bajada(z, "parts", "pob/")]})
        partes.append({"nombre": "Piper", "voz": "*", "muestra": {"voz/piper/piper.exe": 509952}, "bajar": [dict(zip(("url", "sha256", "largo", "en"), (*PIPER, "voz/")))]})
        for idioma, pais, nombre, calidad, primera in VOCES:
            n = f"{pais}-{nombre}-{calidad}"
            p = {"nombre": nombre.capitalize(), "voz": n, "muestra": {}, "bajar": []}
            if primera:
                p["primera"] = idioma
            for f in (n + ".onnx", n + ".onnx.json"):
                r = "voz/voces/" + f
                largo = os.path.getsize(os.path.join(PESADO, r))
                p["muestra"][r] = largo if f.endswith("x") else huella(leer(r))
                p["bajar"].append({"url": f"{HF}{idioma}/{pais}/{nombre}/{calidad}/{f}", "sha256": huella(os.path.join(PESADO, r)), "largo": largo, "en": r})
            partes.append(p)
    nov = json.loads(leer("novedades.json")) if os.path.exists(os.path.join(RAIZ, "novedades.json")) else []
    archivos = sorted(set(d) - {"PoE2 Assistant.exe"})
    texto = json.dumps({"version": version, "partes": partes, "novedades": nov, "archivos": archivos,
                        "borrar": sorted((set(antes.get("borrar", [])) | set(antes.get("archivos", []))) - set(archivos))}, ensure_ascii=False, indent=1).encode()
    with open(os.path.join(a.salida, "update.txt"), "wb") as f:
        f.write(firmar(texto, a.clave) + b"\n" + texto)
    os.remove(os.path.join(a.salida, "PoE2 Assistant.exe"))
    for f in sorted(os.listdir(a.salida)):
        print(f"  {os.path.getsize(os.path.join(a.salida, f)) / 1e6:8.2f} MB  {f}")
    if not a.subir:
        return
    grandes = [os.path.join(a.salida, f) for f in os.listdir(a.salida) if f.startswith("path-of-building-")]
    if grandes:
        if subprocess.run(["gh", "release", "view", "parts", "-R", CASA], capture_output=True).returncode:
            subprocess.run(["gh", "release", "create", "parts", "-R", CASA, "--prerelease", "--title", "Parts (downloaded by the app itself)", "--notes",
                            "Big files that the app downloads by itself the first time it runs, and only again when they change. **You don't need anything from here:** get the app from the "
                            f"[latest release]({CASA}/releases/latest).\n\nThey are [Path of Building Community (PoE2)](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2) as published by its authors "
                            "(MIT license, included), without the drawings and with its own updater switched off: here it only does the math."], check=True)
        subprocess.run(["gh", "release", "upload", "parts", *grandes, "-R", CASA], check=True)
    previa = subprocess.run(["gh", "release", "view", "v" + version, "-R", CASA, "--json", "isPrerelease"], capture_output=True, text=True)
    if previa.returncode == 0 and json.loads(previa.stdout)["isPrerelease"]:  # no paso la prueba la otra vez, asi que nadie la tiene: esta ocupa su lugar
        subprocess.run(["gh", "release", "delete", "v" + version, "-R", CASA, "--yes", "--cleanup-tag"], check=True)
    notas, antes = os.path.join(RAIZ, "notas", f"v{version}.md"), pruebas("v" + version)
    subprocess.run(["gh", "release", "create", "v" + version, os.path.join(a.salida, PROGRAMA), os.path.join(a.salida, "update.txt"), "-R", CASA, "--title", "v" + version, "--prerelease",
                    "--target", git("rev-parse", "HEAD"), *(["--notes-file", notas] if os.path.exists(notas) else ["--generate-notes"])], check=True)
    if not probada("v" + version, antes):
        sys.exit(f"La {version} no paso la prueba: queda como previa y nadie la recibe. Mira {CASA}/actions")
    subprocess.run(["gh", "release", "edit", "v" + version, "-R", CASA, "--prerelease=false", "--latest"], check=True)
    print(f"  La {version} paso la prueba y ya es la ultima.")


if __name__ == "__main__":
    main()
