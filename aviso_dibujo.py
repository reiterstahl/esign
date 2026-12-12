"""Dibuja los avisos de firma como una página PDF vectorial con las fuentes incrustadas."""

from cmath import phase, sqrt
from functools import lru_cache
from hashlib import sha256
from io import BytesIO
from math import pi
from pathlib import Path
import zlib

from fontTools.ttLib import TTFont
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.font.opentype import GlyphAccumulator
from pyhanko.pdf_utils.writer import PageObject, PdfFileWriter

from aviso_cielo import EPOCA, cielo
import aviso_formas as formas
from firma_propia import descomponer
from aviso_fractales import julia, mandelbrot, punto_julia, vista_mandelbrot


FUENTES = Path(__file__).with_name("web") / "fuentes"
FORMATOS = {"estandar": (266, 96), "franja": (266, 40), "cuadro": (120, 120)}

SANS, SANS_MEDIA, SANS_NEGRITA = "HankenGrotesk-Regular", "HankenGrotesk-SemiBold", "HankenGrotesk-Bold"
MONO, MONO_NEGRITA, TITULAR = "JetBrainsMono-Regular", "JetBrainsMono-Bold", "SpaceGrotesk-Bold"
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


@lru_cache(maxsize=4)
def _imagen_comprimida(png):
    """Píxeles de la imagen ya comprimidos para el PDF. Se reutilizan en cada dibujo del aviso."""
    tamano, rgb, alfa = descomponer(png)
    return tamano, zlib.compress(rgb, 6), zlib.compress(alfa, 6)


