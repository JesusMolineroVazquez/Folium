#!/usr/bin/env python3
"""Pasa Folium por los corpus de PDF Arena con los criterios de la propia arena, sin tocar sus resultados.

  ARENA=~/pdf-arena python3 herramientas/mide.py {corrientes|letras|conforme|hostil|reales|internet|reloj} [PÁGINA...]

Hace falta un clon de https://github.com/devruso-php-caca/pdf-arena con sus corpus generados en out/. Para `reales`, los jueces
son MuPDF y PDFium (pymupdf y pypdfium2) y Poppler (pdftoppm); sus dibujos se guardan para no repetirlos.
"""
import collections
import json
import multiprocessing
import os
import subprocess
import sys
import time

import numpy as np

ARENA = os.path.expanduser(os.environ.get("ARENA", "~/ext/pdf-arena"))
AQUI = os.path.dirname(os.path.abspath(__file__))
EXE = os.environ.get("FOLIUM", os.path.join(AQUI, "..", "target", "rapido", "folium"))
TMP = os.environ.get("MIDE_TMP", "/tmp/mide")
for p in (ARENA, os.path.join(ARENA, "medir")):
    sys.path.insert(0, p)
import arena  # noqa: E402

OUT = os.path.join(ARENA, "out")


def corre(pdf, lado, nombre, paginas=(1,), limite=30, memoria=6):
    """(estado, segundos, ruta del último dibujo, salida)."""
    pre = os.path.join(TMP, nombre)
    ppm = "%s_p%d.ppm" % (pre, paginas[-1])
    if os.path.exists(ppm):
        os.remove(ppm)
    t = time.time()
    lim = lambda: __import__("resource").setrlimit(__import__("resource").RLIMIT_DATA, (memoria << 30,) * 2)
    try:
        r = subprocess.run([EXE, pdf, str(lado), pre, *map(str, paginas)], capture_output=True, timeout=limite, preexec_fn=lim)
    except subprocess.TimeoutExpired:
        return "cuelgue", limite, ppm, ""
    sal = r.stdout.decode("utf8", "replace")
    if r.returncode < 0:
        return "cierre", time.time() - t, ppm, sal
    return ("" if os.path.exists(ppm) else "error"), time.time() - t, ppm, sal


def _una(x):
    return F(x)


def en_paralelo(f, xs, n=4):
    global F
    F = f
    with multiprocessing.get_context("fork").Pool(n) as p:
        return p.map(_una, list(xs), 1)


def resumen(res):
    c = collections.Counter(r[1] for r in res)
    for r in res:
        if r[1] != "bien":
            print(*r)
    print("== %d de %d bien" % (c["bien"], len(res)), dict(c), "| peores tiempos:", sorted(((round(r[2], 2), r[0]) for r in res), reverse=True)[:6])


def corrientes(sel):
    import corrientes as gen
    import fino
    import paginas_corrientes as pc
    d = os.path.join(OUT, "corrientes")
    ind = json.load(open(os.path.join(d, "indice.json")))
    pags = ind["paginas"]

    def una(i):
        e, s, ppm, sal = corre(os.path.join(d, "p%02d.pdf" % i), ind["lado"], "c%02d" % i)
        tipos = "+".join(pags[i]["tipos"])
        if e:
            return i, e, s, tipos, sal[-200:]
        a, b = arena.encajar_como(arena.leer_ppm(ppm), arena.leer_ppm(os.path.join(d, "p%02d.ppm" % i)))
        if a.shape != b.shape:
            return i, "medidas", s, tipos
        x = gen.distintos(a, b)
        c = "bien" if x <= pags[i]["umbral"] else "mal"
        if c == "bien" and not pc.SIN_DETALLE & set(pags[i]["tipos"]) and not fino.se_parecen(fino.gris(a), fino.gris(b)):
            c = "detalle"
        return i, c, s, "%.1f%% (%.1f)" % (100 * x, 100 * pags[i]["umbral"]), tipos
    resumen(en_paralelo(una, [int(x) for x in sel] or range(len(pags))))


