"""Saca las capturas del README usando la aplicación de verdad, con una persona, una tarjeta y un GAUDI ficticios.

capturas.py demo
capturas.py claro|oscuro [inicio] [con_tarjeta] [con_gaudi]
"""

import json
import math
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
from time import monotonic, sleep, time

# Antes de importar `comun`, que crea la tarjeta.
os.environ["ESIGN_PRUEBA_PERSONA"] = "Andrea Morales Vega|CPF-0-0000-0000|CA SINPE - PERSONA FISICA v2"
from PIL import Image, ImageDraw  # noqa: E402
import pypdfium2_raw  # noqa: E402

import comun  # noqa: E402
from comun import BASE, COMPILADO, MODULO, PIN, T  # noqa: E402

ESCALA = 2
ANCHO, ALTO, BAJA, PANEL, BARRA = 1280, 860, 640, 336, 60
FOTOS = COMPILADO / "capturas"
FOTOS.mkdir(exist_ok=True)
CASA, PROGRAMA, DOCUMENTOS = T / "casa", T / "programa", Path("/Users/andrea/Documents")
DATOS = CASA / "eSign"
PROGRAMA.mkdir()
DOCUMENTOS.mkdir(parents=True)
shutil.copy(COMPILADO / "debug" / "esign", PROGRAMA)
shutil.copy(next(Path(pypdfium2_raw.__file__).parent.glob("libpdfium.*")), PROGRAMA)
ENTORNO = {**os.environ, "DISPLAY": ":30", "XDG_DATA_HOME": str(CASA), "SLINT_SCALE_FACTOR": str(ESCALA), "ESIGN_PRUEBA_AGENTE": "1",
           "ESIGN_PRUEBA_MODULO": MODULO, "ESIGN_PRUEBA_TSA": f"{BASE}/tsa", "ESIGN_PRUEBA_RAIZ": str(T / "raiz.pem"),
           "ESIGN_PRUEBA_IDIOMA": "es-CR"}
ENTORNO.pop("WAYLAND_DISPLAY", None)
subprocess.Popen(["Xvfb", ":30", "-nocursor", "-fbdir", T, "-screen", "0", f"{ANCHO * ESCALA}x{ALTO * ESCALA}x24"], stderr=subprocess.DEVNULL)
sleep(1)

# Dónde está cada cosa.
CONTINUAR, RAZON, SOY_EL_AUTOR, TEMA, GAUDI, YA_ME_CONECTE, ABAJO = (1111, 781), (1111, 670), (1111, 685), (1104, 28), (1186, 588), (690, 473), (1111, BAJA - 57)
AVISO, ESQUINA, CORRER = (420, 772), (516, 811), (35, -42)

# El sello tarda lo suficiente para fotografiar ese paso.
responder, demora = comun.responder, {}


def con_demora(ruta, cuerpo):
    sleep(demora.get(ruta, 0))
    return responder(ruta, cuerpo)


comun.responder = con_demora


# --- Las manos ---

def x(*orden):
    return subprocess.run(["xdotool", *map(str, orden)], env=ENTORNO, capture_output=True, text=True).stdout.strip()


def mover(a, b):
    x("mousemove", round(a * ESCALA), round(b * ESCALA))


def clic(a, b, espera=0.6):
    mover(a, b)
    x("click", 1)
    sleep(espera)


def arrastrar(desde, hasta, pasos=12):
    mover(*desde)
    x("mousedown", 1)
    for n in range(1, pasos + 1):
        mover(*(a + (b - a) * n / pasos for a, b in zip(desde, hasta)))
        sleep(0.02)
    x("mouseup", 1)
    sleep(0.5)


def esperar(que, condicion, limite=20):
    fin = monotonic() + limite
    while monotonic() < fin:
        if r := condicion():
            return r
        sleep(0.05)
    imagen().save(FOTOS / f"fallo-{sys.argv[1]}.png")
    raise AssertionError(f"no llegó: {que}")


def ventana():
    return x("search", "--name", "^eSign")


def enfocar():
    esperar("el teclado", lambda: x("windowfocus", ventana()) or sleep(0.05) or x("getwindowfocus") == ventana())


