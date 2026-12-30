"""Prepara copias para GAUDI y comprueba respuestas simuladas. La versión en Python tiene que dar el mismo veredicto."""

from datetime import datetime, timedelta
from io import BytesIO
import json
import logging
from pathlib import Path
import re
import subprocess
from unittest.mock import patch

from asn1crypto import crl, keys, ocsp as aocsp, pem
from cryptography.hazmat.primitives import serialization as ser
from PIL import ImageChops
import pypdfium2 as pdfium
from pyhanko.pdf_utils import generic as g
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign import signers
from pyhanko.sign.fields import SigFieldSpec, SigSeedSubFilter, append_signature_field
from pyhanko.sign.signers.pdf_signer import PdfTimeStamper
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko.sign.validation.dss import DocumentSecurityStore
from pyhanko_certvalidator.registry import SimpleCertificateStore

import comun
from comun import (
    AHORA, RAIZ_REPO, SALIDA, T, Autoridad, caso, certificado, con_anotacion, con_formulario, con_metadatos, emisora, girado,
    guardar_pdf, modo, muestras, otra_raiz, pdf_de_prueba, politica, qpdf, raiz, responder, sellador, terminar, ver,
)
from aviso_pdf import ZONA, Diseno, Recuadro, exportar_aviso, huella_documento
import firma_movil
from firma_movil import FirmaMovilPendiente, IdentidadMovil, SesionMovil, preparar_para_gaudi, verificar_respuesta_gaudi
from firmar_pdf import _tabla_con_huecos

logging.disable(logging.CRITICAL)  # pyHanko anota cada rechazo, y acá se esperan.
n, dic, lista, num = g.pdf_name, g.DictionaryObject, g.ArrayObject, g.NumberObject
YO = IdentidadMovil("Andrea Muñoz Vega", "1-0123-0456", "Cédula")
# El teléfono no usa el token: su llave la guarda la autoridad.
movil = comun.persona = Autoridad("ANDREA MUÑOZ VEGA (FIRMA)", emisora, ocsp_url=True, firma=True, serie="CPF-01-0123-0456")
ajeno = Autoridad("LUIS MORA ROJAS (FIRMA)", emisora, ocsp_url=True, firma=True, serie="CPF-01-0999-0456")
sin_uso = Autoridad("ANDREA MUÑOZ VEGA (AUTENTICACION)", emisora, ocsp_url=True, serie="CPF-01-0123-0456")


def motor(pedidos):
    (T / "pedidos.json").write_text(json.dumps(pedidos, default=str))
    subprocess.run(["/salida/debug/examples/gaudi", T], check=True)
    return json.loads((T / "respuestas.json").read_bytes())


def quien(identidad):
    return {"nombre": identidad.nombre, "identificacion": identidad.identificacion, "tipo": identidad.tipo}


# --- La copia preparada ---

def con_contenido(contenido, recursos=b"", paginas=1):
    """Páginas que heredan los recursos y comparten el contenido, que puede dejar estados gráficos abiertos."""
    hijas = b" ".join(b"%d 0 R" % (4 + i) for i in range(paginas))
    objetos = [b"<< /Type /Catalog /Pages 2 0 R >>",
               b"<< /Type /Pages /Kids [%s] /Count %d /MediaBox [0 0 612 792] /Resources << %s >> >>" % (hijas, paginas, recursos),
               b"<< /Length %d >>\nstream\n%s\nendstream" % (len(contenido), contenido),
               *[b"<< /Type /Page /Parent 2 0 R /Contents 3 0 R >>"] * paginas]
    pdf, tabla = b"%PDF-1.4\n", b"0000000000 65535 f \n"
    for numero, cuerpo in enumerate(objetos, 1):
        tabla += b"%010d 00000 n \n" % len(pdf)
        pdf += b"%d 0 obj\n" % numero + cuerpo + b"\nendobj\n"
    total = len(objetos) + 1
    return pdf + b"xref\n0 %d\n%strailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (total, tabla, total, len(pdf))


def etiquetado():
    """Como los que genera Word: un /Document con párrafos y el árbol que va de la página a sus etiquetas."""
    e = IncrementalPdfFileWriter(BytesIO(con_contenido(b"/P << /MCID 0 >> BDC 0.2 0.4 0.8 rg 60 300 99 99 re f EMC")))
    pagina, _ = e.find_page_for_modification(0)
    raiz_, documento, parrafo = (e.allocate_placeholder() for _ in range(3))
    e.add_object(dic({n("/Type"): n("/StructElem"), n("/S"): n("/P"), n("/P"): documento, n("/Pg"): pagina,
                      n("/K"): lista([num(0)])}), idnum=parrafo.idnum)
    e.add_object(dic({n("/Type"): n("/StructElem"), n("/S"): n("/Document"), n("/P"): raiz_, n("/K"): lista([parrafo])}),
                 idnum=documento.idnum)
    e.add_object(dic({
        n("/Type"): n("/StructTreeRoot"), n("/K"): lista([documento]), n("/ParentTreeNextKey"): num(1),
        n("/ParentTree"): e.add_object(dic({n("/Nums"): lista([num(0), e.add_object(lista([parrafo]))])}))}), idnum=raiz_.idnum)
    e.root["/StructTreeRoot"] = raiz_
    e.root["/MarkInfo"] = dic({n("/Marked"): g.BooleanObject(True)})
    e.update_root()
    hoja = pagina.get_object()
    hoja["/StructParents"], hoja["/Tabs"] = num(0), n("/S")
    e.mark_update(pagina)
    return guardar_pdf(e)


