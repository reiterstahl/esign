"""Cielo de San José de Costa Rica en un instante, con las estrellas más brillantes.

`datos/cielo.json` guarda ascensión recta y declinación en grados (J2000). Las estrellas hasta magnitud 4,5 vienen
del Yale Bright Star Catalogue y las líneas de constelaciones, de d3-celestial.
"""

from datetime import datetime, timezone
from functools import lru_cache
import json
from math import asin, atan2, cos, pi, radians, sin, tan
from pathlib import Path


LATITUD, LONGITUD = radians(9.933), -84.083
EPOCA = datetime(2000, 1, 1, 12, tzinfo=timezone.utc)


@lru_cache(maxsize=1)
def _catalogo():
    return json.loads((Path(__file__).with_name("datos") / "cielo.json").read_text(encoding="utf-8"))


def _proyectar(ascension, declinacion, sideral):
    """Disco de radio 1 con el norte arriba y el este a la izquierda, como se ve al mirar hacia arriba."""
    horario, declinacion = radians(sideral - ascension), radians(declinacion)
    altura = asin(sin(LATITUD) * sin(declinacion) + cos(LATITUD) * cos(declinacion) * cos(horario))
    acimut = atan2(-cos(declinacion) * sin(horario),
                   sin(declinacion) * cos(LATITUD) - cos(declinacion) * cos(horario) * sin(LATITUD))
    radio = tan((pi / 2 - altura) / 2) if altura > -pi / 3 else 9
    return -radio * sin(acimut), -radio * cos(acimut)


def _recortar(desde, hasta):
    """Deja la parte del segmento que está sobre el horizonte."""
    dentro = [x * x + y * y <= 1 for x, y in (desde, hasta)]
    if all(dentro):
        return desde, hasta
    if not any(dentro):
        return None
    adentro, afuera = (desde, hasta) if dentro[0] else (hasta, desde)
    inicio, corte = adentro, afuera
    for _ in range(12):
        medio = ((adentro[0] + corte[0]) / 2, (adentro[1] + corte[1]) / 2)
        if medio[0] ** 2 + medio[1] ** 2 <= 1:
            adentro = medio
        else:
            corte = medio
    return inicio, adentro


def cielo(instante):
    """Estrellas (x, y, magnitud) y segmentos de las constelaciones sobre el horizonte."""
    dias = (instante - EPOCA).total_seconds() / 86400
    sideral = (280.46061837 + 360.98564736629 * dias + LONGITUD) % 360
    catalogo = _catalogo()
    estrellas = [(*_proyectar(a, d, sideral), m) for a, d, m in catalogo["estrellas"]]
    segmentos = []
    for linea in catalogo["lineas"]:
        puntos = [_proyectar(a, d, sideral) for a, d in linea]
        segmentos += [s for s in map(_recortar, puntos, puntos[1:]) if s]
    return [e for e in estrellas if e[0] ** 2 + e[1] ** 2 < 0.97], segmentos
