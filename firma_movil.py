from contextlib import closing
from dataclasses import asdict, dataclass, replace
from datetime import datetime
from io import BytesIO
import json
import os
from pathlib import Path
import re
import subprocess
from shutil import rmtree
from tempfile import TemporaryDirectory, mkdtemp
from time import time
from unicodedata import normalize

from PIL import ImageChops
import pypdfium2 as pdfium

from aviso_pdf import PDFIUM, ZONA, DatosAviso, Diseno, exportar_aviso, huella_documento
from firma_visible import RAIZ_NACIONAL, datos_certificado
from firmar_pdf import definir_productor, load_certs_from_pemder, publicar_copia
from gaudi_etiquetas import politica_gaudi
from plataforma import guardar_json  # noqa: F401  Se usa acá y se reexporta.
from plataforma import (
    ES_MACOS, ES_WINDOWS, SIN_CONSOLA, abrir_aplicacion, carpeta_datos, carpeta_gaudi, conservar_zona_windows,
    leer_zona_windows, mostrar_en_carpeta,
)
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.pdf_utils.writer import copy_into_new_writer
from pyhanko.sign.validation import validate_pdf_signature, validate_pdf_timestamp
from pyhanko.sign.validation.dss import DocumentSecurityStore
from pyhanko.sign.validation.status import SignatureCoverageLevel


TIPOS_IDENTIFICACION = ("Cédula", "DIMEX", "DIDI", "Identificación")
# Identificador del Agente GAUDI para macOS (docs/macos-reconocimiento.md).
AGENTE_GAUDI_MACOS = "com.bccr.Firmador-BCCR-Bmac.CFBundleIdentifier"
ACCION_GAUDI = r"""
$ErrorActionPreference = 'Stop'
$archivo = Get-Item -LiteralPath $env:FIRMA_PDF_GAUDI
$shell = New-Object -ComObject Shell.Application
$item = $shell.Namespace($archivo.DirectoryName).ParseName($archivo.Name)
$accion = $item.Verbs() | Where-Object { $_.Name.Replace('&','').Trim() -eq 'Agente GAUDI Firmar' } | Select-Object -First 1
if ($null -eq $accion) { exit 3 }
$accion.DoIt()
"""
ABRIR_AGENTE_GAUDI = r"""
$ErrorActionPreference = 'Stop'
$agente = Get-StartApps | Where-Object { $_.Name -in @('Agente GAUDI', 'GAUDI') } | Select-Object -First 1
if ($null -eq $agente) { exit 3 }
Start-Process -FilePath "$env:WINDIR\explorer.exe" -ArgumentList "shell:AppsFolder\$($agente.AppID)"
"""


class FirmaMovilPendiente(ValueError):
    pass


@dataclass(frozen=True)
class IdentidadMovil:
    nombre: str
    identificacion: str
    tipo: str

    def coincide(self, certificado):
        datos = datos_certificado(certificado)

        def normalizar(texto):
            return "".join(c for c in normalize("NFKD", texto).casefold() if c.isalnum())

        esperada = normalizar(self.identificacion)
        firmada = normalizar(datos.identificacion)
        if self.tipo == datos.tipo_identificacion == "Cédula":
            esperada, firmada = esperada.lstrip("0"), firmada.lstrip("0")
        return self.tipo == datos.tipo_identificacion and esperada == firmada and (
            normalizar(self.nombre) == normalizar(datos.nombre)
        )


def cargar_identidad(ruta=None):
    ruta = carpeta_datos() / "identidad.json" if ruta is None else ruta
    try:
        valores = json.loads(ruta.read_text(encoding="utf-8"))
        identidad = IdentidadMovil(**valores)
    except (OSError, TypeError, ValueError):
        return None
    campos = (identidad.nombre, identidad.identificacion, identidad.tipo)
    if not all(isinstance(campo, str) and campo.strip() for campo in campos):
        return None
    return identidad if identidad.tipo in TIPOS_IDENTIFICACION else None


