"""Lee el aviso personal del perfil local. El archivo contiene colores y geometría."""

from dataclasses import dataclass
import json
import re

from aviso_formas import polilinea


@dataclass(frozen=True)
class Paleta:
    papel: str
    cuadricula: str
    texto: str
    tenue: str
    via: str
    halo: str


@dataclass(frozen=True)
class AvisoPersonal:
    nombre: str
    claro: Paleta
    oscuro: Paleta
    acento: str
    tinta_marca: str
    contorno: str
    marca: tuple


def _color(valor):
    if not isinstance(valor, str) or not re.fullmatch(r"#[0-9a-fA-F]{6}", valor):
        raise ValueError("Color inválido.")
    return valor


def _marca(poligonos):
    if not isinstance(poligonos, list) or not 1 <= len(poligonos) <= 16:
        raise ValueError("Marca inválida.")
    trazos = []
    for puntos in poligonos:
        if not isinstance(puntos, list) or not 3 <= len(puntos) <= 64:
            raise ValueError("Polígono inválido.")
        for punto in puntos:
            if (not isinstance(punto, list) or len(punto) != 2
                    or not all(type(n) in (int, float) and 0 <= n <= 450 for n in punto)):
                raise ValueError("Punto inválido.")
        trazos.extend(polilinea(puntos, cerrar=True))
    return tuple(trazos)


def cargar_aviso_personal(ruta):
    try:
        with ruta.open("rb") as archivo:
            contenido = archivo.read(32769)
        if len(contenido) > 32768:
            return None
        perfil = json.loads(contenido.decode("utf-8-sig"))
        if not isinstance(perfil, dict) or perfil.get("version") != 1:
            return None
        nombre = perfil["nombre"].strip()
        if not 1 <= len(nombre) <= 24 or not nombre.isprintable():
            return None
        claro = Paleta(**{clave: _color(valor) for clave, valor in perfil["claro"].items()})
        oscuro = Paleta(**{clave: _color(valor) for clave, valor in perfil["oscuro"].items()})
        return AvisoPersonal(nombre, claro, oscuro, _color(perfil["acento"]), _color(perfil["tinta_marca"]),
                             _color(perfil["contorno"]), _marca(perfil["marca"]))
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError):
        return None