def achicar():
    """Con la ventana baja, el panel queda sin tanto espacio vacío."""
    x("windowsize", ventana(), ANCHO * ESCALA, BAJA * ESCALA)
    sleep(0.8)


# --- Las fotos ---

def imagen():
    """Lee la pantalla de la memoria de Xvfb, en formato XWD: es mucho más rápido que pedírsela y no quita el teclado."""
    crudo = (T / "Xvfb_screen0").read_bytes()
    campos = struct.unpack(">25I", crudo[:100])
    ancho, alto, fila, colores = campos[4], campos[5], campos[12], campos[19]
    return Image.frombuffer("RGB", (ancho, alto), crudo[campos[0] + colores * 12:], "raw", "BGRX", fila, 1)


def foto(nombre, panel=False):
    mover(700, 1)
    sleep(0.4)
    i = imagen()
    if panel:
        i = i.crop(((ANCHO - PANEL) * ESCALA, BARRA * ESCALA, ANCHO * ESCALA, BAJA * ESCALA))
    # Las esquinas redondeadas y un borde fino la separan de la página.
    radio = 24 if panel else 16
    ImageDraw.Draw(i).rounded_rectangle((0, 0, i.width - 1, i.height - 1), radio, outline=(151, 166, 159), width=2)
    mascara = Image.new("L", (i.width * 2, i.height * 2))
    ImageDraw.Draw(mascara).rounded_rectangle((0, 0, mascara.width - 1, mascara.height - 1), radio * 2, 255)
    i.putalpha(mascara.resize(i.size, Image.LANCZOS))
    i.save(FOTOS / f"{nombre}.webp", quality=88, method=6)


class Ventana:
    def __init__(self, *archivos, tema, estilo="roseta", recientes=()):
        shutil.rmtree(CASA, ignore_errors=True)
        DATOS.mkdir(parents=True)
        for nombre, valor in {
                "preferencias": {"tema": tema, "modo": "tarjeta", "estilo": estilo, "fondo": "oscuro"},
                "identidad": {"nombre": comun.NOMBRE, "identificacion": "0-0000-0000", "tipo": "Cédula"},
                "recientes": {"guardar": True, "documentos": recientes}}.items():
            (DATOS / f"{nombre}.json").write_text(json.dumps(valor))
        self.p = subprocess.Popen([PROGRAMA / "esign", *archivos], env=ENTORNO, stderr=subprocess.DEVNULL)

    def __enter__(self):
        x("windowmove", esperar("la ventana", ventana), 0, 0)
        enfocar()
        sleep(1.8)

    def __exit__(self, *_):
        self.p.kill()
        self.p.wait()


def contrato():
    for viejo in DOCUMENTOS.iterdir():
        viejo.unlink()
    return shutil.copy(Path(__file__).with_name("contrato-014.pdf"), DOCUMENTOS)


# --- Las escenas ---

def inicio(tema):
    recientes = []
    contrato()
    for nombre, horas, metodo in (
            ("contrato-014-firmado.pdf", 0.2, "tarjeta"), ("Propuesta de identidad visual-firmado-gaudi.pdf", 3, "gaudi"),
            ("Planilla de honorarios-firmado.xlsx", 27, "gaudi"), ("Orden de compra 0382-firmado.pdf", 51, "tarjeta"),
            ("Acta de entrega, etapa 1-firmado.pdf", 98, "tarjeta")):
        (DOCUMENTOS / nombre).write_bytes(b"-")
        recientes.append({"ruta": str(DOCUMENTOS / nombre), "cuando": int(time() - horas * 3600), "metodo": metodo})
    with Ventana(tema=tema, recientes=recientes):
        foto(f"inicio-{tema}")


def con_tarjeta(tema):
    demora["/tsa"] = 4
    with Ventana(contrato(), tema=tema):
        arrastrar(AVISO, (AVISO[0] + CORRER[0], AVISO[1] + CORRER[1]))
        clic(*RAZON)
        clic(*SOY_EL_AUTOR, 0.8)
        foto(f"editor-{tema}")
        clic(*CONTINUAR, 1.5)
        achicar()
        x("type", "--delay", 12, PIN)
        foto(f"tarjeta-1-{tema}", panel=True)
        clic(*ABAJO, 2)
        foto(f"tarjeta-2-{tema}", panel=True)
        esperar("la copia firmada", (DOCUMENTOS / "contrato-014-firmado.pdf").exists)
        sleep(1.5)
        foto(f"tarjeta-3-{tema}", panel=True)
    demora.clear()