def comprobar_copia(original, copia, python, pagina, sin_etiquetas):
    lector, referencia = PdfFileReader(BytesIO(copia)), PdfFileReader(BytesIO(python))
    assert copia.count(b"%%EOF") == 1 and lector.xrefs.total_revisions == 1, "tiene más de una revisión"
    assert not _tabla_con_huecos(lector), "la tabla quedó con huecos"
    assert not lector.embedded_signatures
    raices = [x.root for x in (lector, referencia)]
    assert ("/StructTreeRoot" in raices[0]) == ("/StructTreeRoot" in raices[1]), "las etiquetas no son las esperadas"
    hojas = [x.find_page_for_modification(pagina)[0].get_object() for x in (lector, referencia)]
    if sin_etiquetas:
        assert not {"/StructParents", "/Tabs"} & set(hojas[0]) and "/MarkInfo" not in raices[0]
    enlaces = [h["/Annots"][-1].get_object() for h in hojas]
    # PDFium guarda las medidas con menos precisión.
    rectas = [[float(v) for v in e["/Rect"]] for e in enlaces]
    assert all(abs(a - b) < 0.02 for a, b in zip(*rectas)), f"el enlace está corrido: {rectas}"
    assert {k: v for k, v in enlaces[0].items() if k != "/Rect"} == {k: v for k, v in enlaces[1].items() if k != "/Rect"}
    assert len(hojas[0]["/Annots"]) == len(hojas[1]["/Annots"])
    productor = [str(x.trailer["/Info"].get("/Producer")) for x in (lector, PdfFileReader(BytesIO(original), strict=False))
                 if "/Info" in x.trailer]
    # Con metadatos XMP no se toca, para que los dos sigan diciendo lo mismo.
    assert productor[0] == (productor[-1] if "/Metadata" in lector.root else "eSign"), productor
    for i in range(int(lector.root["/Pages"]["/Count"])):
        rust, esperada = ver(copia, i), ver(python, i)
        if i != pagina:
            assert rust.tobytes() == ver(original, i).tobytes(), f"cambió la página {i + 1}"
            continue
        assert rust.tobytes() != ver(original, i).tobytes(), "no se ve el aviso"
        histograma = ImageChops.difference(esperada, rust).convert("L").histogram()
        distintos = sum(histograma[40:]) / sum(histograma)
        if distintos > 0.002:
            SALIDA.mkdir(exist_ok=True)
            esperada.save(SALIDA / "esperada.png"), rust.save(SALIDA / "obtenida.png")
        assert distintos <= 0.002, f"no quedó como en Python: {distintos:.2%} de los píxeles"
    textos = []
    for contenido in (copia, python):
        with pdfium.PdfDocument(contenido) as doc:
            textos.append(re.sub(r"\s+", "", doc[pagina].get_textpage().get_text_range()))
    assert textos[0] == textos[1], "el texto seleccionable es otro"
    (T / "q.pdf").write_bytes(copia)
    revision = subprocess.run(["qpdf", "--check", T / "q.pdf"], capture_output=True, text=True)
    assert revision.returncode == 0, revision.stdout + revision.stderr


def casos_de_preparacion():
    for nombre, contenido in muestras():
        yield nombre, contenido, 0, "roseta", "estandar", (36, 36, 1), False
    donde = (70, 110, 0.8)
    for giro, (estilo, formato) in zip((0, 90, 180, 270, -90), (
            ("linea", "estandar"), ("carreta", "estandar"), ("sello", "cuadro"), ("cielo", "franja"), ("pulso", "cuadro"))):
        yield f"página girada {giro}°", girado(giro), 1, estilo, formato, donde, False
        yield f"girada {giro}° y recortada", girado(giro, "[-20 10 592 802]", "/CropBox [30 50 500 700]"), 1, estilo, formato, \
            donde, False
    for nombre, contenido in {
            "deja un q abierto con otra escala": b"q 0.5 0 0 0.5 90 90 cm 1 0 0 rg 0 0 99 99 re f",
            "cierra un Q de más": b"0 1 0 rg 9 9 99 99 re f Q 0 0 1 rg 200 200 50 50 re f",
            "termina sin espacio": b"q 1 0 0 rg 60 60 99 99 re f Q",
            "página vacía": b""}.items():
        yield nombre, con_contenido(contenido), 0, "dial", "estandar", (36, 600, 1), False
    recursos = b"/ExtGState << /G << /ca 0.5 >> >> /XObject << /eSign0 << >> >>"
    yield "recursos heredados y contenido compartido", con_contenido(b"/G gs 1 0 0 rg 60 60 400 700 re f", recursos, 3), 1, \
        "mosaico", "estandar", (36, 36, 1), False
    yield "con metadatos XMP", con_metadatos(pdf_de_prueba(con_hueco=False)), 0, "trazo", "franja", (36, 36, 1), False
    yield "con huecos", pdf_de_prueba(con_hueco=True), 0, "helecho", "estandar", (36, 36, 1), False
    for sin_etiquetas in (False, True):
        yield f"PDF accesible, {'sin' if sin_etiquetas else 'con'} etiquetas", etiquetado(), 0, "roseta", "estandar", \
            (36, 36, 1), sin_etiquetas


