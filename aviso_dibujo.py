"""Dibuja los avisos de firma como una página PDF vectorial con las fuentes incrustadas."""

from functools import lru_cache
from hashlib import sha256
from io import BytesIO
from pathlib import Path

from fontTools.ttLib import TTFont
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.font.opentype import GlyphAccumulator
from pyhanko.pdf_utils.writer import PageObject, PdfFileWriter

import aviso_formas as formas


FUENTES = Path(__file__).with_name("web") / "fuentes"
FORMATOS = {"estandar": (266, 96), "franja": (266, 40), "cuadro": (120, 120)}

SANS, SANS_MEDIA, SANS_NEGRITA = "HankenGrotesk-Regular", "HankenGrotesk-SemiBold", "HankenGrotesk-Bold"
ARCHIVO, ARCHIVO_MEDIA = "Archivo-Regular", "Archivo-SemiBold"
ARCHIVO_ANCHA, ARCHIVO_ANGOSTA = "Archivo-ExpandedExtraBold", "Archivo-SemiCondensedBold"
ARCHIVO_CONDENSADA = "Archivo-CondensedBold"

PALETA_MOSAICO = ("#15171C", "#E9ECEF", "#2148D8", "#F2502B", "#F7B92E")
TONOS_DIAL = ((360, "#8E9BFF"), (600, "#FFB547"), (960, "#FF7A45"), (1140, "#FF5C7A"), (1440, "#8E9BFF"))

@lru_cache(maxsize=None)
def _archivo_fuente(nombre):
    contenido = (FUENTES / f"{nombre}.ttf").read_bytes()
    tabla = TTFont(BytesIO(contenido))
    unidades = tabla["head"].unitsPerEm
    return contenido, tabla["hhea"].ascent / unidades, -tabla["hhea"].descent / unidades


def _numero(n):
    return f"{n:.3f}".rstrip("0").rstrip(".")


def _color(hexadecimal):
    return " ".join(_numero(int(hexadecimal[i:i + 2], 16) / 255) for i in (1, 3, 5))


class Lienzo:
    """Página del tamaño del aviso. El origen está arriba a la izquierda y las medidas son puntos."""

    def __init__(self, ancho, alto, rotacion=0):
        self.ancho, self.alto = ancho, alto
        self.escritor = PdfFileWriter()
        self.fuentes = {}
        giros = {
            0: (ancho, alto, ""),
            90: (alto, ancho, f"0 1 -1 0 {alto} 0 cm"),
            180: (ancho, alto, f"-1 0 0 -1 {ancho} {alto} cm"),
            270: (alto, ancho, f"0 -1 1 0 0 {ancho} cm"),
        }
        self.ancho_pagina, self.alto_pagina, giro = giros[rotacion]
        self.ordenes = [giro.encode(), f"1 0 0 -1 0 {alto} cm".encode()]

    def trazo(self, trazo, *, relleno=None, linea=None, grosor=1, redondo=False):
        if not trazo:
            return
        operadores = {"M": "m", "L": "l", "C": "c", "Z": "h"}
        partes = ["q"]
        if relleno:
            partes.append(f"{_color(relleno)} rg")
        if linea:
            partes.append(f"{_color(linea)} RG {_numero(grosor)} w" + (" 1 J 1 j" if redondo else ""))
        partes += (" ".join((*map(_numero, valores), operadores[orden])) for orden, *valores in trazo)
        partes.append("B" if relleno and linea else "f" if relleno else "S")
        partes.append("Q")
        self.ordenes.append("\n".join(partes).encode())

    def rectangulo(self, x, y, ancho, alto, relleno):
        self.trazo(formas.rectangulo(x, y, ancho, alto), relleno=relleno)

    def _fuente(self, nombre):
        if nombre not in self.fuentes:
            self.fuentes[nombre] = GlyphAccumulator(
                self.escritor, BytesIO(_archivo_fuente(nombre)[0]), font_size=10, bcp47_lang_code="es-CR",
            )
        return self.fuentes[nombre]

    def medir(self, texto, fuente, tamano=1, espaciado=0):
        return (self._fuente(fuente).shape(texto).x_advance + espaciado * len(texto)) * tamano

    def ajustar(self, textos, fuente, maximo, limite, espaciado=0):
        """Tamaño de letra con el que el texto más largo entra en el límite."""
        return min(maximo, *(limite / max(self.medir(t, fuente, espaciado=espaciado), 0.01) for t in textos))

    def texto(self, texto, x, y, alto_linea, fuente, tamano, color, *, limite=None, espaciado=0, centrado=False):
        """Escribe una línea. `y` es el borde superior de la línea y `espaciado` se mide en em."""
        if not texto:
            return
        if limite is not None:
            tamano = self.ajustar((texto,), fuente, tamano, limite, espaciado)
        if centrado:
            x -= self.medir(texto, fuente, tamano, espaciado) / 2
        _, ascendente, descendente = _archivo_fuente(fuente)
        base = y + (alto_linea + (ascendente - descendente) * tamano) / 2
        glifos = self._fuente(fuente).shape(texto).graphics_ops
        self.ordenes.append(
            f"q {_color(color)} rg BT /{fuente} {_numero(tamano)} Tf {_numero(espaciado * tamano)} Tc "
            f"1 0 0 -1 {_numero(x)} {_numero(base)} Tm ".encode() + glifos + b" ET Q"
        )

    def lineas(self, textos, x, y, alto_linea, fuente, tamano, color, **opciones):
        for i, texto in enumerate(textos):
            self.texto(texto, x, y + i * alto_linea, alto_linea, fuente, tamano, color, **opciones)

    def pdf(self):
        for fuente in self.fuentes.values():
            fuente.prepare_write()
        contenido = generic.StreamObject(stream_data=b"\n".join(self.ordenes))
        contenido.compress()
        recursos = generic.DictionaryObject({
            generic.pdf_name("/Font"): generic.DictionaryObject({
                generic.pdf_name(f"/{nombre}"): fuente.as_resource() for nombre, fuente in self.fuentes.items()
            }),
        })
        self.escritor.insert_page(PageObject(
            contents=self.escritor.add_object(contenido),
            media_box=(0, 0, self.ancho_pagina, self.alto_pagina), resources=recursos,
        ))
        salida = BytesIO()
        self.escritor.write(salida)
        return salida.getvalue()


