#!/usr/bin/env python3
"""Prepara los datos que Folium lleva dentro: CMaps de Adobe, nombres de glifos, codificaciones y las fuentes de repuesto.

  python3 herramientas/datos.py RECURSOS

RECURSOS tiene un clon de adobe-type-tools/cmap-resources (`cmap-resources/`), las Foxit de pdfjs-dist
(`npmpdf/package/standard_fonts/`) y las Liberation del sistema. Hace falta fontTools.
"""
import glob
import io
import os
import re
import struct
import sys
import zlib

from fontTools import agl, subset
from fontTools.encodings import MacRoman, StandardEncoding
from fontTools.ttLib import TTFont

REC = sys.argv[1]
SAL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "folium-core", "datos")
LIB = "/usr/share/fonts/truetype/liberation"


def varint(n):
    o = bytearray()
    while n >= 128:
        o.append(n & 127 | 128)
        n >>= 7
    o.append(n)
    return bytes(o)


def cmap(ruta):
    s = open(ruta, encoding="latin1").read()
    s = re.sub(r"%[^\n]*", "", s)
    m = re.search(r"/WMode\s+(\d)", s)
    uso = re.search(r"/(\S+)\s+usecmap", s)
    esp, ran = [], []
    for b in re.findall(r"begincodespacerange(.*?)endcodespacerange", s, re.S):
        v = re.findall(r"<([0-9A-Fa-f]+)>", b)
        esp += [(len(a) // 2, int(a, 16), int(z, 16)) for a, z in zip(v[::2], v[1::2])]
    for b in re.findall(r"begincidrange(.*?)endcidrange", s, re.S):
        ran += [(len(a) // 2, int(a, 16), int(z, 16), int(c)) for a, z, c in re.findall(r"<(\w+)>\s*<(\w+)>\s*(\d+)", b)]
    for b in re.findall(r"begincidchar(.*?)endcidchar", s, re.S):
        ran += [(len(a) // 2, int(a, 16), int(a, 16), int(c)) for a, c in re.findall(r"<(\w+)>\s*(\d+)", b)]
    ran.sort()
    o = bytes([int(m.group(1)) if m else 0])
    u = uso.group(1).encode() if uso else b""
    o += bytes([len(u)]) + u + varint(len(esp))
    for n, a, z in esp:
        o += bytes([n]) + varint(a) + varint(z)
    # por longitud de código: rangos con la distancia al anterior
    for n in range(1, 5):
        r = [x[1:] for x in ran if x[0] == n]
        o += varint(len(r))
        ant = pc = 0
        for a, z, c in r:
            d = c - pc
            o += varint(a - ant) + varint(z - a) + varint(d << 1 if d >= 0 else (-d << 1) | 1)
            ant, pc = z, c + z - a
    return o


def cmaps():
    todos = {}
    for d in ("Adobe-CNS1-7", "Adobe-GB1-6", "Adobe-Japan1-7", "Adobe-Korea1-2", "Adobe-KR-9"):
        for r in glob.glob(os.path.join(REC, "cmap-resources", d, "CMap", "*")):
            todos[os.path.basename(r)] = cmap(r)
    ind, cuerpo = b"", b""
    for n in sorted(todos):
        z = zlib.compress(todos[n], 9)
        ind += bytes([len(n)]) + n.encode() + struct.pack(">II", len(cuerpo), len(z))
        cuerpo += z
    ind = struct.pack(">II", len(todos), len(ind)) + ind
    open(os.path.join(SAL, "cmaps.bin"), "wb").write(ind + cuerpo)
    print("cmaps.bin", len(ind + cuerpo), len(todos))


def nombres():
    ls = []
    for n, u in sorted(agl.LEGACY_AGL2UV.items() if hasattr(agl, "LEGACY_AGL2UV") else agl.AGL2UV.items()):
        u = u if isinstance(u, (tuple, list)) else (u,)
        ls.append("%s %s" % (n, "%X" % u[0]))
    hay = {l.split()[0] for l in ls}
    for n, u in sorted(agl.AGL2UV.items()):
        if n not in hay:
            ls.append("%s %X" % (n, u if isinstance(u, int) else u[0]))
    ls.sort()
    t = "\n".join(ls)
    open(os.path.join(SAL, "glifos.txt.z"), "wb").write(zlib.compress(t.encode(), 9))
    print("glifos", len(ls))


def codificaciones():
    win = []
    for i in range(256):
        try:
            u = ord(bytes([i]).decode("cp1252"))
        except UnicodeDecodeError:
            u = 0x2022
        win.append(".notdef" if i < 32 else agl.UV2AGL.get(u, ".notdef"))
    win[0x7F] = "bullet"
    win[0xB2], win[0xB3], win[0xB9] = "twosuperior", "threesuperior", "onesuperior"
    win[0xA0], win[0xAD] = "space", "hyphen"
    mac = list(MacRoman.MacRoman)
    mac = [n if n not in ("nbspace", "uni00A0") else "space" for n in mac]
    std = list(StandardEncoding.StandardEncoding)
    out = []
    mac[:32], mac[127] = [".notdef"] * 32, ".notdef"
    for nom, v in (("std", std), ("win", win), ("mac", mac)):
        assert len(v) == 256, (nom, len(v))
        out.append(" ".join(n if n else ".notdef" for n in v))
    # Symbol y ZapfDingbats: la tabla de la norma, que en pdf.js está ya escrita como lista
    w = open(os.path.join(REC, "npmpdf/package/build/pdf.worker.mjs"), encoding="utf8").read()
    for n in ("SymbolSetEncoding", "ZapfDingbatsEncoding"):
        v = re.findall(r'"([^"]*)"', re.search("const %s = \\[(.*?)\\];" % n, w, re.S).group(1))
        assert len(v) == 256
        out.append(" ".join(x or ".notdef" for x in v))
    from fontTools.cffLib import cffExpertSubsetStrings, cffIExpertStrings, cffStandardStrings
    out.append(" ".join(cffStandardStrings))
    # orden estándar de los glifos de Macintosh, para la tabla post
    from fontTools.ttLib.standardGlyphOrder import standardGlyphOrder
    out.append(" ".join(standardGlyphOrder))
    for n in ("ExpertEncoding", "MacExpertEncoding"):
        v = re.findall(r'"([^"]*)"', re.search("const %s = \\[(.*?)\\];" % n, w, re.S).group(1))
        assert len(v) == 256
        out.append(" ".join(x or ".notdef" for x in v))
    out.append(" ".join(cffIExpertStrings))
    out.append(" ".join(cffExpertSubsetStrings))
    open(os.path.join(SAL, "codificaciones.txt"), "w").write("\n".join(out))


def fuentes():
    uni = [*range(0x20, 0x7F), *range(0xA0, 0x180), 0x192, 0x1FC, 0x1FD, 0x1FE, 0x1FF, 0x218, 0x219, 0x21A, 0x21B, 0x2C6, 0x2C7, 0x2C9,
           *range(0x2D8, 0x2DE), *range(0x384, 0x3CF), *range(0x400, 0x460), 0x490, 0x491, *range(0x2010, 0x2028), 0x2030, 0x2032, 0x2033, 0x2039, 0x203A,
           0x203C, 0x203E, 0x2044, 0x207F, 0x20AC, 0x2116, 0x2122, 0x2126, 0x212E, 0x2190, 0x2191, 0x2192, 0x2193, 0x2202, 0x2206, 0x220F, 0x2211,
           0x2212, 0x2215, 0x2219, 0x221A, 0x221E, 0x2229, 0x222B, 0x2248, 0x2260, 0x2261, 0x2264, 0x2265, 0x25A0, 0x25A1, 0x25CA, 0x25CB, 0x25CF,
           0xF001, 0xF002, 0xFB01, 0xFB02]
    for fam, sal in (("Sans", "Sans"), ("Serif", "Serif"), ("Mono", "Mono")):
        for est, e2 in (("Regular", ""), ("Bold", "B"), ("Italic", "I"), ("BoldItalic", "BI")):
            f = TTFont("%s/Liberation%s-%s.ttf" % (LIB, fam, est))
            o = subset.Options()
            o.hinting = False
            o.layout_features = []
            o.glyph_names = True
            o.notdef_outline = True
            o.drop_tables += ["GSUB", "GPOS", "GDEF", "DSIG", "FFTM", "gasp", "kern"]
            s = subset.Subsetter(o)
            s.populate(unicodes=uni)
            s.subset(f)
            # la licencia OFL reserva el nombre «Liberation» para la original
            for r in f["name"].names:
                r.string = r.toUnicode().replace("Liberation", "Folium").replace("LIBERATION", "FOLIUM") if r.nameID in (1, 3, 4, 6, 16) else r.toUnicode()
            b = io.BytesIO()
            f.save(b)
            z = zlib.compress(b.getvalue(), 9)
            open(os.path.join(SAL, "Folium%s%s.ttf.z" % (sal, e2)), "wb").write(z)
            print("Folium%s%s" % (sal, e2), len(b.getvalue()), len(z))
    for f in ("FoxitSymbol", "FoxitDingbats"):
        d = open(os.path.join(REC, "npmpdf/package/standard_fonts", f + ".pfb"), "rb").read()
        open(os.path.join(SAL, f + ".cff"), "wb").write(d)


def cmyk():
    """De CMYK a RGB sin perfil: 9 niveles de cada tinta, tomados de PDFium (cuya tabla es la de siempre, SWOP)."""
    import pypdfium2 as pf
    n, t = 9, 4
    lado = n * n * t
    c = []
    for i in range(n**4):
        q = [i // n**j % n / (n - 1) for j in (3, 2, 1, 0)]
        c.append("%g %g %g %g k %d %d %d %d re f" % (*q, i % (n * n) * t, lado - (i // (n * n) + 1) * t, t, t))
    c = zlib.compress("\n".join(c).encode())
    o = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>", b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 %d %d]/Contents 4 0 R>>" % (lado, lado),
         b"<</Length %d/Filter/FlateDecode>>stream\n%s\nendstream" % (len(c), c)]
    b, pos = b"%PDF-1.4\n", []
    for i, x in enumerate(o):
        pos.append(len(b))
        b += b"%d 0 obj\n%s\nendobj\n" % (i + 1, x)
    x = len(b)
    b += b"xref\n0 5\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % p for p in pos) + b"trailer<</Size 5/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF" % x
    a = pf.PdfDocument(b)[0].render(scale=1).to_numpy()[t // 2::t, t // 2::t, :3][:, :, ::-1]
    assert a.shape == (n * n, n * n, 3)
    # por canales y en diferencias, que se comprime mejor
    z = zlib.compress(a.tobytes(), 9)
    open(os.path.join(SAL, "cmyk.bin.z"), "wb").write(z)
    print("cmyk", len(z), a[0, 0], a[-1, -1])


if len(sys.argv) > 2:
    globals()[sys.argv[2]]()
    sys.exit()
cmaps()
cmyk()
nombres()
codificaciones()
fuentes()
