"""Firma con el binario de Rust y comprueba el resultado con pyHanko (estricto), Poppler y qpdf."""

import asyncio
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
import os
from pathlib import Path
import subprocess
import sys
from tempfile import mkdtemp
from threading import Thread
from urllib.parse import unquote

from asn1crypto import keys, tsp, x509
from cryptography import x509 as cx
from cryptography.hazmat.primitives import hashes, serialization as ser
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509 import ocsp
from cryptography.x509.oid import AuthorityInformationAccessOID as AIA, ExtendedKeyUsageOID as EKU, NameOID
import pkcs11
from pkcs11.util.rsa import encode_rsa_public_key
import pypdfium2 as pdfium
from pyhanko.keys import load_certs_from_pemder
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.timestamps.dummy_client import DummyTimeStamper
from pyhanko.sign.ades.report import AdESPassed
from pyhanko.sign.validation import validate_pdf_signature, validate_pdf_timestamp
from pyhanko.sign.validation.ades import ades_lta_validation
from pyhanko.sign.validation.dss import DocumentSecurityStore
from pyhanko.sign.validation.policy_decl import (
    PdfSignatureValidationSpec, RevinfoOnlineFetchingRule, RevocationInfoGatheringSpec, SignatureValidationSpec,
)
from pyhanko_certvalidator.context import CertValidationPolicySpec
from pyhanko_certvalidator.policy_decl import REQUIRE_REVINFO, CertRevTrustPolicy
from pyhanko_certvalidator.registry import SimpleCertificateStore, SimpleTrustManager

RAIZ_REPO = Path("/src")
sys.path[:0] = [str(RAIZ_REPO), str(RAIZ_REPO / "tests")]
from firmar_pdf import _tabla_con_huecos  # noqa: E402
from test_tabla_con_huecos import pdf_de_prueba  # noqa: E402

SINPE = "--sinpe" in sys.argv
BINARIO = Path("/salida/debug/esign-fase0")
SALIDA = Path("/salida/firmados")
MODULO = "/usr/lib/softhsm/libsofthsm2.so"
PIN = "123456"
AHORA = datetime.now(timezone.utc)
T = Path(mkdtemp())
SERVIDOR = ThreadingHTTPServer(("127.0.0.1", 0), type("H", (BaseHTTPRequestHandler,), {}))
BASE = f"http://127.0.0.1:{SERVIDOR.server_port}"


class Autoridad:
    def __init__(self, nombre, emisor=None, *, publica=None, ca=False, eku=None, ocsp_url=False, firma=False, serie=None,
                 sin_revision=False):
        self.clave = None if publica else rsa.generate_private_key(65537, 2048)
        self.nombre, self.emisor = nombre, emisor or self
        sujeto = cx.Name([cx.NameAttribute(NameOID.COMMON_NAME, nombre)]
                         + ([cx.NameAttribute(NameOID.SERIAL_NUMBER, serie)] if serie else []))
        c = (cx.CertificateBuilder().subject_name(sujeto).issuer_name(self.emisor.cert.subject if emisor else sujeto)
             .public_key(publica or self.clave.public_key()).serial_number(cx.random_serial_number())
             .not_valid_before(AHORA - timedelta(days=1)).not_valid_after(AHORA + timedelta(days=365))
             .add_extension(cx.BasicConstraints(ca, None), True)
             .add_extension(cx.KeyUsage(not ca, firma, False, False, False, ca, ca, False, False), True))
        if emisor:
            # Como en las direcciones del BCCR, el nombre lleva espacios sin codificar.
            accesos = [cx.AccessDescription(AIA.CA_ISSUERS, cx.UniformResourceIdentifier(f"{BASE}/{emisor.nombre}.crt"))]
            if ocsp_url:
                accesos.append(cx.AccessDescription(AIA.OCSP, cx.UniformResourceIdentifier(f"{BASE}/ocsp")))
            c = c.add_extension(cx.AuthorityInformationAccess(accesos), False).add_extension(cx.CRLDistributionPoints(
                [cx.DistributionPoint([cx.UniformResourceIdentifier(f"{BASE}/{emisor.nombre}.crl")], None, None, None)]), False)
        if eku:
            c = c.add_extension(cx.ExtendedKeyUsage([eku]), eku == EKU.TIME_STAMPING)
        if sin_revision:
            c = c.add_extension(cx.OCSPNoCheck(), False)
        self.cert = c.sign(self.emisor.clave, hashes.SHA512() if ca else hashes.SHA256())
        self.der = self.cert.public_bytes(ser.Encoding.DER)

    def lista(self, revocados=()):
        c = (cx.CertificateRevocationListBuilder().issuer_name(self.cert.subject).last_update(AHORA - timedelta(hours=1))
             .next_update(AHORA + timedelta(days=5)).add_extension(cx.CRLNumber(7), False))
        for r in revocados:
            c = c.add_revoked_certificate(cx.RevokedCertificateBuilder().serial_number(r.cert.serial_number)
                                          .revocation_date(AHORA - timedelta(hours=2)).build())
        return c.sign(self.clave, hashes.SHA256()).public_bytes(ser.Encoding.DER)

    asn1 = property(lambda self: x509.Certificate.load(self.der))


