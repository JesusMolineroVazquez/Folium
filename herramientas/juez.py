"""Dibuja la primera página con MuPDF o PDFium, para compararla: juez.py {mupdf|pdfium} FICHERO LADO [PÁGINA]"""
import sys

j, f, lado = sys.argv[1], sys.argv[2], int(sys.argv[3])
pag = int(sys.argv[4]) - 1 if len(sys.argv) > 4 else 0
if j == "mupdf":
    import fitz
    fitz.TOOLS.mupdf_display_errors(False)
    p = fitz.open(f)[pag]
    k = lado / max(p.rect.width, p.rect.height)
    w, h = max(1, int(p.rect.width * k + 0.5)), max(1, int(p.rect.height * k + 0.5))
    x = p.get_pixmap(matrix=fitz.Matrix(w / p.rect.width, h / p.rect.height), alpha=False)
    w, h, b = x.width, x.height, x.samples
    assert x.stride == w * 3
else:
    import pypdfium2 as pdfium
    p = pdfium.PdfDocument(f)[pag]
    w, h = p.get_size()
    x = p.render(scale=lado / max(w, h), may_draw_forms=False).to_numpy()
    b = x[:, :, 2::-1].tobytes() if x.shape[2] >= 3 else x.repeat(3, 2).tobytes()
    h, w = x.shape[:2]
sys.stdout.buffer.write(b"%d %d\n" % (w, h) + b)