INSTANTE = datetime(2026, 12, 26, 15, 4, 5, tzinfo=ZONA)


def preparar_todos():
    pedidos, casos = [], list(casos_de_preparacion())
    for i, (_, contenido, pagina, estilo, formato, (x, y, escala), sin_etiquetas) in enumerate(casos):
        (T / f"original-{i}.pdf").write_bytes(contenido)
        with pdfium.PdfDocument(contenido) as doc:
            r = Recuadro.ubicar(formato, x, y, escala, doc[pagina].get_size())
        pedidos.append(dict(quien(YO), original=T / f"original-{i}.pdf", preparado=T / f"copia-{i}.pdf", pagina=pagina,
                            estilo=estilo, formato=formato, x=r.x, y=r.y, ancho=r.ancho, alto=r.alto,
                            sin_etiquetas=sin_etiquetas, instante=int(INSTANTE.timestamp())))
    for i, (c, p, r) in enumerate(zip(casos, pedidos, motor(pedidos))):
        def probar():
            assert "lista" in r, r
            with patch("firma_movil.datetime", wraps=datetime) as reloj:
                reloj.now.return_value = INSTANTE
                python = preparar_para_gaudi(
                    c[1], c[2], Recuadro(p["x"], p["y"], p["ancho"], p["alto"]), Diseno(c[3], c[4]), YO, carpeta=T / "py",
                    compatibilidad_acrobat=c[6]).contenido
            comprobar_copia(c[1], (T / f"copia-{i}.pdf").read_bytes(), python, c[2], c[6])
        caso(f"prepara: {c[0]}", probar)


def repetidos():
    """El aviso en varios lugares: cada página tiene que quedar como si Python los hubiera dibujado uno por uno."""
    for nombre, contenido, sitios in (
            ("en otra página", girado(0), [(0, "estandar", 36, 36, 1), (2, "estandar", 200, 500, 1)]),
            ("en la misma página", pdf_de_prueba(con_hueco=False), [(0, "estandar", 36, 36, 1), (0, "estandar", 36, 300, 1)]),
            ("con otros formatos", girado(90), [(1, "franja", 70, 110, 0.8), (1, "cuadro", 300, 300, 1), (0, "cuadro", 60, 60, 1.5)]),
            ("en un PDF accesible", etiquetado(), [(0, "estandar", 36, 36, 1), (0, "franja", 36, 600, 1)])):
        def probar():
            (T / "original-r.pdf").write_bytes(contenido)
            medidos = []
            for pagina, formato, x, y, escala in sitios:
                with pdfium.PdfDocument(contenido) as doc:
                    medidos.append((pagina, formato, Recuadro.ubicar(formato, x, y, escala, doc[pagina].get_size())))
            lugares = [dict(pagina=p, formato=f, x=r.x, y=r.y, ancho=r.ancho, alto=r.alto) for p, f, r in medidos]
            pedido = dict(quien(YO), original=T / "original-r.pdf", preparado=T / "copia-r.pdf", estilo="roseta", **lugares[0],
                          otros=lugares[1:], sin_etiquetas=False, instante=int(INSTANTE.timestamp()))
            respuesta, = motor([pedido])
            assert "lista" in respuesta, respuesta
            copia, esperado = (T / "copia-r.pdf").read_bytes(), contenido
            datos = firma_movil.DatosAviso(YO.nombre, YO.identificacion, YO.tipo, huella_documento(contenido), solicitud=INSTANTE)
            for pagina, formato, recuadro in medidos:
                (T / "esperado-r.pdf").unlink(missing_ok=True)
                exportar_aviso(esperado, T / "esperado-r.pdf", pagina, recuadro, Diseno("roseta", formato), datos)
                esperado = (T / "esperado-r.pdf").read_bytes()
            lector = PdfFileReader(BytesIO(copia))
            assert lector.xrefs.total_revisions == 1 and not _tabla_con_huecos(lector)
            for i in range(int(lector.root["/Pages"]["/Count"])):
                histograma = ImageChops.difference(ver(esperado, i), ver(copia, i)).convert("L").histogram()
                assert sum(histograma[40:]) / sum(histograma) <= 0.002, f"la página {i + 1} no quedó como en Python"
                hoja = lector.find_page_for_modification(i)[0].get_object()
                enlaces = sum(a.get_object()["/Subtype"] == "/Link" for a in hoja.get("/Annots", []))
                assert enlaces == sum(p == i for p, *_ in medidos), f"página {i + 1}: {enlaces} enlaces"
            firmada = sellar(con_evidencia(firmar(copia), evidencia()))
            assert firmada.startswith(copia)
        caso(f"repite el aviso {nombre}", probar)