def guardar_identidad(identidad, ruta=None):
    ruta = carpeta_datos() / "identidad.json" if ruta is None else ruta
    guardar_json(ruta, asdict(identidad))


def limpiar_copias_gaudi():
    base = carpeta_gaudi()
    vencimiento = time() - 24 * 60 * 60
    for carpeta in (base, base / "Office"):
        for solicitud in carpeta.glob("firma-*"):
            try:
                if (re.fullmatch(r"firma-[a-z0-9_]{8}", solicitud.name)
                        and solicitud.is_dir() and solicitud.stat().st_mtime < vencimiento):
                    rmtree(solicitud)
            except OSError:
                continue


@dataclass(frozen=True)
class SesionMovil:
    archivo: Path
    contenido: bytes
    indice: int
    identidad: IdentidadMovil
    origen: Path | None = None
    conserva_etiquetas: bool = False
    zona_windows: bytes | None = None


@dataclass(frozen=True)
class RespuestaMovil:
    contenido: bytes
    hora: datetime
    sello_del_documento: bool


def _quitar_etiquetas(escritor):
    raiz = escritor.root
    raiz.pop("/StructTreeRoot", None)
    raiz.pop("/MarkInfo", None)
    for indice in range(raiz["/Pages"]["/Count"]):
        referencia, _ = escritor.find_page_for_modification(indice)
        pagina = referencia.get_object()
        pagina.pop("/StructParents", None)
        if pagina.get("/Tabs") == "/S":
            del pagina["/Tabs"]
        if "/Annots" in pagina:
            for referencia_anotacion in pagina["/Annots"]:
                referencia_anotacion.get_object().pop("/StructParent", None)


def _reescribir(escritor):
    """Copia completa en una sola revisión y con todos los objetos numerados sin saltos.

    Al insertar el aviso, PDFium deja huecos en la tabla de objetos. Acrobat los repara al abrir el PDF y, cuando
    compara lo que GAUDI agregó después de la firma (datos de validación y sello), toma su propia reparación por un
    cambio: «Document has been altered or corrupted». La norma pide que la tabla de la primera revisión no tenga saltos.
    """
    copia = copy_into_new_writer(escritor)
    copia.ensure_output_version(escritor.output_version)
    return copia


def _enlazar_panel_de_firmas(escritor, contenido, indice, recuadro):
    with PDFIUM, pdfium.PdfDocument(contenido) as pdf, closing(pdf[indice]) as pagina:
        caja = recuadro.matriz_pdf(pagina).on_rect(0, 0, 1, 1)
    nombre = generic.pdf_name
    # El Agente crea su propio campo invisible. Acrobat permite abrir su panel
    # de firmas desde un enlace con esta acción de menú.
    enlace = generic.DictionaryObject({
        nombre("/Type"): nombre("/Annot"),
        nombre("/Subtype"): nombre("/Link"),
        nombre("/Rect"): generic.ArrayObject(generic.FloatObject(n) for n in caja),
        nombre("/Border"): generic.ArrayObject(generic.NumberObject(0) for _ in range(3)),
        nombre("/H"): nombre("/N"),
        nombre("/Contents"): generic.TextStringObject("Abrir el panel de firmas digitales"),
        nombre("/A"): generic.DictionaryObject({
            nombre("/S"): nombre("/Named"),
            nombre("/N"): nombre("/ShowHideSignatures"),
        }),
    })
    pagina, _ = escritor.find_page_for_modification(indice)
    escritor.register_annotation(pagina, escritor.add_object(enlace))