class Textos:
    """Frases del aviso según la forma de firmar."""

    def __init__(self, datos):
        partes = datos.nombre.split()
        corte = len(partes) - 2 if len(partes) > 2 else 1
        self.nombre = " ".join(partes)
        self.pila, self.apellidos = " ".join(partes[:corte]), " ".join(partes[corte:])
        self.numero = datos.identificacion
        self.identificacion = f"{datos.tipo_identificacion} {datos.identificacion}"
        self.movil = datos.instante is None
        if self.movil:
            self.leyenda, self.leyenda_corta, self.marca = "Firma digital mediante GAUDI", "Firma con GAUDI", "GAUDI"
            if datos.solicitud is None:
                self.momento = self.momento_corto = "Hora oficial en la firma"
                self.fecha, self.hora_corta, self.bajo_hora = "GAUDI", "GAUDI", "firma móvil"
                self.minutos = None
            else:
                self.momento = f"Solicitud {datos.fecha}, {datos.hora} ({datos.zona})"
                self.momento_corto = f"Solicitud {datos.fecha}, {datos.hora[:5]}"
                self.fecha, self.hora_corta, self.bajo_hora = datos.fecha, datos.hora[:5], "hora de solicitud"
                self.minutos = datos.solicitud.hour * 60 + datos.solicitud.minute
        else:
            self.leyenda = self.leyenda_corta = "Firmado digitalmente"
            self.marca = "firmado"
            self.momento = f"{datos.fecha}, {datos.hora} ({datos.zona})"
            self.momento_corto = f"{datos.fecha}, {datos.hora}"
            self.fecha, self.hora_corta, self.bajo_hora = datos.fecha, datos.hora[:5], datos.zona
            self.minutos = datos.instante.hour * 60 + datos.instante.minute


def _nombre_en_dos(l, t, x, y, maximo, limite, fuente, color, *, interlineado=1.02, espaciado=0.0, primera=None,
                   centrado=False):
    tamano = min(l.ajustar((t.pila,), primera or fuente, maximo, limite, espaciado),
                 l.ajustar((t.apellidos,), fuente, maximo, limite, espaciado))
    alto = tamano * interlineado
    l.texto(t.pila, x, y, alto, primera or fuente, tamano, color, espaciado=espaciado, centrado=centrado)
    l.texto(t.apellidos, x, y + alto, alto, fuente, tamano, color, espaciado=espaciado, centrado=centrado)


