"""Firma OOXML mediante el Agente GAUDI y comprobación del paquete antes de guardar."""

import asyncio
from base64 import b64decode
from dataclasses import dataclass
from hashlib import file_digest
import json
import os
from pathlib import Path
from posixpath import dirname, normpath, split
from shutil import copyfile
import subprocess
from tempfile import mkdtemp
from urllib.parse import unquote
from xml.etree import ElementTree as XML
from zipfile import BadZipFile, ZipFile

from asn1crypto import x509
from pyhanko_certvalidator import CertificateValidator, ValidationContext
from pyhanko_certvalidator.errors import PathBuildingError, ValidationError

from firma_movil import FirmaMovilPendiente, IdentidadMovil
from firma_visible import RAIZ_NACIONAL
from firmar_pdf import load_certs_from_pemder
from plataforma import ES_WINDOWS, SIN_CONSOLA, carpeta_datos


TIPOS_OFFICE = {
    ".docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    ".xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
    ".pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
}
FILTRO_OFFICE = ("Documentos de Office (*.docx;*.xlsx;*.pptx)",)
NS_TIPOS = "{http://schemas.openxmlformats.org/package/2006/content-types}"
NS_RELACIONES = "{http://schemas.openxmlformats.org/package/2006/relationships}"
ORIGEN_FIRMA = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin"
TIPO_FIRMA = "application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml"
TIPOS_FIRMA = {TIPO_FIRMA, "application/vnd.openxmlformats-package.digital-signature-origin",
               "application/vnd.openxmlformats-package.digital-signature-certificate"}
RELACIONES_DOCUMENTO = {base + "/officeDocument" for base in (
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships", "http://purl.oclc.org/ooxml/officeDocument/relationships",
)}

VERIFICAR_OPC = r"""
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName WindowsBase
$paquete = [System.IO.Packaging.Package]::Open($env:ESIGN_OFFICE, 'Open', 'Read')
try {
    $gestor = [System.IO.Packaging.PackageDigitalSignatureManager]::new($paquete)
    if (!$gestor.IsSigned -or $gestor.VerifySignatures($true).ToString() -ne 'Success') { exit 2 }
    $firmas = foreach ($firma in $gestor.Signatures) {
        if (!$firma.Signer) { exit 2 }
        $xml = $firma.Signature.GetXml()
        @{
            parte = $firma.SignaturePart.Uri.OriginalString
            certificado = [Convert]::ToBase64String($firma.Signer.GetRawCertData())
            cadena = @($xml.SelectNodes(".//*[local-name()='X509Certificate' and namespace-uri()='http://www.w3.org/2000/09/xmldsig#']") |
                ForEach-Object { $_.InnerText })
            partes = @($firma.SignedParts | ForEach-Object { $_.OriginalString })
            relaciones = @($firma.SignedRelationshipSelectors | ForEach-Object {
                @{ origen = $_.SourceUri.OriginalString; criterio = [string]$_.SelectorType; valor = $_.SelectionCriteria }
            })
        }
    }
    ConvertTo-Json -InputObject @($firmas) -Depth 5 -Compress
} finally {
    $paquete.Close()
}
"""


@dataclass(frozen=True)
class Relacion:
    origen: str
    id: str
    tipo: str
    destino: str
    modo: str


@dataclass(frozen=True)
class PaqueteOffice:
    principal: str
    partes: dict[str, tuple[str, bytes]]
    relaciones: frozenset[Relacion]
    firmas: dict[str, bytes]


@dataclass(frozen=True)
class SesionOffice:
    origen: Path
    archivo: Path
    identidad: IdentidadMovil
    original: PaqueteOffice
    estado_archivo: tuple[int, int]
    zona_windows: bytes | None = None


def _uri(nombre):
    return "/" + unquote(nombre).lstrip("/").casefold()