def letras(sel):
    import texto
    d = os.path.join(OUT, "letras")
    ind = json.load(open(os.path.join(d, "indice.json")))
    n = len(ind["paginas"])

    def una(i):
        e, s, ppm, sal = corre(texto.ruta(d, i, "pdf"), ind["lado"], "l%02d" % i)
        info = {k: v for k, v in ind["paginas"][i].items() if k in ("que", "nombre", "tipos", "clase", "cara", "caras", "seccion")}
        if e:
            return i, e, s, info, sal[-200:]
        c, b, t, f = texto.juzgar(arena.leer_ppm(ppm), d, i)
        return i, c, s, "%d/%d" % (b, t), f, info
    r = en_paralelo(una, [int(x) for x in sel] or range(n))
    resumen(r)


def conforme(sel):
    import conformidad as cf
    d = os.path.join(OUT, "conforme")
    pruebas, semilla = cf.importar_pruebas(d)
    import conforme_fallos
    tambien = json.load(open(os.path.join(d, "objetivos.json"))).get("tambien", {})
    lado = arena._generar().lado_de(semilla)

    def una(n):
        obj = pruebas[n][2]
        pag = list(conforme_fallos.PAGINAS.get(n, [1]))
        e, s, ppm, sal = corre(os.path.join(d, n + ".pdf"), lado, "f_" + n, pag)
        if e:
            return n, e, s, sal[-200:]
        img = arena.leer_ppm(ppm)
        if obj is None:
            t = cf.casillas_jbig2(n, semilla, img)
            m = [(v, round(x, 2)) for v, x in t if x > cf.UMBRAL_JBIG2]
            return n, "mal" if m else "bien", s, m
        z = conforme_fallos.ZONAS.get(n)
        c = cf.color_zonas(img, z) if z else cf.color_centro(img)
        o = min([obj, *tambien.get(n, ())], key=lambda o: np.abs(c - np.array(o, float)).mean())
        x = np.abs(c - np.array(o, float)).mean()
        return n, "bien" if x <= cf.UMBRAL else "mal", s, "dif=%.1f" % x, c.round().astype(int).tolist(), "quería", list(o), pruebas[n][1][:90]
    resumen(en_paralelo(una, sel or list(pruebas)))


def hostil(sel):
    d = os.path.join(OUT, "hostil")
    fs = sel or sorted(f[:-4] for f in os.listdir(d) if f.endswith(".pdf"))

    def una(n):
        e, s, ppm, sal = corre(os.path.join(d, n + ".pdf"), 1000, "h_" + n, (1,), 45, int(os.environ.get("MEM", "6")))
        # un error limpio vale
        return n, "bien" if e in ("", "error") else e, s, sal[-120:]
    resumen(en_paralelo(una, fs, 2))


def juez(j, f, lado, pag=1):
    if j == "poppler":
        r = subprocess.run(["pdftoppm", "-r", "72", "-scale-to", str(lado), "-f", str(pag), "-l", str(pag), "-cropbox", f], capture_output=True, timeout=60)
        p = r.stdout
        c = p.split(b"\n", 3)
        w, h = map(int, c[1].split())
        return np.frombuffer(c[3], np.uint8, w * h * 3).reshape(h, w, 3)
    ayuda = os.path.join(AQUI, "juez.py")
    r = subprocess.run([sys.executable, ayuda, j, f, str(lado), str(pag)], capture_output=True, timeout=60)
    w, h = map(int, r.stdout.split(b"\n", 1)[0].split())
    return np.frombuffer(r.stdout.split(b"\n", 1)[1], np.uint8, w * h * 3).reshape(h, w, 3)