# --- La respuesta de GAUDI ---

def evidencia(autor=movil, *modos, falta=()):
    """Los certificados, OCSP y CRL que GAUDI guarda en el PDF."""
    modo.update(modos)
    pedido = comun.ocsp.OCSPRequestBuilder().add_certificate(autor.cert, emisora.cert, comun.hashes.SHA1()).build()
    antes, comun.persona = comun.persona, autor
    try:
        datos = {"ocsps": [responder("/ocsp", pedido.public_bytes(ser.Encoding.DER))],
                 "crls": [responder(f"/{a.nombre}.crl", b"") for a in (raiz, politica, emisora)]}
    finally:
        modo.clear()
        comun.persona = antes
    datos["ocsps"] = [aocsp.OCSPResponse.load(d) for d in datos["ocsps"] if "ocsp" not in falta]
    datos["crls"] = [crl.CertificateList.load(d) for d, a in zip(datos["crls"], "rpe") if "crl " + a not in falta]
    datos["certs"] = [a.asn1 for a in (autor, emisora, politica, raiz, comun.tsa, comun.respondedor)]
    return datos


def editar(contenido, cambio):
    e = IncrementalPdfFileWriter(BytesIO(contenido))
    cambio(e)
    return guardar_pdf(e)


def firmar(contenido, autor=movil, *, sello=True, antes=None, visible=False, nombre="Firma1", subfiltro=SigSeedSubFilter.PADES):
    registro = SimpleCertificateStore()
    for a in (emisora, politica):
        registro.register(a.asn1)
    llave = keys.PrivateKeyInfo.load(
        autor.clave.private_bytes(ser.Encoding.DER, ser.PrivateFormat.PKCS8, ser.NoEncryption()))
    e = IncrementalPdfFileWriter(BytesIO(contenido))
    if antes:
        antes(e)
    salida = BytesIO()
    signers.PdfSigner(
        signers.PdfSignatureMetadata(field_name=nombre, subfilter=subfiltro, md_algorithm="sha256"),
        signer=signers.SimpleSigner(autor.asn1, llave, registro), timestamper=sellador if sello else None,
        new_field_spec=SigFieldSpec(nombre, box=(300, 300, 400, 400) if visible else None),
    ).sign_pdf(e, output=salida)
    return salida.getvalue()


def con_evidencia(contenido, datos):
    e = IncrementalPdfFileWriter(BytesIO(contenido))
    firma = e.prev.embedded_regular_signatures[-1]
    DocumentSecurityStore.supply_dss_in_writer(e, firma.pkcs7_content.hex().encode(), **datos)
    return guardar_pdf(e)


def sellar(contenido, antes=None, campo="Sello1"):
    e = IncrementalPdfFileWriter(BytesIO(contenido))
    if antes:
        antes(e)
    salida = BytesIO()
    PdfTimeStamper(sellador, field_name=campo).timestamp_pdf(e, "sha256", output=salida)
    return salida.getvalue()


def etiquetar_sello(e, *, etiqueta="/Form", ajena=False, arbol=lambda pares: pares):
    """La etiqueta que GAUDI le agrega a su sello en los PDF accesibles."""
    raiz_ = e.root["/StructTreeRoot"]
    documento = raiz_.raw_get("/K").raw_get(0)
    clave = int(raiz_["/ParentTreeNextKey"])
    append_signature_field(e, SigFieldSpec("Sello1"))
    campo = e.root["/AcroForm"]["/Fields"].raw_get(-1)
    campo.get_object()["/StructParent"] = num(clave)
    elemento = e.add_object(dic({
        n("/Type"): n("/StructElem"), n("/S"): n(etiqueta), n("/P"): documento, n("/Pg"): campo.get_object().raw_get("/P"),
        n("/K"): dic({n("/Type"): n("/OBJR"), n("/Obj"): campo})}))
    if ajena:
        parrafo = documento.get_object()["/K"].raw_get(0)
        parrafo.get_object()["/Alt"] = g.TextStringObject("Otra cosa")
        e.mark_update(parrafo)
    documento.get_object()["/K"].append(elemento)
    e.mark_update(documento)
    pares = [raiz_["/ParentTree"]["/Nums"].raw_get(i) for i in range(len(raiz_["/ParentTree"]["/Nums"]))]
    # GAUDI escribe el árbol de nuevo y copia la lista de cada página.
    pares[1] = e.add_object(lista(list(pares[1].get_object())))
    raiz_["/ParentTree"] = e.add_object(dic({n("/Nums"): lista(arbol([*pares, num(clave), elemento]))}))
    raiz_["/ParentTreeNextKey"] = num(clave + 1)
    e.mark_update(e.root.raw_get("/StructTreeRoot"))