def preparar_para_gaudi(contenido, indice, recuadro, diseno: Diseno, identidad, *, carpeta=None, origen=None,
                        compatibilidad_acrobat=False):
    if PdfFileReader(BytesIO(contenido), strict=False).embedded_signatures:
        raise ValueError("El PDF ya tiene una firma. Agregar el aviso de GAUDI cambiaría su contenido firmado.")
    if carpeta is None:
        carpeta = carpeta_gaudi()
    carpeta.mkdir(parents=True, exist_ok=True)
    zona = leer_zona_windows(origen) if origen is not None else None
    espacio = Path(mkdtemp(prefix="firma-", dir=carpeta))
    archivo = espacio / f"para-gaudi-{espacio.name.removeprefix('firma-')}.pdf"
    datos = DatosAviso(identidad.nombre, identidad.identificacion, identidad.tipo, huella_documento(contenido),
                      solicitud=datetime.now(ZONA))
    with TemporaryDirectory(dir=espacio, prefix=".preparar-") as temporal:
        con_aviso = Path(temporal) / "copia.pdf"
        exportar_aviso(contenido, con_aviso, indice, recuadro, replace(diseno, mostrar_razon=False), datos)
        with con_aviso.open("rb") as entrada, archivo.open("xb") as salida:
            escritor = IncrementalPdfFileWriter(entrada, strict=False)
            definir_productor(escritor)
            if compatibilidad_acrobat:
                _quitar_etiquetas(escritor)
            escritor = _reescribir(escritor)
            conserva_etiquetas = "/StructTreeRoot" in escritor.root
            _enlazar_panel_de_firmas(escritor, contenido, indice, recuadro)
            escritor.write(salida)
    conservar_zona_windows(archivo, zona)
    return SesionMovil(archivo, archivo.read_bytes(), indice, identidad, origen, conserva_etiquetas, zona)


def _ejecutar_gaudi(comando, entorno=None):
    if not ES_WINDOWS:
        return False
    windows = Path(os.environ["WINDIR"])
    powershell = windows / "System32" / "WindowsPowerShell" / "v1.0" / "powershell.exe"
    try:
        resultado = subprocess.run(
            [str(powershell), "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", comando],
            env=entorno, capture_output=True, timeout=15, creationflags=SIN_CONSOLA,
        )
        if resultado.returncode == 0:
            return True
    except (OSError, subprocess.TimeoutExpired):
        pass
    return False


def agente_gaudi_instalado():
    """En macOS, si Launch Services conoce el Agente GAUDI por su identificador de paquete."""
    if not ES_MACOS:
        return False
    try:
        from AppKit import NSWorkspace
    except ImportError:
        return any((base / "Agente-GAUDI.app").is_dir() for base in (Path("/Applications"), Path.home() / "Applications"))
    return NSWorkspace.sharedWorkspace().URLForApplicationWithBundleIdentifier_(AGENTE_GAUDI_MACOS) is not None


def abrir_agente_gaudi():
    if ES_MACOS:
        return abrir_aplicacion(AGENTE_GAUDI_MACOS)
    return _ejecutar_gaudi(ABRIR_AGENTE_GAUDI)


def entrega_asistida():
    """En macOS el agente no recibe archivos de otras aplicaciones: la persona arrastra la copia hasta él."""
    return ES_MACOS


def iniciar_gaudi(archivo):
    """Entrega la copia al Agente GAUDI. Si no puede, la muestra en la carpeta y entrega False."""
    if ES_MACOS:
        abrir_agente_gaudi()
        try:
            mostrar_en_carpeta(archivo)
        except OSError:
            pass  # La interfaz también muestra la ruta de la copia.
        return False
    entorno = os.environ.copy()
    entorno["FIRMA_PDF_GAUDI"] = str(archivo)
    if _ejecutar_gaudi(ACCION_GAUDI, entorno):
        return True
    if ES_WINDOWS:
        try:
            mostrar_en_carpeta(archivo)
        except OSError:
            pass  # La interfaz también muestra la ruta de la copia.
    return False


def _vista_pagina(contenido, indice):
    with PDFIUM, pdfium.PdfDocument(contenido) as pdf:
        if pdf.get_formtype() == pdfium.raw.FORMTYPE_ACRO_FORM:
            pdf.init_forms()
        with closing(pdf[indice]) as pagina:
            escala = min(2, 1800 / max(pagina.get_size()))
            with closing(pagina.render(scale=escala)) as mapa:
                return mapa.to_pil().convert("RGB")


