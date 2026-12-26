"""Compara los avisos de Rust con los de Python: las órdenes de dibujo una por una, los píxeles y el texto."""

from datetime import datetime, timezone
from hashlib import sha256
from io import BytesIO
from itertools import product
import json
from multiprocessing import Pool
from pathlib import Path
import re
import subprocess
import sys
from tempfile import mkdtemp
from time import perf_counter

from PIL import Image, ImageChops, ImageDraw
import pypdfium2 as pdfium
from pyhanko.pdf_utils.reader import PdfFileReader

sys.path[:0] = ["/src"]
from aviso_dibujo import DIBUJOS, dibujar_aviso  # noqa: E402
from aviso_pdf import ZONA, DatosAviso, Diseno  # noqa: E402
from aviso_personal import cargar_aviso_personal  # noqa: E402
from firma_propia import FirmaPropia, preparar_imagen  # noqa: E402

CARPETA = Path(mkdtemp())
PALETA = dict(papel="#101820", cuadricula="#203040", texto="#ffffff", tenue="#a0b0c0", via="#405060", halo="#304050")
PERFIL = {"version": 1, "nombre": "De prueba", "claro": PALETA | {"papel": "#f0f4f8", "texto": "#101820"}, "oscuro": PALETA,
          "acento": "#e0a030", "tinta_marca": "#101820", "contorno": "#081018",
          "marca": [[[50, 50], [400, 60], [225.5, 400]], [[200, 150], [250, 150], [225, 200]]]}
PERSONAS = [("Andrea Morales Vega", "0-0000-0000", "Cédula"), ("José Ángel Núñez  Güell de la O", "9-9999-9999", "Cédula"),
            ("Zoë Officer", "155800000000", "DIMEX"), ("Madonna", "X1", "Identificación")]
RAZON = "Estoy aprobando este documento"
HORAS = [None, 1796326328, 1772366400, 1782446399]


