"""Junta las licencias de lo que va dentro de eSign: licencias.py destino.txt [pypdfium2.whl [plataforma]]

Falla si alguna biblioteca tiene una licencia que no se revisó o que no es compatible con la GPL 3.
"""
import json
import re
import subprocess
import sys
import zipfile
from pathlib import Path

ACEPTADAS = {"MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0",
             "CDLA-Permissive-2.0", "GPL-3.0-only", "ISC", "MIT-0", "MPL-2.0", "OFL-1.1", "Unicode-3.0", "Unlicense", "Zlib", "0BSD"}
NOMBRE = re.compile(r"^(licen[sc]e|copying|notice|unlicense|copyright)", re.I)
AQUI = Path(__file__).parent


def alternativas(expresion):
    """Las combinaciones con las que se cumple la expresión SPDX."""
    partes = re.findall(r"\(|\)|[^\s()]+(?:\s+WITH\s+[^\s()]+)?", expresion.replace("/", " OR "))

    def suma():
        total = producto()
        while partes and partes[0] == "OR":
            partes.pop(0)
            total += producto()
        return total

    def producto():
        total = termino()
        while partes and partes[0] == "AND":
            partes.pop(0)
            total = [a | b for b in termino() for a in total]
        return total

    def termino():
        parte = partes.pop(0)
        if parte != "(":
            return [{parte}]
        dentro = suma()
        partes.pop(0)
        return dentro

    return suma()


def bibliotecas(plataforma):
    orden = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", plataforma]
    datos = json.loads(subprocess.run(orden, cwd=AQUI, check=True, stdout=subprocess.PIPE).stdout)
    paquetes = {p["id"]: p for p in datos["packages"]}
    nodos = {n["id"]: n for n in datos["resolve"]["nodes"]}
    pendientes = [i for i, p in paquetes.items() if p["name"] in ("esign", "esign-explorador")]
    vistos = set()
    while pendientes:
        if (uno := pendientes.pop()) not in vistos:
            # Lo que solo se usa para compilar o probar no va dentro del programa.
            if any("proc-macro" in t["kind"] for t in paquetes[uno]["targets"]):
                continue
            vistos.add(uno)
            pendientes += [d["pkg"] for d in nodos[uno]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((p for i, p in paquetes.items() if i in vistos and p["source"]), key=lambda p: (p["name"], p["version"]))


def textos(paquete):
    carpeta = Path(paquete["manifest_path"]).parent
    rutas = {r for r in carpeta.iterdir() if r.is_file() and NOMBRE.match(r.name)}
    if paquete["license_file"]:
        rutas.add(carpeta / paquete["license_file"])
    return [r.read_text(encoding="utf-8", errors="replace").strip() for r in sorted(rutas)]


def main(destino, rueda=None, plataforma="x86_64-pc-windows-msvc"):
    grupos, titulos, malas = {}, [], []
    for p in bibliotecas(plataforma):
        nombre = f"{p['name']} {p['version']}"
        licencia = p["license"] or "ver el texto"
        if p["license"] and not any(a <= ACEPTADAS for a in alternativas(p["license"])):
            malas.append(f"{nombre}: {licencia}")
        titulos.append(f"{nombre} ({licencia})  {p['repository'] or ''}".rstrip())
        for texto in textos(p):
            grupos.setdefault(re.sub(r"\s+", " ", texto), (texto, []))[1].append(nombre)
    if malas:
        sys.exit("Licencias sin revisar:\n" + "\n".join(malas))
    propios = sorted((AQUI.parent / "datos").glob("LICENCIA*")) + sorted((AQUI.parent / "web" / "fuentes").glob("OFL*.txt"))
    for ruta in propios:
        grupos[str(ruta)] = (ruta.read_text(encoding="utf-8").strip(), [ruta.stem])
    if rueda:
        with zipfile.ZipFile(rueda) as z:
            for n in z.namelist():
                if ".dist-info/" in n and "licen" in n.lower() and not n.endswith("/"):
                    grupos[n] = (z.read(n).decode("utf-8", "replace").strip(), [f"PDFium y pypdfium2: {Path(n).name}"])
    raya = "=" * 100
    bloques = [f"{raya}\n{', '.join(quienes)}\n{raya}\n\n{texto}" for texto, quienes in grupos.values()]
    cabeza = "eSign se distribuye con la licencia GNU GPL 3.0 (LICENSE.txt) e incluye el trabajo de estos proyectos:\n\n"
    Path(destino).write_text(cabeza + "\n".join(titulos) + "\n\n" + "\n\n".join(bloques) + "\n", encoding="utf-8")
    print(f"{len(titulos)} bibliotecas, {len(grupos)} textos")


main(*sys.argv[1:])