def _roseta(l, t, datos, formato, fondo, razon):
    papel, texto, tenue, verde, rosa = "#F2F7F5", "#0E2B2A", "#2F4D4B", "#0F6B66", "#C0305F"
    semilla = sha256(f"{datos.tipo_identificacion}|{datos.identificacion}|{t.nombre.casefold()}".encode()).digest()
    exterior, interior = formas.roseta(semilla), formas.roseta(semilla, interior=True)
    l.rectangulo(0, 0, l.ancho, l.alto, papel)

    def dibujar(x, y, escala):
        l.trazo(formas.transformar(exterior, x, y, escala), linea=verde, grosor=0.4)
        l.trazo(formas.transformar(interior, x, y, escala), linea=rosa, grosor=0.4)

    if formato == "estandar":
        l.trazo(formas.transformar(interior, 262, 92, 1.1), linea="#C5DBD8", grosor=0.33)
        dibujar(46, 48, 1.2)
        l.texto(t.leyenda, 118, 11, 8, SANS_MEDIA, 7, "#0B5A56")
        _nombre_en_dos(l, t, 118, 22, 18, 140, SANS_NEGRITA, texto, espaciado=-0.02, primera=SANS)
        l.lineas((t.identificacion, t.momento, razon), 118, 61, 9.2, SANS, 7, tenue, limite=140)
    elif formato == "franja":
        dibujar(32, 20, 1.06)
        l.texto(t.nombre, 92, 4, 14, SANS_NEGRITA, 13, texto, limite=166, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 92, 19, 8, SANS, 6.2, tenue, limite=166)
    else:
        dibujar(60, 22, 1.06)
        l.rectangulo(0, 67, 120, 53, papel)
        l.texto(t.nombre, 60, 70, 13, SANS_NEGRITA, 12, texto, limite=108, espaciado=-0.01, centrado=True)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 60, 86, 8, SANS, 6.6, tenue, limite=108, centrado=True)


def _mosaico(l, t, datos, formato, fondo, razon):
    tinta, tenue = "#15171C", "#444953"
    l.rectangulo(0, 0, l.ancho, l.alto, "#FFFFFF")
    filas = 4 if formato == "estandar" else 2
    escala = {"estandar": 1, "franja": 20 / 24, "cuadro": 30 / 24}[formato]
    for color, trazo in formas.mosaico(datos.huella, filas=filas):
        # El borde del mismo color cubre las uniones entre piezas.
        l.trazo(formas.transformar(trazo, escala=escala), relleno=PALETA_MOSAICO[color],
                linea=PALETA_MOSAICO[color], grosor=0.25)

    if formato == "estandar":
        _nombre_en_dos(l, t, 107, 8, 17, 152, ARCHIVO_ANCHA, tinta, espaciado=-0.02)
        corta = datos.huella.hex()
        detalle = [t.momento, razon, f"{t.leyenda_corta}. Documento {corta[:4]}…{corta[-4:]}"]
        detalle = [linea for linea in detalle if linea]
        arriba = 88 - 9.2 * (len(detalle) + 1)
        l.texto(t.identificacion, 107, arriba, 9.2, ARCHIVO_MEDIA, 7, tinta)
        l.lineas(detalle, 107, arriba + 9.2, 9.2, ARCHIVO, 7, tenue, limite=152)
    elif formato == "franja":
        l.texto(t.nombre, 90, 4, 14, ARCHIVO_ANCHA, 13, tinta, limite=168, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 90, 19, 8, ARCHIVO, 6.2, tenue, limite=168)
    else:
        _nombre_en_dos(l, t, 7, 64.5, 13, 106, ARCHIVO_ANCHA, tinta, interlineado=1, espaciado=-0.02)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 7, 93, 7.4, ARCHIVO, 6.2, tenue, limite=106)