def tapar(e):
    """Dibuja un rectángulo sobre la página."""
    pagina, _ = e.find_page_for_modification(0)
    hoja = pagina.get_object()
    partes = hoja.raw_get("/Contents")
    if isinstance(hoja["/Contents"], g.StreamObject):
        partes = lista([partes])
    partes = partes.get_object() if isinstance(partes, g.IndirectObject) else partes
    nuevo = e.add_object(g.StreamObject(stream_data=b"q 1 1 1 rg 300 300 200 200 re f 0 g 300 300 20 20 re f Q"))
    hoja["/Contents"] = lista([*(partes.raw_get(i) for i in range(len(partes))), nuevo])
    e.mark_update(pagina)


def anotar(e):
    pagina, _ = e.find_page_for_modification(0)
    e.register_annotation(pagina, e.add_object(dic({
        n("/Type"): n("/Annot"), n("/Subtype"): n("/Link"), n("/Rect"): lista(map(num, (0, 0, 600, 700))),
        n("/A"): dic({n("/S"): n("/URI"), n("/URI"): g.TextStringObject("http://ejemplo.invalid")})})))


def al_abrir(e):
    e.root["/OpenAction"] = dic({n("/S"): n("/JavaScript"), n("/JS"): g.TextStringObject("app.alert(1)")})
    e.update_root()


def cambiar_texto(e):
    """Cambia un objeto que no es la página: el dibujo del aviso."""
    pagina, _ = e.find_page_for_modification(0)
    formas = pagina.get_object()["/Resources"]["/XObject"]
    forma = formas.raw_get(next(iter(formas)))
    e.objects[(forma.generation, forma.idnum)] = g.StreamObject(dict(forma.get_object()), stream_data=b"")


def deshacer(copia, contenido):
    """Vuelve a poner los objetos de la copia que cambiaron, salvo los que lleva la firma."""
    lector = PdfFileReader(BytesIO(copia))
    final = PdfFileReader(BytesIO(contenido))
    original, actual = lector.get_historical_resolver(0), final.get_historical_resolver(final.xrefs.total_revisions - 1)
    e = IncrementalPdfFileWriter(BytesIO(contenido))
    for ref in lector.xrefs.explicit_refs_in_revision(0):
        antes, despues = original(ref), actual(ref)
        if antes == despues or ref.idnum == lector.trailer.raw_get("/Info").idnum:
            continue
        objeto = e.get_object(g.Reference(ref.idnum, ref.generation, e))
        if isinstance(antes, g.StreamObject):
            e.objects[(ref.generation, ref.idnum)] = g.StreamObject(dict(antes), encoded_data=antes.encoded_data)
            continue
        for clave in (set(objeto) | set(antes)) - {"/AcroForm", "/DSS", "/Extensions"}:
            if clave == "/Annots":
                objeto[clave] = lista([a for a in (objeto[clave].raw_get(i) for i in range(len(objeto[clave])))
                                       if a.get_object()["/Subtype"] == "/Widget" or a in antes[clave]])
            elif clave in antes:
                objeto[clave] = antes.raw_get(clave)
            else:
                del objeto[clave]
        e.mark_update(g.Reference(ref.idnum, ref.generation, e))
    return guardar_pdf(e)


def preparado(contenido, sin_etiquetas=False):
    (T / "o.pdf").write_bytes(contenido)
    r = motor([dict(quien(YO), original=T / "o.pdf", preparado=T / "c.pdf", pagina=0, estilo="roseta", formato="estandar", x=36,
                    y=36, ancho=266, alto=96, sin_etiquetas=sin_etiquetas, instante=int(INSTANTE.timestamp()))])
    assert "lista" in r[0], r
    return (T / "c.pdf").read_bytes()


def veredicto_python(copia, respuesta, identidad, raices):
    (T / "r.pdf").write_bytes(respuesta)
    try:
        r = verificar_respuesta_gaudi(SesionMovil(T / "c.pdf", copia, 0, identidad), T / "r.pdf", raices, esperar_escritura=True)
        return {"hora": int(r.hora.timestamp()), "sello_del_documento": r.sello_del_documento}
    except FirmaMovilPendiente as e:
        return {"pendiente": str(e)}
    except Exception as e:  # noqa: BLE001
        return {"error": f"{type(e).__name__}: {e}"}


