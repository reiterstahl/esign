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


def _hoja(x, y, angulo, largo, ancho):
    """Folíolo con punta, que nace en (x, y)."""
    c, s = cos(angulo), sin(angulo)

    def punto(a, b):
        return x + a * c - b * s, y + a * s + b * c

    return [
        ("M", x, y), ("C", *punto(largo * 0.15, -ancho), *punto(largo * 0.7, -ancho * 0.75), *punto(largo, 0)),
        ("C", *punto(largo * 0.7, ancho * 0.55), *punto(largo * 0.15, ancho * 0.6), x, y), ("Z",),
    ]


def helecho(semilla, largo):
    """Fronda que nace en el origen, crece hacia arriba y se enrolla. Devuelve el tallo, los nervios y las hojas."""
    sentido = 1 if semilla[0] % 2 else -1
    pares = 7 + semilla[1] % 7
    inclinacion = -pi / 2 - sentido * (0.15 + semilla[2] / 255 * 0.25)
    enrollado = 5.6 + semilla[3] / 255 * 2.6
    apertura = 0.85 + semilla[4] / 255 * 0.45
    vigor = 0.27 + semilla[5] / 255 * 0.17
    caida = 0.2 + semilla[6] / 255 * 0.6
    pasos = 240
    x = y = 0.0
    angulo, tallo = inclinacion, [(0.0, 0.0)]
    rumbo = [angulo]
    for i in range(pasos):
        t = i / pasos
        angulo = inclinacion + sentido * (0.75 * t + enrollado * max(0, t - 0.56) ** 2 * 5.6)
        avance = largo / pasos
        x, y = x + cos(angulo) * avance, y + sin(angulo) * avance
        tallo.append((x, y))
        rumbo.append(angulo)

    nervios, hojas = [], []
    for k in range(pares * 2):
        t = 0.12 + 0.6 * (k / (pares * 2 - 1)) ** 0.9
        i = min(int(t * pasos), pasos)
        lado = 1 if k % 2 else -1
        tamano = largo * vigor * max(0, sin(pi * (0.24 + 0.76 * (t - 0.12) / 0.61))) ** 0.8
        if lado == sentido:
            tamano *= 1 - 0.55 * max(0, t - 0.3) / 0.42  # El lado interior deja libre la espiral.
        if tamano < largo * 0.012:
            continue
        direccion = rumbo[i] + lado * apertura * (1 - 0.25 * t)
        px, py = tallo[i]
        curva = [(px, py)]
        cantidad = max(3, round(tamano / (largo * 0.026)))
        for n in range(cantidad):
            u = (n + 1) / cantidad
            paso = tamano / cantidad
            giro = direccion - lado * (0.5 - caida) * u
            px, py = px + cos(giro) * paso, py + sin(giro) * paso
            curva.append((px, py))
            hoja = min(tamano * 0.22, largo * 0.052) * (1 - u) ** 0.6 + largo * 0.008
            for cara in (-1, 1):
                hojas += _hoja(px, py, giro + cara * 1.0, hoja, hoja * 0.24)
        hojas += _hoja(px, py, giro, largo * 0.02, largo * 0.005)
        nervios += polilinea(curva)
    return polilinea(tallo), nervios, hojas


