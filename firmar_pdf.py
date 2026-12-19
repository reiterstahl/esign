import argparse
import asyncio
from contextlib import asynccontextmanager
import getpass
from io import BytesIO
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from uuid import uuid4
import warnings

import aiohttp
import pkcs11
from cryptography.utils import CryptographyDeprecationWarning

# pyHanko importa DSA al iniciar para admitir formatos antiguos.
with warnings.catch_warnings():
    warnings.filterwarnings(
        "ignore",
        message=r"^DSA is deprecated and support will be removed in a future release\.",
        category=CryptographyDeprecationWarning,
        module=r"^pyhanko\.sign\.signers\.pdf_cms$",
    )
    from pyhanko.sign import PdfSignatureMetadata, PdfSigner

from pyhanko.config.pkcs11 import PKCS11SignatureConfig, TokenCriteria
from pyhanko.keys import load_certs_from_pemder
from pyhanko.pdf_utils.generic import DictionaryObject, TextStringObject, pdf_name
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.metadata import model as pdf_metadata
from pyhanko.pdf_utils.misc import PdfError
from pyhanko.pdf_utils.writer import copy_into_new_writer
from pyhanko.sign.fields import SigFieldSpec, SigSeedSubFilter, enumerate_sig_fields
from pyhanko.sign.general import SigningError
from pyhanko.sign.pkcs11 import PKCS11Signer, PKCS11SigningContext
from pyhanko.sign.timestamps import HTTPTimeStamper
from pyhanko.sign.timestamps.common_utils import dummy_digest
from pyhanko_certvalidator import ValidationContext
from pyhanko_certvalidator.errors import PathBuildingError, ValidationError
from red_certificados import consultas_certificados, sesion_publica
from plataforma import conservar_zona_windows, leer_zona_windows, publicar_sin_reemplazar


TSA_SINPE = "http://tsa.sinpe.fi.cr/tsahttp/"
PRODUCTOR_PDF = "eSign"

# pyHanko usa el mismo productor para XMP y para el escritor del sello de archivo.
pdf_metadata.VENDOR = PRODUCTOR_PDF


class SelladorConAvance(HTTPTimeStamper):
    """Avisa cuando la tarjeta terminó de firmar y cuando llegó el sello de tiempo de la firma."""

    def __init__(self, *args, avance, **kwargs):
        super().__init__(*args, **kwargs)
        self.avance = avance
        self.firma_sellada = False

    async def async_timestamp(self, message_digest, md_algorithm):
        # pyHanko pide un sello de prueba para calcular el espacio y otro para el documento completo.
        if self.firma_sellada or message_digest == dummy_digest(md_algorithm):
            return await super().async_timestamp(message_digest, md_algorithm)
        self.avance("sello")
        respuesta = await super().async_timestamp(message_digest, md_algorithm)
        self.firma_sellada = True
        self.avance("validacion")
        return respuesta


def publicar_copia(temporal, destino):
    publicar_sin_reemplazar(temporal, destino)


def definir_productor(escritor):
    clave = pdf_name("/Producer")
    valor = TextStringObject(PRODUCTOR_PDF)
    try:
        info = escritor.trailer.raw_get("/Info")
    except KeyError:
        escritor.set_info(DictionaryObject({clave: valor}))
    else:
        info.get_object()[clave] = valor
        escritor.mark_update(info)


def reescribir(escritor):
    """Copia completa en una sola revisión y con todos los objetos numerados sin saltos.

    Algunos programas, entre ellos PDFium al insertar el aviso, dejan huecos en la tabla de objetos. Acrobat los repara
    al abrir el PDF y, cuando compara lo que se agregó después de la firma (datos de validación y sello), toma su propia
    reparación por un cambio: «Document has been altered or corrupted». La norma pide que la tabla de la primera
    revisión no tenga saltos.
    """
    copia = copy_into_new_writer(escritor)
    copia.ensure_output_version(escritor.output_version)
    return copia


def tiene_firmas(lector):
    """Incluye las de formatos antiguos, que pyHanko omite en embedded_signatures."""
    return any(True for _ in enumerate_sig_fields(lector, filled_status=True))