def foto(tamano, fondo, formato):
    lienzo = Image.new("RGBA", tamano, fondo)
    ancho, alto = tamano
    puntos = [(ancho * x, alto * y) for x, y in ((.1, .7), (.3, .2), (.35, .8), (.6, .3), (.9, .6))]
    ImageDraw.Draw(lienzo).line(puntos, fill=(20, 30, 120, 255), width=ancho // 90, joint="curve")
    salida = BytesIO()
    (lienzo.convert("RGB") if formato == "JPEG" else lienzo).save(salida, formato, quality=92)
    return salida.getvalue()


def pedido(estilo, formato, n, movil=False, razon="", rotacion=0, **extra):
    nombre, identificacion, tipo = PERSONAS[n % len(PERSONAS)]
    segundos = HORAS[n % len(HORAS)] if movil else HORAS[1 + n % 3]
    return dict(estilo=estilo, formato=formato, nombre=nombre, identificacion=identificacion, tipo=tipo, movil=movil,
                segundos=segundos, razon=razon, rotacion=rotacion, huella=list(sha256(f"doc {n}".encode()).digest()),
                muestra=n % 5 == 0, claro=n % 2 == 0, perfil=PERFIL, **extra)


def con_python(p, personal, firma):
    hora = p["segundos"] and datetime.fromtimestamp(p["segundos"], timezone.utc).astimezone(ZONA)
    datos = DatosAviso(p["nombre"], p["identificacion"], p["tipo"], bytes(p["huella"]), instante=None if p["movil"] else hora,
                       solicitud=hora if p["movil"] else None, razon=p["razon"] or None, muestra=p["muestra"])
    diseno = Diseno(p["estilo"], p["formato"], "claro" if p["claro"] else "oscuro", True, personal,
                    firma.con_ajustes(p.get("ajustes", {})))
    return dibujar_aviso(diseno, datos, p["rotacion"])


def cmap(fuente):
    texto = fuente["/ToUnicode"].data.decode("ascii")
    salida = {}
    for desde, hasta, destinos in re.findall(r"<(\w{4})> <(\w{4})> \[([^]]*)\]", texto):
        for i, d in enumerate(re.findall(r"<(\w+)>", destinos)):
            salida[f"{int(desde, 16) + i:04x}"] = d
    return salida | {a: b for a, b in re.findall(r"^<(\w{4})> <(\w+)>$", texto, re.M)}


def ordenes(pdf):
    """El contenido con el texto en lugar de los códigos de glifo, que cada versión numera a su manera."""
    pagina = PdfFileReader(BytesIO(pdf)).root["/Pages"]["/Kids"][0]
    recursos = pagina["/Resources"]
    dibujo = pagina["/Contents"]
    if "/Aviso" in recursos.get("/XObject", {}):
        dibujo = recursos["/XObject"]["/Aviso"]
        recursos = dibujo["/Resources"]
    mapas = {nombre[1:]: cmap(recursos["/Font"][nombre]) for nombre in recursos["/Font"]}
    lineas = []
    # pyHanko además envuelve cada texto en un /Span con el texto original.
    contenido = re.sub(rb"/Span <<\s*/ActualText .*?>> BDC (.*?) EMC", rb"\1", dibujo.data, flags=re.S)
    for linea in contenido.decode("latin1").splitlines():
        if fuente := re.search(r"BT /(\S+) ", linea):
            mapa = mapas[fuente[1]]
            linea = re.sub(r"<(\w*)>", lambda m: "(" + "".join(
                chr(int(c, 16)) for g in re.findall("....", m[1]) for c in re.findall("....", mapa.get(g, "fffd"))) + ")", linea)
            linea = re.sub(r" \S+ 0 Td ET Q$", " ET Q", linea)  # pyHanko mueve el cursor antes de cerrar.
        lineas.append(linea)
    return lineas


def parecidas(una, otra):
    """Iguales, salvo diferencias de redondeo de una milésima de punto."""
    a, b = una.split(" "), otra.split(" ")
    if len(a) != len(b):
        return False
    for x, y in zip(a, b):
        if x != y:
            try:
                if abs(float(x) - float(y)) > 0.0011:
                    return False
            except ValueError:
                return False
    return True


def imagen(pdf):
    with pdfium.PdfDocument(pdf) as documento:
        pagina = documento[0]
        vista = pagina.render(scale=3, fill_color=(255, 255, 255, 0), maybe_alpha=True).to_pil().convert("RGBA")
        return vista, pagina.get_textpage().get_text_range()


def preparar(*recursos):
    global PERSONALES
    PERSONALES = recursos


def comparar(i, p):
    inicio = perf_counter()
    esperado = con_python(p, *PERSONALES)
    tiempo = perf_counter() - inicio
    obtenido = (CARPETA / f"{i}.pdf").read_bytes()
    caso = " ".join(str(p[k]) for k in ("estilo", "formato", "nombre", "movil", "rotacion"))
    a, b = ordenes(esperado), ordenes(obtenido)
    malas = [(x, y) for x, y in zip(a, b) if x != y and not parecidas(x, y)]
    (va, ta), (vb, tb) = imagen(esperado), imagen(obtenido)
    pixel = 255 if va.size != vb.size else max(m for _, m in ImageChops.difference(va, vb).getextrema())
    fallo = None
    if len(a) != len(b) or malas or pixel > 8 or ta != tb:
        fallo = (caso, f"{len(a)}/{len(b)} órdenes", malas[:2], f"píxel {pixel}", "texto igual" if ta == tb else "TEXTO DISTINTO")
    return dict(fallo=fallo, distintas=sum(x != y for x, y in zip(a, b)), total=len(a), tiempo=tiempo, pixel=pixel,
                bytes=(len(esperado), len(obtenido)))


def main():
    fotos = {"firma-png": foto((1800, 700), (0, 0, 0, 0), "PNG"), "firma-jpg": foto((5000, 2200), (250, 249, 245, 255), "JPEG")}
    for nombre, contenido in fotos.items():
        (CARPETA / nombre).write_bytes(contenido)
    (CARPETA / "firma-python.png").write_bytes(preparar_imagen(fotos["firma-png"]))
    (CARPETA / "perfil.json").write_text(json.dumps(PERFIL))
    personal = cargar_aviso_personal(CARPETA / "perfil.json")
    firma = FirmaPropia((CARPETA / "firma-python.png").read_bytes())

    formatos = ("estandar", "franja", "cuadro")
    pedidos = []
    for estilo, formato in product([*DIBUJOS, "personalizado", "mifirma"], formatos):
        for movil in (False, True):
            for n in range(4):
                pedidos.append(pedido(estilo, formato, n + 4 * movil, movil, "" if movil or n % 2 else RAZON))
    pedidos += [pedido(e, f, 1, rotacion=r) for (e, f), r in zip(product(DIBUJOS, formatos), (90, 180, 270) * 12)]
    pedidos += [pedido("mifirma", f, 2, ajustes=dict(distribucion=d, tamano=t, horizontal=h, vertical=1 - h))
                for f, d, t, h in product(formatos, ("arriba", "izquierda"), (0.5, 0.8), (0, 0.33, 1))]
    # Muchos documentos distintos en los diseños que dependen de la huella.
    pedidos += [pedido(e, "estandar", n) for e, n in product(("mandelbrot", "mosaico", "pulso", "cielo"), range(20, 45))]
    for i, p in enumerate(pedidos[-100:]):
        p["segundos"] = 1767225600 + i * 313337
    # Y muchas personas en los que dependen de la identificación.
    for e, n in product(("julia", "roseta", "helecho", "carreta", "sello"), range(20)):
        pedidos.append(pedido(e, formatos[n % 3], n) | {"identificacion": f"1-{n:04}-0000"})
    (CARPETA / "pedidos.json").write_text(json.dumps(pedidos))
    if subprocess.run([f"/salida/debug/examples/avisos", CARPETA]).returncode:
        sys.exit("✘ el programa de Rust falló")

    with Pool(4, initializer=preparar, initargs=(personal, firma)) as procesos:
        resultados = procesos.starmap(comparar, enumerate(pedidos), chunksize=8)
    fallos = [r["fallo"] for r in resultados if r["fallo"]]
    distintas, total, tiempo = (sum(r[k] for r in resultados) for k in ("distintas", "total", "tiempo"))
    peor, tamanos = max(r["pixel"] for r in resultados), [sum(r["bytes"][i] for r in resultados) for i in (0, 1)]
    for f in fallos[:12]:
        print("✘", *f)
    print(f"{len(pedidos) - len(fallos)}/{len(pedidos)} avisos iguales. {distintas} de {total} órdenes difieren en 0,001 pt. "
          f"Mayor diferencia de un píxel: {peor}/255. Python: {tiempo * 1000:.0f} ms. "
          f"Tamaño medio: {tamanos[0] // len(pedidos) // 1024} KB y {tamanos[1] // len(pedidos) // 1024} KB.")

    for nombre, contenido in fotos.items():
        a = Image.open(BytesIO(preparar_imagen(contenido))).convert("RGBA")
        b = Image.open(CARPETA / f"{nombre}-rust.png").convert("RGBA")
        if max(abs(a.width - b.width), abs(a.height - b.height)) > 1:
            fallos.append(nombre)
            print("✘", nombre, a.size, b.size)
            continue
        dif = ImageChops.difference(a, b.resize(a.size) if a.size != b.size else b).convert("RGB").convert("L").histogram()
        media = sum(i * n for i, n in enumerate(dif)) / sum(dif)
        print(f"{'✔' if media < 0.5 else '✘'} {nombre}: {a.size} y {b.size}, diferencia media {media:.3f}/255")
        if media >= 0.5:
            fallos.append(nombre)
    sys.exit(bool(fallos))


if __name__ == "__main__":
    main()
