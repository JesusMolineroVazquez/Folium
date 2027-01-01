#!/usr/bin/env python3
"""Compara lo que dibujan dos versiones de Folium, byte a byte, y dice qué documentos salen distintos.

  python3 herramientas/compara.py ANTES DESPUES [--lado 400] [--paginas 1] [--hilos 3] PDF_O_CARPETA...

ANTES y DESPUES son dos `folium` ya compilados. Para los cambios que no deben tocar ni un píxel.
"""
import argparse
import hashlib
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor


def documentos(sitios):
    for s in sitios:
        if os.path.isfile(s):
            yield s
        for raiz, _, ficheros in sorted(os.walk(s)):
            yield from (os.path.join(raiz, f) for f in sorted(ficheros) if f.lower().endswith(".pdf"))


def huellas(programa, pdf, lado, paginas):
    """El resumen de cada página dibujada, o por qué no ha salido ninguna."""
    with tempfile.TemporaryDirectory() as d:
        orden = [programa, pdf, str(lado), os.path.join(d, "s")] + [str(p) for p in range(1, paginas + 1)]
        try:
            subprocess.run(orden, capture_output=True, timeout=120)
        except subprocess.TimeoutExpired:
            return "tarda demasiado"
        r = {}
        for f in os.listdir(d):
            with open(os.path.join(d, f), "rb") as h:
                r[f] = hashlib.md5(h.read()).hexdigest()
        return r or "no dibuja nada"


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("antes")
    a.add_argument("despues")
    a.add_argument("sitios", nargs="+")
    a.add_argument("--lado", type=int, default=400)
    a.add_argument("--paginas", type=int, default=1)
    a.add_argument("--hilos", type=int, default=3)
    o = a.parse_args()
    programas = [os.path.abspath(o.antes), os.path.abspath(o.despues)]

    def uno(pdf):
        return pdf, [huellas(p, pdf, o.lado, o.paginas) for p in programas]

    total = distintos = 0
    with ThreadPoolExecutor(o.hilos) as e:
        for pdf, (x, y) in e.map(uno, documentos(o.sitios)):
            total += 1
            if x != y:
                distintos += 1
                print("DISTINTO", pdf, *(r if isinstance(r, str) else "" for r in (x, y)), flush=True)
    print(f"{distintos} distintos de {total}")
    raise SystemExit(distintos > 0)


main()