def casos_de_respuesta():
    copia = preparado(pdf_de_prueba(con_hueco=False))
    bien = evidencia()
    firmada = firmar(copia)
    completa = sellar(con_evidencia(firmada, bien))

    # nombre, copia, respuesta, qué se espera («firmada», «sello», «pendiente» o parte del error), opciones
    yield "firma con sello, evidencia y sello del documento", copia, completa, "firmada"
    yield "sin sello del documento", copia, con_evidencia(firmada, bien), "firmada"
    sola = firmar(copia, sello=False)
    yield "la hora sale del sello del documento", copia, sellar(con_evidencia(sola, bien)), "sello"
    yield "dos firmas de la misma persona", copia, sellar(con_evidencia(firmar(completa, nombre="Firma2"), bien), campo="Sello2"), \
        "firmada"
    yield "dos sellos del documento", copia, sellar(completa, campo="Sello2"), "firmada"
    for nombre, original in (("formulario", con_formulario(pdf_de_prueba(con_hueco=False))),
                             ("anotación", con_anotacion(pdf_de_prueba(con_hueco=False), indirecta=True)),
                             ("metadatos XMP", con_metadatos(pdf_de_prueba(con_hueco=False))),
                             ("tabla comprimida", qpdf(pdf_de_prueba(con_hueco=False), "--object-streams=generate"))):
        otra = preparado(original)
        yield f"PDF con {nombre}", otra, sellar(con_evidencia(firmar(otra), bien)), "firmada"
    # Con otro programa se puede reescribir un objeto sin cambiarlo.
    yield "reescribe la página sin cambiarla", copia, sellar(con_evidencia(firmar(
        copia, antes=lambda e: e.mark_update(e.find_page_for_modification(0)[0])), bien)), "firmada"

    accesible = preparado(etiquetado())
    lista_ = con_evidencia(firmar(accesible), bien)
    yield "PDF accesible", accesible, sellar(lista_), "firmada"
    yield "PDF accesible con la etiqueta del sello", accesible, sellar(lista_, etiquetar_sello), "firmada"
    for nombre, opciones in {
            "de otro tipo": {"etiqueta": "/P"}, "que cambia un párrafo": {"ajena": True},
            "que descoloca el árbol": {"arbol": lambda p: [*p[2:], *p[:2]]},
            "que saca una etiqueta": {"arbol": lambda p: [p[0], g.NullObject(), *p[2:]]}}.items():
        yield f"etiqueta {nombre}", accesible, sellar(lista_, lambda e, o=opciones: etiquetar_sello(e, **o)), "cambios posteriores"

    yield "sin firmar todavía", copia, copia, "pendiente"
    yield "a medio escribir", copia, completa[:-300], "pendiente"
    yield "guardada sin firma", copia, editar(copia, lambda e: e.set_info(dic({n("/Title"): g.TextStringObject("x")}))), "pendiente"
    yield "otro archivo", copia, firmar(pdf_de_prueba(con_hueco=False)), "debe corresponder"
    yield "sin hora certificada", copia, con_evidencia(sola, bien), "sello de tiempo verificable"
    yield "el sello es anterior a la firma", copia, con_evidencia(firmar(sellar(con_evidencia(sola, bien)), sello=False,
                                                                         nombre="Firma2"), bien), "sello de tiempo verificable"
    yield "firmó otra persona", copia, sellar(con_evidencia(firmar(copia, ajeno), evidencia(ajeno))), "difiere de los datos"
    yield "certificado de autenticación", copia, sellar(con_evidencia(firmar(copia, sin_uso), evidencia(sin_uso))), "no es de firma"
    yield "raíz desconocida", copia, completa, "", {"raiz": otra_raiz}
    yield "sin datos de validación", copia, firmada, ""
    yield "sin OCSP, con la CRL", copia, con_evidencia(firmada, evidencia(falta=["ocsp"])), "firmada"
    yield "sin nada sobre la persona", copia, con_evidencia(firmada, evidencia(falta=["ocsp", "crl e"])), "siga vigente"
    yield "sin CRL de la autoridad", copia, con_evidencia(firmada, evidencia(falta=["crl p"])), "siga vigente"
    yield "revocado en OCSP", copia, con_evidencia(firmada, evidencia(movil, "revocado")), "REVOCADO"
    yield "revocado solo en la CRL", copia, con_evidencia(firmada, evidencia(movil, "crl con la persona", falta=["ocsp"])), "REVOCADO"
    yield "autoridad revocada", copia, con_evidencia(firmada, evidencia(movil, "emisora revocada")), "REVOCADO"
    yield "OCSP firmado por otro", copia, con_evidencia(firmada, evidencia(movil, "ocsp impostor", falta=["crl e"])), "siga vigente"

    for nombre, cambio, motivo in (
            ("tapa parte de la página", tapar, "Cambió una página"), ("agrega un enlace", anotar, "anotación nueva"),
            ("agrega código", al_abrir, "Cambió el catálogo"), ("borra el aviso", cambiar_texto, "Cambió el objeto")):
        yield f"{nombre} antes de firmar", copia, sellar(con_evidencia(firmar(copia, antes=cambio), bien)), motivo
        yield f"{nombre} después de firmar", copia, sellar(con_evidencia(firmada, bien), cambio), motivo
        # Al final todo está como al principio, pero lo que se firmó fue otra cosa.
        yield f"{nombre} y lo deshace después de firmar", copia, deshacer(copia, con_evidencia(firmar(copia, antes=cambio), bien)), \
            motivo
    yield "campo de firma visible", copia, sellar(con_evidencia(firmar(copia, visible=True), bien)), "no es una firma invisible"
    dano = bytearray(completa)
    dano[completa.index(b"/ByteRange", len(copia)) - 40] ^= 1
    yield "un byte cambiado", copia, bytes(dano), ""
    # La firma dice cubrir menos de lo que hay.
    rango = re.search(rb"/ByteRange \[0 (\d+) (\d+) (\d+)", completa[len(copia):])
    corto = completa.replace(rango[0], rango[0][:-len(rango[3])] + b"%0*d" % (len(rango[3]), int(rango[3]) - 9), 1)
    yield "la firma no cubre su revisión", copia, corto, ""