class Lienzo:
    """Página del tamaño del aviso. El origen está arriba a la izquierda y las medidas son puntos."""

    def __init__(self, ancho, alto, rotacion=0):
        self.ancho, self.alto = ancho, alto
        self.escritor = PdfFileWriter()
        self.fuentes = {}
        self.imagenes = {}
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
        if not texto:
            return 0  # Una fuente sin glifos no se puede incrustar.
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

    def imagen(self, png, x, y, ancho, alto):
        """Incrusta un PNG con transparencia en el recuadro dado."""
        (pixeles_ancho, pixeles_alto), rgb, alfa = _imagen_comprimida(png)

        def objeto(datos, espacio, extra=None):
            imagen = generic.StreamObject(generic.DictionaryObject({
                generic.pdf_name("/Type"): generic.pdf_name("/XObject"),
                generic.pdf_name("/Subtype"): generic.pdf_name("/Image"),
                generic.pdf_name("/Width"): generic.NumberObject(pixeles_ancho),
                generic.pdf_name("/Height"): generic.NumberObject(pixeles_alto),
                generic.pdf_name("/ColorSpace"): generic.pdf_name(espacio),
                generic.pdf_name("/BitsPerComponent"): generic.NumberObject(8),
                generic.pdf_name("/Filter"): generic.pdf_name("/FlateDecode"),
                **(extra or {}),
            }), encoded_data=datos)
            return self.escritor.add_object(imagen)

        mascara = objeto(alfa, "/DeviceGray")
        nombre = f"Im{len(self.imagenes)}"
        self.imagenes[nombre] = objeto(rgb, "/DeviceRGB", {generic.pdf_name("/SMask"): mascara})
        self.ordenes.append(
            f"q {_numero(ancho)} 0 0 {_numero(-alto)} {_numero(x)} {_numero(y + alto)} cm /{nombre} Do Q".encode()
        )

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
        if self.imagenes:
            recursos[generic.pdf_name("/XObject")] = generic.DictionaryObject({
                generic.pdf_name(f"/{nombre}"): referencia for nombre, referencia in self.imagenes.items()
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


def _cadena(l, t, datos, formato, fondo, razon, perfil):
    paleta = perfil.claro if fondo == "claro" else perfil.oscuro
    papel, cuadricula, texto, tenue, via = paleta.papel, paleta.cuadricula, paleta.texto, paleta.tenue, paleta.via
    senal, halo = perfil.acento, paleta.halo
    l.rectangulo(0, 0, l.ancho, l.alto, papel)
    paso = 10 if formato == "franja" else 12
    rejilla = []
    for x in range(0, l.ancho, paso):
        rejilla += formas.polilinea([(x + 0.25, 0), (x + 0.25, l.alto)])
    for y in range(0, l.alto, paso):
        rejilla += formas.polilinea([(0, y + 0.25), (l.ancho, y + 0.25)])
    l.trazo(rejilla, linea=cuadricula, grosor=0.5)

    def monograma(x, y, lado):
        l.rectangulo(x, y, lado, lado, senal)
        l.trazo(formas.transformar(perfil.marca, x, y, lado / 450), relleno=perfil.tinta_marca)

    def nodos(posiciones, titular, radio, radio_titular, borde):
        l.trazo(formas.circulo(*titular, radio_titular * 1.8), relleno=halo)
        puntos = [p for posicion in posiciones for p in formas.circulo(*posicion, radio)]
        l.trazo(puntos + formas.circulo(*titular, radio_titular), relleno=senal, linea=perfil.contorno, grosor=borde)

    if formato == "franja":
        monograma(8, 8, 24)
        l.trazo(formas.polilinea([(40, 8), (266, 8)]), linea=via, grosor=0.8)
        l.trazo(formas.polilinea([(40, 8), (250, 8)]), linea=senal, grosor=1.2)
        cantidad = len(datos.cadena)
        nodos([(40 + 210 * (i + 0.5) / (cantidad + 0.5), 8) for i in range(cantidad)], (250, 8), 2, 3.4, 0.6)
        l.texto(t.nombre, 40, 14, 13, TITULAR, 11.5, texto, limite=206, espaciado=-0.01)
        momento = f"{t.identificacion}. {t.momento_corto}" if t.movil else f"{t.identificacion}, {t.momento}"
        l.texto(momento, 40, 28, 7, MONO, 6, tenue, limite=218)
        return

    x, y_titular, y_cadena = (16, 53, 9) if formato == "estandar" else (14, 58, 12)
    l.trazo(formas.polilinea([(x, 0), (x, l.alto)]), linea=via, grosor=0.8)
    l.trazo(formas.polilinea([(x, 0), (x, y_titular)]), linea=senal, grosor=1.4)
    nodos([(x, y_cadena + 4 + 11 * i) for i in range(len(datos.cadena))], (x, y_titular), 2.4, 4.4, 0.7)
    if formato == "estandar":
        l.lineas(datos.cadena, 30, y_cadena, 11, MONO, 6.4, tenue, limite=196)
        l.texto(t.nombre, 30, 42, 22, TITULAR, 19, texto, limite=226, espaciado=-0.02)
        l.texto(t.identificacion, 30, 66, 7.6, MONO, 6.6, texto)
        l.lineas((t.momento, razon), 30, 75.1, 9.1, MONO, 6.6, tenue, limite=178)
        monograma(232, 10, 24)
        ancho = l.medir(t.marca, MONO_NEGRITA, 6.6) + 10
        l.trazo(formas.rectangulo_redondeado(256 - ancho, 74, ancho, 12, 2), relleno=senal)
        l.texto(t.marca, 256 - ancho + 5, 74, 12, MONO_NEGRITA, 6.6, perfil.contorno)
    else:
        cortas = [c.removesuffix(" de Costa Rica").removeprefix("Política ") for c in datos.cadena]
        l.lineas([c[:1].upper() + c[1:] for c in cortas], 27, y_cadena, 11, MONO, 6.2, tenue, limite=58)
        monograma(89, 9, 22)
        _nombre_en_dos(l, t, 27, 50, 15, 86, TITULAR, texto, interlineado=1, espaciado=-0.02)
        l.texto(t.identificacion, 27, 87, 8.4, MONO, 6.2, texto, limite=88)
        l.lineas((t.momento_corto, t.leyenda_corta), 27, 95.4, 8.4, MONO, 6.2, tenue, limite=88)


def _semilla_persona(datos, t):
    return sha256(f"{datos.tipo_identificacion}|{datos.identificacion}|{t.nombre.casefold()}".encode()).digest()


def _roseta(l, t, datos, formato, fondo, razon):
    papel, texto, tenue, verde, rosa = "#F2F7F5", "#0E2B2A", "#2F4D4B", "#0F6B66", "#C0305F"
    semilla = _semilla_persona(datos, t)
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


# Bandas de lejos a cerca, orla, conjunto y texto secundario.
PALETAS_MANDELBROT = (
    (("#0A1128", "#10204A", "#17356F", "#215197", "#3576BE", "#62A2DC", "#A4D0F0", "#E3F2FB"), "#FFB53A", "#050916", "#B4C6DE"),
    (("#180B24", "#2B1140", "#471A5E", "#6C2476", "#9A3082", "#CB4C82", "#F08383", "#FFD0B0"), "#FFF1C9", "#0C0413", "#D8BFDB"),
    (("#06201E", "#0A3431", "#0F4E48", "#176E62", "#2B947C", "#5DBB95", "#A3DDB4", "#E6F7DA"), "#FF8A5C", "#031110", "#AFD0C6"),
    (("#1F0D08", "#3A150B", "#5F1F0D", "#8C300F", "#BE4C13", "#E8761F", "#FBAE48", "#FFE3A1"), "#FFFBE6", "#100503", "#E3C3B0"),
)


def _mandelbrot(l, t, datos, formato, fondo, razon):
    bandas, orla, interior, tenue = PALETAS_MANDELBROT[datos.huella[3] % len(PALETAS_MANDELBROT)]
    ancho, alto, rumbo = {"estandar": (134, 96, 0), "franja": (92, 40, 0), "cuadro": (120, 70, pi / 2)}[formato]
    centro, vista, giro = vista_mandelbrot(datos.huella, rumbo)
    capas, orilla, conjunto = mandelbrot(
        centro, vista / min(ancho, alto) * 1.15, giro, ancho, alto, paso=0.5 if formato == "estandar" else 0.42,
    )
    l.rectangulo(0, 0, l.ancho, l.alto, bandas[0])
    for capa, color in zip(capas, bandas[1:]):
        l.trazo(capa, relleno=color)
    l.trazo(orilla, relleno=orla)
    l.trazo(conjunto, relleno=interior)

    if formato == "estandar":
        l.rectangulo(134, 0, 132, 96, bandas[0])
        l.texto(t.leyenda, 144, 12, 8, SANS_MEDIA, 7, orla)
        _nombre_en_dos(l, t, 144, 24, 17, 112, TITULAR, "#FFFFFF", espaciado=-0.02)
        l.lineas((t.identificacion, t.momento, razon), 144, 62, 9.2, SANS, 7, tenue, limite=114)
    elif formato == "franja":
        l.rectangulo(92, 0, 174, 40, bandas[0])
        l.texto(t.nombre, 100, 4, 14, TITULAR, 12.5, "#FFFFFF", limite=158, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 100, 19, 8, SANS, 6.2, tenue, limite=158)
    else:
        l.rectangulo(0, 69, 120, 51, interior)
        l.texto(t.nombre, 60, 73, 13, TITULAR, 11.5, "#FFFFFF", limite=108, espaciado=-0.01, centrado=True)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 60, 89, 8, SANS, 6.6, tenue, limite=108, centrado=True)


def _encajar(trazos, x, y, ancho, alto, acostado=False):
    """Escala los trazos a la caja, centrados. `acostado` los gira un cuarto de vuelta."""
    if acostado:
        trazos = [[(o, *(n for a, b in zip(v[::2], v[1::2]) for n in (-b, a))) for o, *v in trazo] for trazo in trazos]
    xs = [n for trazo in trazos for _, *v in trazo for n in v[::2]]
    ys = [n for trazo in trazos for _, *v in trazo for n in v[1::2]]
    escala = min(ancho / (max(xs) - min(xs)), alto / (max(ys) - min(ys)))
    dx = x + ancho / 2 - (max(xs) + min(xs)) / 2 * escala
    dy = y + alto / 2 - (max(ys) + min(ys)) / 2 * escala
    return [formas.transformar(trazo, dx, dy, escala) for trazo in trazos]


# Orla, conjunto y texto secundario.
PALETAS_JULIA = (
    ("#F26B4E", "#3A1048", "#5B4563"), ("#E9A11B", "#0D3557", "#3F5669"),
    ("#2E8C9A", "#6B1420", "#6B4A48"), ("#D9582B", "#123F2C", "#41594D"),
)


def _julia(l, t, datos, formato, fondo, razon):
    semilla = _semilla_persona(datos, t)
    orla, tinta, tenue = PALETAS_JULIA[semilla[4] % len(PALETAS_JULIA)]
    c = punto_julia(semilla)
    punta = (1 + sqrt(1 - 4 * c)) / 2  # El punto fijo marca el extremo, que se acuesta sobre la horizontal.
    ancho, alto = {"estandar": (136, 92), "franja": (90, 37), "cuadro": (112, 64)}[formato]
    dibujo, radio = 150 if formato == "estandar" else 104, (1 + (1 + 4 * abs(c)) ** 0.5) / 2
    _, orilla, conjunto = julia(c, 2.04 * radio / dibujo, phase(punta) + 0.12, dibujo, dibujo, bandas=2,
                                paso=0.5, orla=0.5, filo=0.14)
    x, y = (4, 3) if formato == "cuadro" else (2, (l.alto - alto) / 2)
    orilla, conjunto = _encajar((orilla, conjunto), x, y, ancho, alto)
    l.trazo(orilla, relleno=orla)
    l.trazo(conjunto, relleno=tinta)

    if formato == "estandar":
        l.texto(t.leyenda, 146, 12, 8, SANS_MEDIA, 7, tenue)
        _nombre_en_dos(l, t, 146, 23, 18, 114, SANS_NEGRITA, tinta, espaciado=-0.02, primera=SANS)
        l.lineas((t.identificacion, t.momento, razon), 146, 62, 9.2, SANS, 7, tenue, limite=116)
    elif formato == "franja":
        l.texto(t.nombre, 98, 4, 14, SANS_NEGRITA, 13, tinta, limite=162, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 98, 19, 8, SANS, 6.2, tenue, limite=162)
    else:
        l.texto(t.nombre, 60, 70, 13, SANS_NEGRITA, 12, tinta, limite=110, espaciado=-0.01, centrado=True)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 60, 86, 8, SANS, 6.6, tenue, limite=110, centrado=True)


