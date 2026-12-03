from datetime import datetime, timedelta, timezone
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from asn1crypto import x509
from cryptography import x509 as crypto_x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.hazmat.primitives.serialization import pkcs12
from cryptography.x509.oid import NameOID

import firma_app
import firma_office
from firma_movil import FirmaMovilPendiente, IdentidadMovil


ARCHIVOS = {".docx": "word/document.xml", ".xlsx": "xl/workbook.xml", ".pptx": "ppt/presentation.xml"}
IDENTIDAD = IdentidadMovil("Andrea Morales Vega", "1-0123-4567", "Cédula")
PREFIJO = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/"


def crear_paquete(ruta, *, documento="<prueba/>", firma=False, relacion="rId1"):
    principal = ARCHIVOS[ruta.suffix]
    firmas = (f'<Override PartName="/_xmlsignatures/firma.xml" ContentType="{firma_office.TIPO_FIRMA}"/>'
              '<Override PartName="/_xmlsignatures/origen.sigs" '
              'ContentType="application/vnd.openxmlformats-package.digital-signature-origin"/>') if firma else ""
    origen = (f'<Relationship Id="rId2" Type="{firma_office.ORIGEN_FIRMA}" Target="_xmlsignatures/origen.sigs"/>') if firma else ""
    with ZipFile(ruta, "w") as paquete:
        paquete.writestr("[Content_Types].xml", f'''<Types xmlns="{firma_office.NS_TIPOS[1:-1]}">
            <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
            <Override PartName="/{principal}" ContentType="{firma_office.TIPOS_OFFICE[ruta.suffix]}"/>
            {firmas}</Types>''')
        paquete.writestr("_rels/.rels", f'''<Relationships xmlns="{firma_office.NS_RELACIONES[1:-1]}">
            <Relationship Id="{relacion}" Type="{PREFIJO}officeDocument" Target="{principal}"/>
            {origen}</Relationships>''')
        paquete.writestr(principal, documento)
        if firma:
            paquete.writestr("_xmlsignatures/origen.sigs", b"")
            paquete.writestr("_xmlsignatures/firma.xml", b"<firma-simulada/>")


def certificado_prueba():
    clave = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    nombre = crypto_x509.Name([
        crypto_x509.NameAttribute(NameOID.COMMON_NAME, IDENTIDAD.nombre + " (FIRMA)"),
        crypto_x509.NameAttribute(NameOID.SERIAL_NUMBER, "CPF-01-0123-4567"),
    ])
    ahora = datetime.now(timezone.utc)
    cert = (crypto_x509.CertificateBuilder().issuer_name(nombre).subject_name(nombre).public_key(clave.public_key())
            .serial_number(crypto_x509.random_serial_number()).not_valid_before(ahora - timedelta(hours=1))
            .not_valid_after(ahora + timedelta(days=1))
            .add_extension(crypto_x509.KeyUsage(True, True, False, False, False, False, False, False, False), critical=True)
            .sign(clave, hashes.SHA256()))
    return cert, clave


FIRMAR_OPC_PRUEBA = r"""
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName WindowsBase
$certificado = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new($env:ESIGN_PRUEBA_PFX)
$paquete = [System.IO.Packaging.Package]::Open($env:ESIGN_PRUEBA_ARCHIVO, 'Open', 'ReadWrite')
try {
    $gestor = [System.IO.Packaging.PackageDigitalSignatureManager]::new($paquete)
    $gestor.CertificateOption = [System.IO.Packaging.CertificateEmbeddingOption]::InSignaturePart
    $gestor.HashAlgorithm = 'http://www.w3.org/2001/04/xmlenc#sha256'
    $partes = [Uri[]]@($paquete.GetParts() | Where-Object {
        $_.ContentType -ne 'application/vnd.openxmlformats-package.relationships+xml'
    } | ForEach-Object { $_.Uri })
    $relaciones = [System.IO.Packaging.PackageRelationshipSelector[]]@($paquete.GetRelationships() | ForEach-Object {
        [System.IO.Packaging.PackageRelationshipSelector]::new($_.SourceUri, 'Id', $_.Id)
    })
    $null = $gestor.Sign($partes, $certificado, $relaciones)
} finally {
    $paquete.Close()
}
"""


