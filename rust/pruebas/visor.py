"""El visor en Rust tiene que mostrar las páginas igual que pypdfium2: mismas medidas y mismos píxeles."""
from io import BytesIO
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from PIL import Image, ImageChops
import pypdfium2 as pdfium
import pypdfium2_raw

sys.path.insert(0, "/src")
from pyhanko.pdf_utils import generic, writer
from pyhanko.pdf_utils.generic import pdf_name as N

BIBLIOTECA = next(Path(pypdfium2_raw.__file__).parent.glob("libpdfium.*"))
fallos = 0


def muestra(giro=0, caja=(0, 0, 612, 792), campo=False, nota=False, paginas=1, etiquetas=False, clave=None):
    w = writer.PdfFileWriter()
    for n in range(paginas):
        dibujo = b"0.9 0.3 0.1 rg 40 40 200 90 re f 0 0 0 RG 3 w 60 300 m 300 700 l S BT /F 40 Tf 60 500 Td (P%d) Tj ET" % n
        fuente = generic.DictionaryObject({N("/Type"): N("/Font"), N("/Subtype"): N("/Type1"), N("/BaseFont"): N("/Helvetica")})
        recursos = generic.DictionaryObject({N("/Font"): generic.DictionaryObject({N("/F"): fuente})})
        pagina = writer.PageObject(contents=w.add_object(generic.StreamObject(stream_data=dibujo)),
                                   media_box=caja, resources=recursos)
        if giro:
            pagina["/Rotate"] = generic.NumberObject(giro)
        ref = w.insert_page(pagina)
        anotaciones = generic.ArrayObject()
        for hay, tipo, extra in [(nota, "/Square", {"/IC": generic.ArrayObject([generic.FloatObject(v) for v in (0, 0, 1)])}),
                                 (campo, "/Widget", {"/FT": N("/Tx"), "/T": generic.pdf_string(f"c{n}")})]:
            if not hay:
                continue
            forma = generic.StreamObject({N("/Type"): N("/XObject"), N("/Subtype"): N("/Form"), N("/BBox"): generic.ArrayObject(
                [generic.NumberObject(v) for v in (0, 0, 100, 40)])}, stream_data=b"0 0.6 0.2 rg 0 0 100 40 re f")
            anotacion = generic.DictionaryObject({
                N("/Type"): N("/Annot"), N("/Subtype"): N(tipo), N("/F"): generic.NumberObject(4),
                N("/Rect"): generic.ArrayObject([generic.NumberObject(v) for v in (300, 100, 400, 140)]),
                N("/AP"): generic.DictionaryObject({N("/N"): w.add_object(forma)}),
                **{N(k): v for k, v in extra.items()}})
            anotaciones.append(w.add_object(anotacion))
        if anotaciones:
            ref.get_object()["/Annots"] = anotaciones
        if campo:
            w.root["/AcroForm"] = generic.DictionaryObject({N("/Fields"): generic.ArrayObject([anotaciones[-1]])})
    if etiquetas:
        w.root["/MarkInfo"] = generic.DictionaryObject({N("/Marked"): generic.BooleanObject(True)})
    if clave:
        w.encrypt(clave, clave)
    salida = BytesIO()
    w.write(salida)
    return salida.getvalue()


CASOS = {
    "simple": dict(), "tres paginas": dict(paginas=3), "etiquetado": dict(etiquetas=True),
    **{f"girado {g}": dict(giro=g, nota=True) for g in (90, 180, 270)},
    "caja corrida": dict(caja=(-20, 30, 500, 421.5)), "con campo": dict(campo=True), "con nota": dict(nota=True),
    "enorme": dict(caja=(0, 0, 9000, 300)),
}


def comprobar(nombre, bien, detalle=""):
    global fallos
    fallos += not bien
    print("✔" if bien else "✘", nombre, "" if bien else detalle)


def esperado(contenido, escala, transparente):
    with pdfium.PdfDocument(contenido) as d:
        if d.get_formtype() == pdfium.raw.FORMTYPE_ACRO_FORM:
            d.init_forms()
        etiquetas = bool(pdfium.raw.FPDFCatalog_IsTagged(d.raw))
        paginas = []
        for i in range(len(d)):
            pagina = d[i]
            ancho, alto = pagina.get_size()
            e = min(escala, 5000 / max(ancho, alto))
            mapa = (pagina.render(scale=e, fill_color=(255, 255, 255, 0), force_bitmap_format=pdfium.raw.FPDFBitmap_BGRA)
                    if transparente else pagina.render(scale=e, force_bitmap_format=pdfium.raw.FPDFBitmap_BGR))
            paginas.append((ancho, alto, mapa.to_pil().convert("RGBA" if transparente else "RGB")))
        return etiquetas, paginas


with TemporaryDirectory() as t:
    visor = subprocess.Popen(["/salida/debug/examples/visor", BIBLIOTECA, t], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def pedir(contenido, escala, tipo):
        (Path(t) / "x.pdf").write_bytes(contenido)
        print(f"{t}/x.pdf {escala} {tipo}", file=visor.stdin, flush=True)
        return visor.stdout.readline().strip().split("|")

    for nombre, opciones in CASOS.items():
        contenido = muestra(**opciones)
        for escala, tipo in [(1, "p"), (1.37, "p"), (0.115, "p"), (2.25, "t")]:
            etiquetas, paginas = esperado(contenido, escala, tipo == "t")
            r = pedir(contenido, escala, tipo)
            bien, detalle = r == ["abierto", str(len(paginas)), str(etiquetas).lower()], [r]
            for ancho, alto, imagen in paginas:
                a, b, w, h, archivo = visor.stdout.readline().strip().split("|")
                datos = Path(archivo).read_bytes()
                iguales = (int(w), int(h)) == imagen.size and datos == imagen.tobytes()
                if not iguales or abs(float(a) - ancho) + abs(float(b) - alto) > 1e-3:
                    bien = False
                    detalle.append((a, b, ancho, alto, w, h, imagen.size, len(datos), len(imagen.tobytes())))
            comprobar(f"{nombre}, {tipo} a {escala}", bien, detalle)
    comprobar("los campos se ven", esperado(muestra(campo=True), 1, False)[1][0][2].getpixel((350, 792 - 120)) != (255, 255, 255))
    for nombre, contenido, texto in [("con contraseña", muestra(clave="hola"), "contraseña"), ("dañado", b"%PDF-1.7 nada", "dañado"),
                                     ("vacío", b"", "")]:
        r = pedir(contenido, 1, "p")
        comprobar(f"rechaza {nombre}", r[0] == "error" and texto in r[1], r)
    visor.stdin.close()
    comprobar("cierra bien", visor.wait() == 0)

print("\nTodo bien" if not fallos else f"\n{fallos} con fallos")
sys.exit(bool(fallos))
