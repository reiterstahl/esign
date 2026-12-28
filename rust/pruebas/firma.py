"""Firma con el binario de Rust y comprueba el resultado con pyHanko (estricto), Poppler y qpdf."""

import asyncio
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import subprocess
import sys

from PIL import ImageChops
import pypdfium2 as pdfium
from pyhanko.keys import load_certs_from_pemder
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.ades.report import AdESPassed
from pyhanko.sign.validation import validate_pdf_signature, validate_pdf_timestamp
from pyhanko.sign.validation.ades import ades_lta_validation
from pyhanko.sign.validation.dss import DocumentSecurityStore
from pyhanko.sign.validation.policy_decl import (
    PdfSignatureValidationSpec, RevinfoOnlineFetchingRule, RevocationInfoGatheringSpec, SignatureValidationSpec,
)
from pyhanko_certvalidator.context import CertValidationPolicySpec
from pyhanko_certvalidator.policy_decl import REQUIRE_REVINFO, CertRevTrustPolicy
from pyhanko_certvalidator.registry import SimpleTrustManager

from comun import (
    BASE, COMPILADO, MODULO, PIN, RAIZ_REPO, SALIDA, T, caso, certificado, con_formulario, con_metadatos, girado, modo, muestras,
    pdf_de_prueba, persona, qpdf, raiz, terminar, ver,
)
from aviso_pdf import Diseno, Recuadro, exportar_aviso
from firma_visible import datos_certificado
from firmar_pdf import _tabla_con_huecos

SINPE = "--sinpe" in sys.argv
BINARIO = COMPILADO / "debug" / "esign-motor"


def firmar(contenido, nombre, *extra, pin=PIN, raiz_="raiz.pem", local=True):
    origen, destino = T / f"{nombre}.pdf", T / f"{nombre}-firmado.pdf"
    origen.write_bytes(contenido)
    destino.unlink(missing_ok=True)
    orden = [BINARIO, origen, destino, "--modulo", MODULO, "--raiz", T / raiz_] + (["--red-local"] if local else [])
    orden += ([] if SINPE else ["--tsa", f"{BASE}/tsa"]) + list(extra)
    r = subprocess.run(list(map(str, orden)), env={**os.environ, "ESIGN_PIN_DE_PRUEBA": pin}, capture_output=True, text=True,
                       timeout=60)
    return r, destino.read_bytes() if destino.exists() else None


def pdf_valido(contenido, firmas=1, *, estricto=True, avisos=False):
    """Todas las firmas y sellos, solo con lo que trae el PDF y con la revocación obligatoria: así lo comprueba eSign."""
    lector = PdfFileReader(BytesIO(contenido), strict=estricto)
    raices = [raiz.asn1, *load_certs_from_pemder([RAIZ_REPO / "certificados" / "raiz-nacional-cr.pem"])]
    assert (len(lector.embedded_regular_signatures), len(lector.embedded_timestamp_signatures)) == (firmas, firmas)
    dss, contexto = DocumentSecurityStore.read_dss(lector), {"trust_roots": raices, "revocation_mode": "require"}
    for firma in lector.embedded_regular_signatures:
        estado = validate_pdf_signature(firma, dss.as_validation_context(contexto))
        assert estado.bottom_line and estado.timestamp_validity.trusted, estado.pretty_print_details()
        assert firma.signer_cert.subject.native["common_name"] == persona.nombre
    for sello in lector.embedded_timestamp_signatures:
        estado = validate_pdf_timestamp(sello, dss.as_validation_context(contexto))
        assert estado.intact and estado.valid and estado.trusted, "sello del documento"
    # Y con el procedimiento de ETSI EN 319 102-1 para firmas con archivo a largo plazo.
    firma = lector.embedded_regular_signatures[-1]
    reglas = CertValidationPolicySpec(
        trust_manager=SimpleTrustManager.build(raices), revinfo_policy=CertRevTrustPolicy(REQUIRE_REVINFO))
    lta = asyncio.run(ades_lta_validation(firma, PdfSignatureValidationSpec(SignatureValidationSpec(
        cert_validation_policy=reglas, revinfo_gathering_policy=RevocationInfoGatheringSpec(
            RevinfoOnlineFetchingRule.LOCAL_ONLY)))))
    assert lta.ades_subindic == AdESPassed.OK, lta.ades_subindic
    sello = lector.embedded_timestamp_signatures[-1]
    assert sello.compute_integrity_info() is None and sello.coverage.name.startswith("ENTIRE"), sello.coverage
    (T / "p.pdf").write_bytes(contenido)
    popp = subprocess.run(["pdfsig", "-nocert", T / "p.pdf"], capture_output=True, text=True).stdout
    assert popp.count("Signature is Valid") == firmas, popp  # Poppler no verifica sellos de documento.
    chequeo = subprocess.run(["qpdf", "--check", T / "p.pdf"], capture_output=True, text=True)
    # qpdf devuelve 3 si solo tiene advertencias.
    assert chequeo.returncode in ((0, 3) if avisos else (0,)), chequeo.stdout + chequeo.stderr
    return lector, firma