raiz = Autoridad("CA RAIZ DE PRUEBA", ca=True)
politica = Autoridad("CA POLITICA DE PRUEBA", raiz, ca=True)
emisora = Autoridad("CA EMISORA DE PRUEBA", politica, ca=True)
respondedor = Autoridad("OCSP DE PRUEBA", emisora, eku=EKU.OCSP_SIGNING, sin_revision=True)
impostor = Autoridad("OCSP IMPOSTOR", politica, eku=EKU.OCSP_SIGNING, sin_revision=True)
tsa = Autoridad("TSA DE PRUEBA", politica, eku=EKU.TIME_STAMPING)
otra_raiz = Autoridad("OTRA RAIZ", ca=True)

# Lo que cada caso de error cambia en el servidor.
modo = set()
registro = SimpleCertificateStore()
registro.register(politica.asn1)  # El sellador ya agrega su propio certificado.
sellador = DummyTimeStamper(tsa_cert=tsa.asn1, certs_to_embed=registro, tsa_key=keys.PrivateKeyInfo.load(
    tsa.clave.private_bytes(ser.Encoding.DER, ser.PrivateFormat.PKCS8, ser.NoEncryption())))


def responder(ruta, cuerpo):
    if ruta == "/tsa":
        pedido = tsp.TimeStampReq.load(cuerpo)
        if "sello ajeno" in modo:
            pedido["nonce"] = 12345
        return sellador.request_tsa_response(pedido).dump()
    if ruta == "/ocsp":
        if "sin ocsp" in modo:
            return None
        pedido = ocsp.load_der_ocsp_request(cuerpo)
        quien = impostor if "ocsp impostor" in modo else respondedor
        revocado = "revocado" in modo
        assert pedido.serial_number == persona.cert.serial_number
        return (ocsp.OCSPResponseBuilder().add_response(
            cert=persona.cert, issuer=emisora.cert, algorithm=hashes.SHA1(),
            cert_status=ocsp.OCSPCertStatus.REVOKED if revocado else ocsp.OCSPCertStatus.GOOD,
            this_update=AHORA - timedelta(minutes=5), next_update=AHORA + timedelta(hours=8),
            revocation_time=AHORA - timedelta(days=1) if revocado else None, revocation_reason=None)
            # Por clave, pyHanko rechaza a un respondedor sin SubjectKeyIdentifier, aunque firme él mismo.
            .responder_id(ocsp.OCSPResponderEncoding.NAME, quien.cert).certificates([quien.cert])
            .sign(quien.clave, hashes.SHA256()).public_bytes(ser.Encoding.DER))
    for a in (raiz, politica, emisora):
        if ruta == f"/{a.nombre}.crt":
            return a.der
        if ruta == f"/{a.nombre}.crl":
            return a.lista([persona] if "crl con la persona" in modo else [emisora] if "emisora revocada" in modo else [])
    return None