# Hoja, nervio, texto y texto secundario.
PALETAS_HELECHO = (
    ("#2F8552", "#174A2D", "#12301F", "#45604F"), ("#6E7F1F", "#3D4710", "#2B310F", "#575B3E"),
    ("#1C7F83", "#0D4548", "#0B3234", "#43605F"), ("#B0561F", "#5E2A0C", "#3B1D0D", "#6B5143"),
)


def _helecho(l, t, datos, formato, fondo, razon):
    semilla = _semilla_persona(datos, t)
    hoja, nervio, texto, tenue = PALETAS_HELECHO[semilla[7] % len(PALETAS_HELECHO)]
    caja = {"estandar": (4, 2, 92, 92, False), "franja": (3, 1, 92, 38, True), "cuadro": (4, 1, 112, 62, True)}[formato]
    tallo, nervios, hojas = _encajar(formas.helecho(semilla, 110), *caja)
    grosor = {"estandar": 1.3, "franja": 0.8, "cuadro": 1}[formato]
    l.trazo(hojas, relleno=hoja)
    l.trazo(nervios, linea=nervio, grosor=grosor * 0.28)
    l.trazo(tallo, linea=nervio, grosor=grosor, redondo=True)

    if formato == "estandar":
        l.texto(t.leyenda, 108, 12, 8, SANS_MEDIA, 7, hoja)
        _nombre_en_dos(l, t, 108, 23, 18, 150, SANS_NEGRITA, texto, espaciado=-0.02, primera=SANS)
        l.lineas((t.identificacion, t.momento, razon), 108, 62, 9.2, SANS, 7, tenue, limite=150)
    elif formato == "franja":
        l.texto(t.nombre, 102, 4, 14, SANS_NEGRITA, 13, texto, limite=158, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 102, 19, 8, SANS, 6.2, tenue, limite=158)
    else:
        _nombre_en_dos(l, t, 6, 64, 14.5, 108, SANS_NEGRITA, texto, interlineado=1, espaciado=-0.02, primera=SANS)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 6, 94.5, 7.8, SANS, 6.4, tenue, limite=108)


