"""Conjuntos de Mandelbrot y de Julia como curvas de nivel vectoriales."""

from cmath import exp, phase
from functools import lru_cache
from math import gcd, log, log2, pi, sin, sqrt

from aviso_formas import polilinea


# Bulbos de la cardioide principal: cada fracción da una forma de brazos distinta.
BULBOS = tuple((p, q) for q in range(3, 10) for p in range(1, q) if gcd(p, q) == 1)
ESCAPE = 4096.0
LOG_ESCAPE = log(ESCAPE)


def borde_cardioide(giro):
    """Punto del borde de la cardioide principal para un giro interno entre 0 y 1."""
    w = exp(2j * pi * giro)
    return w / 2 - w * w / 4


def _normal(giro):
    """Dirección unitaria hacia afuera de la cardioide."""
    w = exp(2j * pi * giro)
    tangente = 1j * (w - w * w) / 2
    return -1j * tangente / abs(tangente)


def bulbo(p, q):
    """Centro, radio aproximado y dirección del bulbo p/q."""
    giro, radio = p / q, sin(pi * p / q) / (q * q)
    return borde_cardioide(giro) + _normal(giro) * radio, radio, _normal(giro)


def _escape(z, c, limite, parametro):
    """Conteo continuo de iteraciones y distancia al conjunto. Dentro del conjunto la distancia es cero.

    `parametro` indica si se recorre el plano de c (Mandelbrot) o el de z (Julia).
    """
    zr, zi, cr, ci = z.real, z.imag, c.real, c.imag
    dr, di, suma = (0.0, 0.0, 1.0) if parametro else (1.0, 0.0, 0.0)
    for n in range(limite):
        rr, ii = zr * zr, zi * zi
        if rr + ii > ESCAPE:
            modulo = sqrt(rr + ii)
            distancia = modulo * log(modulo) / max(sqrt(dr * dr + di * di), 1e-12)
            return n + 1 - log2(log(rr + ii) / LOG_ESCAPE), distancia
        dr, di = 2 * (zr * dr - zi * di) + suma, 2 * (zr * di + zi * dr)
        zr, zi = rr - ii + cr, 2 * zr * zi + ci
    return float(limite), 0.0


def _interior(c):
    """Cardioide principal y bulbo de periodo dos, que no necesitan iterarse."""
    x, y2 = c.real, c.imag * c.imag
    q = (x - 0.25) ** 2 + y2
    return q * (q + x - 0.25) <= 0.25 * y2 or (x + 1) ** 2 + y2 <= 0.0625


def _curvas(campo, columnas, filas, nivel, paso, minimo):
    """Contornos cerrados de la región con valor mayor o igual al nivel (cuadrados marchantes)."""
    siguiente = {}

    def cruce(i, j, horizontal):
        a = campo[j][i]
        b = campo[j][i + 1] if horizontal else campo[j + 1][i]
        t = min(max((nivel - a) / (b - a), 0.02), 0.98)
        return (i + t, j) if horizontal else (i, j + t)

    for j in range(filas - 1):
        arriba, abajo = campo[j], campo[j + 1]
        for i in range(columnas - 1):
            caso = ((arriba[i] >= nivel) | (arriba[i + 1] >= nivel) << 1
                    | (abajo[i + 1] >= nivel) << 2 | (abajo[i] >= nivel) << 3)
            if caso in (0, 15):
                continue
            lados = {"n": (i, j, True), "e": (i + 1, j, False), "s": (i, j + 1, True), "o": (i, j, False)}
            for desde, hasta in {
                1: ("no",), 2: ("en",), 3: ("eo",), 4: ("se",), 5: ("no", "se"), 6: ("sn",), 7: ("so",),
                8: ("os",), 9: ("ns",), 10: ("en", "os"), 11: ("es",), 12: ("oe",), 13: ("ne",), 14: ("on",),
            }[caso]:
                siguiente[lados[desde]] = lados[hasta]

    trazo = []
    while siguiente:
        inicio, lado = siguiente.popitem()
        vuelta = [inicio]
        while lado != inicio:
            vuelta.append(lado)
            lado = siguiente.pop(lado, inicio)
        puntos = [cruce(*lado) for lado in vuelta]
        area = abs(sum(x1 * y2 - x2 * y1 for (x1, y1), (x2, y2) in zip(puntos, puntos[1:] + puntos[:1]))) / 2
        if area * paso * paso >= minimo:
            trazo += polilinea([((x - 1) * paso, (y - 1) * paso) for x, y in _simplificar(puntos)], cerrar=True)
    return trazo