def atender(self):
    cuerpo = self.rfile.read(int(self.headers.get("Content-Length", 0)))
    datos = responder(unquote(self.path), cuerpo)
    self.send_response(200 if datos is not None else 404)
    self.send_header("Content-Length", str(len(datos or b"")))
    self.end_headers()
    self.wfile.write(datos or b"")


SERVIDOR.RequestHandlerClass.do_GET = SERVIDOR.RequestHandlerClass.do_POST = atender
SERVIDOR.RequestHandlerClass.log_message = lambda *_: None
Thread(target=SERVIDOR.serve_forever, daemon=True).start()


def crear_token():
    (T / "tokens").mkdir()
    (T / "hsm.conf").write_text(f"directories.tokendir = {T / 'tokens'}\nobjectstore.backend = file\n")
    os.environ["SOFTHSM2_CONF"] = str(T / "hsm.conf")
    subprocess.run(["softhsm2-util", "--init-token", "--free", "--label", "BCCR", "--pin", PIN, "--so-pin", "000000"],
                   check=True, capture_output=True)
    A = pkcs11.Attribute
    with pkcs11.lib(MODULO).get_token(token_label="BCCR").open(rw=True, user_pin=PIN) as sesion:
        publica, _ = sesion.generate_keypair(pkcs11.KeyType.RSA, 2048, label="Firma", id=b"\x01", store=True)
        spki = keys.PublicKeyInfo.wrap(keys.RSAPublicKey.load(encode_rsa_public_key(publica)), "rsa").dump()
        firma = Autoridad("ANDREA MUÑOZ VEGA (FIRMA)", emisora, publica=ser.load_der_public_key(spki), ocsp_url=True,
                          firma=True, serie="CPF-01-0123-0456")
        autenticacion = Autoridad("ANDREA MUÑOZ VEGA (AUTENTICACION)", emisora)
        for etiqueta, id_, c in (("Firma", b"\x01", firma), ("Autenticacion", b"\x02", autenticacion)):
            sesion.create_object({
                A.CLASS: pkcs11.ObjectClass.CERTIFICATE, A.CERTIFICATE_TYPE: pkcs11.CertificateType.X_509, A.TOKEN: True,
                A.LABEL: etiqueta, A.ID: id_, A.VALUE: c.der, A.SUBJECT: c.cert.subject.public_bytes(),
                A.ISSUER: c.cert.issuer.public_bytes(), A.SERIAL_NUMBER: c.asn1["tbs_certificate"]["serial_number"].dump()})
    return firma


persona = crear_token()
(T / "raiz.pem").write_bytes(raiz.cert.public_bytes(ser.Encoding.PEM))
(T / "otra.pem").write_bytes(otra_raiz.cert.public_bytes(ser.Encoding.PEM))


def firmar(contenido, nombre, *, pin=PIN, raiz_="raiz.pem", local=True):
    origen, destino = T / f"{nombre}.pdf", T / f"{nombre}-firmado.pdf"
    origen.write_bytes(contenido)
    destino.unlink(missing_ok=True)
    orden = [BINARIO, origen, destino, "--modulo", MODULO, "--raiz", T / raiz_] + (["--red-local"] if local else [])
    orden += [] if SINPE else ["--tsa", f"{BASE}/tsa"]
    r = subprocess.run(list(map(str, orden)), env={**os.environ, "ESIGN_PIN_DE_PRUEBA": pin}, capture_output=True, text=True,
                       timeout=60)
    return r, destino.read_bytes() if destino.exists() else None