PALETA_CARRETA = ("#1A1830", "#E85D1F", "#C21F3A", "#1F5FA8", "#F5B321", "#FFF8EC")


def _carreta(l, t, datos, formato, fondo, razon):
    tinta, rojo, tenue = PALETA_CARRETA[0], PALETA_CARRETA[2], "#4C4658"
    l.rectangulo(0, 0, l.ancho, l.alto, "#FFFFFF")
    x, y, escala = {"estandar": (214, 48, 1.32), "franja": (228, 20, 0.98), "cuadro": (60, 16, 1.1)}[formato]
    for color, trazo in formas.carreta(_semilla_persona(datos, t)):
        l.trazo(formas.transformar(trazo, x, y, escala), relleno=PALETA_CARRETA[color])

    if formato == "estandar":
        l.texto(t.leyenda, 10, 12, 8, ARCHIVO_MEDIA, 7, rojo)
        _nombre_en_dos(l, t, 10, 24, 17, 132, ARCHIVO_ANCHA, tinta, espaciado=-0.02)
        l.lineas((t.identificacion, t.momento, razon), 10, 61, 9.2, ARCHIVO, 7, tenue, limite=134)
    elif formato == "franja":
        l.texto(t.nombre, 8, 4, 14, ARCHIVO_ANCHA, 13, tinta, limite=164, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 8, 19, 8, ARCHIVO, 6.2, tenue, limite=164)
    else:
        l.texto(t.nombre, 60, 71, 13, ARCHIVO_ANCHA, 11, tinta, limite=110, espaciado=-0.02, centrado=True)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 60, 87, 8, ARCHIVO, 6.4, tenue, limite=108, centrado=True)