class PruebasOffice(unittest.TestCase):
    def setUp(self):
        self.carpeta = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch.object(firma_office, "carpeta_datos", return_value=self.carpeta / "perfil"))

    def test_prepara_copia_inalterada_para_cada_formato(self):
        for sufijo in ARCHIVOS:
            with self.subTest(sufijo=sufijo):
                origen = self.carpeta / ("original" + sufijo)
                crear_paquete(origen)
                sesion = firma_office.preparar_office(origen, IDENTIDAD)
                self.assertEqual(sesion.archivo.read_bytes(), origen.read_bytes())
                self.assertEqual(sesion.original.principal, "/" + ARCHIVOS[sufijo])
                with self.assertRaises(FirmaMovilPendiente):
                    firma_office.verificar_office(sesion, sesion.archivo)

    def test_rechaza_copia_que_cambio_contenido_o_relaciones(self):
        origen = self.carpeta / "original.docx"
        copia = self.carpeta / "copia.docx"
        crear_paquete(origen)
        sesion = firma_office.preparar_office(origen, IDENTIDAD)
        for opciones in ({"documento": "<otro/>"}, {"relacion": "rId3"}):
            with self.subTest(opciones=opciones):
                crear_paquete(copia, firma=True, **opciones)
                with self.assertRaisesRegex(ValueError, "no coincide con el contenido"):
                    firma_office.verificar_office(sesion, copia)

    def test_rechaza_firma_que_no_cubre_la_relacion_principal(self):
        origen = self.carpeta / "original.xlsx"
        copia = self.carpeta / "copia.xlsx"
        crear_paquete(origen)
        crear_paquete(copia, firma=True)
        sesion = firma_office.preparar_office(origen, IDENTIDAD)
        firmas = [{"parte": "/_xmlsignatures/firma.xml", "partes": [sesion.original.principal], "relaciones": []}]
        with patch.object(firma_office, "_firmas_opc", return_value=firmas):
            with self.assertRaisesRegex(ValueError, "no protege todo"):
                firma_office.verificar_office(sesion, copia, raices=[])

    @unittest.skipUnless(os.name == "nt", "el verificador OPC de Windows se prueba en GitHub Actions")
    def test_verifica_firma_opc_real_en_los_tres_formatos(self):
        cert, clave = certificado_prueba()
        pfx = self.carpeta / "identidad.pfx"
        pfx.write_bytes(pkcs12.serialize_key_and_certificates(b"prueba", clave, cert, None, serialization.NoEncryption()))
        raiz = x509.Certificate.load(cert.public_bytes(serialization.Encoding.DER))
        powershell = Path(os.environ["WINDIR"]) / "System32" / "WindowsPowerShell" / "v1.0" / "powershell.exe"
        zona = b"[ZoneTransfer]\r\nZoneId=3\r\n"
        for sufijo in ARCHIVOS:
            with self.subTest(sufijo=sufijo):
                origen = self.carpeta / ("original" + sufijo)
                crear_paquete(origen)
                if sufijo == ".docx":
                    Path(f"{origen}:Zone.Identifier").write_bytes(zona)
                sesion = firma_office.preparar_office(origen, IDENTIDAD)
                resultado = subprocess.run(
                    [str(powershell), "-NoProfile", "-NonInteractive", "-Command", FIRMAR_OPC_PRUEBA],
                    env={**os.environ, "ESIGN_PRUEBA_PFX": str(pfx), "ESIGN_PRUEBA_ARCHIVO": str(sesion.archivo)},
                    capture_output=True, timeout=25,
                )
                self.assertEqual(resultado.returncode, 0, resultado.stderr.decode(errors="replace"))
                firma_office.verificar_office(sesion, sesion.archivo, raices=[raiz])
                with self.assertRaisesRegex(ValueError, "difiere de la identidad"):
                    otra = firma_office.SesionOffice(origen, sesion.archivo, IdentidadMovil("Otra Persona", "1-0123-4567", "Cédula"),
                                                    sesion.original, sesion.estado_archivo)
                    firma_office.verificar_office(otra, sesion.archivo, raices=[raiz])
                if sufijo == ".docx":
                    with (patch.object(firma_app, "cargar_identidad", return_value=None),
                          patch.object(firma_app, "guardar_identidad"),
                          patch.object(firma_app, "verificar_office", side_effect=lambda s, a: firma_office.verificar_office(s, a, [raiz]))):
                        app = firma_app.Aplicacion()
                        app._office_sesion = sesion
                        salida = app._guardar_office(sesion.archivo)
                    destino = self.carpeta / salida["archivo"]
                    self.assertEqual(Path(f"{destino}:Zone.Identifier").read_bytes(), zona)
                self.assertFalse(firma_office.leer_paquete(origen).firmas)
