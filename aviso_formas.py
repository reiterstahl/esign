"""Geometría de los avisos. Cada forma sale de un dato de la firma y se repite con los mismos datos.

Los trazos son listas de instrucciones: ("M", x, y), ("L", x, y), ("C", x1, y1, x2, y2, x, y) y ("Z",).
Las coordenadas crecen hacia la derecha y hacia abajo.
"""

from math import cos, pi, sin
from unicodedata import normalize


ARCO = 0.5522847498  # Distancia de control para aproximar un cuarto de círculo.


def rectangulo(x, y, ancho, alto):
    return [("M", x, y), ("L", x + ancho, y), ("L", x + ancho, y + alto), ("L", x, y + alto), ("Z",)]


def rectangulo_redondeado(x, y, ancho, alto, radio):
    k = radio * (1 - ARCO)
    derecha, abajo = x + ancho, y + alto
    return [
        ("M", x + radio, y), ("L", derecha - radio, y), ("C", derecha - k, y, derecha, y + k, derecha, y + radio),
        ("L", derecha, abajo - radio), ("C", derecha, abajo - k, derecha - k, abajo, derecha - radio, abajo),
        ("L", x + radio, abajo), ("C", x + k, abajo, x, abajo - k, x, abajo - radio),
        ("L", x, y + radio), ("C", x, y + k, x + k, y, x + radio, y), ("Z",),
    ]


def circulo(x, y, radio):
    k = radio * ARCO
    return [
        ("M", x - radio, y), ("C", x - radio, y - k, x - k, y - radio, x, y - radio),
        ("C", x + k, y - radio, x + radio, y - k, x + radio, y),
        ("C", x + radio, y + k, x + k, y + radio, x, y + radio),
        ("C", x - k, y + radio, x - radio, y + k, x - radio, y), ("Z",),
    ]


def polilinea(puntos, cerrar=False):
    trazo = [("M" if i == 0 else "L", x, y) for i, (x, y) in enumerate(puntos)]
    return trazo + [("Z",)] if cerrar else trazo


def transformar(trazo, dx=0, dy=0, escala=1):
    return [
        (orden, *(n * escala + (dy if i % 2 else dx) for i, n in enumerate(valores)))
        for orden, *valores in trazo
    ]


def roseta(semilla, interior=False):
    """Guilloché centrado en el origen. La semilla identifica a la persona firmante."""
    b = semilla[8:] if interior else semilla
    n = 7 + b[0] % 8
    m = n + 3 + b[1] % 9
    k = 2 + b[2] % 4
    onda, rizo, fase = 5 + b[3] % 6, 2.5 + b[4] % 4, b[5] / 40
    base, lineas, pasos = (17, 9, 260) if interior else (31, 11, 260)
    trazo = []
    for j in range(lineas):
        desfase = 2 * pi * j / lineas
        puntos = []
        for i in range(pasos):
            t = 2 * pi * i / pasos
            r = base + onda * sin(n * t + desfase) + rizo * cos(m * t - desfase * k + fase)
            puntos.append((r * cos(t), r * sin(t)))
        trazo += polilinea(puntos, cerrar=True)
    return trazo


def mosaico(huella, columnas=4, filas=4, lado=24):
    """Piezas del mosaico como pares (color, trazo). El color es un índice de la paleta."""
    fondos, piezas = [], []
    for i in range(columnas * filas):
        x, y = i % columnas * lado, i // columnas * lado
        forma, tinta = huella[i], huella[i + 16]
        fondo = tinta % 5
        color = (fondo + 1 + (tinta >> 4) % 4) % 5
        fondos.append((fondo, rectangulo(x, y, lado, lado)))

        esquinas = ((x, y), (x + lado, y), (x + lado, y + lado), (x, y + lado))
        giro = (forma >> 3) % 4
        p, q, opuesta, z = (esquinas[(giro + paso) % 4] for paso in range(4))

        def cuarto(centro, desde, hasta):
            controles = [
                tuple(punto[eje] + ARCO * (otro[eje] - centro[eje]) for eje in (0, 1))
                for punto, otro in ((desde, hasta), (hasta, desde))
            ]
            return [("M", *centro), ("L", *desde), ("C", *controles[0], *controles[1], *hasta), ("Z",)]

        tipo = forma % 6
        if tipo in (0, 1):
            trazo = cuarto(p, q, z)
        elif tipo == 2:
            medio = ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
            cima = ((medio[0] + (z[0] - p[0]) / 2), (medio[1] + (z[1] - p[1]) / 2))
            trazo = cuarto(medio, p, cima) + cuarto(medio, cima, q)
        elif tipo == 3:
            trazo = polilinea((p, q, opuesta), cerrar=True)
        elif tipo == 4:
            trazo = circulo(x + lado / 2, y + lado / 2, lado / 3)
        else:
            trazo = cuarto(p, q, z) + cuarto(opuesta, z, q)
        piezas.append((color, trazo))
    return fondos + piezas


def marcas_dial(minutos):
    """Devuelve las marcas encendidas, las apagadas y la aguja, centradas en el origen."""
    encendidas, apagadas, aguja = [], [], []
    for i in range(96):
        angulo = 2 * pi * i / 96 - pi / 2
        interior = 44 - (5 if i % 4 else 9)
        marca = polilinea([(r * cos(angulo), r * sin(angulo)) for r in (44, interior)])
        (encendidas if minutos is not None and i * 15 <= minutos else apagadas).extend(marca)
    if minutos is not None:
        angulo = 2 * pi * minutos / 1440 - pi / 2
        aguja = polilinea([(r * cos(angulo), r * sin(angulo)) for r in (43, 34)])
    return encendidas, apagadas, aguja


def marcas_regla(minutos, x, ancho):
    encendidas, apagadas = [], []
    for i in range(96):
        posicion = x + i * ancho / 95
        marca = polilinea([(posicion, 0), (posicion, 5 if i % 4 else 9)])
        (encendidas if minutos is not None and i * 15 <= minutos else apagadas).extend(marca)
    return encendidas, apagadas


def trazo_nombre(nombre, ancho, alto, lineas):
    """Cinta de líneas que sigue las letras del nombre. La primera línea es la principal."""
    letras = [ord(c) - 97 for c in normalize("NFD", nombre).lower() if "a" <= c <= "z"] or [12]
    if len(letras) == 1:
        letras *= 2
    valores = [letra / 25 for letra in letras]
    vueltas = max(4, min(11, round(len(valores) / 1.7), round(ancho / alto * 2.6)))
    pasos, margen = 420, ancho * 0.07
    amplitud = min(ancho * 0.085, alto * 0.36)

    def altura(t):
        posicion = t * (len(valores) - 1)
        i = min(int(posicion), len(valores) - 2)
        f = posicion - i
        return valores[i] + (valores[i + 1] - valores[i]) * f * f * (3 - 2 * f)

    cinta = []
    for j in range(lineas):
        u = j / (lineas - 1)
        puntos = []
        for i in range(pasos + 1):
            t = i / pasos
            fuerza = (0.18 + 0.82 * altura(t)) * sin(pi * min(1, t * 0.93 + 0.05)) ** 0.55
            fase = 2 * pi * vueltas * t + altura(t) * 1.6 + u * 0.55
            puntos.append((
                margen + (ancho - 2 * margen) * t + cos(fase) * amplitud * fuerza * (1 - u * 0.25) + u * 5 * (t - 0.4),
                alto * 0.52 - sin(fase - 0.5) * alto * 0.43 * fuerza * (1 - u * 0.5) - (t - 0.5) * alto * 0.12,
            ))
        cinta.append(polilinea(puntos))
    return cinta