def _cielo(l, t, datos, formato, fondo, razon):
    noche, boveda, linea, tenue, oro = "#080D24", "#101A42", "#5B72BE", "#B9C3E2", "#FFDB8A"
    l.rectangulo(0, 0, l.ancho, l.alto, noche)
    x, y, radio = {"estandar": (48, 48, 44), "franja": (46, 20, 62), "cuadro": (60, 34, 70)}[formato]
    l.trazo(formas.circulo(x, y, radio), relleno=boveda, linea=linea, grosor=0.5)
    estrellas, segmentos = cielo(datos.instante or datos.solicitud or EPOCA)
    l.trazo([orden for puntos in segmentos for orden in formas.polilinea(
        [(x + radio * a, y + radio * b) for a, b in puntos])], linea=linea, grosor=0.3)
    tamano = (radio / 44) ** 0.35
    for brillantes, color in ((False, "#FFFFFF"), (True, oro)):
        l.trazo([orden for a, b, m in estrellas if (m < 1.6) == brillantes for orden in formas.circulo(
            x + radio * a, y + radio * b, max(0.2, 1.3 - 0.25 * m) * tamano)], relleno=color)

    if formato == "estandar":
        l.texto(t.leyenda, 106, 12, 8, SANS_MEDIA, 7, oro)
        _nombre_en_dos(l, t, 106, 23, 18, 150, SANS_NEGRITA, "#FFFFFF", espaciado=-0.02, primera=SANS)
        l.lineas((t.identificacion, t.momento, razon), 106, 62, 9.2, SANS, 7, tenue, limite=150)
    elif formato == "franja":
        l.rectangulo(92, 0, 174, 40, noche)
        l.texto(t.nombre, 100, 4, 14, SANS_NEGRITA, 13, "#FFFFFF", limite=158, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 100, 19, 8, SANS, 6.2, tenue, limite=158)
    else:
        l.rectangulo(0, 68, 120, 52, noche)
        l.texto(t.nombre, 60, 71, 13, SANS_NEGRITA, 12, "#FFFFFF", limite=108, espaciado=-0.01, centrado=True)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 60, 87, 8, SANS, 6.6, tenue, limite=108, centrado=True)