def carreta(semilla):
    """Rueda pintada, centrada en el origen y de radio 46. Devuelve pares (color, trazo); el color es un índice."""
    puntas = (8, 10, 12, 16)[semilla[0] % 4]
    tonos = [1, 2, 3, 4]
    for i in range(3, 0, -1):
        j = semilla[i] % (i + 1)
        tonos[i], tonos[j] = tonos[j], tonos[i]
    a, b, c, d = tonos
    blanco, tinta = 5, 0
    piezas = [(tinta, circulo(0, 0, 46)), (a, circulo(0, 0, 45))]

    def polar(radio, angulo):
        return radio * cos(angulo), radio * sin(angulo)

    def petalo(angulo, desde, hasta, medio, base=0.0):
        punta = polar(hasta, angulo)
        cuerpo = desde + (hasta - desde) * 0.62
        return [
            ("M", *polar(desde, angulo - base)),
            ("C", *polar(desde + (hasta - desde) * 0.2, angulo - medio), *polar(cuerpo, angulo - medio * 1.15), *punta),
            ("C", *polar(cuerpo, angulo + medio * 1.15), *polar(desde + (hasta - desde) * 0.2, angulo + medio),
             *polar(desde, angulo + base)),
            ("Z",),
        ]

    def corona(cantidad, color, desde, hasta, medio, giro=0.0, base=0.0):
        trazo = []
        for k in range(cantidad):
            trazo += petalo(2 * pi * (k + giro) / cantidad - pi / 2, desde, hasta, medio, base)
        piezas.append((color, trazo))

    def puntos(cantidad, color, radio, tamano, giro=0.0):
        trazo = []
        for k in range(cantidad):
            trazo += circulo(*polar(radio, 2 * pi * (k + giro) / cantidad - pi / 2), tamano)
        piezas.append((color, trazo))

    def triangulos(cantidad, color, desde, hasta):
        trazo = []
        for k in range(cantidad):
            t, m = 2 * pi * k / cantidad - pi / 2, pi / cantidad
            trazo += polilinea([polar(desde, t - m), polar(hasta, t), polar(desde, t + m)], cerrar=True)
        piezas.append((color, trazo))

    paso = pi / puntas
    # Borde
    if semilla[4] % 3 == 0:
        triangulos(puntas * 3, blanco, 45, 39.5)
    elif semilla[4] % 3 == 1:
        puntos(puntas * 3, blanco, 42, 1.5)
        puntos(puntas * 3, tinta, 42, 0.6)
    else:
        triangulos(puntas * 2, blanco, 45, 38.8)
        puntos(puntas * 2, d, 42.9, 1.2)
    piezas.append((tinta, circulo(0, 0, 38.6)))
    piezas.append((b, circulo(0, 0, 37.8)))
    # Pétalos grandes y los que asoman entre ellos
    corona(puntas, tinta, 15, 37.6, paso * 0.98, 0.5)
    corona(puntas, c, 15, 36.6, paso * 0.86, 0.5)
    corona(puntas, blanco, 15, 37.4, paso * 0.80)
    corona(puntas, d, 15, 35.4, paso * 0.60)
    if semilla[5] % 2:
        corona(puntas, tinta, 19, 31, paso * 0.22)
        puntos(puntas, blanco, 32.2, 1.0, 0.5)
    else:
        corona(puntas, blanco, 20, 29, paso * 0.26)
        puntos(puntas, tinta, 30.5, 1.1, 0.5)
    # Centro
    piezas.append((tinta, circulo(0, 0, 19)))
    piezas.append((a, circulo(0, 0, 18.2)))
    if semilla[6] % 2:
        triangulos(puntas, blanco, 18.2, 13.4)
    else:
        puntos(puntas, blanco, 15.7, 1.3, 0.5)
    piezas.append((tinta, circulo(0, 0, 12.6)))
    piezas.append((blanco, circulo(0, 0, 11.9)))
    corona(8, c, 2, 11.4, pi / 8 * 0.95)
    corona(8, b, 2, 8.2, pi / 8 * 0.7, 0.5)
    piezas.append((tinta, circulo(0, 0, 3.4)))
    piezas.append((d if d != 0 else a, circulo(0, 0, 2.6)))
    return piezas


def pulso(huella, ancho, alto, separacion=0.42):
    """Una barra por cada dígito hexadecimal de la huella. La altura de la barra es el valor del dígito."""
    digitos = [valor for byte in huella for valor in (byte >> 4, byte & 15)]
    paso = ancho / len(digitos)
    grosor = paso * (1 - separacion)
    barras = []
    for i, valor in enumerate(digitos):
        altura = alto * (0.07 + 0.93 * valor / 15)
        barras.append(rectangulo_redondeado(i * paso, (alto - altura) / 2, grosor, altura, min(grosor / 2, altura / 2)))
    return barras


def curva_suave(puntos):
    """Curva que pasa por todos los puntos (Catmull-Rom convertida a Bézier)."""
    trazo = [("M", *puntos[0])]
    for i in range(len(puntos) - 1):
        p0, p1, p2 = puntos[max(i - 1, 0)], puntos[i], puntos[i + 1]
        p3 = puntos[min(i + 2, len(puntos) - 1)]
        trazo.append(("C", p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6,
                      p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6, *p2))
    return trazo


def hilo(huella, ancho, amplitud=0.9):
    """Línea de firma con una ondulación mínima: un punto por cada byte de la huella."""
    paso = ancho / (len(huella) - 1)
    return curva_suave([(i * paso, (byte / 255 - 0.5) * 2 * amplitud) for i, byte in enumerate(huella)])


def sello(semilla, radio, marcas=72):
    """Anillo doble con marcas radiales cuyo largo sale de la semilla de la persona."""
    interior = radio * 0.84
    banda = radio - interior
    rayas = []
    for i in range(marcas):
        valor = (semilla[i // 4 % len(semilla)] >> (2 * (i % 4))) & 3
        largo = banda * (0.3 + 0.16 * valor)
        angulo = 2 * pi * i / marcas - pi / 2
        inicio = interior + (banda - largo) / 2
        rayas += polilinea([(cos(angulo) * inicio, sin(angulo) * inicio),
                            (cos(angulo) * (inicio + largo), sin(angulo) * (inicio + largo))])
    return circulo(0, 0, radio) + circulo(0, 0, interior), rayas