def _tabla_con_huecos(lector):
    tablas = lector.xrefs
    numeros, total = set(), 0
    for revision in range(tablas.total_revisions):
        total = max(total, tablas.get_xref_container_info(revision).size)
        numeros.update(referencia.idnum for referencia in tablas.explicit_refs_in_revision(revision))
    return any(numero not in numeros for numero in range(1, total))


def _abrir_para_firmar(entrada):
    escritor = IncrementalPdfFileWriter(entrada)
    if escritor.prev.xrefs.hybrid_xrefs_present:
        entrada.seek(0)
        escritor = IncrementalPdfFileWriter(entrada, strict=False)
    lector = escritor.prev
    # Reescribir invalidaría las firmas y los permisos que ya tenga el PDF, y no conserva el cifrado.
    if lector.encrypted or tiene_firmas(lector) or "/Perms" in lector.root or not _tabla_con_huecos(lector):
        return escritor
    copia = BytesIO()
    reescribir(escritor).write(copia)
    copia.seek(0)
    return IncrementalPdfFileWriter(copia)


async def firmar_pdf(origen, destino, razon, firmante, sellador, contexto, *, aviso=None, zona_windows=None):
    campo = f"Firma_{uuid4().hex}"
    metadatos = PdfSignatureMetadata(
        field_name=campo,
        md_algorithm="sha256",
        reason=razon,
        subfilter=SigSeedSubFilter.PADES,
        embed_validation_info=True,
        use_pades_lta=True,
        validation_context=contexto,
    )
    especificacion = SigFieldSpec(sig_field_name=campo)
    estilo = None
    if aviso is not None:
        especificacion, estilo = aviso.preparar(origen, campo, firmante.signing_cert, razon)
    firmador = PdfSigner(
        metadatos,
        firmante,
        timestamper=sellador,
        new_field_spec=especificacion,
        stamp_style=estilo,
    )

    # Publicar el PDF completo de una vez y conservar cualquier archivo previo.
    with TemporaryDirectory(dir=destino.parent, prefix=".firma-") as carpeta:
        temporal = Path(carpeta) / "documento.pdf"
        archivo = BytesIO(origen) if isinstance(origen, bytes) else origen.open("rb")
        with archivo as entrada, temporal.open("wb") as salida:
            escritor = _abrir_para_firmar(entrada)
            definir_productor(escritor)
            try:
                await firmador.async_sign_pdf(escritor, output=salida)
            finally:
                await contexto.aclose()
        conservar_zona_windows(temporal, zona_windows)
        publicar_copia(temporal, destino)


def listar_tarjetas(modulo):
    tarjetas = list(pkcs11.lib(str(modulo)).get_tokens(token_flags=pkcs11.TokenFlag.TOKEN_INITIALIZED))
    if not tarjetas:
        print("No se detectaron tarjetas en ese módulo.")
    for tarjeta in tarjetas:
        print(f"Tarjeta {tarjeta.label!r}")
        with tarjeta.open() as sesion:
            certificados = sesion.get_objects({pkcs11.Attribute.CLASS: pkcs11.ObjectClass.CERTIFICATE})
            for certificado in certificados:
                print(f"  Certificado {certificado[pkcs11.Attribute.LABEL]!r}")


async def firmar_con_tarjeta(args):
    if not args.origen.is_file():
        raise ValueError("El PDF de entrada no existe.")
    if args.destino.exists():
        raise ValueError("El archivo de salida ya existe. Elegí otro nombre.")
    if not args.destino.parent.is_dir():
        raise ValueError("La carpeta de salida no existe.")
    if not sys.stdin.isatty():
        raise ValueError("Abrí una terminal interactiva para introducir el PIN.")

    raices = list(load_certs_from_pemder([args.raiz]))
    cadena = list(load_certs_from_pemder(args.cadena))
    configuracion = PKCS11SignatureConfig(
        module_path=str(args.modulo),
        token_criteria=TokenCriteria(label=args.token),
        cert_label=args.certificado,
        key_label=args.clave,
        other_certs=cadena,
    )
    pin = getpass.getpass("PIN de la tarjeta: ")
    await firmar_con_pkcs11(args.origen, args.destino, args.razon, configuracion, pin, raices, cadena)
    print(f"Copia firmada guardada en {args.destino}")