def _pulso(l, t, datos, formato, fondo, razon):
    tinta, tenue, senal = "#15171C", "#4A4F59", "#E0341C"
    x, y, ancho, alto = {"estandar": (6, 6, 254, 40), "franja": (4, 5, 104, 30), "cuadro": (6, 6, 108, 46)}[formato]
    barras = [formas.transformar(b, x, y) for b in formas.pulso(datos.huella, ancho, alto)]
    # Las barras de color son los dígitos que el aviso escribe.
    l.trazo([orden for barra in barras[4:-4] for orden in barra], relleno=tinta)
    l.trazo([orden for barra in barras[:4] + barras[-4:] for orden in barra], relleno=senal)
    corta = f"{datos.huella.hex()[:4]}…{datos.huella.hex()[-4:]}"

    if formato == "estandar":
        l.texto(t.nombre, 6, 50, 18, SANS_NEGRITA, 17, tinta, limite=196, espaciado=-0.02)
        ancho_corta = l.medir(corta, MONO_NEGRITA, 8)
        l.texto(corta, 260 - ancho_corta, 50, 18, MONO_NEGRITA, 8, senal)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento if not razon else f"{t.momento}. {razon}"),
                 6, 71, 9.2, SANS, 7, tenue, limite=254)
    elif formato == "franja":
        l.texto(t.nombre, 116, 3, 14, SANS_NEGRITA, 12.5, tinta, limite=144, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 116, 17, 7.6, SANS, 6, tenue, limite=144)
        l.texto(corta, 116, 32, 6, MONO_NEGRITA, 5.4, senal)
    else:
        _nombre_en_dos(l, t, 6, 56, 14, 108, SANS_NEGRITA, tinta, interlineado=1, espaciado=-0.02)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 6, 85.5, 7.6, SANS, 6.4, tenue, limite=108)
        l.texto(corta, 6, 109, 8, MONO_NEGRITA, 6.4, senal)


def _linea(l, t, datos, formato, fondo, razon):
    tinta, tenue = "#1F242E", "#4F5662"
    corta = f"{datos.huella.hex()[:4]}…{datos.huella.hex()[-4:]}"

    def regla(x, y, ancho):
        l.trazo(formas.transformar(formas.hilo(datos.huella, ancho), x, y), linea=tinta, grosor=0.55, redondo=True)
        l.trazo(formas.circulo(x + ancho, y, 1.4), relleno=tinta)

    if formato == "estandar":
        l.texto(t.nombre, 6, 12, 22, SANS_MEDIA, 19, tinta, limite=254, espaciado=-0.02)
        regla(6, 41, 252)
        detalle = [f"{t.leyenda}. {t.identificacion}", t.momento, razon]
        l.lineas([d for d in detalle if d], 6, 48, 9.2, SANS, 7, tenue, limite=210)
        l.texto(corta, 260 - l.medir(corta, MONO, 6.4), 48, 9.2, MONO, 6.4, tenue)
    elif formato == "franja":
        l.texto(t.nombre, 4, 2, 15, SANS_MEDIA, 13, tinta, limite=258, espaciado=-0.01)
        regla(4, 21, 256)
        l.texto(f"{t.leyenda}. {t.identificacion}. {t.momento_corto}", 4, 26, 8, SANS, 6.2, tenue, limite=220)
        l.texto(corta, 262 - l.medir(corta, MONO, 5.6), 26, 8, MONO, 5.6, tenue)
    else:
        _nombre_en_dos(l, t, 6, 22, 16, 108, SANS_MEDIA, tinta, interlineado=1.02, espaciado=-0.02)
        regla(6, 60, 106)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 6, 67, 8.4, SANS, 6.6, tenue, limite=108)
        l.texto(corta, 6, 96, 8.4, MONO, 6, tenue)