def verificar_respuesta_gaudi(sesion, archivo, raices=None, *, al_comprobar=None, esperar_escritura=False):
    contenido = archivo.read_bytes()
    if contenido == sesion.contenido:
        raise FirmaMovilPendiente("GAUDI todavía no ha firmado esta copia.")
    if not contenido.startswith(sesion.contenido):
        raise ValueError("El archivo firmado debe corresponder al PDF que preparó eSign.")

    # Un lector puede recuperar una revisión anterior mientras se escribe la última.
    if esperar_escritura and not contenido[-1024:].rstrip(b"\x00\t\n\f\r ").endswith(b"%%EOF"):
        raise FirmaMovilPendiente("GAUDI todavía está escribiendo el PDF.")
    pdf = PdfFileReader(BytesIO(contenido), strict=False)
    if not pdf.embedded_regular_signatures:
        raise FirmaMovilPendiente("El PDF todavía no contiene una firma de GAUDI.")
    if al_comprobar is not None:
        al_comprobar()
    dss = DocumentSecurityStore.read_dss(pdf)
    raices = list(load_certs_from_pemder([RAIZ_NACIONAL])) if raices is None else raices
    contexto = dict(trust_roots=raices, revocation_mode="require")
    horas_documento, horas_firma = [], []
    sellos_verificados = []
    for sello in pdf.embedded_timestamp_signatures:
        estado = validate_pdf_timestamp(sello, dss.as_validation_context(contexto))
        if not (estado.intact and estado.valid and estado.trusted):
            raise ValueError("No se pudo verificar el sello de tiempo del documento.")
        if estado.coverage >= SignatureCoverageLevel.ENTIRE_REVISION:
            sellos_verificados.append(sello)
            horas_documento.append((sello.signed_revision, estado.timestamp))
    politica = politica_gaudi(sellos_verificados) if sellos_verificados else None
    horas_sustitutas = []
    for firma in pdf.embedded_regular_signatures:
        estado = validate_pdf_signature(firma, dss.as_validation_context(contexto), diff_policy=politica)
        if not estado.bottom_line:
            if estado.intact and estado.valid and estado.trusted and not estado.docmdp_ok:
                raise ValueError("El PDF contiene cambios posteriores a la firma que eSign no pudo validar.")
            raise ValueError("No se pudo verificar la firma de GAUDI.")
        if not sesion.identidad.coincide(firma.signer_cert):
            raise ValueError("El nombre o la identificación del certificado difiere del aviso preparado.")
        sello_asociado = estado.timestamp_validity
        if sello_asociado and sello_asociado.intact and sello_asociado.valid and sello_asociado.trusted:
            horas_firma.append(sello_asociado.timestamp)
        else:
            posteriores = [hora for revision, hora in horas_documento if revision > firma.signed_revision]
            if not posteriores:
                raise ValueError("La firma no tiene un sello de tiempo verificable que cubra su revisión.")
            horas_sustitutas.append(min(posteriores))
    antes = _vista_pagina(sesion.contenido, sesion.indice)
    despues = _vista_pagina(contenido, sesion.indice)
    if antes.size != despues.size or ImageChops.difference(antes, despues).getbbox() is not None:
        raise ValueError("La página del aviso cambió al firmar con GAUDI.")
    return RespuestaMovil(contenido, min(horas_firma or horas_sustitutas).astimezone(ZONA), not horas_firma)


def guardar_respuesta_gaudi(contenido, destino, zona_windows=None):
    with TemporaryDirectory(dir=destino.parent, prefix=".firma-") as carpeta:
        temporal = Path(carpeta) / "resultado.pdf"
        temporal.write_bytes(contenido)
        conservar_zona_windows(temporal, zona_windows)
        publicar_copia(temporal, destino)