def comprobar(original, firmado, extra=(), firmas=1, **tolerancia):
    lector, firma = pdf_valido(firmado, firmas, **tolerancia)
    antes = PdfFileReader(BytesIO(original), strict=False)
    if firmas > 1 or not _tabla_con_huecos(antes):
        assert firmado.startswith(original), "los bytes originales cambiaron"
    if firmas == 1:
        assert not _tabla_con_huecos(lector), "la tabla quedó con huecos"
        # Con metadatos XMP no se toca el productor, para que los dos sigan diciendo lo mismo.
        previo, productor = (x.trailer["/Info"].get("/Producer") if "/Info" in x.trailer else None for x in (antes, lector))
        assert productor == (previo if "/Metadata" in lector.root else "eSign"), f"productor {productor!r}"
    assert "/ESIC" in lector.root["/Extensions"]
    # La página tiene que quedar igual que si el aviso lo hubiera puesto la versión en Python.
    p = dict(zip(extra[::2], extra[1::2]))
    pagina, formato = int(p.get("--pagina", 1)) - 1, p.get("--formato", "estandar")
    razon = p.get("--razon")
    assert firma.sig_object.get("/Reason") == razon, firma.sig_object.get("/Reason")
    datos = datos_certificado(firma.signer_cert, razon, huella=sha256(original).digest(),
                              instante=firma.self_reported_timestamp)
    with pdfium.PdfDocument(original) as doc:
        medidas = doc[pagina].get_size()
    recuadro = Recuadro.ubicar(formato, *(float(p.get(c, d)) for c, d in (("--x", 36), ("--y", 36), ("--escala", 1))), medidas)
    (T / "con-aviso.pdf").unlink(missing_ok=True)
    exportar_aviso(original, T / "con-aviso.pdf", pagina, recuadro,
                   Diseno(p.get("--estilo", "roseta"), formato, mostrar_razon=razon is not None), datos)
    esperada, obtenida = ver((T / "con-aviso.pdf").read_bytes(), pagina), ver(firmado, pagina)
    limpia = ver(original, pagina)
    assert obtenida.tobytes() != limpia.tobytes(), "no se ve el aviso"
    diferencia = ImageChops.difference(esperada, obtenida).convert("L").histogram()
    distintos = sum(diferencia[40:]) / sum(diferencia)
    if distintos > 0.002:
        esperada.save(SALIDA / "esperada.png"), obtenida.save(SALIDA / "obtenida.png")
    assert distintos <= 0.002, f"el aviso no quedó como en Python: {distintos:.2%} de los píxeles"
    for n in range(len(antes.root["/Pages"]["/Kids"])):
        if n != pagina:
            assert ver(original, n).tobytes() == ver(firmado, n).tobytes(), f"cambió la página {n + 1}"