def _sello(l, t, datos, formato, fondo, razon):
    tinta, tenue = "#26344A", "#4F5A6B"
    semilla = _semilla_persona(datos, t)
    iniciales = (t.pila[:1] + t.apellidos[:1]).upper()

    def dibujar(x, y, radio, letra):
        anillos, rayas = formas.sello(semilla, radio)
        l.trazo(formas.transformar(anillos, x, y), linea=tinta, grosor=0.5)
        l.trazo(formas.transformar(rayas, x, y), linea=tinta, grosor=0.45)
        l.texto(iniciales, x, y - letra * 0.62, letra * 1.24, TITULAR, letra, tinta, espaciado=0.02, centrado=True)

    if formato == "estandar":
        dibujar(48, 48, 40, 21)
        l.texto(t.leyenda, 102, 12, 8, SANS_MEDIA, 7, tenue)
        _nombre_en_dos(l, t, 102, 23, 17, 156, SANS_MEDIA, tinta, espaciado=-0.02)
        detalle = [t.identificacion, t.momento, razon]
        l.lineas([d for d in detalle if d], 102, 61, 9.2, SANS, 7, tenue, limite=156)
    elif formato == "franja":
        dibujar(20, 20, 17, 9)
        l.texto(t.nombre, 46, 4, 14, SANS_MEDIA, 13, tinta, limite=214, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 46, 19, 8, SANS, 6.2, tenue, limite=214)
    else:
        dibujar(60, 34, 29, 15)
        l.texto(t.nombre, 60, 70, 13, SANS_MEDIA, 11.5, tinta, limite=110, espaciado=-0.01, centrado=True)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 60, 85, 8, SANS, 6.4, tenue, limite=110, centrado=True)


# «Mi firma»: (x, y, ancho, alto) del espacio de la firma. Los datos ocupan el resto y nunca quedan tapados.
ZONAS_FIRMA = {
    ("estandar", "arriba"): (6, 3, 254, 50),
    ("estandar", "izquierda"): (4, 6, 118, 84),
    ("franja", "izquierda"): (4, 3, 92, 34),
    ("cuadro", "arriba"): (8, 4, 104, 52),
}


def zona_firma(formato, distribucion):
    """En franja no entra la firma arriba, ni en cuadro a la izquierda: esos formatos tienen una sola distribución."""
    distribucion = {"franja": "izquierda", "cuadro": "arriba"}.get(formato, distribucion)
    return distribucion, ZONAS_FIRMA[formato, distribucion]


def ubicar_firma(formato, firma, tamano_imagen):
    """Recuadro (x, y, ancho, alto) de la imagen dentro de su espacio. La interfaz repite esta cuenta al arrastrar."""
    _, (zx, zy, zancho, zalto) = zona_firma(formato, firma.distribucion)
    pixeles_ancho, pixeles_alto = tamano_imagen
    escala = min(zancho / pixeles_ancho, zalto / pixeles_alto) * firma.tamano
    ancho, alto = pixeles_ancho * escala, pixeles_alto * escala
    return zx + (zancho - ancho) * firma.horizontal, zy + (zalto - alto) * firma.vertical, ancho, alto