def qpdf(contenido, *opciones):
    (T / "q.pdf").write_bytes(contenido)
    subprocess.run(["qpdf", *opciones, T / "q.pdf", T / "q2.pdf"], check=True)
    return (T / "q2.pdf").read_bytes()


def muestras():
    sano = pdf_de_prueba(con_hueco=False)
    yield "tabla", sano
    yield "tabla comprimida", qpdf(sano, "--object-streams=generate")
    yield "linealizado", qpdf(sano, "--linearize")
    yield "dos revisiones", con_anotacion(sano, indirecta=True)
    yield "anotación directa", con_anotacion(sano, indirecta=False)
    yield "revisión sobre tabla comprimida", con_anotacion(qpdf(sano, "--object-streams=generate"), indirecta=True)
    yield "formulario", con_formulario(sano)
    doc = pdfium.PdfDocument.new()
    for _ in range(60):
        doc.new_page(612, 792).close()
    b = BytesIO()
    doc.save(b)
    yield "60 páginas de PDFium", b.getvalue()


def _escribir(e):
    b = BytesIO()
    e.write(b)
    # pyHanko saltea un número por revisión, y el prototipo todavía no acepta huecos.
    return b.getvalue()


def con_anotacion(pdf, *, indirecta):
    e = IncrementalPdfFileWriter(BytesIO(pdf))
    e._lastobj_id -= 1
    n = generic.pdf_name
    enlace = generic.DictionaryObject({n("/Type"): n("/Annot"), n("/Subtype"): n("/Link"), n("/Rect"): generic.ArrayObject(
        map(generic.FloatObject, (10.5, 10, 50, 50))), n("/Contents"): generic.TextStringObject("Ñandú (raro) \\ fin")})
    lista = generic.ArrayObject([e.add_object(enlace)])
    pagina, _ = e.find_page_for_modification(0)
    pagina.get_object()["/Annots"] = e.add_object(lista) if indirecta else lista
    e.mark_update(pagina)
    return _escribir(e)


def con_formulario(pdf):
    e = IncrementalPdfFileWriter(BytesIO(pdf))
    e._lastobj_id -= 1
    n = generic.pdf_name
    campo = e.add_object(generic.DictionaryObject({n("/FT"): n("/Tx"), n("/T"): generic.TextStringObject("Nombre"),
                                                   n("/V"): generic.TextStringObject("José")}))
    e.root["/AcroForm"] = e.add_object(generic.DictionaryObject({n("/Fields"): e.add_object(generic.ArrayObject([campo]))}))
    e.update_root()
    return _escribir(e)