# Donde el motor nuevo es más exigente a propósito: Python solo compara cómo se ve la página del aviso con lo anterior a la
# firma, así que no nota un enlace o un código que GAUDI hubiera agregado antes de firmar.
MAS_ESTRICTO = {"agrega un enlace antes de firmar", "agrega código antes de firmar", "campo de firma visible"}


def verificar_todos():
    casos = [(*c, {}) if len(c) == 4 else c for c in casos_de_respuesta()]
    pedidos = []
    for i, (_, copia, respuesta, _, opciones) in enumerate(casos):
        (T / f"copia-{i}.pdf").write_bytes(copia)
        (T / f"respuesta-{i}.pdf").write_bytes(respuesta)
        (T / f"raiz-{i}.pem").write_bytes(pem.armor("CERTIFICATE", opciones.get("raiz", raiz).der))
        pedidos.append(dict(quien(YO), preparado=T / f"copia-{i}.pdf", respuesta=T / f"respuesta-{i}.pdf", raiz=T / f"raiz-{i}.pem"))
    respuestas = motor(pedidos)
    for (nombre, copia, respuesta, esperado, opciones), r in zip(casos, respuestas):
        def probar():
            python = veredicto_python(copia, respuesta, YO, [opciones.get("raiz", raiz).asn1])
            if esperado in ("firmada", "sello"):
                assert r.get("sello_del_documento") is (esperado == "sello"), f"rust: {r} · python: {python}"
                assert abs(r["hora"] - AHORA.timestamp()) < 300, r
                assert {k: r[k] for k in python if k != "error"} == python, f"rust: {r} · python: {python}"
            elif esperado == "pendiente":
                assert "pendiente" in r and "pendiente" in python, f"rust: {r} · python: {python}"
            else:
                assert esperado in r.get("error", "—"), f"rust: {r}"
                assert "error" in python or nombre in MAS_ESTRICTO, f"python lo acepta: {python}"
        caso(f"{'acepta' if esperado in ('firmada', 'sello') else 'espera' if esperado == 'pendiente' else 'rechaza'}: {nombre}",
             probar)
    print(f"  verificar tarda {sorted(r['ms'] for r in respuestas)[len(respuestas) // 2]:.0f} ms en Rust (sin optimizar)")