@asynccontextmanager
async def _sesion_de_firma(configuracion, pin, token):
    if token is None:
        async with PKCS11SigningContext(configuracion, user_pin=pin) as firmante:
            yield firmante
        return

    # La interfaz acaba de comprobar el certificado en este token. Abrilo sin enumerar ranuras otra vez.
    with token.open(user_pin=pin) as sesion:
        firmante = PKCS11Signer(
            sesion, cert_label=configuracion.cert_label, key_label=configuracion.key_label,
            signing_cert=configuracion.signing_certificate, ca_chain=configuracion.other_certs,
        )
        await firmante.ensure_objects_loaded()
        yield firmante


async def firmar_con_pkcs11(origen, destino, razon, configuracion, pin, raices, cadena=(), *, aviso=None,
                            avance=lambda paso: None, token=None, zona_windows=None):
    if not pin:
        raise ValueError("El PIN está vacío.")
    if destino.exists():
        raise FileExistsError("El archivo de salida ya existe. Elegí otro nombre.")
    if not destino.parent.is_dir():
        raise ValueError("La carpeta de salida no existe.")
    if isinstance(origen, Path):
        zona_windows = leer_zona_windows(origen)
    async with _sesion_de_firma(configuracion, pin, token) as firmante, sesion_publica() as sesion:
        contexto = ValidationContext(
            trust_roots=raices,
            other_certs=cadena,
            allow_fetching=True,
            fetcher_backend=consultas_certificados(sesion),
            revocation_mode="require",
        )
        sellador = SelladorConAvance(TSA_SINPE, timeout=15, avance=avance)
        await firmar_pdf(origen, destino, razon, firmante, sellador, contexto, aviso=aviso, zona_windows=zona_windows)


def main():
    programa = argparse.ArgumentParser(description="Prototipo de firma digital de PDF con tarjeta.")
    comandos = programa.add_subparsers(dest="comando", required=True)
    tarjetas = comandos.add_parser("tarjetas", help="Mostrar tarjetas y etiquetas de certificados accesibles.")
    tarjetas.add_argument("--modulo", type=Path, required=True, help="Ruta al módulo PKCS#11 del lector.")

    firma = comandos.add_parser("firmar", help="Firmar una copia del PDF con la tarjeta.")
    firma.add_argument("origen", type=Path)
    firma.add_argument("destino", type=Path)
    firma.add_argument("--modulo", type=Path, required=True)
    firma.add_argument("--token", required=True, help="Etiqueta de la tarjeta.")
    firma.add_argument("--certificado", required=True, help="Etiqueta del certificado de firma.")
    firma.add_argument("--clave", help="Etiqueta de la clave cuando difiere de la del certificado.")
    firma.add_argument("--raiz", type=Path, required=True, help="Certificado raíz de confianza en DER o PEM.")
    firma.add_argument("--cadena", type=Path, action="append", default=[], help="Certificados intermedios adicionales.")
    firma.add_argument("--razon", help="Razón de la firma que se guardará en el PDF.")
    args = programa.parse_args()
    try:
        if not args.modulo.is_file():
            raise ValueError("El módulo PKCS#11 indicado no existe.")
        if args.comando == "tarjetas":
            listar_tarjetas(args.modulo.resolve())
        else:
            args.modulo = args.modulo.resolve()
            asyncio.run(firmar_con_tarjeta(args))
    except KeyboardInterrupt:
        programa.exit(130, "\nFirma cancelada.\n")
    except (
        OSError, ValueError, PdfError, SigningError, pkcs11.PKCS11Error,
        PathBuildingError, ValidationError, aiohttp.ClientError,
    ) as error:
        programa.exit(1, f"No se pudo completar la operación. {error or type(error).__name__}\n")


if __name__ == "__main__":
    main()
