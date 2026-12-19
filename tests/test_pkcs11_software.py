"""Firma completa con un token PKCS#11 de software (SoftHSM) en lugar de una tarjeta.

Cubre el camino real de la tarjeta sin lector: detección del controlador, PIN, firma PAdES con aviso visible,
sello de tiempo y validación. Se omite si SoftHSM no está instalado.
"""

import asyncio
from datetime import datetime, timedelta, timezone
from io import BytesIO
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from asn1crypto import crl, keys, x509
from cryptography import x509 as cx
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID
import pkcs11
from pkcs11.util.rsa import encode_rsa_public_key
import pypdfium2 as pdfium
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.timestamps.dummy_client import DummyTimeStamper
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko_certvalidator import ValidationContext
from pyhanko_certvalidator.registry import SimpleCertificateStore

from aviso_pdf import Diseno, Recuadro
import firma_visible
import firmar_pdf
from test_tabla_con_huecos import pdf_de_prueba


PIN = "123456"
MODULOS = (
    os.environ.get("SOFTHSM2_MODULE", ""),
    "/opt/homebrew/lib/softhsm/libsofthsm2.so",
    "/usr/local/lib/softhsm/libsofthsm2.so",
    "/usr/lib/softhsm/libsofthsm2.so",
    "/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so",
)
MODULO = next((Path(ruta) for ruta in MODULOS if ruta and Path(ruta).is_file()), None)


def _nombre(comun, serie=None):
    atributos = [cx.NameAttribute(NameOID.COMMON_NAME, comun)]
    if serie:
        atributos.append(cx.NameAttribute(NameOID.SERIAL_NUMBER, serie))
    return cx.Name(atributos)


def _certificado(sujeto, publica, emisor, clave_emisor, *, ca=False, sello=False, firma=False):
    ahora = datetime.now(timezone.utc)
    constructor = (
        cx.CertificateBuilder().subject_name(sujeto).issuer_name(emisor).public_key(publica)
        .serial_number(cx.random_serial_number()).not_valid_before(ahora - timedelta(days=1))
        .not_valid_after(ahora + timedelta(days=365))
        .add_extension(cx.BasicConstraints(ca, None), critical=True)
        .add_extension(cx.KeyUsage(not ca, firma, False, False, False, ca, ca, False, False), critical=True)
        .add_extension(cx.SubjectKeyIdentifier.from_public_key(publica), critical=False)
        .add_extension(cx.AuthorityKeyIdentifier.from_issuer_public_key(clave_emisor.public_key()), critical=False)
    )
    if sello:
        constructor = constructor.add_extension(cx.ExtendedKeyUsage([ExtendedKeyUsageOID.TIME_STAMPING]), critical=True)
    return constructor.sign(clave_emisor, hashes.SHA256())


def _asn1(certificado):
    return x509.Certificate.load(certificado.public_bytes(serialization.Encoding.DER))


