"""Lo que comparten las pruebas: una autoridad con su servidor, un token de software y PDF de muestra."""

from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import mkdtemp
from threading import Thread
from time import monotonic, sleep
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
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.sign.timestamps.dummy_client import DummyTimeStamper
from pyhanko_certvalidator.registry import SimpleCertificateStore

RAIZ_REPO = Path(__file__).resolve().parents[2]
# En Docker, `target` está en /salida. En una Mac se usa el del repositorio.
COMPILADO = Path("/salida") if Path("/salida").is_dir() else RAIZ_REPO / "rust" / "target"
sys.path[:0] = [str(RAIZ_REPO), str(RAIZ_REPO / "tests")]
from test_tabla_con_huecos import pdf_de_prueba  # noqa: E402

SALIDA = COMPILADO / "firmados"
MODULO = next(r for r in ("/usr/lib/softhsm/libsofthsm2.so", "/opt/homebrew/lib/softhsm/libsofthsm2.so") if Path(r).is_file())
PIN = "123456"
# De quién es la tarjeta y quién la emitió. Las capturas del README usan otros nombres.
NOMBRE, SERIE, EMISORA = os.environ.get("ESIGN_PRUEBA_PERSONA", "ANDREA MUÑOZ VEGA|CPF-01-0123-0456|CA EMISORA DE PRUEBA").split("|")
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
emisora = Autoridad(EMISORA, politica, ca=True)
respondedor = Autoridad("OCSP DE PRUEBA", emisora, eku=EKU.OCSP_SIGNING, sin_revision=True)
impostor = Autoridad("OCSP IMPOSTOR", politica, eku=EKU.OCSP_SIGNING, sin_revision=True)
tsa = Autoridad("TSA DE PRUEBA", politica, eku=EKU.TIME_STAMPING)
otra_raiz = Autoridad("OTRA RAIZ", ca=True)

# Lo que cada caso de error cambia en el servidor.
modo = set()
pedidos = set()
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
    pedidos.add(self.path)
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
        firma = Autoridad(f"{NOMBRE} (FIRMA)", emisora, publica=ser.load_der_public_key(spki), ocsp_url=True,
                          firma=True, serie=SERIE)
        autenticacion = Autoridad(f"{NOMBRE} (AUTENTICACION)", emisora)
        for etiqueta, id_, c in (("Firma", b"\x01", firma), ("Autenticacion", b"\x02", autenticacion)):
            sesion.create_object({
                A.CLASS: pkcs11.ObjectClass.CERTIFICATE, A.CERTIFICATE_TYPE: pkcs11.CertificateType.X_509, A.TOKEN: True,
                A.LABEL: etiqueta, A.ID: id_, A.VALUE: c.der, A.SUBJECT: c.cert.subject.public_bytes(),
                A.ISSUER: c.cert.issuer.public_bytes(), A.SERIAL_NUMBER: c.asn1["tbs_certificate"]["serial_number"].dump()})
    return firma


persona = crear_token()
(T / "raiz.pem").write_bytes(raiz.cert.public_bytes(ser.Encoding.PEM))
(T / "otra.pem").write_bytes(otra_raiz.cert.public_bytes(ser.Encoding.PEM))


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


def guardar_pdf(e):
    b = BytesIO()
    e.write(b)
    return b.getvalue()


def girado(rotacion, caja="[0 0 612 792]", recorte=""):
    """Tres páginas: la del medio está rotada y recortada, y hereda el giro de su carpeta."""
    flujo = b"0.2 0.4 0.8 rg 60 60 99 99 re f 0.9 0.5 0.1 rg 200 500 150 40 re f"
    hoja = b"<< /Type /Page /Parent %d 0 R /MediaBox " + caja.encode() + b" " + recorte.encode() + b" /Contents 7 0 R /Resources << >> >>"
    objetos = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [3 0 R 4 0 R 6 0 R] /Count 3 >>", hoja % 2,
               b"<< /Type /Pages /Parent 2 0 R /Kids [5 0 R] /Count 1 /Rotate %d >>" % rotacion, hoja % 4, hoja % 2,
               b"<< /Length %d >>\nstream\n" % len(flujo) + flujo + b"\nendstream"]
    pdf, tabla = b"%PDF-1.4\n", b"0000000000 65535 f \n"
    for n, cuerpo in enumerate(objetos, 1):
        tabla += b"%010d 00000 n \n" % len(pdf)
        pdf += b"%d 0 obj\n" % n + cuerpo + b"\nendobj\n"
    return pdf + b"xref\n0 8\n" + tabla + b"trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % len(pdf)