def _textos_mi_firma(l, t, formato, distribucion, razon):
    tinta, tenue = "#1F242E", "#4F5662"
    distribucion, _ = zona_firma(formato, distribucion)
    if formato == "estandar" and distribucion == "arriba":
        l.texto(t.nombre, 6, 55, 18, SANS_MEDIA, 15, tinta, limite=254, espaciado=-0.02)
        detalle = (f"{t.leyenda}. {t.identificacion}", t.momento if not razon else f"{t.momento}. {razon}")
        l.lineas(detalle, 6, 74, 9.2, SANS, 7, tenue, limite=254)
    elif formato == "estandar":
        l.texto(t.leyenda, 128, 12, 8, SANS_MEDIA, 7, tenue)
        _nombre_en_dos(l, t, 128, 23, 16, 132, SANS_MEDIA, tinta, espaciado=-0.02)
        detalle = [t.identificacion, t.momento, razon]
        l.lineas([d for d in detalle if d], 128, 60, 9.2, SANS, 7, tenue, limite=132)
    elif formato == "franja":
        l.texto(t.nombre, 104, 4, 14, SANS_MEDIA, 12.5, tinta, limite=156, espaciado=-0.01)
        l.lineas((f"{t.leyenda}. {t.identificacion}", t.momento), 104, 19, 8, SANS, 6.2, tenue, limite=156)
    else:
        _nombre_en_dos(l, t, 6, 62, 14, 108, SANS_MEDIA, tinta, interlineado=1.02, espaciado=-0.02)
        l.lineas((t.leyenda, t.identificacion, t.momento_corto), 6, 92, 8, SANS, 6.4, tenue, limite=108)


def _mi_firma(l, t, datos, formato, fondo, razon, firma):
    tamano, _, _ = _imagen_comprimida(firma.imagen)
    l.imagen(firma.imagen, *ubicar_firma(formato, firma, tamano))
    _textos_mi_firma(l, t, formato, firma.distribucion, razon)


@lru_cache(maxsize=16)
def dibujar_fondo_mi_firma(formato, distribucion, datos):
    """Solo los datos de «Mi firma», sin la imagen: la vista previa pone la imagen encima para moverla sin redibujar."""
    lienzo = Lienzo(*FORMATOS[formato])
    _textos_mi_firma(lienzo, Textos(datos), formato, distribucion, None)
    return lienzo.pdf()

DIBUJOS = {
    "roseta": _roseta, "mosaico": _mosaico, "dial": _dial, "trazo": _trazo, "mandelbrot": _mandelbrot,
    "julia": _julia, "helecho": _helecho, "carreta": _carreta, "cielo": _cielo, "pulso": _pulso,
    "linea": _linea, "sello": _sello,
}


@lru_cache(maxsize=64)
def dibujar_aviso(diseno, datos, rotacion=0):
    """PDF de una página con el aviso. `rotacion` es la de la página donde se va a insertar."""
    lienzo = Lienzo(*FORMATOS[diseno.formato], rotacion)
    razon = datos.razon if diseno.mostrar_razon else None
    textos = Textos(datos)
    if diseno.estilo == "personalizado":
        _cadena(lienzo, textos, datos, diseno.formato, diseno.fondo, razon, diseno.aviso_personal)
    elif diseno.estilo == "mifirma":
        _mi_firma(lienzo, textos, datos, diseno.formato, diseno.fondo, razon, diseno.firma_propia)
    else:
        DIBUJOS[diseno.estilo](lienzo, textos, datos, diseno.formato, diseno.fondo, razon)
    if datos.muestra:
        lienzo.trazo(formas.rectangulo_redondeado(lienzo.ancho - 55, 1, 54, 10, 2), relleno="#FFFFFF", linea="#9C2718", grosor=0.6)
        lienzo.texto("VISTA PREVIA", lienzo.ancho - 28, 1, 10, SANS_NEGRITA, 6.4, "#9C2718", centrado=True)
    return lienzo.pdf()