def ya_firmados():
    """Un PDF que ya tiene firmas va intacto, y tienen que seguir valiendo todas."""
    sano, bien = pdf_de_prueba(con_hueco=False), evidencia(ajeno)

    def firmado(original, autor=ajeno, visible=True):
        return sellar(con_evidencia(firmar(original, autor, visible=visible), evidencia(autor)))

    def pedir(original, respuesta, nombre="ya"):
        for sufijo, contenido in (("original", original), ("respuesta", respuesta)):
            (T / f"{nombre}-{sufijo}.pdf").write_bytes(contenido)
        copia = T / f"{nombre}-copia.pdf"
        copia.unlink(missing_ok=True)
        lista_, = motor([dict(quien(YO), original=T / f"{nombre}-original.pdf", preparado=copia, sin_aviso=True, estilo="roseta",
                              instante=int(INSTANTE.timestamp()))])
        if "lista" not in lista_:
            return lista_
        assert copia.read_bytes() == original, "tocó el original"
        (T / "raiz-ya.pem").write_bytes(pem.armor("CERTIFICATE", raiz.der))
        r, = motor([dict(quien(YO), preparado=copia, respuesta=T / f"{nombre}-respuesta.pdf", raiz=T / "raiz-ya.pem")])
        return r

    def con_la_mia(original, autor=movil, **opciones):
        return sellar(con_evidencia(firmar(original, autor, nombre="Firma2", **opciones), evidencia(autor)), campo="Sello2")

    def buena(original, cuantas):
        def probar():
            respuesta = con_la_mia(original)
            r = pedir(original, respuesta)
            assert "hora" in r, r
            lector = PdfFileReader(BytesIO(respuesta))
            assert len(lector.embedded_regular_signatures) == cuantas
            contexto = {"trust_roots": [raiz.asn1], "revocation_mode": "require"}
            dss = DocumentSecurityStore.read_dss(lector)
            for firma in lector.embedded_regular_signatures:
                estado = validate_pdf_signature(firma, dss.as_validation_context(contexto))
                assert estado.bottom_line, estado.pretty_print_details()
        return probar

    uno = firmado(sano)
    caso("ya firmado: agrega la firma sin tocar la anterior", buena(uno, 2))
    caso("ya firmado dos veces", buena(sellar(con_evidencia(firmar(uno, nombre="Otra"), evidencia()), campo="Sello3"), 3))
    caso("ya firmado, sin datos de validación", buena(con_evidencia(firmar(sano, ajeno), bien), 2))
    caso("ya firmado, con tabla comprimida", buena(firmado(qpdf(sano, "--object-streams=generate")), 2))
    caso("ya firmado, con formulario", buena(firmado(con_formulario(sano)), 2))
    caso("ya firmado, accesible", buena(firmado(etiquetado()), 2))

    def rechaza(texto, original, respuesta):
        def probar():
            r = pedir(original, respuesta)
            assert texto in r.get("error", r.get("pendiente", "—")), r
        return probar

    mia = firmado(sano, movil)
    caso("ya firmado por la misma persona: la firma vieja no cuenta",
         rechaza("todavía no contiene una firma", mia, sellar(mia, campo="Sello2")))
    caso("ya firmado: firmó otra persona", rechaza("difiere de los datos", uno, con_la_mia(uno, ajeno)))
    caso("ya firmado: tapa parte de la página", rechaza("Cambió una página", uno, con_la_mia(uno, antes=tapar)))

    def listas_aparte(e):
        """Algunos programas guardan cada lista de validación en su propio objeto."""
        dss = e.root["/DSS"]
        for clave in ("/Certs", "/OCSPs", "/CRLs", "/VRI"):
            if not isinstance(dss.raw_get(clave), g.IndirectObject):
                dss[clave] = e.add_object(dss[clave])
        e.mark_update(e.root.raw_get("/DSS")) if isinstance(e.root.raw_get("/DSS"), g.IndirectObject) else e.update_root()

    aparte = editar(uno, listas_aparte)
    caso("ya firmado, con los datos de validación aparte", buena(aparte, 2))
    ref = PdfFileReader(BytesIO(aparte)).root["/DSS"].raw_get("/Certs")

    def cambiar_lista(cambio):
        def cambiar(e):
            antes = e.get_object(g.Reference(ref.idnum, ref.generation, e))
            e.objects[(ref.generation, ref.idnum)] = lista(cambio([antes.raw_get(i) for i in range(len(antes))]))
        return sellar(con_la_mia(aparte), cambiar, campo="Sello4")

    def suma():
        r = pedir(aparte, cambiar_lista(lambda x: [*x, x[0]]))
        assert "hora" in r, r
    caso("ya firmado: suma datos de validación a los anteriores", suma)
    caso("ya firmado: saca datos de validación anteriores",
         rechaza("datos de validación de una firma anterior", aparte, cambiar_lista(lambda x: x[1:])))
    caso("certificado que no admite cambios",
         rechaza("no permite cambios", certificado(sano, 1), sano))


def principal():
    preparar_todos()
    repetidos()
    ya_firmados()
    for nombre, contenido, texto in (("PDF ya firmado", None, "ya tiene una firma"),
                                     ("PDF certificado", certificado(pdf_de_prueba(con_hueco=False), 2), "")):
        def rechazar():
            try:
                preparado(contenido or firmar(pdf_de_prueba(con_hueco=False)))
            except AssertionError as e:
                assert texto in str(e), e
            else:
                raise AssertionError("lo preparó igual")
        if contenido is None:
            caso(f"rechaza: {nombre}", rechazar)
    verificar_todos()


    def programa(autor, codigo, texto):
        def probar():
            (T / "documento.pdf").write_bytes(pdf_de_prueba(con_hueco=False))
            r, salida, firmado, copias = comun.con_agente(
                T / "documento.pdf", lambda copia: sellar(con_evidencia(firmar(copia.read_bytes(), autor), evidencia(autor))))
            assert r == codigo and texto in salida, salida
            assert (firmado is not None and not copias) if codigo == 0 else firmado is None, copias
        return probar


    caso("el programa prepara, espera, comprueba y guarda", programa(movil, 0, "Firma comprobada"))
    caso("el programa no guarda la firma de otra persona", programa(ajeno, 1, "difiere de los datos"))
    terminar()


if __name__ == "__main__":
    principal()