def _tipos_contenido(paquete):
    tipos = XML.fromstring(paquete.read("[Content_Types].xml"))
    if tipos.tag != NS_TIPOS + "Types":
        raise ValueError("El documento no tiene una tabla de tipos de Office válida.")
    extensiones = {tipo.attrib["Extension"].casefold(): tipo.attrib["ContentType"] for tipo in tipos.findall(NS_TIPOS + "Default")}
    partes = {_uri(tipo.attrib["PartName"]): tipo.attrib["ContentType"] for tipo in tipos.findall(NS_TIPOS + "Override")}
    for nombre in paquete.namelist():
        if nombre != "[Content_Types].xml" and not nombre.endswith("/"):
            ruta = _uri(nombre)
            tipo = partes.get(ruta) or extensiones.get(ruta.rpartition(".")[2])
            if not tipo:
                raise ValueError("El documento contiene una parte sin tipo de contenido.")
            yield nombre, ruta, tipo


def _origen_relaciones(ruta):
    if ruta == "/_rels/.rels":
        return "/"
    carpeta, archivo = split(ruta)
    if carpeta.endswith("/_rels") and archivo.endswith(".rels"):
        return carpeta.removesuffix("/_rels") + "/" + archivo.removesuffix(".rels")
    raise ValueError("El documento contiene relaciones de Office mal ubicadas.")


def _leer_relaciones(paquete, nombre, origen, partes_firma):
    xml = XML.fromstring(paquete.read(nombre))
    if xml.tag != NS_RELACIONES + "Relationships":
        raise ValueError("El documento contiene relaciones de Office inválidas.")
    ids = set()
    for item in xml.findall(NS_RELACIONES + "Relationship"):
        identificador, tipo, destino = (item.attrib[clave] for clave in ("Id", "Type", "Target"))
        modo = item.get("TargetMode", "Internal")
        if not identificador or identificador in ids or modo not in {"Internal", "External"}:
            raise ValueError("El documento contiene relaciones de Office ambiguas.")
        ids.add(identificador)
        if modo == "Internal":
            ruta, separador, fragmento = destino.partition("#")
            destino = _uri(normpath(ruta if ruta.startswith("/") else dirname(origen) + "/" + ruta))
            if origen == "/" and tipo == ORIGEN_FIRMA and destino in partes_firma and not separador:
                continue
            destino += separador + fragmento
        yield Relacion(origen, identificador, tipo, destino, modo)


def leer_paquete(ruta):
    esperado = TIPOS_OFFICE.get(ruta.suffix.lower())
    if esperado is None:
        raise ValueError("Elegí un archivo .docx, .xlsx o .pptx.")
    try:
        with ZipFile(ruta) as paquete:
            entradas = list(_tipos_contenido(paquete))
            if len({uri for _, uri, _ in entradas}) != len(entradas):
                raise ValueError("El documento contiene partes de Office duplicadas.")
            partes_firma = {uri for _, uri, tipo in entradas if tipo in TIPOS_FIRMA}
            partes, firmas, relaciones = {}, {}, set()
            for nombre, uri, tipo in entradas:
                if tipo == "application/vnd.openxmlformats-package.relationships+xml":
                    origen = _origen_relaciones(uri)
                    if origen not in partes_firma:
                        relaciones.update(_leer_relaciones(paquete, nombre, origen, partes_firma))
                elif uri not in partes_firma or tipo == TIPO_FIRMA:
                    with paquete.open(nombre) as archivo:
                        huella = file_digest(archivo, "sha256").digest()
                    if tipo == TIPO_FIRMA:
                        firmas[uri] = huella
                    else:
                        partes[uri] = (tipo, huella)
    except (BadZipFile, KeyError, XML.ParseError, NotImplementedError) as error:
        raise ValueError("No se pudo leer el documento como un archivo de Office válido.") from error

    principales = [r.destino for r in relaciones if r.origen == "/" and r.tipo in RELACIONES_DOCUMENTO and r.modo == "Internal"]
    if len(principales) != 1 or partes.get(principales[0], (None,))[0] != esperado:
        raise ValueError("El contenido del documento no coincide con su formato de Office.")
    return PaqueteOffice(principales[0], partes, frozenset(relaciones), firmas)


