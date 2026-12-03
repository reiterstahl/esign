from contextlib import closing
from dataclasses import dataclass
from datetime import datetime
from io import BytesIO
import os
from pathlib import Path
import re

import pkcs11
import pypdfium2 as pdfium
from asn1crypto import x509

from aviso_dibujo import dibujar_aviso
from aviso_pdf import CADENA_PERSONA_FISICA, PDFIUM, ZONA, DatosAviso, Diseno, Recuadro, huella_documento
from firmar_pdf import PKCS11SignatureConfig
from pyhanko.pdf_utils.content import PdfContent
from pyhanko.pdf_utils.layout import AxisAlignment, BoxConstraints, InnerScaling, SimpleBoxLayoutRule
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.fields import SigFieldSpec
from pyhanko.stamp import StaticStampStyle


RAIZ_NACIONAL = Path(__file__).with_name("certificados") / "raiz-nacional-cr.pem"


class TarjetaNoDisponible(ValueError):
    """La firma necesita que la persona vuelva a detectar la tarjeta."""


@dataclass(frozen=True)
class TarjetaDetectada:
    token: pkcs11.Token
    configuracion: PKCS11SignatureConfig


def cadena_certificado(certificado):
    """Nombres cortos de las autoridades. La firma solo se completa si la cadena llega a la raíz nacional."""
    emisor = str(certificado.issuer.native.get("common_name", "")).strip()
    if "PERSONA FISICA" in emisor.upper():
        return CADENA_PERSONA_FISICA
    if "PERSONA JURIDICA" in emisor.upper():
        return CADENA_PERSONA_FISICA[0], "Política persona jurídica", "CA SINPE"
    return CADENA_PERSONA_FISICA[0], emisor or "Autoridad certificadora"


def datos_certificado(certificado, razon=None, *, huella=b"", instante=None):
    sujeto = certificado.subject.native
    nombre = re.sub(r"\s*\(FIRMA\)\s*$", "", sujeto.get("common_name", ""), flags=re.IGNORECASE).strip()
    serie = str(sujeto.get("serial_number", "")).strip()
    if not nombre or not serie:
        raise ValueError("El certificado de firma debe incluir el nombre y la identificación.")

    prefijo, _, valor = serie.partition("-")
    etiquetas = {"CPF": "Cédula", "DIMEX": "DIMEX", "DIDI": "DIDI"}
    tipo = etiquetas.get(prefijo.upper(), "Identificación")
    valor = valor if prefijo.upper() in etiquetas else serie
    if not valor:
        raise ValueError("El certificado de firma no contiene un número de identificación.")
    if tipo == "Cédula" and re.fullmatch(r"0[1-9]-\d{4}-\d{4}", valor):
        valor = valor[1:]

    local = datetime.now(ZONA) if instante is None else instante.astimezone(ZONA)
    return DatosAviso(nombre, valor, tipo, huella, local, razon, cadena_certificado(certificado))


def detectar_tarjeta(modulo=None):
    if modulo is not None:
        rutas = (modulo,)
    else:
        rutas = (
            Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Smart Card Middleware" / "bin" / "idoPKCS.dll",
            Path(os.environ.get("WINDIR", r"C:\Windows")) / "System32" / "aetpkss1.dll",
        )
    instaladas = [ruta for ruta in rutas if ruta.is_file()]
    if not instaladas:
        raise ValueError("No se encontró el controlador de firma digital. Instalá el controlador del lector.")

    filtros = {pkcs11.Attribute.CLASS: pkcs11.ObjectClass.CERTIFICATE}
    ultimo_error = None
    for ruta in instaladas:
        opciones = []
        try:
            for token in pkcs11.lib(str(ruta)).get_tokens(token_flags=pkcs11.TokenFlag.TOKEN_INITIALIZED):
                with token.open() as sesion:
                    for objeto in sesion.get_objects(filtros):
                        certificado = x509.Certificate.load(objeto[pkcs11.Attribute.VALUE])
                        usos = certificado.key_usage_value
                        if usos is not None and "non_repudiation" in usos.native:
                            opciones.append((token, objeto[pkcs11.Attribute.LABEL], certificado))
        except pkcs11.PKCS11Error as error:
            ultimo_error = error
            continue
        if len(opciones) > 1:
            raise ValueError("Se encontró más de un certificado de firma. Dejá conectada solo la tarjeta que querés usar.")
        if opciones:
            token, nombre, certificado = opciones[0]
            configuracion = PKCS11SignatureConfig(module_path=str(ruta), cert_label=nombre, signing_certificate=certificado)
            return TarjetaDetectada(token, configuracion)
    raise TarjetaNoDisponible("No se detectó la tarjeta de firma. Revisá que esté insertada en el lector.") from ultimo_error


class ContenidoAviso(PdfContent):
    """Incorpora el aviso vectorial a la apariencia de la firma."""

    def __init__(self, pdf):
        super().__init__()
        self.pdf = pdf

    def render(self):
        objeto = self.writer.import_page_as_xobject(PdfFileReader(BytesIO(self.pdf)))
        self.resources.xobject["/Aviso"] = objeto
        x1, y1, x2, y2 = objeto.get_object()["/BBox"]
        self.box = BoxConstraints(width=abs(x2 - x1), height=abs(y2 - y1))
        return b"/Aviso Do"


@dataclass(frozen=True)
class AvisoVisible:
    indice: int
    recuadro: Recuadro
    diseno: Diseno

    def preparar(self, documento: bytes, campo, certificado, razon):
        datos = datos_certificado(certificado, razon, huella=huella_documento(documento))
        with PDFIUM, pdfium.PdfDocument(documento) as pdf, closing(pdf[self.indice]) as pagina:
            matriz = self.recuadro.matriz_pdf(pagina)
            caja = tuple(round(n) for n in matriz.on_rect(0, 0, 1, 1))
            rotacion = pagina.get_rotation()

        estilo = StaticStampStyle(
            background=ContenidoAviso(dibujar_aviso(self.diseno, datos, rotacion)), border_width=0,
            background_layout=SimpleBoxLayoutRule(AxisAlignment.ALIGN_MIN, AxisAlignment.ALIGN_MIN,
                                                   inner_content_scaling=InnerScaling.STRETCH_FILL),
        )
        return SigFieldSpec(sig_field_name=campo, on_page=self.indice, box=caja), estilo