def reales(sel, internet=False):
    """Con `internet`, los mil documentos de `medir/internet.py bajar`: cada página es ID|PÁGINA."""
    import fino
    import reales as rl
    if internet:
        c = json.load(open(os.path.join(ARENA, "medir", "internet_corpus.json")))["juzgadas"]
        pags = {"%s|%d" % (i, k): {"jueces": ["mupdf", "pdfium", "poppler"], "detalle": True} for i, ks in c.items() for k in ks}
        rutas = {q: os.path.join(OUT, "internet", q.split("|")[0] + ".pdf") for q in pags}
    else:
        rutas = rl.pdfs()
        pags = json.load(open(os.path.join(ARENA, "medir", "reales_corpus.json")))["paginas"]
    hoja = lambda n: int(n.split("|")[1]) if internet else 1
    guarda = os.path.join(os.path.dirname(ARENA), "jueces")
    os.makedirs(guarda, exist_ok=True)

    def dibujo(j, n):
        f = os.path.join(guarda, "%s_%s.npy" % (j, n))
        if os.path.exists(f):
            return np.load(f)
        try:
            a = juez(j, rutas[n], rl.LADO, hoja(n))
        except Exception:
            a = np.zeros((1, 1, 3), np.uint8)
        np.save(f, a)
        return a

    def bloques(a):
        B = rl.BLOQUE
        h, w = a.shape[0] // B, a.shape[1] // B
        return a[:h * B, :w * B].reshape(h, B, w, B, 3).mean((1, 3)).round().astype(np.uint8)

    def una(n):
        e, s, ppm, sal = corre(rutas[n], rl.LADO, "r_" + n.replace("|", "_"), (hoja(n),), 25)
        if e:
            return n, e, s, sal[-160:]
        a = arena.leer_ppm(ppm)
        if min(a.shape[:2]) < rl.BLOQUE:
            return n, "pequeña", s
        b = bloques(a)
        hay = {j: dibujo(j, n) for j in pags[n]["jueces"] if j != "pdfkit"}
        hay = {j: x for j, x in hay.items() if min(x.shape[:2]) >= rl.BLOQUE}
        como = {j: (rl.distintos(b, bloques(x)), rl.tinta(b, bloques(x)) if b.shape == bloques(x).shape else 1) for j, x in hay.items()}
        txt = " ".join("%s:%.3f/%.2f" % (j[:3], *v) for j, v in como.items())
        ok = [j for j, v in como.items() if v[0] <= rl.UMBRAL and v[1] <= rl.TINTA]
        if not ok:
            return n, "mal", s, txt
        if pags[n]["detalle"] and not any(fino.se_parecen(fino.gris(a), fino.gris(hay[j])) for j in ok):
            return n, "detalle", s, txt
        return n, "bien", s
    xs = sel or sorted(pags)
    if len(xs) == 1 and "/" in xs[0] and xs[0][0].isdigit():  # K/N: una de cada N, desde la K
        k, m = map(int, xs[0].split("/"))
        xs = sorted(pags)[k::m]
    resumen(en_paralelo(una, xs))


def internet(sel):
    reales(sel, True)


def reloj(sel):
    """Los tiempos que puntúan en Interactividad, con los documentos de internet: pasar páginas, abrir y ampliar."""
    import internet as it
    c = json.load(open(os.path.join(ARENA, "medir", "internet_corpus.json")))
    for p, (_, lado) in it.PRUEBAS.items():
        if sel and p not in sel:
            continue
        ms = {}
        for i, ks in c["sesiones"][p]:
            for _ in range(int(os.environ.get("VECES", "3"))):
                r = subprocess.run([EXE, os.path.join(OUT, "internet", i + ".pdf"), str(lado), os.path.join(TMP, "reloj"), *map(str, ks)], capture_output=True, timeout=60)
                abre = 0
                for l in r.stdout.decode("utf8", "replace").splitlines():
                    d = json.loads(l) if l.startswith("{") else {}
                    if d.get("paso") == "abrir" and p == "abrir":
                        abre = d["s"]
                    if d.get("paso") == "pagina":
                        ms.setdefault("%s|%d" % (i, d["n"]), []).append(1000 * (abre + d["s"]))
        ms = {q: sorted(v)[len(v) // 2] for q, v in ms.items()}
        notas = [it.nota_pagina(ms[q], p) if q in ms else 0.0 for q in c["velocidad"][p]]
        v = sorted(((round(x, 1), q, c["velocidad"][p][q]) for q, x in ms.items() if q in c["velocidad"][p]), reverse=True)
        print("%-8s nota %.4f  mediana %.1f ms  faltan %d  peores (ms, página, el maduro más rápido):" % (p, it.nota_prueba(notas), v[len(v) // 2][0], sum(q not in ms for q in c["velocidad"][p])), v[:14])


if __name__ == "__main__":
    os.makedirs(TMP, exist_ok=True)
    {"corrientes": corrientes, "letras": letras, "conforme": conforme, "hostil": hostil, "reales": reales, "internet": internet, "reloj": reloj}[sys.argv[1]](sys.argv[2:])