def preparar_office(origen, identidad):
    base = carpeta_datos() / "GAUDI" / "Office"
    base.mkdir(parents=True, exist_ok=True)
    carpeta = Path(mkdtemp(prefix="firma-", dir=base))
    archivo = carpeta / origen.name
    try:
        copyfile(origen, archivo)
        original = leer_paquete(archivo)
        zona = None
        if ES_WINDOWS:
            try:
                zona = Path(f"{origen}:Zone.Identifier").read_bytes()
            except OSError as error:
                # Algunos sistemas de archivos no admiten flujos de datos alternativos.
                if not isinstance(error, FileNotFoundError) and getattr(error, "winerror", None) not in {1, 50, 123}:
                    raise
    except (ValueError, OSError):
        archivo.unlink(missing_ok=True)
        carpeta.rmdir()
        raise
    estado = archivo.stat()
    return SesionOffice(origen, archivo, identidad, original, (estado.st_size, estado.st_mtime_ns), zona)


def _firmas_opc(archivo):
    if not ES_WINDOWS:
        raise ValueError("La comprobación de firmas de Office requiere Windows.")
    powershell = Path(os.environ["WINDIR"]) / "System32" / "WindowsPowerShell" / "v1.0" / "powershell.exe"
    resultado = subprocess.run(
        [str(powershell), "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", VERIFICAR_OPC],
        env={**os.environ, "ESIGN_OFFICE": str(archivo)}, capture_output=True, timeout=30,
        creationflags=SIN_CONSOLA,
    )
    if resultado.returncode:
        raise ValueError("Windows no pudo verificar la firma nativa del documento de Office.")
    return json.loads(resultado.stdout.decode("utf-8-sig"))


def _verificar_cobertura(original, firma):
    # Office deja que las propiedades descriptivas y la miniatura queden fuera de la firma.
    partes = {uri for uri in original.partes if not uri.startswith("/docprops/")}
    partes.add(original.principal)
    firmadas = {_uri(uri) for uri in firma["partes"]}
    selectores = {(_uri(s["origen"]), s["criterio"], s["valor"]) for s in firma["relaciones"]}
    relaciones = (r for r in original.relaciones if r.origen in partes or r.origen == "/" and r.tipo in RELACIONES_DOCUMENTO)
    if not partes <= firmadas or any((r.origen, "Id", r.id) not in selectores and
                                      (r.origen, "Type", r.tipo) not in selectores for r in relaciones):
        raise ValueError("La firma no protege todo el contenido del documento de Office.")


async def _validar_certificado(certificado, cadena, raices):
    contexto = ValidationContext(trust_roots=raices, allow_fetching=True, revocation_mode="require")
    try:
        await CertificateValidator(certificado, cadena, validation_context=contexto).async_validate_usage({"non_repudiation"})
    except (PathBuildingError, ValidationError) as error:
        raise ValueError("No se pudo verificar el certificado de firma contra la raíz nacional y sus datos de revocación.") from error
    finally:
        await contexto.aclose()


def verificar_office(sesion, archivo, raices=None):
    resultado = leer_paquete(archivo)
    if resultado.partes != sesion.original.partes or resultado.relaciones != sesion.original.relaciones:
        raise ValueError("La copia de GAUDI no coincide con el contenido del documento de Office que seleccionaste.")
    anteriores = set(sesion.original.firmas.values())
    if not anteriores.issubset(resultado.firmas.values()):
        raise ValueError("La copia de GAUDI cambió las firmas que ya estaban en el documento.")
    nuevas = {parte for parte, huella in resultado.firmas.items() if huella not in anteriores}
    if not nuevas:
        raise FirmaMovilPendiente("Todavía no aparece una firma nueva en el documento.")

    firmas = {_uri(firma["parte"]): firma for firma in _firmas_opc(archivo)}
    if not nuevas <= firmas.keys():
        raise ValueError("Windows no reconoció la firma nueva en el paquete de Office.")
    raices = list(load_certs_from_pemder([RAIZ_NACIONAL])) if raices is None else raices
    for parte in nuevas:
        firma = firmas[parte]
        _verificar_cobertura(sesion.original, firma)
        certificado = x509.Certificate.load(b64decode(firma["certificado"]))
        if not sesion.identidad.coincide(certificado):
            raise ValueError("El certificado que firmó el documento difiere de la identidad indicada.")
        cadena = [x509.Certificate.load(b64decode(c)) for c in firma["cadena"]]
        asyncio.run(_validar_certificado(certificado, cadena, raices))