def certificado(pdf, permiso):
    """Una certificación con el formato justo para que se lean sus permisos. La firma en sí no es válida."""
    n, dic = generic.pdf_name, generic.DictionaryObject
    e = IncrementalPdfFileWriter(BytesIO(pdf))
    firma = e.add_object(dic({n("/Type"): n("/Sig"), n("/Reference"): generic.ArrayObject([dic({
        n("/TransformMethod"): n("/DocMDP"), n("/TransformParams"): dic({n("/P"): generic.NumberObject(permiso)})})])}))
    e.root["/Perms"] = dic({n("/DocMDP"): firma})
    e.update_root()
    return guardar_pdf(e)


def con_metadatos(pdf):
    e = IncrementalPdfFileWriter(BytesIO(pdf))
    n = generic.pdf_name
    e.root["/Metadata"] = e.add_object(generic.StreamObject(
        {n("/Type"): n("/Metadata"), n("/Subtype"): n("/XML")}, stream_data=(
            b"<x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'/>"
            b"</x:xmpmeta>")))
    e.update_root()
    e.set_info(generic.DictionaryObject({n("/Producer"): generic.TextStringObject("Otro programa")}))
    b = BytesIO()
    e._update_meta = lambda: None
    e.write(b)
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
    return guardar_pdf(e)


def con_formulario(pdf):
    e = IncrementalPdfFileWriter(BytesIO(pdf))
    e._lastobj_id -= 1
    n = generic.pdf_name
    campo = e.add_object(generic.DictionaryObject({n("/FT"): n("/Tx"), n("/T"): generic.TextStringObject("Nombre"),
                                                   n("/V"): generic.TextStringObject("José")}))
    e.root["/AcroForm"] = e.add_object(generic.DictionaryObject({n("/Fields"): e.add_object(generic.ArrayObject([campo]))}))
    e.update_root()
    return guardar_pdf(e)


def ver(contenido, pagina):
    doc = pdfium.PdfDocument(contenido)
    doc.init_forms()
    return doc[pagina].render(scale=2).to_pil().convert("RGB")


def con_agente(original, firmar, raiz_=raiz, espera=30):
    """Corre el programa de consola y hace de Agente GAUDI: firma la copia que aparece y la escribe de a poco."""
    casa, origen = Path(mkdtemp(dir=T)), T / f"con-agente{original.suffix}"
    shutil.copyfile(original, origen)
    for anterior in T.glob("con-agente-firmado-rust*"):
        anterior.unlink()
    (casa / "eSign").mkdir()
    (casa / "eSign" / "identidad.json").write_text(json.dumps(
        {"nombre": "Andrea Muñoz Vega", "identificacion": "1-0123-0456", "tipo": "Cédula"}))
    (T / "raiz-agente.pem").write_bytes(raiz_.cert.public_bytes(ser.Encoding.PEM))
    p = subprocess.Popen([COMPILADO / "debug" / "esign-motor", "gaudi", origen, "--raiz", T / "raiz-agente.pem", "--red-local"],
                         env={**os.environ, "XDG_DATA_HOME": str(casa)}, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    limite, copias = monotonic() + espera, []
    while not copias and p.poll() is None and monotonic() < limite:
        sleep(0.05)
        copias = [c for c in (casa / "eSign" / "GAUDI").rglob(f"*{original.suffix}") if c.stat().st_size]
    if copias:
        firmado = firmar(copias[0])
        with copias[0].open("wb") as f:
            for i in range(0, len(firmado), len(firmado) // 3 + 1):
                f.write(firmado[i:i + len(firmado) // 3 + 1])
                f.flush()
                sleep(0.4)
    salida, errores = p.communicate(timeout=espera)
    destino = T / f"con-agente-firmado-rust{original.suffix}"
    return p.returncode, salida + errores, destino.read_bytes() if destino.exists() else None, list((casa / "eSign" / "GAUDI").rglob("firma-*"))


fallos = []


def caso(nombre, funcion):
    try:
        funcion()
        print("✔", nombre)
    except Exception as e:  # noqa: BLE001
        fallos.append(nombre)
        print("✘", nombre, "→", type(e).__name__, str(e)[:900])


def terminar():
    print(f"\n{len(fallos)} con fallos: {', '.join(fallos)}" if fallos else "\nTodo bien")
    sys.exit(bool(fallos))
