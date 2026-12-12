from contextlib import closing
from dataclasses import dataclass
from datetime import datetime
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from threading import RLock
from zoneinfo import ZoneInfo

import pypdfium2 as pdfium

from aviso_dibujo import DIBUJOS, FORMATOS, dibujar_aviso
from aviso_personal import AvisoPersonal
from firma_propia import FirmaPropia
from plataforma import conservar_zona_windows


# PDFium no admite llamadas simultáneas. Todo uso de pypdfium2 toma este cerrojo.
PDFIUM = RLock()
ESTILOS = tuple(DIBUJOS)
FONDOS = ("oscuro", "claro")
ESCALA_MINIMA, ESCALA_MAXIMA = 0.6, 2
ZONA = ZoneInfo("America/Costa_Rica")
MESES = ("ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic")
CADENA_PERSONA_FISICA = ("Raíz nacional de Costa Rica", "Política persona física", "CA SINPE")
NOMBRE_MUESTRA = "Andrea Morales Vega"
CEDULA_MUESTRA = "0-0000-0000"


@dataclass(frozen=True)
class Diseno:
    estilo: str = "roseta"
    formato: str = "estandar"
    fondo: str = "oscuro"
    mostrar_razon: bool = False
    aviso_personal: AvisoPersonal | None = None
    firma_propia: FirmaPropia | None = None

    def __post_init__(self):
        disponible = (self.estilo in DIBUJOS or (self.estilo == "personalizado" and self.aviso_personal is not None)
                      or (self.estilo == "mifirma" and self.firma_propia is not None))
        if not disponible or self.formato not in FORMATOS or self.fondo not in FONDOS:
            raise ValueError("El diseño del aviso no existe.")


@dataclass(frozen=True)
class DatosAviso:
    """El aviso usa la hora de solicitud en GAUDI y el instante de firma con tarjeta."""

    nombre: str
    identificacion: str
    tipo_identificacion: str
    huella: bytes
    instante: datetime | None = None
    razon: str | None = None
    cadena: tuple[str, ...] = CADENA_PERSONA_FISICA
    muestra: bool = False
    solicitud: datetime | None = None

    @property
    def fecha(self):
        momento = self.instante or self.solicitud
        return f"{momento.day} {MESES[momento.month - 1]} {momento.year}"

    @property
    def hora(self):
        return f"{self.instante or self.solicitud:%H:%M:%S}"

    @property
    def zona(self):
        desfase = (self.instante or self.solicitud).strftime("%z")
        return f"UTC{desfase[:3]}:{desfase[3:]}"


def huella_documento(contenido):
    """SHA-256 del PDF antes de firmarlo."""
    return sha256(contenido).digest()


def entre(valor, minimo, maximo):
    return min(max(valor, minimo), maximo)


@dataclass(frozen=True)
class Recuadro:
    """Coordenadas superiores izquierdas en puntos de la página tal como se ve."""

    x: float
    y: float
    ancho: float
    alto: float

    @classmethod
    def ubicar(cls, formato, x, y, escala, pagina):
        """Conserva la proporción del formato y mantiene el aviso dentro de la página."""
        ancho, alto = FORMATOS[formato]
        escala = min(entre(escala, ESCALA_MINIMA, ESCALA_MAXIMA), pagina[0] / ancho, pagina[1] / alto)
        ancho, alto = ancho * escala, alto * escala
        return cls(entre(x, 0, pagina[0] - ancho), entre(y, 0, pagina[1] - alto), ancho, alto)

    def matriz_pdf(self, pagina):
        ancho_pagina, alto_pagina = pagina.get_size()
        precision = 16
        conversor = pdfium.PdfPosConv(
            pagina, (0, 0, round(ancho_pagina * precision), round(alto_pagina * precision), 0)
        )

        def convertir(x, y):
            return conversor.to_page(round(x * precision), round(y * precision))

        origen = convertir(self.x, self.y + self.alto)
        derecha = convertir(self.x + self.ancho, self.y + self.alto)
        arriba = convertir(self.x, self.y)
        return pdfium.PdfMatrix(
            derecha[0] - origen[0], derecha[1] - origen[1],
            arriba[0] - origen[0], arriba[1] - origen[1],
            *origen,
        )


def imagen_aviso(diseno, datos, escala):
    """PNG con fondo transparente para mostrar en pantalla el mismo dibujo que va al PDF."""
    return png_de_pdf(dibujar_aviso(diseno, datos), escala)


def png_de_pdf(contenido, escala):
    with PDFIUM, pdfium.PdfDocument(contenido) as documento, closing(documento[0]) as pagina:
        with closing(pagina.render(scale=escala, fill_color=(255, 255, 255, 0), maybe_alpha=True)) as mapa:
            salida = BytesIO()
            mapa.to_pil().save(salida, "PNG")
            return salida.getvalue()


def exportar_aviso(origen: bytes, destino: Path, indice, recuadro, diseno, datos, *, zona_windows=None):
    with (
        PDFIUM,
        pdfium.PdfDocument(origen) as documento,
        pdfium.PdfDocument(dibujar_aviso(diseno, datos)) as aviso,
        closing(documento[indice]) as pagina,
    ):
        ancho, alto = FORMATOS[diseno.formato]
        with closing(aviso.page_as_xobject(0, documento)) as dibujo:
            objeto = dibujo.as_pageobject()
        objeto.set_matrix(pdfium.PdfMatrix(1 / ancho, 0, 0, 1 / alto, 0, 0).multiply(recuadro.matriz_pdf(pagina)))
        pagina.insert_obj(objeto)
        pagina.gen_content()
        with destino.open("xb") as salida:
            try:
                documento.save(salida)
                conservar_zona_windows(destino, zona_windows)
            except Exception:
                salida.close()
                destino.unlink(missing_ok=True)
                raise