@unittest.skipIf(MODULO is None or shutil.which("softhsm2-util") is None, "SoftHSM no está instalado")
class PruebasTokenDeSoftware(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        carpeta = Path(cls.enterClassContext(TemporaryDirectory()))
        (carpeta / "tokens").mkdir()
        configuracion = carpeta / "softhsm2.conf"
        configuracion.write_text(f"directories.tokendir = {carpeta / 'tokens'}\nobjectstore.backend = file\n")
        cls.enterClassContext(patch.dict(os.environ, {"SOFTHSM2_CONF": str(configuracion)}))
        subprocess.run(["softhsm2-util", "--init-token", "--free", "--label", "BCCR", "--pin", PIN, "--so-pin", "000000"],
                       check=True, capture_output=True)
        cls.carpeta = carpeta

        # Jerarquía de prueba: raíz, persona firmante en el token y autoridad de sellado.
        claves = [rsa.generate_private_key(65537, 2048) for _ in range(2)]
        raiz = _nombre("CA RAIZ DE PRUEBA")
        cls.raiz = _certificado(raiz, claves[0].public_key(), raiz, claves[0], ca=True)
        tsa = _certificado(_nombre("TSA DE PRUEBA"), claves[1].public_key(), raiz, claves[0], sello=True)
        ahora = datetime.now(timezone.utc)
        lista = (cx.CertificateRevocationListBuilder().issuer_name(raiz).last_update(ahora - timedelta(hours=1))
                 .next_update(ahora + timedelta(days=7)).add_extension(cx.CRLNumber(1), critical=False)
                 .add_extension(cx.AuthorityKeyIdentifier.from_issuer_public_key(claves[0].public_key()), critical=False)
                 .sign(claves[0], hashes.SHA256()))

        token = pkcs11.lib(str(MODULO)).get_token(token_label="BCCR")
        with token.open(rw=True, user_pin=PIN) as sesion:
            publica, _ = sesion.generate_keypair(pkcs11.KeyType.RSA, 2048, label="Firma", id=b"\x01", store=True)
            clave_publica = serialization.load_der_public_key(
                keys.PublicKeyInfo.wrap(keys.RSAPublicKey.load(encode_rsa_public_key(publica)), "rsa").dump())
            firma = _certificado(_nombre("ANDREA MORALES VEGA (FIRMA)", "CPF-01-0123-0456"), clave_publica, raiz, claves[0],
                                 firma=True)
            sesion.create_object({
                pkcs11.Attribute.CLASS: pkcs11.ObjectClass.CERTIFICATE,
                pkcs11.Attribute.CERTIFICATE_TYPE: pkcs11.CertificateType.X_509,
                pkcs11.Attribute.TOKEN: True, pkcs11.Attribute.LABEL: "Firma", pkcs11.Attribute.ID: b"\x01",
                pkcs11.Attribute.VALUE: firma.public_bytes(serialization.Encoding.DER),
                pkcs11.Attribute.SUBJECT: firma.subject.public_bytes(),
                pkcs11.Attribute.ISSUER: firma.issuer.public_bytes(),
                pkcs11.Attribute.SERIAL_NUMBER: _asn1(firma)["tbs_certificate"]["serial_number"].dump(),
            })

        cls.certificados = [_asn1(c) for c in (cls.raiz, tsa, firma)]
        clave_tsa = keys.PrivateKeyInfo.load(claves[1].private_bytes(
            serialization.Encoding.DER, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
        registro = SimpleCertificateStore()
        registro.register_multiple(cls.certificados)
        cls.lista = crl.CertificateList.load(lista.public_bytes(serialization.Encoding.DER))

        class Sellador(firmar_pdf.SelladorConAvance, DummyTimeStamper):
            def __init__(self, *args, avance, **opciones):
                DummyTimeStamper.__init__(self, tsa_cert=cls.certificados[1], tsa_key=clave_tsa, certs_to_embed=registro)
                self.avance, self.firma_sellada = avance, False

            async_request_tsa_response = DummyTimeStamper.async_request_tsa_response

        cls.sellador = Sellador

    def _contexto(self, **_):
        return ValidationContext(trust_roots=[self.certificados[0]], other_certs=self.certificados, crls=[self.lista],
                                 allow_fetching=False, revocation_mode="require")

    def test_detecta_el_token_y_firma_con_aviso(self):
        tarjeta = firma_visible.detectar_tarjeta(MODULO)
        self.assertEqual(tarjeta.configuracion.cert_label, "Firma")

        sano = BytesIO()
        with pdfium.PdfDocument.new() as pdf:
            pdf.new_page(612, 792).close()
            pdf.save(sano)
        # Con huecos en la tabla de objetos, la firma va sobre una copia reescrita.
        for nombre, origen in (("sano", sano.getvalue()), ("con-huecos", pdf_de_prueba(con_hueco=True))):
            with self.subTest(pdf=nombre):
                self._firmar_y_validar(tarjeta, origen, self.carpeta / f"{nombre}-firmado.pdf")
                firmado = (self.carpeta / f"{nombre}-firmado.pdf").read_bytes()
                self.assertEqual(firmado.startswith(origen), nombre == "sano")

    def _firmar_y_validar(self, tarjeta, origen, destino):
        aviso = firma_visible.AvisoVisible(0, Recuadro.ubicar("estandar", 40, 600, 1, (612, 792)), Diseno("roseta"))
        pasos = []
        with patch.object(firmar_pdf, "SelladorConAvance", self.sellador), \
                patch.object(firmar_pdf, "ValidationContext", self._contexto):
            asyncio.run(firmar_pdf.firmar_con_pkcs11(
                origen, destino, "He revisado este documento", tarjeta.configuracion, PIN,
                [self.certificados[0]], aviso=aviso, avance=pasos.append, token=tarjeta.token,
            ))

        self.assertEqual(pasos, ["sello", "validacion"])
        lector = PdfFileReader(BytesIO(destino.read_bytes()))
        firma = lector.embedded_regular_signatures[0]
        estado = validate_pdf_signature(firma, self._contexto())
        self.assertTrue(estado.bottom_line)
        self.assertTrue(estado.timestamp_validity.valid)
        self.assertEqual(firma.signer_cert.subject.native["common_name"], "ANDREA MORALES VEGA (FIRMA)")
        self.assertEqual(len(lector.embedded_timestamp_signatures), 1)

    def test_pin_incorrecto(self):
        tarjeta = firma_visible.detectar_tarjeta(MODULO)
        with self.assertRaises(pkcs11.PinIncorrect):
            with tarjeta.token.open(user_pin="999999"):
                pass