def firma_buena(nombre, contenido, *extra, firmas=1):
    def probar():
        r, firmado = firmar(contenido, "bueno", *extra)
        assert r.returncode == 0, r.stderr
        SALIDA.mkdir(exist_ok=True)
        (SALIDA / f"{nombre}{'-sinpe' if SINPE else ''}.pdf").write_bytes(firmado)
        comprobar(contenido, firmado, extra, firmas)
        if nombre == "tabla":
            print(r.stdout.split("\n\n")[-1].rstrip())
    caso(nombre, probar)


def rechazo(nombre, texto, contenido=None, *, modos=(), **opciones):
    def probar():
        modo.update(modos)
        try:
            r, firmado = firmar(contenido or pdf_de_prueba(con_hueco=False), "malo", **opciones)
        finally:
            modo.clear()
        assert r.returncode and firmado is None, "firmó igual"
        assert texto in r.stderr, r.stderr
    caso(f"rechaza: {nombre}", probar)


def principal():
    todas = list(muestras())
    sano = todas[0][1]
    for nombre, contenido in todas[:1] if SINPE else todas:
        firma_buena(nombre, contenido)
    if not SINPE:
        modo.add("sin ocsp")
        firma_buena("sin OCSP, con la CRL", sano)
        modo.clear()

        # El aviso: diseños, razón, tamaño, rotaciones y páginas recortadas.
        donde = ("--pagina", "2", "--x", "70", "--y", "110")
        recorte = "/CropBox [30 50 500 700]"
        for giro, (estilo, formato) in zip((0, 90, 180, 270, -90), (
                ("linea", "estandar"), ("carreta", "estandar"), ("sello", "cuadro"), ("cielo", "franja"), ("pulso", "cuadro"))):
            firma_buena(f"página girada {giro}°", girado(giro), *donde, "--estilo", estilo, "--formato", formato)
            firma_buena(f"girada {giro}° y recortada", girado(giro, "[-20 10 592 802]", recorte), *donde, "--estilo", estilo,
                        "--formato", formato, "--escala", "0.8", "--razon", "Revisión y aprobación (año 2026) \\ «ok»")
        firma_buena("aviso que no entra en la esquina", sano, "--x", "9000", "--y", "9000", "--escala", "2", "--razon", "Apruebo")
        firma_buena("PDF con metadatos XMP", con_metadatos(sano))

        # Con huecos se reescribe; con firmas anteriores se agrega otra sin tocar nada.
        firma_buena("PDF con huecos", pdf_de_prueba(con_hueco=True, raiz=b"/Lang (es-CR) "))
        firma_buena("PDF con huecos y formulario", con_formulario(pdf_de_prueba(con_hueco=True)))
        primera = firmar(sano, "firmado")[1]
        firma_buena("segunda firma", primera, "--x", "36", "--y", "200", "--estilo", "sello", firmas=2)
        segunda = firmar(primera, "firmado2", "--y", "200")[1]
        firma_buena("tercera firma", segunda, "--y", "320", "--estilo", "dial", firmas=3)
        comprimido = firmar(qpdf(sano, "--object-streams=generate"), "firmado3")[1]
        firma_buena("segunda firma sobre tabla comprimida", comprimido, "--y", "200", firmas=2)

        rechazo("PIN incorrecto", "PIN es incorrecto", pin="999999")
        rechazo("certificado revocado", "REVOCADO", modos=["revocado"])
        rechazo("revocado en la CRL, sin OCSP", "REVOCADO", modos=["sin ocsp", "crl con la persona"])
        rechazo("autoridad revocada", "REVOCADO", modos=["emisora revocada"])
        rechazo("OCSP firmado por otro, y revocado en la CRL", "REVOCADO", modos=["ocsp impostor", "crl con la persona"])
        rechazo("raíz desconocida", "no es de confianza", raiz_="otra.pem")
        rechazo("sello de otro pedido", "otro pedido", modos=["sello ajeno"])
        rechazo("red local sin permiso", "No se encontró quién emitió", local=False)
        rechazo("PDF certificado que no admite cambios", "certificado", certificado(sano, 1))
        rechazo("PDF cifrado", "protegido", qpdf(sano, "--encrypt", "", "x", "256", "--"))
        rechazo("archivo que no es PDF", "", b"hola")
    terminar()


if __name__ == "__main__":
    principal()