def _dial(l, t, datos, formato, fondo, razon):
    tinta, tenue, apagada, claro = "#15171C", "#444953", "#5B606B", "#C9CCD3"
    tono = next((color for limite, color in TONOS_DIAL if (t.minutos or 0) < limite), TONOS_DIAL[0][1])
    tamano_hora = 19 if t.movil else 25

    if formato == "franja":
        l.rectangulo(0, 0, l.ancho, l.alto, tinta)
        encendidas, apagadas = formas.marcas_regla(t.minutos, 10, 246)
        l.trazo(apagadas, linea=apagada, grosor=0.9)
        l.trazo(encendidas, linea=tono, grosor=1.5)
        l.texto(t.hora_corta, 10, 13, 22, ARCHIVO_CONDENSADA, tamano_hora, "#FFFFFF")
        l.texto(t.nombre, 70, 13, 13, ARCHIVO_ANGOSTA, 12.5, "#FFFFFF", limite=188)
        detalle = f"{t.identificacion}. {t.momento_corto}" if t.movil else f"{t.leyenda}. {t.identificacion}, {t.fecha}"
        l.texto(detalle, 70, 27, 7, ARCHIVO, 6.4, claro, limite=188)
        return

    centro = 48 if formato == "estandar" else 60
    escala = centro / 48
    l.trazo(formas.circulo(centro, centro, 47 * escala), relleno=tinta)
    encendidas, apagadas, aguja = (
        formas.transformar(marcas, centro, centro, escala) for marcas in formas.marcas_dial(t.minutos)
    )
    l.trazo(apagadas, linea=apagada, grosor=0.9 * escala)
    l.trazo(encendidas, linea=tono, grosor=1.5 * escala)
    l.trazo(aguja, linea="#FFFFFF", grosor=2.6 * escala, redondo=True)
    if formato == "estandar":
        l.texto(t.hora_corta, 48, 33, 22, ARCHIVO_CONDENSADA, tamano_hora, "#FFFFFF", centrado=True)
        l.texto(t.bajo_hora, 48, 55, 8, ARCHIVO, 6.4, claro, centrado=True)
        l.texto(t.leyenda, 108, 13, 8, ARCHIVO, 7, tenue)
        _nombre_en_dos(l, t, 108, 24, 18, 150, ARCHIVO_ANGOSTA, tinta, interlineado=1.04, espaciado=-0.01)
        l.lineas((t.identificacion, t.momento if t.movil else t.fecha, razon), 108, 63, 9.2, ARCHIVO, 7, tenue, limite=150)
    else:
        l.texto(t.marca.capitalize() if not t.movil else "Firma con", 60, 22, 7, ARCHIVO, 5.8, claro, centrado=True)
        l.texto(t.hora_corta, 60, 28, 22, ARCHIVO_CONDENSADA, tamano_hora, "#FFFFFF", centrado=True)
        _nombre_en_dos(l, t, 60, 52, 10.5, 66, ARCHIVO_ANGOSTA, "#FFFFFF", interlineado=1.05, centrado=True)
        l.lineas((t.numero, "Solicitud " + t.fecha if datos.solicitud else t.fecha), 60, 75, 7, ARCHIVO, 5.8, claro, limite=62, centrado=True)


def _trazo(l, t, datos, formato, fondo, razon):
    tinta, tenue, pluma = "#171A4A", "#3E4166", "#2B32CF"
    ancho, alto, lineas, fina, gruesa = {
        "estandar": (266, 60, 12, 0.42, 1.3), "franja": (96, 40, 8, 0.36, 1), "cuadro": (120, 62, 10, 0.4, 1.2),
    }[formato]
    principal, *cinta = formas.trazo_nombre(t.nombre, ancho, alto, lineas)
    l.trazo([orden for linea in cinta for orden in linea], linea=pluma, grosor=fina, redondo=True)
    l.trazo(principal, linea=pluma, grosor=gruesa, redondo=True)

    if formato == "estandar":
        l.texto(t.nombre, 4, 58, 20, SANS_NEGRITA, 19, tinta, limite=256, espaciado=-0.025)
        separador = ". " if t.movil else ", "
        leyenda = f"{t.leyenda}: {razon[0].lower()}{razon[1:]}" if razon else t.leyenda
        l.lineas((f"{t.identificacion}{separador}{t.momento}", leyenda), 4, 78, 8, SANS, 6.8, tenue, limite=256)
    elif formato == "franja":
        l.texto(t.nombre, 102, 4, 14, SANS_NEGRITA, 13, tinta, limite=158, espaciado=-0.02)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 102, 19, 8, SANS, 6, tenue, limite=158)
    else:
        _nombre_en_dos(l, t, 4, 63, 16, 112, SANS_NEGRITA, tinta, interlineado=1, espaciado=-0.025)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 4, 95.5, 7.6, SANS, 6.4, tenue, limite=112)


DIBUJOS = {"roseta": _roseta, "mosaico": _mosaico, "dial": _dial, "trazo": _trazo}


@lru_cache(maxsize=64)
def dibujar_aviso(diseno, datos, rotacion=0):
    """PDF de una página con el aviso. `rotacion` es la de la página donde se va a insertar."""
    lienzo = Lienzo(*FORMATOS[diseno.formato], rotacion)
    razon = datos.razon if diseno.mostrar_razon else None
    DIBUJOS[diseno.estilo](lienzo, Textos(datos), datos, diseno.formato, diseno.fondo, razon)
    if datos.muestra:
        lienzo.trazo(formas.rectangulo_redondeado(lienzo.ancho - 55, 1, 54, 10, 2), relleno="#FFFFFF", linea="#9C2718", grosor=0.6)
        lienzo.texto("VISTA PREVIA", lienzo.ancho - 28, 1, 10, SANS_NEGRITA, 6.4, "#9C2718", centrado=True)
    return lienzo.pdf()