def comprobar(original, firmado):
    assert firmado.startswith(original), "los bytes originales cambiaron"
    lector = PdfFileReader(BytesIO(firmado))
    assert not _tabla_con_huecos(lector), "la tabla quedó con huecos"
    raices = [raiz.asn1, *load_certs_from_pemder([RAIZ_REPO / "certificados" / "raiz-nacional-cr.pem"])]
    firma, = lector.embedded_regular_signatures
    sello, = lector.embedded_timestamp_signatures
    # Solo con lo que trae el PDF, sin red, y con la revocación obligatoria: así lo comprueba eSign.
    dss, contexto = DocumentSecurityStore.read_dss(lector), {"trust_roots": raices, "revocation_mode": "require"}
    estado = validate_pdf_signature(firma, dss.as_validation_context(contexto))
    assert estado.bottom_line and estado.timestamp_validity.trusted, estado.pretty_print_details()
    estado = validate_pdf_timestamp(sello, dss.as_validation_context(contexto))
    assert estado.intact and estado.valid and estado.trusted, "sello del documento"
    # Y con el procedimiento de ETSI EN 319 102-1 para firmas con archivo a largo plazo.
    reglas = CertValidationPolicySpec(
        trust_manager=SimpleTrustManager.build(raices), revinfo_policy=CertRevTrustPolicy(REQUIRE_REVINFO))
    lta = asyncio.run(ades_lta_validation(firma, PdfSignatureValidationSpec(SignatureValidationSpec(
        cert_validation_policy=reglas, revinfo_gathering_policy=RevocationInfoGatheringSpec(
            RevinfoOnlineFetchingRule.LOCAL_ONLY)))))
    assert lta.ades_subindic == AdESPassed.OK, lta.ades_subindic
    assert firma.signer_cert.subject.native["common_name"] == persona.nombre
    assert sello.compute_integrity_info() is None and sello.coverage.name.startswith("ENTIRE"), sello.coverage
    (T / "p.pdf").write_bytes(firmado)
    popp = subprocess.run(["pdfsig", "-nocert", T / "p.pdf"], capture_output=True, text=True).stdout
    assert popp.count("Signature is Valid") == 1, popp  # Poppler no verifica sellos de documento.
    chequeo = subprocess.run(["qpdf", "--check", T / "p.pdf"], capture_output=True, text=True)
    assert chequeo.returncode == 0, chequeo.stdout + chequeo.stderr
    # La página se ve igual fuera del aviso, y el aviso aparece.
    vistas = []
    for b in (original, firmado):
        doc = pdfium.PdfDocument(b)
        doc.init_forms()
        vistas.append(doc[0].render(scale=1).to_pil().convert("RGB"))
    antes, despues = vistas
    zona = (36, antes.height - 91, 277, antes.height - 35)
    assert antes.crop(zona).tobytes() != despues.crop(zona).tobytes(), "no se ve el aviso"
    for v in vistas:
        v.paste((0, 0, 0), zona)
    assert antes.tobytes() == despues.tobytes(), "cambió algo fuera del aviso"


fallos = 0


def caso(nombre, funcion):
    global fallos
    try:
        funcion()
        print("✔", nombre)
    except Exception as e:  # noqa: BLE001
        fallos += 1
        print("✘", nombre, "→", type(e).__name__, str(e)[:900])


def firma_buena(nombre, contenido):
    def probar():
        r, firmado = firmar(contenido, "bueno")
        assert r.returncode == 0, r.stderr
        SALIDA.mkdir(exist_ok=True)
        (SALIDA / f"{nombre}{'-sinpe' if SINPE else ''}.pdf").write_bytes(firmado)
        comprobar(contenido, firmado)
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


todas = list(muestras())
for nombre, contenido in todas[:1] if SINPE else todas:
    firma_buena(nombre, contenido)
if not SINPE:
    modo.add("sin ocsp")
    firma_buena("sin OCSP, con la CRL", todas[0][1])
    modo.clear()
    rechazo("PIN incorrecto", "PIN incorrecto", pin="999999")
    rechazo("certificado revocado", "REVOCADO", modos=["revocado"])
    rechazo("revocado en la CRL, sin OCSP", "REVOCADO", modos=["sin ocsp", "crl con la persona"])
    rechazo("autoridad revocada", "REVOCADO", modos=["emisora revocada"])
    rechazo("OCSP firmado por otro, y revocado en la CRL", "REVOCADO", modos=["ocsp impostor", "crl con la persona"])
    rechazo("raíz desconocida", "no es de confianza", raiz_="otra.pem")
    rechazo("sello de otro pedido", "otro pedido", modos=["sello ajeno"])
    rechazo("red local sin permiso", "No se encontró quién emitió", local=False)
    rechazo("PDF con huecos", "huecos", pdf_de_prueba(con_hueco=True))
    rechazo("PDF ya firmado", "ya tiene una firma", firmar(todas[0][1], "firmado")[1])
    rechazo("PDF cifrado", "protegido", qpdf(todas[0][1], "--encrypt", "", "x", "256", "--"))
    rechazo("archivo que no es PDF", "", b"hola")
print("\nTodo bien" if not fallos else f"\n{fallos} con fallos")
sys.exit(bool(fallos))