def _simplificar(puntos, tolerancia=0.12):
    """Quita los puntos que casi no se apartan de la línea entre sus vecinos."""
    salida = []
    for i, (x, y) in enumerate(puntos):
        if salida and len(puntos) > 8:
            (ax, ay), (bx, by) = salida[-1], puntos[(i + 1) % len(puntos)]
            largo = ((bx - ax) ** 2 + (by - ay) ** 2) ** 0.5
            if largo < 3 and abs((bx - ax) * (ay - y) - (ax - x) * (by - ay)) < tolerancia * max(largo, 0.01):
                continue
        salida.append((x, y))
    return salida


def _capas(funcion, escala, ancho, alto, bandas, paso, minimo, filo, orla):
    """Bandas de nivel de lejos a cerca, la orla y el conjunto, en una caja de ancho × alto puntos."""
    columnas, filas = int(ancho / paso) + 3, int(alto / paso) + 3
    nada = [-1e9] * columnas
    conteo, cercania = [nada], [nada]
    for j in range(1, filas - 1):
        valores = [funcion((i - 1) * paso, (j - 1) * paso) for i in range(1, columnas - 1)]
        conteo.append([-1e9, *(v for v, _ in valores), -1e9])
        # La cercanía se mide en puntos del aviso. Adentro es apenas positiva para interpolar un borde suave.
        cercania.append([-1e9, *(-d / escala if d else 0.2 for _, d in valores), -1e9])
    conteo.append(nada)
    cercania.append(nada)
    fuera = sorted(v for fila, cerca in zip(conteo, cercania) for v, d in zip(fila, cerca) if v > -1e8 and d < -orla)
    niveles = sorted({round(fuera[len(fuera) * k // bandas], 3) for k in range(1, bandas)}) if fuera else []
    capas = [_curvas(conteo, columnas, filas, nivel, paso, minimo) for nivel in niveles]
    return tuple(capas), _curvas(cercania, columnas, filas, -orla, paso, minimo), _curvas(
        cercania, columnas, filas, -filo, paso, minimo)


@lru_cache(maxsize=16)
def mandelbrot(centro, escala, giro, ancho, alto, *, limite=110, bandas=8, paso=0.5, minimo=0.1, filo=0.16, orla=0.6):
    """Capas del conjunto. `escala` es la parte del plano complejo que ocupa un punto del aviso."""
    vuelta = exp(1j * giro) * escala

    def valor(x, y):
        c = centro + complex(x - ancho / 2, alto / 2 - y) * vuelta
        return (float(limite), 0.0) if _interior(c) else _escape(0j, c, limite, True)

    return _capas(valor, escala, ancho, alto, bandas, paso, minimo, filo, orla)


@lru_cache(maxsize=16)
def julia(c, escala, giro, ancho, alto, *, limite=110, bandas=8, paso=0.5, minimo=0.1, filo=0.16, orla=0.6):
    vuelta = exp(1j * giro) * escala

    def valor(x, y):
        return _escape(complex(x - ancho / 2, alto / 2 - y) * vuelta, c, limite, False)

    return _capas(valor, escala, ancho, alto, bandas, paso, minimo, filo, orla)


def vista_mandelbrot(huella, rumbo):
    """Centro, acercamiento y giro que le tocan a un documento. `rumbo` es hacia donde crece el bulbo."""
    centro, radio, normal = bulbo(*BULBOS[huella[0] % len(BULBOS)])
    giro = phase(normal) - rumbo + (huella[2] / 255 - 0.5) * 0.7
    return centro + normal * radio * 1.5, radio * (4.8 + huella[1] / 255 * 1.4), giro


def punto_julia(semilla):
    """Parámetro apenas fuera de la cardioide, donde el conjunto forma cadenas de espirales."""
    giro = 0.09 + 0.31 * (semilla[0] * 256 + semilla[1]) / 65535
    if semilla[2] % 2:
        giro = 1 - giro
    return borde_cardioide(giro) + _normal(giro) * (0.004 + 0.010 * semilla[3] / 255)
