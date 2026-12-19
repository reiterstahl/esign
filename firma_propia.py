"""«Mi firma»: la imagen de la firma manuscrita que cada persona carga para su aviso.

eSign no confía en el archivo que recibe: lo decodifica con límites, toma solo los píxeles, limpia el fondo,
recorta los márgenes y guarda un PNG nuevo sin metadatos. El nombre, la identificación y la fecha del aviso los
escribe siempre eSign; la imagen solo aporta el trazo.
"""

from dataclasses import dataclass, replace
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, UnidentifiedImageError


ARCHIVO_IMAGEN, ARCHIVO_AJUSTES = "mi-firma.png", "mi-firma.json"
BYTES_MAXIMOS = 15 * 1024 * 1024
PIXELES_MAXIMOS = 40_000_000
MINIMO = (800, 200)        # Lados de la imagen que se carga.
MINIMO_TRAZO = (300, 80)   # Lados del trazo, después de recortar los márgenes.
LADO_GUARDADO = 1600       # Más de 200 ppp con el aviso al doble de tamaño. Más píxeles no se notan y hacen todo lento.
LADO_ACEPTADO = 2400       # Las versiones 1.3.0 a 1.3.2 guardaban hasta 2400 px: esas firmas siguen sirviendo.
FORMATOS_ACEPTADOS = {"PNG", "JPEG"}
DISTRIBUCIONES = ("arriba", "izquierda")
TAMANOS = (0.5, 1.0)


class ImagenNoValida(ValueError):
    pass


@dataclass(frozen=True)
class FirmaPropia:
    imagen: bytes
    distribucion: str = "arriba"
    tamano: float = 1.0
    horizontal: float = 0.5
    vertical: float = 0.5

    def con_ajustes(self, ajustes):
        return replace(self, **validar_ajustes(ajustes))

    def ajustes(self):
        return {"distribucion": self.distribucion, "tamano": self.tamano,
                "horizontal": self.horizontal, "vertical": self.vertical}


def _entre(valor, minimo, maximo):
    if type(valor) not in (int, float) or valor != valor:
        raise ValueError("Ajuste inválido.")
    return round(min(max(float(valor), minimo), maximo), 3)


def validar_ajustes(ajustes):
    if not isinstance(ajustes, dict):
        raise ValueError("Ajustes inválidos.")
    distribucion = ajustes.get("distribucion", "arriba")
    if distribucion not in DISTRIBUCIONES:
        raise ValueError("Distribución inválida.")
    return {
        "distribucion": distribucion,
        "tamano": _entre(ajustes.get("tamano", 1.0), *TAMANOS),
        "horizontal": _entre(ajustes.get("horizontal", 0.5), 0, 1),
        "vertical": _entre(ajustes.get("vertical", 0.5), 0, 1),
    }


def _abrir(contenido):
    try:
        # Solo se prueban PNG y JPEG: los lectores de otros formatos nunca ven el archivo.
        with Image.open(BytesIO(contenido), formats=sorted(FORMATOS_ACEPTADOS)) as imagen:
            if imagen.format not in FORMATOS_ACEPTADOS:
                raise ImagenNoValida("Elegí una imagen PNG o JPG.")
            # Se mira el encabezado antes de decodificar: una imagen enorme no llega a ocupar memoria.
            if imagen.width * imagen.height > PIXELES_MAXIMOS:
                raise ImagenNoValida("La imagen es demasiado grande. Usá una de menos de 40 megapíxeles.")
            imagen.load()
            return imagen.copy()
    except (UnidentifiedImageError, Image.DecompressionBombError, OSError, SyntaxError) as error:
        raise ImagenNoValida("No se pudo leer la imagen. Elegí un PNG o un JPG.") from error


def _transparencia(imagen):
    """Canal alfa del trazo. Sin transparencia propia, el papel claro se vuelve transparente."""
    rgba = imagen.convert("RGBA")
    alfa = rgba.getchannel("A")
    if alfa.getextrema()[0] < 250:
        return rgba
    # Escaneo o foto: lo que se acerca al blanco es papel.
    gris = imagen.convert("L")
    papel, tinta = 225, 120
    alfa = gris.point(lambda v: 0 if v >= papel else 255 if v <= tinta else round((papel - v) * 255 / (papel - tinta)))
    rgba.putalpha(alfa)
    return rgba