def con_gaudi(tema):
    import gaudi  # Cambia por quién responde el servidor.
    autor = comun.persona = comun.Autoridad(f"{comun.NOMBRE} (FIRMA)", comun.emisora, ocsp_url=True, firma=True, serie=comun.SERIE)
    with Ventana(contrato(), tema=tema, estilo="dial"):
        clic(*GAUDI, 0.8)
        clic(*YA_ME_CONECTE)
        clic(*CONTINUAR, 1)
        achicar()
        foto(f"gaudi-1-{tema}", panel=True)
        clic(*ABAJO, 1.5)
        copia = esperar("la copia para GAUDI", lambda: next(
            (c for c in (DATOS / "GAUDI").rglob("*.pdf") if c.stat().st_size), None))
        foto(f"gaudi-2-{tema}", panel=True)
        copia.write_bytes(gaudi.sellar(gaudi.con_evidencia(gaudi.firmar(copia.read_bytes(), autor), gaudi.evidencia(autor))))
        esperar("la copia firmada", (DOCUMENTOS / "contrato-014-firmado-gaudi.pdf").exists)
        sleep(1.5)
        foto(f"gaudi-3-{tema}", panel=True)


def demostracion():
    cuadros, tiempos, puntero = [], [], (640, 420)
    medida = (1100, round(1100 * ALTO / ANCHO))
    flecha = [(0, 0), (0, 17), (4, 13.2), (6.8, 19.4), (9.6, 18.2), (6.9, 12.2), (12.2, 12.2)]

    def cuadro(ms):
        i = imagen()
        puntos = [(puntero[0] * ESCALA + p * 3, puntero[1] * ESCALA + q * 3) for p, q in flecha]
        d = ImageDraw.Draw(i)
        d.polygon(puntos, fill=(20, 24, 22))
        d.line([*puntos, puntos[0]], fill="white", width=4, joint="curve")
        cuadros.append(i.resize(medida, Image.LANCZOS))
        tiempos.append(ms)

    def ir(a, b, pasos=8):
        nonlocal puntero
        desde = puntero
        for n in range(1, pasos + 1):
            s = (1 - math.cos(math.pi * n / pasos)) / 2
            puntero = desde[0] + (a - desde[0]) * s, desde[1] + (b - desde[1]) * s
            mover(*puntero)
            sleep(0.06)
            cuadro(45)

    def elegir(a, b):
        ir(a, b, 6)
        x("click", 1)
        sleep(0.5)
        cuadro(950)

    with Ventana(contrato(), tema="claro"):
        mover(*puntero)
        cuadro(700)
        ir(*AVISO)
        x("mousedown", 1)
        ir(560, 640, 10)
        ir(AVISO[0] + CORRER[0], AVISO[1] + CORRER[1], 10)
        x("mouseup", 1)
        cuadro(500)
        # De la esquina: primero a franja, después a cuadro y de vuelta a estándar.
        a, b = ESQUINA[0] + CORRER[0], ESQUINA[1] + CORRER[1]
        ir(a, b, 6)
        x("mousedown", 1)
        for corrida in ((50, -48), (-115, 38), (0, 0)):
            ir(a + corrida[0], b + corrida[1], 9)
            cuadro(700)
        x("mouseup", 1)
        for diseno in ((1226, 224), (998, 312), (1226, 312), (1074, 135)):
            elegir(*diseno)
        elegir(*TEMA)
        elegir(998, 135)
        elegir(*TEMA)
    cuadros[0].save(FOTOS / "demo.webp", save_all=True, append_images=cuadros[1:], duration=tiempos, loop=0, quality=80, method=4)
    print(len(cuadros), "cuadros,", sum(tiempos) / 1000, "segundos")


if sys.argv[1] == "demo":
    demostracion()
else:
    for escena in sys.argv[2:] or ("inicio", "con_tarjeta", "con_gaudi"):
        globals()[escena](sys.argv[1])