def preparar_imagen(contenido):
    """PNG limpio a partir del archivo que eligió la persona."""
    if len(contenido) > BYTES_MAXIMOS:
        raise ImagenNoValida("La imagen pesa más de 15 MB.")
    imagen = _abrir(contenido)
    if imagen.width < MINIMO[0] or imagen.height < MINIMO[1]:
        raise ImagenNoValida(f"La imagen mide {imagen.width} × {imagen.height} px. "
                             f"Para que se vea nítida, usá una de al menos {MINIMO[0]} × {MINIMO[1]} px.")
    rgba = _transparencia(imagen)
    # Los píxeles casi transparentes no cuentan como trazo al recortar.
    caja = rgba.getchannel("A").point(lambda v: 255 if v > 24 else 0).getbbox()
    if caja is None:
        raise ImagenNoValida("No se encontró la firma en la imagen. Usá un fondo blanco o transparente.")
    margen = max(4, round(max(caja[2] - caja[0], caja[3] - caja[1]) * 0.02))
    caja = (max(caja[0] - margen, 0), max(caja[1] - margen, 0),
            min(caja[2] + margen, rgba.width), min(caja[3] + margen, rgba.height))
    trazo = rgba.crop(caja)
    if trazo.width < MINIMO_TRAZO[0] or trazo.height < MINIMO_TRAZO[1]:
        raise ImagenNoValida("La firma ocupa muy poco de la imagen. Usá una imagen donde la firma se vea más grande.")
    trazo.thumbnail((LADO_GUARDADO, LADO_GUARDADO), Image.Resampling.LANCZOS, reducing_gap=3.0)
    # Sin color en lo transparente: evita bordes claros al escalar y no guarda restos del fondo.
    trazo = Image.composite(trazo, Image.new("RGBA", trazo.size, (0, 0, 0, 0)), trazo.getchannel("A"))
    salida = BytesIO()
    trazo.save(salida, "PNG", compress_level=6)
    return salida.getvalue()


def cargar_firma_propia(carpeta):
    try:
        imagen = (carpeta / ARCHIVO_IMAGEN).read_bytes()
        ajustes = json.loads((carpeta / ARCHIVO_AJUSTES).read_text(encoding="utf-8"))
        if len(imagen) > BYTES_MAXIMOS or not isinstance(ajustes, dict) or ajustes.get("version") != 1:
            return None
        with Image.open(BytesIO(imagen), formats=["PNG"]) as prueba:
            if prueba.format != "PNG" or max(prueba.size) > LADO_ACEPTADO or prueba.mode != "RGBA":
                return None
        return FirmaPropia(imagen, **validar_ajustes(ajustes))
    except (OSError, ValueError, UnidentifiedImageError, Image.DecompressionBombError):
        return None


def guardar_firma_propia(carpeta, firma):
    carpeta.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=carpeta, prefix=".mi-firma-") as temporal:
        imagen, ajustes = Path(temporal) / ARCHIVO_IMAGEN, Path(temporal) / ARCHIVO_AJUSTES
        imagen.write_bytes(firma.imagen)
        ajustes.write_text(json.dumps({"version": 1, **firma.ajustes()}), encoding="utf-8")
        imagen.replace(carpeta / ARCHIVO_IMAGEN)
        ajustes.replace(carpeta / ARCHIVO_AJUSTES)


def eliminar_firma_propia(carpeta):
    for nombre in (ARCHIVO_AJUSTES, ARCHIVO_IMAGEN):
        (carpeta / nombre).unlink(missing_ok=True)


def descomponer(png):
    """Píxeles RGB y alfa del PNG guardado, para incrustarlos en el PDF."""
    with Image.open(BytesIO(png), formats=["PNG"]) as imagen:
        rgba = imagen.convert("RGBA")
    return rgba.size, rgba.convert("RGB").tobytes(), rgba.getchannel("A").tobytes()


def tamano_imagen(png):
    """Ancho y alto en píxeles, leídos del encabezado sin decodificar la imagen."""
    with Image.open(BytesIO(png), formats=["PNG"]) as imagen:
        return imagen.size
